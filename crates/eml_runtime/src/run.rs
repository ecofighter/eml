//! 実行の駆動。runの始めと終わり (docs/spec/native.mdの「実行の始めと終わり」)、workerのfactoryと、スタックの形
//! (docs/spec/native.mdの「安全点」) を持つ。ループとworkerのスレッドは`eml_sched::sequence::run`のものである。
#![allow(unsafe_code)]

use std::mem::ManuallyDrop;
use std::sync::{Arc, Mutex, PoisonError};

use eml_heap::{Control, Ctx, Fault, Frozen, HostRef, IoDriver, Mode, Owners, Stop, Word};
use eml_sched::cells::TaskStats;
use eml_sched::config::{Finished, RunConfig, RunStats, Sched, Seat};
use eml_sched::driver::DriverKind;
use eml_sched::error::{RunFault, RuntimeError};
use eml_sched::exec::{Env, Halt, Place, Workers};
use eml_sched::policy::Standard;
use eml_sched::run::{Cause, Stopped};
use eml_sched::sequence::{self, Counts, Outcome, Start};

use crate::arch;
use crate::constants::{self, Datum};
use crate::enter::detached;
use crate::exec::NativeExec;
use crate::image::{
    CRow, Census, DATUM_BIG_INT, DATUM_C, DATUM_EFFECT, DATUM_EMPTY_MUT_ARRAY, DATUM_FLOAT,
    DATUM_FN, DATUM_MASK, DATUM_SIG, DATUM_STRING, DatumRow, Entrances, Image, Options,
};
use crate::limits::{self, Bounds, Limit, Limits};
use crate::loads::Loads;
use crate::mode::Engine;
use crate::stack;
use crate::worker::{NATIVE_CODE, Worker};

/// workerのスタックに予約するバイト数。予約するだけで、ページはスタックが伸びるにつれて確定する。
pub const WORKER_STACK: usize = 1 << 30;
/// runが始めたスレッドで、スタックの最も低いアドレス (`base`) から`hard`までのバイト数。`Aborting`の間に`hard`より
/// 下に作られうるいちばん大きいフレーム (`eml$apply$m`のフレームで、1.5 MBほど) とサービスのフレームを足した量より
/// 大きい (docs/spec/native.mdの「タスクの上限」)。
pub const STACK_HARD_MARGIN: usize = 2 << 20;
/// 呼ぶスレッドで、`base`から`hard`までのバイト数。始めたスレッドと同じである (docs/spec/native.mdの「安全点」)。
pub const CALLER_HARD_MARGIN: usize = 2 << 20;
/// `hard`から、ふつうに動くときの上限`real`までのバイト数。
pub const LIMIT_HEADROOM_BYTES: usize = 2 << 20;
/// 呼ぶスレッドのスタックが`base`と`top`の間にこれだけしか持たなければ、そのスレッドではコードを動かさない。
pub(crate) const CALLER_LEAST: usize = 4 << 20;
/// 呼ぶスレッドでコードを動かせないときの誤り (docs/spec/native.mdの「実行の始めと終わり」)。
pub const TOO_SMALL: &str = "the calling thread's stack is too small for main-thread tasks";

pub(crate) fn fault(fault: RunFault) -> RuntimeError {
    RuntimeError::Fault {
        fault,
        function: NATIVE_CODE.to_string(),
        at: None,
        trace: None,
    }
}

pub(crate) fn internal(what: &'static str) -> RuntimeError {
    fault(RunFault::Internal(what))
}

/// 呼ぶスレッドのスタックの`base`と`top`を測る。`base`と`top`の間が`CALLER_LEAST`以下なら、そのスレッドではコードを
/// 動かさないので`TOO_SMALL`の誤りを返す。合わせた席ではrunの始めに、分かれた席ではメインのworkerが最初の項で
/// 呼ぶ (docs/spec/native.mdの「メインのworker」)。
pub(crate) fn caller_stack() -> Result<(usize, usize), RuntimeError> {
    stack::caller()
        .filter(|&(base, top)| top - base > CALLER_LEAST)
        .ok_or_else(|| internal(TOO_SMALL))
}

/// `loads`のプログラムを、スケジューラのrunの手順 (`eml_sched::sequence::run`) で走らせる。`config.seat`の席で動き、
/// 合わせた席では呼ぶスレッドがworker 0である。`driver`は、渡せばworker 0のdriverになる。
///
/// `config.control`は、その間にほかのrunかスレッドが使うことがある (docs/spec/lir.mdの「エンジンの約束」のR-1)。
/// このrunは、`Control`から読んだ値でどの`unsafe`の操作も守らず、ヒープを読むか落とすかは、`settle`が`Retired.ran`と
/// `driver_kept`だけで決める。
///
/// # Safety
/// `loads`のどの`Image`も、表は呼び出しの間生きていて変わらず、どの`Str`もUTF-8を持つ。どの`DatumRow.slot`も、ほかの
/// 誰も使わない書ける1語で、8にそろう。`DATUM_MASK`の行は、行そのものもその`items`の指す項目も、そのslotを読むコードか、
/// 読んだ語を使うコードが動きうる間、動かず変わらない (docs/spec/native.mdの「データ」)。
/// 呼び出しは、同じ`loads`のほかのrunと重ならない。
/// `entrances`のthunkと、それが呼ぶエントリ (`entries::<M>()`) は、どれもモード`M`のものである。
/// `entrances.main.thunk`を`entrances.main.code`と`entrances.argv`で呼ぶことは、`loads`のためにコンパイルしたemlの
/// コードへの正しい呼び出しであるか、そのコードの規則を守る代役を走らせる。`entrances.root_result`があれば、それを
/// 根の`Task`を`argv[0]`に入れて呼ぶことも同じである。どの`Door`の`params`も、その`code`の関数の仮引数の数である。
/// ただし`root_result`がなければ、呼ぶ側は`main`の引数を自分で`argv`に置いてよく、そのときの`main.params`は0である。
/// runは`params`を、項に渡す語の数と比べるためにだけ読む。代役は`ctx`を呼ばれたスレッドの上でだけ使い、emlのコードか
/// エントリの呼び出しをまたいでそれへの参照を持たない。panicで巻き戻らない。`eml_fatal`で終わりうる呼び出しをまたいで、
/// デストラクタを持つ値を生かしておかない。emlのコードが残しうる状態の`ctx`で戻る。`entrances.start`、`resume`、
/// `resume_io`、`job`のうちあるものを、`Entrances`の文書のとおりの`argv`で、タスクの項か仕事の項のIDの下で呼ぶことも
/// 同じである。
/// `argv`の語はその文書が書くReprで、起こしは`Wake`の生のタグ、操作は生の番号であり、どちらも箱に入れた語ではない。
///
/// K-1. `entrances`にあるどのthunkも、それが呼ぶものも、runの`cells`の関数とworkerの`WorkerCore`を、
/// docs/spec/scheduler.mdの「信頼の一覧」のSM-7のとおりにだけ使う。つまり、呼ばれたスレッドの上で、受け取った`Ctx`と、
/// その`Ctx`の`runtime`の後ろのworkerの核で使う。`cells`の関数に渡す語と、`WorkerCore::schedule`で置く語はどれも、
/// 項が動くIDの下で、その`Ctx`の上で`eml_sched::cells`のC2を守る。`Ctx`はC1を守る。`Here`は`cells`の関数にだけ渡す。
/// runの登録表は、C3が許すとおりにだけ動かす。`WorkerCore::schedule`に渡す`Runnable`は、このrunの`cells`の関数が
/// このworkerの上で返したものを1回だけそのまま渡すか、`cell`と`worker`が動いているタスク自身のセルとIDで、語
/// (`closure`、`k`) が即値のものである。`cells`の関数か`schedule`が語を受け取った後は、thunkもそれが呼ぶものも、その
/// 物体と、それだけが生かしている物体を指す、数えないポインタを持たない。だから`Start`のエントリの閉包は、
/// `Registry::start`がタスクのIDへ`share`した語か即値で、エントリがその参照を1つ持ち、そこからだけ届く`share`した
/// 物体を指す参照は、その外にない。`Heap::transfer_back`が`enter`に求めるのはこれである。
///
/// K-2. `start`があれば、それは`argv[0]`の閉包の参照を1つ取る。閉包はタスクのIDの局所の値である。`resume`と
/// `resume_io`は、あれば`argv[0]`の継続の参照を1つ取り、`job`があれば、それは`argv[0]`の仕事の閉包の参照を1つ取る。
/// どれも`argv[0]`を初期化したまま残す。
///
/// K-3. `start`か`resume`か`resume_io`があってそれが戻ったとき、タスクは`cells`を通して待ちに入ったか、終わり方の行の
/// エントリ (`eml_x_AsyncFinishOk`、`eml_x_AsyncFinishIo`、`eml_x_AsyncFinishPanic`) で終わり方をworkerに残した
/// (docs/spec/native.mdの「タスク」)。終わり方として残す値は、`finish_ok`の行が残す語で、タスクのIDの下で
/// `cells::finish`のC2を守り、タスクはその参照を1つ渡す。
///
/// K-4. `job`があれば、それが`argv[0]`に残す語は仕事の終わりで、即値か、その`Ctx`の上の仕事のIDの生きている物体であり、
/// runがその参照を1つ受け取る。それはその`Ctx`の上で`Heap::share`の`# Safety`を満たし、`Ctx::heap_mut`の`# Safety`が
/// `share`から除く物体に届かない (docs/spec/scheduler.mdのSM-5)。下ろしたコードでは、これはdocs/spec/object-model.mdの
/// 「evidence の3つの物体」による。値は退いたevidenceにしか届かない。
///
/// K-5. どの`Image.c`のどの`CRow`も、ある`blocking`のCの関数の宣言の行である。`name`と`params`は呼び出しの間生きていて
/// 変わらず、`name`はUTF-8で、`params`と`ret`はその宣言の引数と結果の類の番号 (`c_param_class`、`c_ret_class`) である。
/// `call`はその宣言のためにつないだ橋渡しと呼ぶ先で (署名は宣言の`c_signature()`)、どのスレッドから呼んでもよく、
/// プロセスが終わるまで有効なコードを指す。`dtor`は、結果がハンドルならその型のdtorで、プロセスが終わるまで呼べる。runが見捨てた`blocking`の呼び出しの結果は、runの後に
/// プールのスレッドで壊れることがあるためである (docs/spec/unsafe.mdの「ハンドルの型」)。
///
/// `entrances.argv`は根の項の引数と結果の場所である。`main`の引数と結果ごとにslotを持ち (`root_result`の引数と結果には
/// 1語)、結果の数によらず、少なくとも1語の、読めて初期化された場所を指す。runはそれをworker 0のスレッドの上で、根の項が
/// 動く間だけ読み書きし、呼び出しの間ほかのスレッドはそれに触れない。タスクの項と仕事の項を呼ぶ`argv`は
/// `entrances.argv`でなく、その1回の呼び出しの間だけ生きる、workerの自分の3語である。`start`、`resume`、
/// `resume_io`、`job`のうちあるものは、戻った後にも切られた後にも、それへのポインタを持たない。`entrances.result_rc`が真なら、
/// エントリ (`root_result`があればそれ、なければ`main`) が`argv[0]`に置く結果は、runが持って手放す数える語である。
/// `entrances.shown`があれば、速いモードではその結果は文字列である。runは結果を手放す代わりに写す。
/// `root_result`があれば、`main`が`argv[0]`に置く結果は、runが持つ根の`Task`の参照である。
/// `driver`は、渡すなら、R-3の全体を守る (docs/spec/lir.mdの「エンジンの約束」)。
pub unsafe fn run<M: Engine>(
    loads: &Loads,
    entrances: &Entrances,
    config: &RunConfig,
    host: HostRef,
    options: Options,
    driver: Option<Box<dyn IoDriver>>,
) -> Result<Finished, RuntimeError> {
    // 合わせた席では呼ぶスレッドでworker 0が動くので、どのスレッドも始まる前にそのスタックを1回だけ測る。分かれた
    // 席ではここで測らない。メインのworkerは固定したタスクだけを動かし、最初の項で測る。固定したタスクのないrunは
    // 呼ぶスレッドを測らない (docs/spec/native.mdの「メインのworker」)
    let merged = config.seat == Seat::Merged;
    let caller = if merged { Some(caller_stack()?) } else { None };
    // 読み込み時の値は、どのfactoryより前に作る。factoryはrunの外で失敗しない。1回のrunのヒープはrunとともに落ちる
    // ので、値もrunごとに作り直す
    let mut region = None;
    for image in loads.images() {
        // SAFETY: 呼ぶ側の約束
        region = unsafe { fill_data::<M>(&config.control, region, image) }?;
    }
    let owners = Owners::new();
    // 渡したdriverがなければ、`sequence::run`はrunの時間の基準を同じ`config.clock`から始めるので、種類はこの時計の答えと
    // 基準の答えとで等しい。渡したdriverがあれば`Injected`である。セッションのrunは、受け継いだ基準から種類を読む
    // (`Session::run`。docs/spec/io.mdの「時計とdriver」)
    let drivers = match (&driver, config.clock.is_virtual()) {
        (Some(_), _) => DriverKind::Injected,
        (None, false) => DriverKind::Real,
        (None, true) => DriverKind::Virtual,
    };
    let workers = NativeWorkers {
        entrances,
        loads,
        region,
        options,
        caller,
        merged,
        sched: config.sched,
        n: config.control.limits().workers as u32,
        drivers,
        session: Mutex::new(None),
        #[cfg(eml_prof)]
        prof: config.prof.clone(),
    };
    let start = Start {
        owners: &owners,
        host: &host,
        config,
        driver,
        session: None,
    };
    // SAFETY: `NativeWorkers`と`NativeExec`はSM-5とSM-9を守る。エンジンが`WorkerCore`を通して行うのは4つである
    // (SM-7)。ループが`enter`に渡したエントリでの`Registry::started`と`resumed`、このworkerの`Ctx`と`Here`とタスクが
    // 残した終わり方での`cells::finish` (C1はエンジンが守り、C2はその終わり方についての呼ぶ側の約束K-3による)、
    // `finish`が返したものの`schedule`、仕事の結果の`set_end`である。仕事の結果は、呼ぶ側の約束K-4により、仕事のIDの
    // 下で参照を1つ持ち、`share`してよい (SM-5)。ほかに`cells`か核に届くものは、どれも呼ぶ側のthunkの中で動き、呼ぶ
    // 側の約束K-1による。`owners`はrunのすべての`Ctx`の表で、`driver`は呼ぶ側の約束によりR-3を守る。
    // `config.control`は、その間にほかのrunかスレッドが使うことがある (R-1)。このrunは、`Control`から読んだ値で
    // どの`unsafe`の操作も守らず、ヒープを読むか落とすかは、`settle`が`Retired.ran`と`driver_kept`だけで決める
    let outcome = unsafe { sequence::run(&workers, start) };
    settle(outcome, options.census, workers.calling(), workers.n, &host)
}

/// runのworkerのfactory。
pub(crate) struct NativeWorkers<'r, M: Mode> {
    pub(crate) entrances: &'r Entrances,
    pub(crate) loads: &'r Loads,
    /// 読み込み時の値の凍結した塊。どのworkerのヒープもコードを動かす前にこれを付ける。
    pub(crate) region: Option<Arc<Frozen<M>>>,
    pub(crate) options: Options,
    /// 合わせた席で測った、呼ぶスレッドのスタックの`base`と`top`。分かれた席では測らないので`None`である。
    pub(crate) caller: Option<(usize, usize)>,
    pub(crate) merged: bool,
    pub(crate) sched: Sched,
    /// workerの数N。メインのworkerの止める語と方針の番号である。
    pub(crate) n: u32,
    /// runのdriverの出どころ。どのworkerも同じものを読む。
    pub(crate) drivers: DriverKind,
    /// セッションのrunでworker 0が使う`Ctx`と、その根のうち印を付け終えた数。worker 0のfactoryが取り出す。取り出されずに
    /// 残っていれば、runはどの項も動かす前に断られた (docs/spec/native.mdの「セッション」)。
    pub(crate) session: Mutex<Option<(Ctx<M>, usize)>>,
    /// workerが自分を登録する記録。runの設定から写す (docs/spec/native.mdの「プロファイルの登録」)。
    #[cfg(eml_prof)]
    pub(crate) prof: Option<eml_prof::Sampler>,
}

// 登録の状態は`Phase`の数で、samplerが採取するのは`Run`だけである (docs/spec/native.mdの「プロファイルの登録」)
#[cfg(eml_prof)]
const _: () = assert!(eml_sched::run::Phase::Run as u8 == eml_prof::RUN);

impl<M: Mode> NativeWorkers<'_, M> {
    /// `place`の止める語の番号。
    fn index(&self, place: Place) -> u32 {
        slot(place, self.n)
    }

    /// 呼ぶスレッドで動くworkerの場所。
    pub(crate) fn calling(&self) -> Place {
        if self.merged {
            Place::Worker(0)
        } else {
            Place::Main
        }
    }

    /// `place`のworkerのスタックの`base`と`top`と、`base`から`hard`までの余白。始めたスレッドは今のスタックポインタを
    /// `top`とし、そこから予約の大きさを引いて`base`とする。合わせた席の呼ぶスレッドは測った組を使い、分かれた席の
    /// 呼ぶスレッド (メインのworker) はまだ測っていないので`None`で、最初の項で測る。始めたスレッドの`top`は、本当の
    /// スタックの上端よりこのフレームまでの分だけ低いことがある。その差は余白に収まる (docs/spec/native.mdの「安全点」)。
    fn stack_of(&self, place: Place) -> Option<((usize, usize), usize)> {
        if place == self.calling() {
            self.caller.map(|pair| (pair, CALLER_HARD_MARGIN))
        } else {
            let top = arch::stack_pointer();
            Some((
                (top.saturating_sub(self.options.stack), top),
                STACK_HARD_MARGIN,
            ))
        }
    }
}

impl<'r, M: Engine> Workers for NativeWorkers<'r, M> {
    type Exec = NativeExec<'r, M>;
    type Retired = Retired<M>;

    fn policy(&self, place: Place) -> Standard {
        Standard::of(self.sched, self.index(place))
    }

    fn stack(&self, _place: Place) -> Option<usize> {
        Some(self.options.stack)
    }

    unsafe fn on_worker(
        &self,
        mut env: Env<'_, Standard>,
        run: impl FnOnce(*mut NativeExec<'r, M>) -> Result<(), Halt>,
    ) -> Retired<M> {
        let place = env.place();
        // セッションのrunのworker 0は、セッションの`Ctx`で動く。`Session::run`が、それをこのrunの`config.control`の上に
        // 作ったことを確かめて置いた (SM-9)。lockを持つ間にpanicするものはないので、毒は捨ててよい
        let resumed = match place {
            Place::Worker(0) => self
                .session
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
            _ => None,
        };
        let marked = resumed.as_ref().map_or(0, |&(_, marked)| marked);
        let continues = resumed.is_some();
        // 作ったときから`ManuallyDrop`に入れる。`NativeExec`を組むまでの巻き戻しも、ほかのworkerが動く間にヒープを
        // 落とさない (docs/spec/scheduler.mdの「panic」)
        let mut ctx = ManuallyDrop::new(match resumed {
            Some((ctx, _)) => ctx,
            None => Ctx::<M>::for_worker(
                Arc::clone(env.control()),
                env.owners(),
                env.host().clone(),
                self.index(place) as usize,
            ),
        });
        let stack = self.stack_of(place);
        if let Some(region) = &self.region {
            // SAFETY: 塊を付けても、`Ctx`の持つ語は変わらない
            unsafe { ctx.heap_mut() }.attach(Arc::clone(region));
        }
        let Some(core) = env.take_core() else {
            return Retired {
                place,
                ran: Err(Halt::Stopped),
                error: Some(internal("the worker's core is taken twice")),
                ctx,
                stats: RunStats::default(),
                marked,
                shown: None,
            };
        };
        // 核を取った後の文はどれも1つの閉包に入れる。プロファイル用のビルドでは、runに記録があれば、workerはその閉包の
        // 間ずっと登録されている。落とすのも結果を読むのもworkerの時間である (docs/spec/native.mdの「プロファイルの登録」)
        // 状態の閉包は核でなく、核の`Signs`だけを持つ
        #[cfg(eml_prof)]
        let (k, signs) = (core.index(), Arc::clone(core.signs()));
        let retire = move || {
            drop(env);
            let mut worker = Worker::new(core, self.loads, self.drivers);
            worker.marked = marked;
            // 測ったworkerだけが、自分のスタックの組をフックの値に書く。分かれた席のメインのworkerはまだ測っていないので
            // ここでは書かず、最初の項で測って書く (docs/spec/native.mdの「メインのworker」)
            match stack {
                Some(((base, top), margin)) => {
                    worker.core.set_stack(base, top);
                    worker.limits = Limits::new(Some(Bounds::new(base, margin)));
                }
                None => worker.limits.later = true,
            }
            limits::set(&mut worker, &mut *ctx, Limit::Stops);
            // worker 0のほかのヒープは、作ったときの仕事を数えない。セッションの`Ctx`は前のrunの数を持つので、このrunの
            // 始めからを数える (docs/spec/native.mdの「実行の始めと終わり」)
            let base = match place {
                Place::Worker(0) if !continues => RunStats::default(),
                _ => M::stats(&ctx, &worker),
            };
            let exec = NativeExec::new(ctx, worker, *self.entrances);
            let (ran, ctx, mut worker) = exec.run(run);
            // `Ctx`は`Retired`に入って呼ぶスレッドへ移るので、どのエントリの外にもない (docs/spec/object-model.mdの
            // 「`unsafe` の核」のT18)。panicしたworkerの`Ctx`は読まない
            debug_assert!(
                ran == Err(Halt::Panicked) || detached(&ctx),
                "the context is still entered"
            );
            // panicしたworkerの`Ctx`は読まない (docs/spec/native.mdの「実行の始めと終わり」)
            let stats = match ran {
                Err(Halt::Panicked) => RunStats::default(),
                _ => since(M::stats(&ctx, &worker), &base),
            };
            let error = worker.error.take();
            let marked = worker.marked;
            let shown = worker.shown.take();
            // 核はこのスレッドで落とす
            drop(worker);
            Retired {
                place,
                ran,
                error,
                ctx,
                stats,
                marked,
                shown,
            }
        };
        #[cfg(eml_prof)]
        if let Some(sampler) = &self.prof {
            return sampler.registered(k, Box::new(move || signs.phase(k) as u8), retire);
        }
        retire()
    }
}

/// 終わったworkerが残すもの。`Ctx`は切り離してあり、`ManuallyDrop`の中にあるので、誰かが落とすまで生きる。
pub(crate) struct Retired<M: Mode> {
    pub(crate) place: Place,
    pub(crate) ran: Result<(), Halt>,
    pub(crate) error: Option<RuntimeError>,
    pub(crate) ctx: ManuallyDrop<Ctx<M>>,
    pub(crate) stats: RunStats,
    /// `ctx`の根の表のうち、共有の印を付け終えた先頭の根の数 (workerの`Worker.marked`)。セッションは次のrunへ渡す。
    pub(crate) marked: usize,
    /// 表示するrunで、worker 0が根の結果から写した文字列。ほかのworkerと、写さなかったrunでは`None`である。
    pub(crate) shown: Option<String>,
}

/// `outcome`からrunの結果を決める。判定は`verdict`が決める。ヒープを読むか落とすかは、`Retired.ran`と`driver_kept`だけで決める。driverが保留を残せばどの`Ctx`も漏らし、
/// そうでなければpanicしたworkerの`Ctx`を漏らして、ほかを落とす。
///
/// どの行でも`host`を1回だけ書き出し、それに`Ctx`もヒープも使わない。成功の行は取り込みの後、終わりの検査の前に
/// 書き出し、その誤りがrunの誤りになる。ほかの行は結果を決めた後、`Ctx`を落とす前に書き出し、その誤りは捨てる。
/// 呼ぶのは`sequence::run`が戻った後、つまりどのworkerのスレッドもjoinした後で、`Host`のメソッドの中ではない。
fn settle<M: Engine>(
    outcome: Outcome<Retired<M>>,
    census: Census,
    calling: Place,
    n: u32,
    host: &HostRef,
) -> Result<Finished, RuntimeError> {
    let Outcome {
        stop,
        exit,
        counts,
        retired,
        carried: _,
    } = outcome;
    let kept = retired.iter().any(|r| r.driver_kept);
    let mut retired: Vec<Retired<M>> = retired.into_iter().map(|r| r.retired).collect();
    // `Outcome`は、止まりがなければどのworkerもきれいに終わったとは約束しない。成功の行は自分でそれを確かめる
    let clean = !kept && retired.iter().all(|r| r.ran == Ok(()));
    let success = stop.is_none() && clean;
    let result = match verdict(stop, exit, clean, &mut retired, n) {
        Ok(code) if success => finish(&mut retired, census, calling, code, counts, host),
        Ok(code) => Ok(finished(&retired, code, counts)),
        Err(error) => Err(error),
    };
    if !success {
        // runの誤りか終了コードが残るので、書き出しの誤りは捨てる
        let _ = host.flush();
    }
    for r in retired {
        if kept || r.ran == Err(Halt::Panicked) {
            continue;
        }
        drop(ManuallyDrop::into_inner(r.ctx));
    }
    result
}

/// runの判定。`Ok(None)`は止まりがなくどのworkerもきれいに終わったrun、`Ok(Some(code))`は`exit`で終わったrun、`Err`は
/// runの誤りである (docs/spec/native.mdの「実行の始めと終わり」の表)。最初に記録した止まりが決め、止めるビットの
/// 止まりでは、コードの中で同じ止まりに当たったworkerのうち番号のいちばん小さいものが場所を名指す。終わりの検査は
/// しない。1回のrunとセッションのrunが分け合う。読むのは`Retired.error`だけで、ヒープは読まない。`clean`は、どの
/// workerもdriverを残さず、`Ok(())`で終わったかである。
pub(crate) fn verdict<M: Mode>(
    stop: Option<Stopped>,
    exit: Option<i64>,
    clean: bool,
    retired: &mut [Retired<M>],
    n: u32,
) -> Result<Option<i64>, RuntimeError> {
    match stop {
        None if clean => Ok(exit),
        None => Err(internal(
            "a run ended with no stop but not every worker ended cleanly",
        )),
        Some(Stopped {
            worker,
            cause: Cause::Halt,
        }) => {
            let halted = retired.iter().position(|r| slot(r.place, n) == worker);
            let stop = halted.and_then(|k| retired[k].error.as_ref().and_then(stop_bit));
            let error = match stop {
                Some(stop) => lowest(stop, retired, n),
                None => halted.and_then(|k| retired[k].error.take()),
            };
            match (error, exit) {
                (Some(error), _) => Err(error),
                (None, Some(code)) => Ok(Some(code)),
                (None, None) => Err(internal("a worker halted without an error")),
            }
        }
        // 判定のデッドロックは、どの関数も名指さない (docs/spec/scheduler.mdの「誤り、止めること、終わり」)
        Some(Stopped {
            cause: Cause::Fault(RunFault::Deadlock),
            ..
        }) => Err(RuntimeError::Deadlock),
        Some(Stopped {
            cause: Cause::Fault(f),
            ..
        }) => {
            let error = fault(f);
            Err(match stop_bit(&error) {
                Some(stop) => lowest(stop, retired, n).unwrap_or(error),
                None => error,
            })
        }
    }
}

/// 止めるビットの止まり`stop`で、コードの中で止まったworkerのうち番号のいちばん小さいもの (メインのworkerは最後) の
/// 誤り。止めるビットはどのworkerの語にも同時に立つので、どのループかworkerが先に記録するかはスケジュールで決まる。
/// 番号で選べば、それによらない (docs/spec/native.mdの「実行の始めと終わり」)。読むのは`Retired.error`だけで、
/// ヒープは読まない。
fn lowest<M: Mode>(stop: Stop, retired: &mut [Retired<M>], n: u32) -> Option<RuntimeError> {
    retired
        .iter_mut()
        .filter(|r| r.error.as_ref().and_then(stop_bit) == Some(stop))
        .min_by_key(|r| slot(r.place, n))
        .and_then(|r| r.error.take())
}

/// `error`が止めるビットの止まり (割り込み、終了の求め、確保量の上限) なら、その止まり。`extern`の中で当たったものも
/// 同じ止まりである。
fn stop_bit(error: &RuntimeError) -> Option<Stop> {
    match error {
        RuntimeError::Fault {
            fault: RunFault::Stopped(stop) | RunFault::Extern(Fault::Stopped(stop)),
            ..
        } if matches!(
            stop,
            Stop::Interrupted | Stop::Terminated | Stop::MemoryLimit
        ) =>
        {
            Some(*stop)
        }
        _ => None,
    }
}

/// `image`の読み込み時の値を作り、どのslotも書く (docs/spec/native.mdの「`Image`」)。ヒープの種類の値は`constants::build`で
/// `parent`を親に持つ塊の物体にしてその語を書き、エフェクトは番号そのものを、マスクは行の`items`の番地を書く。
/// `DATUM_C`の行には、`bits`を添字とする`image.c`の行の番地を書く。どの行もない添字なら、slotを1つも書かずに断る。
/// 塊の鎖の新しい先頭を返す。新しい物体がなければ`parent`のままである。コードを動かすどのヒープも、動かす前に先頭を付ける。
///
/// # Safety
/// `image`の表は呼び出しの間生きている。`data`の文字列は正しく、どのslotも`run`の求めるとおりの、ほかの誰も使わない
/// 書ける1語である。`DATUM_MASK`の行は、行そのものもその`items`の指す項目も、そのslotを読むコードか、読んだ語を使う
/// コードが動きうる間、動かず変わらない (docs/spec/native.mdの「データ」)。書く間にslotを読むコードは
/// ない。1回のrunでは、runごとに、そのrunのどのworkerのスレッドも始まる前に走る。1つの`Image`のrunは重ならない (`run`の約束) ので、workerのスレッドを始めることが、書いたslotをそのスレッドに
/// 見せる。セッションでは読み込みごとに1回だけ、どのrunの外で走る (`Session::attach`の約束)。
pub(crate) unsafe fn fill_data<M: Mode>(
    control: &Arc<Control>,
    parent: Option<Arc<Frozen<M>>>,
    image: &Image,
) -> Result<Option<Arc<Frozen<M>>>, RuntimeError> {
    // SAFETY: 呼ぶ側の約束
    let (data, c) = unsafe { (image.data.as_slice(), image.c.as_slice()) };
    // `DATUM_C`の`bits`は番地でなく添字なので、どのslotを書くより前に、どれも行を指すと確かめる
    let rows: Vec<*const CRow> = data
        .iter()
        .filter(|row| row.kind == DATUM_C)
        .map(|row| {
            let row = usize::try_from(row.bits).ok().and_then(|i| c.get(i));
            row.map(|row| &raw const *row)
                .ok_or_else(|| fault(RunFault::Internal("a C datum names no row of its image")))
        })
        .collect::<Result<_, _>>()?;
    let raw = |row: &&DatumRow| matches!(row.kind, DATUM_EFFECT | DATUM_SIG | DATUM_MASK);
    let data_of = |row: &&DatumRow| match row.kind {
        // SAFETY: 呼ぶ側の約束
        DATUM_STRING => Ok(Datum::String(unsafe { row.text.as_str() })),
        DATUM_BIG_INT => Ok(Datum::BigInt(row.bits as i64)),
        DATUM_FLOAT => Ok(Datum::Float(row.bits)),
        DATUM_EMPTY_MUT_ARRAY => Ok(Datum::EmptyMutArray),
        DATUM_FN => match u16::try_from(row.bits) {
            Ok(arity) => Ok(Datum::Fn {
                arity,
                code: row.code,
            }),
            _ => Err(fault(RunFault::Internal(
                "a function value has an arity out of range",
            ))),
        },
        _ => Err(fault(RunFault::Internal("a datum has an unknown kind"))),
    };
    let objects: Vec<&DatumRow> = data
        .iter()
        .filter(|row| !raw(row) && row.kind != DATUM_C)
        .collect();
    let datums = objects.iter().map(data_of).collect::<Result<Vec<_>, _>>()?;
    let built = constants::build::<M>(control, parent.as_ref(), &datums)
        .map_err(|_| fault(RunFault::Internal("the constants cannot be frozen")))?;
    for (row, w) in objects.into_iter().zip(built.words) {
        // SAFETY: 呼ぶ側の約束
        unsafe { row.slot.cast::<Word>().write(w) };
    }
    for row in data.iter().filter(raw) {
        // SAFETY: 呼ぶ側の約束。行の種類は`DATUM_EFFECT`、`DATUM_SIG`、`DATUM_MASK`のどれかで、`row`は写しでなく
        // `image`の表の行を指す
        unsafe { constants::write_raw(row) };
    }
    for (row, address) in data.iter().filter(|row| row.kind == DATUM_C).zip(rows) {
        // SAFETY: 呼ぶ側の約束。slotは1語である。番地はprovenanceを保つためにポインタのまま書く
        unsafe { row.slot.cast::<*const CRow>().write(address) };
    }
    Ok(built.region.or(parent))
}

/// `place`の止める語の番号。メインのworkerはworker 0..N-1の後のN番目である。
fn slot(place: Place, n: u32) -> u32 {
    match place {
        Place::Worker(k) => k,
        Place::Main => n,
    }
}

/// 止まりのない (成功か`exit`で終わった) runの終わり。どのヒープでもほかのスレッドからの解放を取り込み、呼ぶスレッドの
/// ヒープを最後にする。`host`を書き出し、終わりの確かめとcensusをすべてのヒープの上で1回行う
/// (docs/spec/scheduler.mdの「runの終わり」)。
fn finish<M: Engine>(
    retired: &mut [Retired<M>],
    census: Census,
    calling: Place,
    exit: Option<i64>,
    counts: Counts,
    host: &HostRef,
) -> Result<Finished, RuntimeError> {
    for r in retired.iter_mut().filter(|r| r.place != calling) {
        r.ctx.reclaim();
    }
    for r in retired.iter_mut().filter(|r| r.place == calling) {
        r.ctx.reclaim();
    }
    host.flush().map_err(|f| fault(f.into()))?;
    for r in retired.iter_mut() {
        if !r.ctx.check_finished() {
            return Err(internal("the evidence list or a yield is left at the end"));
        }
        if r.ctx.take_fault().is_some() {
            return Err(internal("a fault is left parked at the end"));
        }
    }
    let mut ctxs: Vec<&mut Ctx<M>> = retired.iter_mut().map(|r| &mut *r.ctx).collect();
    M::end(&mut ctxs, census)?;
    Ok(finished(retired, exit, counts))
}

/// workerの数と登録表の数を合わせた`Finished`。ネイティブのコードが数えない欄は0である。
pub(crate) fn finished<M: Mode>(
    retired: &[Retired<M>],
    exit: Option<i64>,
    counts: Counts,
) -> Finished {
    let mut stats = RunStats::default();
    for r in retired {
        add(&mut stats, &r.stats);
    }
    // 登録表はどのモードでも数えるが、`RunStats`に写すのは検査モードだけである
    // (docs/spec/scheduler.mdの「`RunStats`」)
    if M::CHECKED {
        // 欄を残らず分けるので、登録表が数を足せば、ここで写し忘れずにコンパイルが止まる
        let TaskStats {
            tasks,
            parks,
            dropped_failures,
            cancels,
            timers,
            channel_ops,
            channel_waits,
            channels_swept,
            completions,
        } = counts.tasks;
        stats.tasks = tasks;
        stats.parks = parks;
        stats.dropped_failures = dropped_failures;
        stats.cancels = cancels;
        stats.timers = timers;
        stats.channel_ops = channel_ops;
        stats.channel_waits = channel_waits;
        stats.channels_swept = channels_swept;
        stats.completions = completions;
    }
    Finished {
        stats,
        exit,
        workers: counts.workers as usize,
        placed_tasks: counts.placed_tasks,
        pinned_tasks: counts.pinned_tasks,
        holds_raised: counts.holds_raised,
        holds_lowered: counts.holds_lowered,
        claims: counts.claims,
        join_waits: counts.join_waits,
        reorders: counts.reorders,
    }
}

/// `other`の数を`stats`に足す。回数は足し、最大は大きい方を取る。
fn add(stats: &mut RunStats, other: &RunStats) {
    fold(stats, other, |a, b| a + b, u64::max);
}

/// `base`からの`now`の仕事。回数は引き、最大はそのまま残す。
fn since(mut now: RunStats, base: &RunStats) -> RunStats {
    fold(&mut now, base, |a, b| a - b, |a, _| a);
    now
}

/// `stats`の各欄を、回数は`count`で、最大は`peak`で`other`と合わせる。
fn fold(
    stats: &mut RunStats,
    other: &RunStats,
    count: impl Fn(u64, u64) -> u64,
    peak: impl Fn(u64, u64) -> u64,
) {
    let RunStats {
        evidence_steps,
        yields,
        yield_frames,
        unwound_frames,
        string_bytes_copied,
        rc_increments,
        rc_decrements,
        boxes,
        unboxes,
        allocations,
        reuses,
        peak_objects,
        tasks,
        parks,
        dropped_failures,
        cancels,
        timers,
        shared_objects,
        promotions,
        channel_ops,
        channel_waits,
        channels_swept,
        completions,
    } = *other;
    let c = |field: &mut u64, value: u64| *field = count(*field, value);
    c(&mut stats.evidence_steps, evidence_steps);
    c(&mut stats.yields, yields);
    c(&mut stats.yield_frames, yield_frames);
    c(&mut stats.unwound_frames, unwound_frames);
    c(&mut stats.string_bytes_copied, string_bytes_copied);
    c(&mut stats.rc_increments, rc_increments);
    c(&mut stats.rc_decrements, rc_decrements);
    c(&mut stats.boxes, boxes);
    c(&mut stats.unboxes, unboxes);
    c(&mut stats.allocations, allocations);
    c(&mut stats.reuses, reuses);
    c(&mut stats.tasks, tasks);
    c(&mut stats.parks, parks);
    c(&mut stats.dropped_failures, dropped_failures);
    c(&mut stats.cancels, cancels);
    c(&mut stats.timers, timers);
    c(&mut stats.shared_objects, shared_objects);
    c(&mut stats.promotions, promotions);
    c(&mut stats.channel_ops, channel_ops);
    c(&mut stats.channel_waits, channel_waits);
    c(&mut stats.channels_swept, channels_swept);
    c(&mut stats.completions, completions);
    stats.peak_objects = peak(stats.peak_objects, peak_objects);
}

/// `fill_data`が`DATUM_C`の行に書く番地。`Image`をテストが組み、どのスレッドも始めず、コードにも入らない。
#[cfg(test)]
mod c_data {
    use std::sync::Arc;

    use eml_cabi::CCall;
    use eml_heap::{Control, Fast, Limits};

    use super::fill_data;
    use crate::image::{C_RET_VOID, CRow, DATUM_C, DatumRow, Image, NO_EFFECT, Slice, Str};

    unsafe extern "C" fn bridge(_: *const (), _: *const u64) -> u64 {
        0
    }

    fn row() -> CRow {
        CRow {
            name: Str::new("Test.f"),
            params: Slice::new(&[]),
            ret: C_RET_VOID,
            call: CCall {
                bridge,
                callee: std::ptr::null(),
            },
            dtor: None,
        }
    }

    fn datum(bits: u64, slot: *mut u64) -> DatumRow {
        DatumRow {
            kind: DATUM_C,
            bits,
            text: Str::new(""),
            code: std::ptr::null(),
            slot,
            items: Slice::new(&[]),
        }
    }

    fn image(c: &[CRow], data: &[DatumRow]) -> Image {
        Image {
            functions: Slice::new(&[]),
            files: Slice::new(&[]),
            data: Slice::new(data),
            paps: Slice::new(&[]),
            entries: Slice::new(&[]),
            c: Slice::new(c),
            panic_effect: NO_EFFECT,
            io_effect: NO_EFFECT,
        }
    }

    #[test]
    fn a_c_datum_gets_the_address_of_its_row() {
        let control = Arc::new(Control::new(Limits::default()));
        let rows = [row(), row()];
        let mut slot = 0u64;
        let data = [datum(1, &raw mut slot)];
        // SAFETY: 表はこの関数の中で生きていて、slotは書ける1語である
        let filled = unsafe { fill_data::<Fast>(&control, None, &image(&rows, &data)) };
        filled.expect("the datum names a row");
        assert_eq!(slot, (&raw const rows[1]).addr() as u64);
    }

    #[test]
    fn a_c_datum_out_of_its_image_writes_no_slot() {
        let control = Arc::new(Control::new(Limits::default()));
        let rows = [row()];
        let (mut first, mut second) = (7u64, 7u64);
        let data = [datum(0, &raw mut first), datum(1, &raw mut second)];
        // SAFETY: `a_c_datum_gets_the_address_of_its_row`と同じ
        let filled = unsafe { fill_data::<Fast>(&control, None, &image(&rows, &data)) };
        assert!(filled.is_err());
        assert_eq!((first, second), (7, 7));
    }
}

/// `settle`の中でだけ起こる、表の行と、ほかのworkerのヒープの漏れ (docs/spec/native.mdの「実行の始めと終わり」)。
/// `Outcome`をテストが組むので、どのスレッドも始めない。ただし、最後の根の項で登録表を確かめる2つのテストは、
/// 代役のrunでworkerを始め、1つは2つのworkerで流す。`eml_enter`を通るので、Miriでは流さない。
#[cfg(test)]
mod end {
    use std::io;
    use std::mem::ManuallyDrop;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use eml_heap::{
        Buffering, Checked, Control, Ctx, Fast, Fault, Host, HostRef, Limits, Opened, Owners,
        StdHost, Stop, Stream,
    };
    use eml_sched::config::{Finished, RunStats};
    use eml_sched::error::{RunFault, RuntimeError};
    use eml_sched::exec::{Halt, Place};
    use eml_sched::run::{Cause, Stopped};
    use eml_sched::sequence::{Counts, Outcome, Retiree};

    use super::{Retired, fault, settle};
    use crate::image::Census;
    use crate::mode::Engine;

    fn host() -> HostRef {
        HostRef::new(Arc::new(StdHost::new(
            Box::new(io::sink()),
            Box::new(io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        )))
    }

    /// `n`個のworkerのrunの、worker 0..N-1とメインのworkerの`Ctx`を、1つの所有者の表の上に作る。
    fn ctxs<M: Engine>(n: usize, host: &HostRef) -> Vec<Ctx<M>> {
        let control = Arc::new(Control::new(Limits {
            workers: n,
            ..Limits::default()
        }));
        let owners = Owners::new();
        (0..=n)
            .map(|k| Ctx::<M>::for_worker(Arc::clone(&control), &owners, host.clone(), k))
            .collect()
    }

    /// worker 0とメインのworkerの2つの`Ctx`。
    fn two<M: Engine>() -> [Ctx<M>; 2] {
        two_on(&host())
    }

    fn two_on<M: Engine>(host: &HostRef) -> [Ctx<M>; 2] {
        let [zero, main] = <[Ctx<M>; 2]>::try_from(ctxs(1, host)).ok().unwrap();
        [zero, main]
    }

    fn retired<M: Engine>(place: Place, ran: Result<(), Halt>, ctx: Ctx<M>) -> Retiree<Retired<M>> {
        Retiree {
            place,
            retired: Retired {
                place,
                ran,
                error: None,
                ctx: ManuallyDrop::new(ctx),
                stats: RunStats::default(),
                marked: 0,
                shown: None,
            },
            driver_kept: false,
        }
    }

    /// worker 0と、分かれた席のメインのworkerのrun。
    fn outcome<M: Engine>(stop: Option<Stopped>, ctxs: [Ctx<M>; 2]) -> Outcome<Retired<M>> {
        let [zero, main] = ctxs;
        Outcome {
            stop,
            exit: None,
            counts: Counts::default(),
            retired: vec![
                retired(Place::Worker(0), Ok(()), zero),
                retired(Place::Main, Ok(()), main),
            ],
            carried: None,
        }
    }

    /// メインのworkerのヒープに、数える物体を1つ残す。
    fn leak_in_the_peer<M: Engine>(mut ctxs: [Ctx<M>; 2]) -> [Ctx<M>; 2] {
        // SAFETY: 作った物体の参照は捨て、ヒープとともに落とす
        let _ = unsafe { ctxs[1].heap_mut().alloc_data(0, 0, 0, false) };
        ctxs
    }

    /// 分かれた席の1つのworkerのrunを、`host`の上で終える。
    fn settled<M: Engine>(
        outcome: Outcome<Retired<M>>,
        host: &HostRef,
    ) -> Result<Finished, RuntimeError> {
        settle(outcome, Census::Check, Place::Main, 1, host)
    }

    /// 関数`function`で`stop`により止まったworkerの誤り。
    fn stopped_in(function: &str, fault: RunFault) -> RuntimeError {
        RuntimeError::Fault {
            fault,
            function: function.to_string(),
            at: None,
            trace: None,
        }
    }

    /// 終わりの検査はrunのすべてのヒープを見るので、呼ぶスレッドでないworkerのヒープの漏れも報告する。
    #[test]
    fn a_leak_in_a_peers_heap_is_reported() {
        let leak = || Err(RuntimeError::Leak(vec![("Data".to_string(), 1)]));
        let fast = settled(outcome(None, leak_in_the_peer(two::<Fast>())), &host());
        assert_eq!(fast, leak());
        let checked = settled(outcome(None, leak_in_the_peer(two::<Checked>())), &host());
        assert_eq!(checked, leak());
        assert!(settled(outcome(None, two::<Fast>()), &host()).is_ok());
    }

    /// 誤りを持たずに止まったworkerと、終了コードのないrunは内部の誤りである。
    #[test]
    fn a_halt_without_an_error_is_internal() {
        let stop = Stopped {
            worker: 0,
            cause: Cause::Halt,
        };
        assert_eq!(
            settled(outcome(Some(stop), two::<Fast>()), &host()),
            Err(fault(RunFault::Internal(
                "a worker halted without an error"
            )))
        );
    }

    /// 2つのworkerとメインのworkerのrun。Outcomeには、workerの番号の順でない並びで入れる。
    fn three(stop: Stopped, errors: [Option<RuntimeError>; 2]) -> Outcome<Retired<Fast>> {
        let [zero, one, main] = <[Ctx<Fast>; 3]>::try_from(ctxs(2, &host())).ok().unwrap();
        let [e0, e1] = errors;
        let halted = |place, ctx, error: Option<RuntimeError>| {
            let mut r = retired(place, Err(Halt::Stopped), ctx);
            r.retired.error = error;
            r
        };
        Outcome {
            stop: Some(stop),
            exit: None,
            counts: Counts::default(),
            retired: vec![
                halted(Place::Worker(1), one, e1),
                halted(Place::Worker(0), zero, e0),
                retired(Place::Main, Ok(()), main),
            ],
            carried: None,
        }
    }

    /// 2つのworkerとメインのworkerのrunを、捨てるhostの上で終える。
    fn settled_three(outcome: Outcome<Retired<Fast>>) -> Result<Finished, RuntimeError> {
        settle(outcome, Census::Check, Place::Main, 2, &host())
    }

    /// メインのworkerのループが割り込みを先に記録しても、コードの中で同じ止まりに当たったworkerのうち、番号のいちばん
    /// 小さいものの誤りが場所を名指す (docs/spec/native.mdの「実行の始めと終わり」)。
    #[test]
    fn a_stop_bit_stop_names_the_lowest_worker_in_code() {
        let interrupted = || RunFault::Stopped(Stop::Interrupted);
        let stop = || Stopped {
            worker: 2,
            cause: Cause::Fault(interrupted()),
        };
        let errors = [
            Some(stopped_in("f", interrupted())),
            Some(stopped_in("g", interrupted())),
        ];
        assert_eq!(
            settled_three(three(stop(), errors)),
            Err(stopped_in("f", interrupted()))
        );
        // どのworkerもコードの中で同じ止まりに当たっていなければ、`<native code>`を名指す
        let errors = [Some(stopped_in("f", RunFault::Stopped(Stop::Ended))), None];
        assert_eq!(
            settled_three(three(stop(), errors)),
            Err(fault(interrupted()))
        );
        // 割り込みと終了の求めが一緒に立っても、ほかのビットで止まったworkerは、番号が小さくても名指さない
        let terminated = || RunFault::Stopped(Stop::Terminated);
        let errors = [
            Some(stopped_in("f", terminated())),
            Some(stopped_in("g", interrupted())),
        ];
        assert_eq!(
            settled_three(three(stop(), errors)),
            Err(stopped_in("g", interrupted()))
        );
        let first = Stopped {
            worker: 2,
            cause: Cause::Fault(terminated()),
        };
        let errors = [Some(stopped_in("f", interrupted())), None];
        assert_eq!(
            settled_three(three(first, errors)),
            Err(fault(terminated()))
        );
        // 確保量の上限も同じである
        let memory = || RunFault::Stopped(Stop::MemoryLimit);
        let first = Stopped {
            worker: 2,
            cause: Cause::Fault(memory()),
        };
        let in_extern = || RunFault::Extern(Fault::Stopped(Stop::MemoryLimit));
        let errors = [
            Some(stopped_in("f", interrupted())),
            Some(stopped_in("g", in_extern())),
        ];
        assert_eq!(
            settled_three(three(first, errors)),
            Err(stopped_in("g", in_extern()))
        );
    }

    /// 最初の記録が、止めるビットで止まったworkerの`Halt`でも同じである。`extern`の中で当たった止まりも同じ止まりと
    /// 数える。
    #[test]
    fn a_halt_on_a_stop_bit_names_the_lowest_worker_in_code() {
        let stop = || Stopped {
            worker: 1,
            cause: Cause::Halt,
        };
        let in_extern = || RunFault::Extern(Fault::Stopped(Stop::Terminated));
        let errors = [
            Some(stopped_in("f", in_extern())),
            Some(stopped_in("g", RunFault::Stopped(Stop::Terminated))),
        ];
        assert_eq!(
            settled_three(three(stop(), errors)),
            Err(stopped_in("f", in_extern()))
        );
        // 止めたworkerがいちばん小さい番号なら、その誤りのままである
        let zero = Stopped {
            worker: 0,
            cause: Cause::Halt,
        };
        let errors = [
            Some(stopped_in("f", in_extern())),
            Some(stopped_in("g", RunFault::Stopped(Stop::Terminated))),
        ];
        assert_eq!(
            settled_three(three(zero, errors)),
            Err(stopped_in("f", in_extern()))
        );
        // ほかのビットで止まったworkerは、番号が小さくても名指さない
        let errors = [
            Some(stopped_in("f", RunFault::Stopped(Stop::Interrupted))),
            Some(stopped_in("g", RunFault::Stopped(Stop::Terminated))),
        ];
        assert_eq!(
            settled_three(three(stop(), errors)),
            Err(stopped_in("g", RunFault::Stopped(Stop::Terminated)))
        );
        // 止めるビットの止まりでなければ、止めたworkerの誤りのままである
        let depth = || RunFault::Stopped(Stop::DepthLimit);
        let errors = [
            Some(stopped_in("f", depth())),
            Some(stopped_in("g", depth())),
        ];
        assert_eq!(
            settled_three(three(stop(), errors)),
            Err(stopped_in("g", depth()))
        );
    }

    /// 書いたバイトを共有の列に足す`Write`。
    struct Shared(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Shared {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            // 失敗したテストの巻き戻しがhostを落として書き出すときも、もう1度panicしない
            let mut out = self
                .0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            out.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// ループが記録した止まりで終わるrunでも、hostがまとめて持つ出力を、誤りを返す前に書き出す。
    #[test]
    fn a_fault_row_writes_the_output_before_its_error() {
        let out = Arc::new(Mutex::new(Vec::new()));
        let std_host = Arc::new(StdHost::new(
            Box::new(Shared(Arc::clone(&out))),
            Box::new(io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        ));
        let host = HostRef::new(Arc::clone(&std_host) as Arc<dyn Host>);
        let ctxs = two_on::<Fast>(&host);
        std_host.write(Stream::Out, b"out\n").unwrap();
        assert!(out.lock().unwrap().is_empty());
        let interrupted = || RunFault::Stopped(Stop::Interrupted);
        let stop = Stopped {
            worker: 1,
            cause: Cause::Fault(interrupted()),
        };
        assert_eq!(
            settled(outcome(Some(stop), ctxs), &host),
            Err(fault(interrupted()))
        );
        assert_eq!(out.lock().unwrap().as_slice(), b"out\n");
    }

    /// 書いたものを`flush`まで持ち、`flush`の回数を数えるhost。`fails`なら、`flush`は何も書かずに誤りを返す。
    #[derive(Default)]
    struct Counting {
        held: Mutex<Vec<u8>>,
        written: Mutex<Vec<u8>>,
        flushes: AtomicUsize,
        fails: bool,
    }

    impl Counting {
        fn failing() -> Arc<Counting> {
            Arc::new(Counting {
                fails: true,
                ..Counting::default()
            })
        }

        fn host(self: &Arc<Self>) -> HostRef {
            HostRef::new(Arc::clone(self) as Arc<dyn Host>)
        }

        fn flushes(&self) -> usize {
            self.flushes.load(Ordering::Relaxed)
        }

        fn written(&self) -> Vec<u8> {
            self.written.lock().unwrap().clone()
        }
    }

    impl Host for Counting {
        fn write_line(&self, stream: Stream, line: &str) -> io::Result<()> {
            self.write(stream, format!("{line}\n").as_bytes())
        }

        fn write(&self, _stream: Stream, bytes: &[u8]) -> io::Result<()> {
            self.held.lock().unwrap().extend_from_slice(bytes);
            Ok(())
        }

        fn flush(&self) -> io::Result<()> {
            self.flushes.fetch_add(1, Ordering::Relaxed);
            if self.fails {
                return Err(io::Error::other("the output is full"));
            }
            let held = std::mem::take(&mut *self.held.lock().unwrap());
            self.written.lock().unwrap().extend_from_slice(&held);
            Ok(())
        }

        fn open(&self, _path: &str) -> io::Result<Opened> {
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    /// 成功の行は、終わりの検査の前にhostを1回だけ書き出す。検査が漏れを報告するときも、出力は書かれる。
    #[test]
    fn the_success_row_flushes_the_host_once() {
        let counting = Arc::new(Counting::default());
        counting.write(Stream::Out, b"out\n").unwrap();
        let finished = settled(
            outcome(None, two_on::<Fast>(&counting.host())),
            &counting.host(),
        );
        assert!(finished.is_ok());
        assert_eq!(
            (counting.flushes(), counting.written()),
            (1, b"out\n".to_vec())
        );
        let counting = Arc::new(Counting::default());
        counting.write(Stream::Out, b"out\n").unwrap();
        let ctxs = leak_in_the_peer(two_on::<Fast>(&counting.host()));
        assert_eq!(
            settled(outcome(None, ctxs), &counting.host()),
            Err(RuntimeError::Leak(vec![("Data".to_string(), 1)]))
        );
        assert_eq!(
            (counting.flushes(), counting.written()),
            (1, b"out\n".to_vec())
        );
    }

    /// 書き出しの誤りがrunの誤りになるのは、成功の行だけである。ほかの行では、run自身の誤りか終了コードが残る。
    #[test]
    fn a_flush_error_is_the_runs_only_on_the_success_row() {
        let failing = Counting::failing();
        let on = || two_on::<Fast>(&failing.host());
        assert_eq!(
            settled(outcome(None, on()), &failing.host()),
            Err(fault(Fault::Output("the output is full".into()).into()))
        );
        let interrupted = || RunFault::Stopped(Stop::Interrupted);
        let stop = Stopped {
            worker: 1,
            cause: Cause::Fault(interrupted()),
        };
        assert_eq!(
            settled(outcome(Some(stop), on()), &failing.host()),
            Err(fault(interrupted()))
        );
        let halt = || Stopped {
            worker: 0,
            cause: Cause::Halt,
        };
        let depth = || stopped_in("f", RunFault::Stopped(Stop::DepthLimit));
        let mut halted = outcome(Some(halt()), on());
        halted.retired[0].retired.ran = Err(Halt::Stopped);
        halted.retired[0].retired.error = Some(depth());
        assert_eq!(settled(halted, &failing.host()), Err(depth()));
        let mut exited = outcome(Some(halt()), on());
        exited.retired[0].retired.ran = Err(Halt::Stopped);
        exited.exit = Some(3);
        assert_eq!(
            settled(exited, &failing.host()).map(|finished| finished.exit),
            Ok(Some(3))
        );
        assert_eq!(failing.flushes(), 4);
    }

    /// 成功の行では、書き出しの誤りが、ほかのworkerのヒープの漏れより先に報告される。書き出しは終わりの検査の前に
    /// あるからである。
    #[test]
    fn a_flush_error_wins_over_a_leak_in_a_peers_heap() {
        let failing = Counting::failing();
        let ctxs = leak_in_the_peer(two_on::<Fast>(&failing.host()));
        assert_eq!(
            settled(outcome(None, ctxs), &failing.host()),
            Err(fault(Fault::Output("the output is full".into()).into()))
        );
        assert_eq!(failing.flushes(), 1);
    }

    /// 漏らすヒープを持つテスト。AddressSanitizerのジョブは、`fatal::`をleakの検出を切ったstepで流す
    /// (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
    mod fatal {
        use super::*;

        /// 破棄処理で数を1つ増やす`Foreign`の値。
        struct Counted(Arc<AtomicUsize>);

        impl Drop for Counted {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
        }

        /// `Foreign`の物体を1つ持たせる。
        fn leave_a_foreign(ctx: &mut Ctx<Fast>, drops: &Arc<AtomicUsize>) {
            // SAFETY: 物体の参照は捨て、ヒープとともに残す
            let _ = unsafe {
                ctx.heap_mut()
                    .alloc_foreign(Counted(Arc::clone(drops)), false)
            };
        }

        /// driverを残したworkerがあるrunを、`counting`の上で組む。止まりは`stop`で、どのヒープにも`Foreign`の物体を
        /// 1つ残す。
        fn kept(
            stop: Option<Stopped>,
            counting: &Arc<Counting>,
            drops: &Arc<AtomicUsize>,
        ) -> Outcome<Retired<Fast>> {
            let mut ctxs = two_on::<Fast>(&counting.host());
            for ctx in &mut ctxs {
                leave_a_foreign(ctx, drops);
            }
            let mut outcome = outcome(stop, ctxs);
            outcome.retired[1].driver_kept = true;
            outcome
        }

        fn driver_kept() -> RunFault {
            RunFault::Driver("the driver kept pending ops after quiesce".to_string())
        }

        /// どれかのworkerがdriverを残したrunは、止まりのとおりに終わり、どのヒープも落とさない。
        #[test]
        fn a_kept_driver_leaks_every_heap() {
            let drops = Arc::new(AtomicUsize::new(0));
            let mut ctxs = two::<Fast>();
            for ctx in &mut ctxs {
                leave_a_foreign(ctx, &drops);
            }
            let stop = Stopped {
                worker: 0,
                cause: Cause::Fault(driver_kept()),
            };
            let mut outcome = outcome(Some(stop), ctxs);
            outcome.retired[0].driver_kept = true;
            assert_eq!(settled(outcome, &host()), Err(fault(driver_kept())));
            assert_eq!(drops.load(Ordering::Relaxed), 0);
        }

        /// driverを残したworkerがあるrunは、止まりのとおりに終わってどのヒープも漏らすが、hostがまとめて持つ出力は
        /// 1回の書き出しで書く。
        #[test]
        fn a_kept_driver_with_a_stop_writes_the_output() {
            let (counting, drops) = (Arc::new(Counting::default()), Arc::new(AtomicUsize::new(0)));
            counting.write(Stream::Out, b"out\n").unwrap();
            let stop = Stopped {
                worker: 0,
                cause: Cause::Fault(driver_kept()),
            };
            let outcome = kept(Some(stop), &counting, &drops);
            assert_eq!(
                settled(outcome, &counting.host()),
                Err(fault(driver_kept()))
            );
            assert_eq!(
                (counting.flushes(), counting.written()),
                (1, b"out\n".to_vec())
            );
            assert_eq!(drops.load(Ordering::Relaxed), 0);
        }

        const UNCLEAN: &str = "a run ended with no stop but not every worker ended cleanly";

        /// 止まりがなくても、driverを残したworkerがあれば、runは内部の誤りで終わり、どのヒープも確かめず、落とさない。
        /// hostは1回だけ書き出す。
        #[test]
        fn no_stop_with_a_kept_driver_reads_no_heap() {
            let (counting, drops) = (Arc::new(Counting::default()), Arc::new(AtomicUsize::new(0)));
            let outcome = kept(None, &counting, &drops);
            assert_eq!(
                settled(outcome, &counting.host()),
                Err(fault(RunFault::Internal(UNCLEAN)))
            );
            assert_eq!(counting.flushes(), 1);
            assert_eq!(drops.load(Ordering::Relaxed), 0);
        }

        /// 止まりがなくても、エントリがpanicしたworkerがあれば、runは内部の誤りで終わり、どのヒープも確かめない。
        /// panicしたworkerのヒープは落とさない。hostは1回だけ書き出す。
        #[test]
        fn no_stop_with_a_panicked_worker_reads_no_heap() {
            let (counting, drops) = (Arc::new(Counting::default()), Arc::new(AtomicUsize::new(0)));
            let mut ctxs = two_on::<Fast>(&counting.host());
            leave_a_foreign(&mut ctxs[0], &drops);
            let mut outcome = outcome(None, ctxs);
            outcome.retired[0].retired.ran = Err(Halt::Panicked);
            assert_eq!(
                settled(outcome, &counting.host()),
                Err(fault(RunFault::Internal(UNCLEAN)))
            );
            assert_eq!(counting.flushes(), 1);
            assert_eq!(drops.load(Ordering::Relaxed), 0);
        }
    }

    /// `main`が根のスコープを開くが核に置かずに、タスクを1つ置いて戻る代役。タスクの持ち主はworker `owner`である。
    /// 根を置かないので、`main`の項がrunの最後の根の項になる。
    #[cfg(not(miri))]
    fn unrooted_main<'a>(
        owner: u32,
        after: impl Fn() + Sync + 'a,
    ) -> crate::exec::tasks::Stand<'a> {
        use crate::exec::tasks::{Stand, spawn_on};
        Stand::new(move |ctx, worker, argv| {
            let scope = worker.core.shared().lock().open_root().unwrap();
            // SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値である
            unsafe { spawn_on(ctx, worker, scope, eml_heap::Word::UNIT, owner) };
            // SAFETY: runの`argv`は少なくとも1語である
            unsafe { argv.write(eml_heap::Word::UNIT) };
            after();
        })
    }

    /// 準備のできた列にタスクを残して最後の根の項が終わると、runは成功せず、内部の誤りで
    /// 終わる (docs/spec/scheduler.mdの「runの終わり」)。`eml_enter`を通るので、Miriでは流さない。
    #[cfg(not(miri))]
    #[test]
    fn a_task_left_in_the_ready_queue_fails_the_run() {
        use crate::exec::tasks::{Stand, Stands, run_stands};
        let stands = Stands {
            main: unrooted_main(0, || {}),
            start: Stand::new(|_, _, _| panic!("the task starts after the last root item")),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
        let finished = unsafe { run_stands(&stands, 1, eml_sched::config::Sched::InOrder) };
        assert_eq!(finished, Err(super::internal("a task is left at the end")));
    }

    /// worker 1でgateを待つタスクを残して最後の根の項が終わっても、同じ誤りで終わる。タスクの継続はセルにあり、
    /// 成功の行の`sweep_all`がそれを落とす前に、根の項が登録表を確かめる (docs/spec/scheduler.mdの「runの終わり」)。
    #[cfg(not(miri))]
    #[test]
    fn a_task_left_parked_fails_the_run_at_two_workers() {
        use crate::exec::tasks::{Latch, Opens, Stand, Stands, current, run_stands};
        let parked = Latch::default();
        let stands = Stands {
            main: unrooted_main(1, || parked.wait()),
            start: Stand::new(|_, worker, _| {
                let _opens = Opens(vec![&parked]);
                let me = current(worker);
                let gate = worker.core.open_gate();
                let run = worker
                    .core
                    .shared()
                    .lock()
                    .park(gate, me, eml_heap::Word::UNIT);
                assert!(run.unwrap().is_none(), "the gate is closed");
            }),
            resume: Stand::idle(),
            resume_io: Stand::idle(),
            job: Stand::idle(),
        };
        // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値だけを渡す
        let finished = unsafe { run_stands(&stands, 2, eml_sched::config::Sched::InOrder) };
        assert_eq!(finished, Err(super::internal("a task is left at the end")));
        assert_eq!(stands.panicked(), Vec::<String>::new());
    }
}

/// workerの方針が`RunConfig.sched`から来ること。`eml_enter`を通るので、Miriでは流さない
/// (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
#[cfg(all(test, not(miri)))]
mod policy {
    use std::sync::Mutex;

    use eml_heap::Word;
    use eml_sched::config::Sched;
    use eml_sched::policy::{Policy, Seeded};

    use crate::exec::tasks::{Stand, Stands, deposit, open_root, run_stands, spawn};

    /// seedのrunでは、worker 0は準備のできた2つのタスクを、`Standard::of`がそのseedで作る方針の順に取る。最初の
    /// 取り出しはworker 0の方針の最初の引きなので、同じseedの`Seeded`から言える。
    #[test]
    fn a_seed_reaches_the_policy() {
        let mut firsts = Vec::new();
        for seed in 0..8 {
            let started = Mutex::new(Vec::new());
            let stands = Stands {
                main: Stand::new(|ctx, worker, argv| {
                    // SAFETY: `main`の代役の中で、`argv`はrunのものである
                    let scope = unsafe { open_root(worker, argv) };
                    // SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値か`ctx`に作った物体である
                    unsafe { spawn(ctx, worker, scope, Word::imm(0)) };
                    // SAFETY: 代役の中で、`ctx`と`worker`はその項のものである。閉包は即値か`ctx`に作った物体である
                    unsafe { spawn(ctx, worker, scope, Word::imm(1)) };
                }),
                start: Stand::new(|_, worker, argv| {
                    // SAFETY: `start`の`Door`の`argv[0]`はタスクの閉包で、即値である
                    started
                        .lock()
                        .unwrap()
                        .push(unsafe { argv.read() }.imm_value());
                    deposit(worker);
                }),
                resume: Stand::idle(),
                resume_io: Stand::idle(),
                job: Stand::idle(),
            };
            // SAFETY: 代役は`cells`と核に、自分の項の`Ctx`と核と即値か自分が作った物体だけを渡す
            let finished = unsafe { run_stands(&stands, 1, Sched::Seeded(seed)).unwrap() };
            let first = Seeded::new(seed, 0).pick(2) as i64;
            assert_eq!(*started.lock().unwrap(), [first, 1 - first], "seed {seed}");
            assert_eq!(finished.reorders, first as u64, "seed {seed}");
            firsts.push(first);
        }
        // 調べたseedには、どちらの順もある
        assert!(firsts.contains(&0) && firsts.contains(&1), "{firsts:?}");
    }
}
