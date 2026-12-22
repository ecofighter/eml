//! `ctx.runtime`の後ろのworkerの構造体と、そこに失敗を記録する関数 (docs/spec/native.md の「実行の始めと終わり」)。
#![allow(unsafe_code)]

use eml_heap::{Ctx, Fault, Mode, Word};
use eml_sched::cells::{CellRef, Hold, Outcome};
use eml_sched::core::WorkerCore;
use eml_sched::driver::DriverKind;
use eml_sched::error::{CodeAt, RunFault, RuntimeError, Trace};
use eml_sched::job::{Done, Root};
use eml_sched::policy::Standard;

use crate::enter::{FATAL_RECORDED, Fatal};
use crate::image::CRow;
use crate::limits::Limits;
use crate::loads::Loads;
use crate::par::{Latent, Traces};

/// コードの中の場所が分からない誤りの、関数の名前。
pub(crate) const NATIVE_CODE: &str = "<native code>";

/// 1つのworkerが、`Ctx`の外に持つもの。workerの核と、動いている項の冷たい状態である。`Ctx`はこれを持たず、これも
/// `Ctx`を持たない。項の間は`ctx.runtime`の後ろにあり、エントリはそこから届く (docs/spec/native.mdの「`eml_enter`」)。
pub struct Worker<'t> {
    pub(crate) core: WorkerCore<Standard>,
    /// runが読む読み込みの列。
    loads: &'t Loads,
    /// 根の`Task`。`Item::Root(Root::Main)`の始めの関数が返し、`Item::Root(Root::Result)`がエントリに渡す。workerの
    /// 構造体がその参照を1つ持つ。
    pub(crate) root: Option<Word>,
    /// 動いている項の冷たい状態。`NativeExec::enter`が項を開くときに書く。
    pub(crate) cur: Current,
    /// 今の上限の類とスタックの限度。類を変えるのは`limits::set`だけである。
    pub(crate) limits: Limits,
    /// 底までの中断の理由。このworkerで底までの中断が進んでいる間だけ`Some`である。書くのは`exit`の行と
    /// `eml_rt_failed`で、項の底が取る (docs/spec/native.mdの「externの失敗」)。
    pub(crate) bottom: Option<Bottom>,
    /// 置いたpanic。`Some`なら、そのメッセージの語は生きている文字列で、workerの構造体がその参照を1つ持つ。
    /// 書くのは`park_panic`と`park_carried`だけで、取り出した者がその参照を持つ。
    pub(crate) panic: Option<Parked>,
    pub(crate) error: Option<RuntimeError>,
    /// 検査モードで生成したコードが数える`RunStats`の数。添字は`COUNT_*`である。
    pub(crate) counts: [u64; COUNTS],
    /// runのdriverの出どころ。どのworkerもrunのものを持ち、タスクの行が`TaskCx`で読む (docs/spec/native.mdの「タスク」)。
    pub(crate) drivers: DriverKind,
    /// 根の表のうち、共有の印を付け終えた先頭の根の数。`mark_roots`が上げ、`root_set`が下げる
    /// (docs/spec/object-model.mdの「セッションの根」)。
    pub(crate) marked: usize,
    /// 表示するrunで、根の結果の地点がエントリの結果から写した文字列。`Retired`でrunの呼び手へ戻る。
    pub(crate) shown: Option<String>,
    /// 昇格前の`par`のforkの輪 (docs/spec/native.mdの「`par`」)。
    pub(crate) latent: Latent,
    /// 検査モードで数える昇格の数。`RunStats.promotions`になる。
    pub(crate) promotions: u64,
    /// その場で動いた`par`の左の子のバックトレースのスタック (`par::Traces`の約束)。項の始め、昇格前のforkを残して
    /// 戻った項の誤り (`returned`)、致命的な戻りで、検査モードのときに空にする。
    pub(crate) traces: Traces,
    /// 中断で戻った`par`の子か仕事のバックトレース。書くのは`par::boundary`の中断の道と、取られた右の子を待つjoin
    /// (`wait_right`) と、左の子のトレースを取るjoin (`carry`) である。読む所 (`eml_rt_left`、`eml_rt_join`、仕事の
    /// 項の底) は、どれも同じ道の上で先に書く所を通るので、前の値を読まない。仕事の項が`boundary`の後に内部の誤りで
    /// 戻ると、値は次の項の始めまで残る。`traces`と同じ3つの所で、検査モードのときに空にする
    /// (docs/spec/native.mdの「バックトレース」)。
    pub(crate) aborted: Option<Box<Trace>>,
}

/// 底までの中断の理由 (docs/spec/native.mdの「externの失敗」)。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Bottom {
    /// `exit`の終了コード。
    Exit(i64),
    /// 捕まえるハンドラのない`Panic`の失敗。`message`が`Some`になるのは`fault`が`Fault::Engine`のときだけで、置いた
    /// メッセージの語の参照を1つ持つ。`at`は失敗を最初に上げた位置である。`trace`は上げた所で記録したバックトレースで
    /// ある (docs/spec/native.mdの「バックトレース」)。
    Panic {
        fault: Fault,
        message: Option<Word>,
        at: Option<CodeAt>,
        trace: Option<Box<Trace>>,
    },
}

/// 置いたpanicのメッセージの語と、それを最初に上げた位置。`at`が`None`なら、位置は上げる地点のものである。`trace`は
/// `par`の子か仕事が運んできたバックトレースで、上げ直しが使う (docs/spec/native.mdの「バックトレース」)。
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Parked {
    pub(crate) message: Word,
    pub(crate) at: Option<CodeAt>,
    pub(crate) trace: Option<Box<Trace>>,
}

/// 動いている項の冷たい状態。項の種類と、タスクの項ではそのセルと、項が預けた終わり方である
/// (docs/spec/native.mdの「`eml_enter`」)。
pub(crate) struct Current {
    pub(crate) kind: Running,
    /// 項が預けた終わり方。`enter`はエントリが戻った後にそれを取り、`cells::finish`に渡す。`None`のまま戻ったタスクの
    /// 項は、待ちに入ったタスクである。
    pub(crate) outcome: Option<Outcome>,
    /// channelの予約。予約の行が置き、続く確定の行が取り出す。予約から確定までのコードには、安全点も切り替えも捕まえる
    /// 失敗もない (docs/spec/tasks.mdの「channel」)。だから予約は、置いた項の中で確定され、項は予約を持ったまま終わらない。
    /// `returned`は、予約を残して終わった項を内部の誤りにする。`opened`は項を開くたびに新しい`Current`を書くので、
    /// 前の項の予約が後の項に届くことはない。
    pub(crate) hold: Option<Hold>,
    /// 項が根のスコープを核に置いたか。置くのは`main`の項だけである。核はそれを`eml_runtime`に見せないので、ここで持つ。
    /// 置かなかった`main`の項はrunの最後の根の項になり、`returned`はそこで登録表を確かめる
    /// (docs/spec/native.mdの「実行の始めと終わり」)。
    pub(crate) rooted: bool,
}

/// 動いている項の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Running {
    Root(Root),
    /// タスクの項と、そのタスクのセルである。
    Task(CellRef),
    /// 仕事の項と、仕事の終わりをどうするかである。
    Job(Done),
}

/// `eml_rt_audit_count`の`which`の語。
pub const COUNT_BOXES: i64 = 0;
pub const COUNT_UNBOXES: i64 = 1;
pub const COUNT_UNWOUND_FRAMES: i64 = 2;
pub const COUNT_REUSES: i64 = 3;
pub(crate) const COUNTS: usize = 4;

/// `eml_rt_audit_data`の`what`の語。誤りに付ける4つの文言を選ぶ。
pub const DATA_UNPACK: i64 = 0;
pub const DATA_SWITCH: i64 = 1;
pub const DATA_RELEASE: i64 = 2;
pub const DATA_STRUCT_UNBOX: i64 = 3;

impl<'t> Worker<'t> {
    pub(crate) fn new(
        core: WorkerCore<Standard>,
        loads: &'t Loads,
        drivers: DriverKind,
    ) -> Worker<'t> {
        Worker {
            core,
            loads,
            root: None,
            cur: Current {
                kind: Running::Root(Root::Main),
                outcome: None,
                hold: None,
                rooted: false,
            },
            limits: Limits::new(None),
            bottom: None,
            panic: None,
            error: None,
            counts: [0; COUNTS],
            drivers,
            marked: 0,
            shown: None,
            latent: Latent::new(),
            promotions: 0,
            traces: Vec::new(),
            aborted: None,
        }
    }

    /// runが読む読み込みの列。
    pub(crate) fn loads(&self) -> &'t Loads {
        self.loads
    }

    /// 組み込みの`Panic`と`IO`のマシンの番号 (`Image.panic_effect`、`Image.io_effect`)。
    pub(crate) fn raise_effects(&self) -> (u32, u32) {
        self.loads.raise_effects()
    }

    /// `address`にあるエントリのコードの署名の語。どの読み込みもそのエントリを持たなければ`None`。
    pub(crate) fn entry_sig(&self, address: usize) -> Option<u64> {
        self.loads.entry_sig(address)
    }

    /// 番地`address`にある`Image.c`の行と、そのマシンを通した番号 (`Loads::c_row`)。
    pub(crate) fn c_row(&self, address: usize) -> Option<(u32, &'t CRow)> {
        self.loads.c_row(address)
    }

    /// `rest`個の引数を待つPAPのアダプタのコード。
    pub(crate) fn pap(&self, rest: u32) -> Option<*const u8> {
        self.loads.pap(rest)
    }

    /// `at`での`fault`の誤り。関数の名前は、そのアドレスをコードに含む関数のものである。
    pub(crate) fn error_at(&self, fault: RunFault, at: Option<CodeAt>) -> RuntimeError {
        self.loads.error_at(fault, at)
    }
}

/// `ctx.runtime`の後ろのworker。
///
/// # Safety
/// `ctx.runtime()`は生きている`Worker`を指す。それは`Worker::new`で作り、その`Loads`がまだ生きているもので、
/// 書き込めるポインタを通して置いてある。返した借用が生きている間、ほかの誰もその`Worker`を読み書きしない。ほかの
/// 参照はなく、持ち主もそれに触れない。呼ぶ側は、返した借用を通して`loads`を置き換えない。借用の寿命は呼ぶ側が
/// 選ぶので、置き換えると、より短く生きる`Loads`を残しうる。`NativeExec`は、`run`の間だけworkerを置き、置いている間は持ち主への参照を
/// 作らないことでこれを満たす (docs/spec/native.mdの「`eml_enter`」)。`Ctx::set_runtime`は安全な関数で、ほかの
/// コードも任意のポインタを置けるので、この前提は型では守れない。
pub(crate) unsafe fn of<'a, M: Mode>(ctx: &'a mut Ctx<M>) -> &'a mut Worker<'a> {
    let worker = ctx.runtime().cast::<Worker<'a>>();
    assert!(!worker.is_null(), "no native run holds this context");
    // SAFETY: 呼ぶ側の約束。この借用は`ctx`の借用と一緒に終わるので、2つが同時にあることはない
    unsafe { &mut *worker }
}

/// `ctx.runtime`の後ろのworkerと`ctx`の両方を貸す。上限の類を書くサービスは、workerの上限と`Ctx`の`stack_limit`を
/// 一緒に書くのでこれを使う。
///
/// # Safety
/// `of`と同じ。返した2つの借用は重ならない。`Worker`は`Ctx`を持たず、`Ctx`も`Worker`を持たないためである
/// (docs/spec/native.mdの「`eml_enter`」)。返したworkerの借用が生きている間、呼ぶ側は`ctx`から`of`か`record`で
/// 2つ目の借用を作らない。
pub(crate) unsafe fn split<'a, M: Mode>(
    ctx: &'a mut Ctx<M>,
) -> (&'a mut Worker<'a>, &'a mut Ctx<M>) {
    let worker = ctx.runtime().cast::<Worker<'a>>();
    assert!(!worker.is_null(), "no native run holds this context");
    // SAFETY: 呼ぶ側の約束。workerは`ctx`の外にある別の場所で、ほかに借りるものはない
    (unsafe { &mut *worker }, ctx)
}

/// 根の表のうち、先頭の`marked`個より後ろの根に共有の印を付け、`marked`を表の長さにする。forkの3か所
/// (`par`の昇格、`AsyncForkJob`の行、`Async`のタスクを始める行) が、ほかのIDへ値を渡す前に呼ぶ。こうすれば、子の
/// IDも根を読める (docs/spec/object-model.mdの「セッションの根」)。受け手はヒープの今のworkerである。根の値は`Unr`
/// なので`lin`の物体に届かず、`share`は印を付けるだけである。新しい根がなければ、確保も`share`もしない。
///
/// # Safety
/// `ctx`はこのworkerの生きている`Ctx`で、呼ぶ側は`Ctx::heap_mut`の前提を守っている。根の語は、`Ctx::root_set`の前提の
/// とおり、即値か、このヒープか付けた塊の生きている物体を指す。根から届くevidenceは退いたものだけなので、根は
/// `heap_mut`の前提が`share`から外す物体に届かない (docs/spec/object-model.mdの「evidenceの3つの物体」)。
pub(crate) unsafe fn mark_roots<M: Mode>(
    marked: &mut usize,
    ctx: &mut Ctx<M>,
) -> Result<(), RunFault> {
    let len = ctx.roots().len();
    if *marked >= len {
        return Ok(());
    }
    let id = ctx.heap().worker();
    for i in *marked..len {
        let Some(&Some(root)) = ctx.roots().nth(i) else {
            continue;
        };
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.heap_mut().share(root, id) }?;
    }
    *marked = len;
    Ok(())
}

/// `at`での`fault`の誤りをworkerの構造体へ移し、駆動にそれを伝える符号を返す。誤りは`Err`が`shim`に届く前に移す。
/// 致命的な誤りの道は、デストラクタを持たないフレームしかまたがないためである (docs/spec/native.md の「`eml_fatal`」)。
///
/// # Safety
/// `of`と同じ。
pub unsafe fn record<M: Mode>(ctx: &mut Ctx<M>, fault: RunFault, at: Option<CodeAt>) -> Fatal {
    // SAFETY: 呼ぶ側の約束
    let worker = unsafe { of(ctx) };
    let error = worker.error_at(fault, at);
    worker.keep(error)
}

impl Worker<'_> {
    /// `record`の誤りと同じだが、誤りは根のタスクの失敗である。根の結果の項で捕まえられなかった失敗は、エントリの関数が
    /// `root_result`で起こし直したもので、位置を持たず、`entry$`を除いたエントリの関数の名前を付ける
    /// (docs/spec/scheduler.mdの「誤り、止めること、終わり」)。
    pub(crate) fn root_error(&self, fault: RunFault, at: Option<CodeAt>) -> RuntimeError {
        match self.error_at(fault, at) {
            RuntimeError::Fault {
                fault, function, ..
            } => RuntimeError::Fault {
                fault,
                function: function
                    .strip_prefix("entry$")
                    .map_or(function.clone(), str::to_string),
                at: None,
                trace: None,
            },
            error => error,
        }
    }

    /// 誤り`error`をworkerの構造体へ移し、駆動にそれを伝える符号を返す。
    pub(crate) fn keep(&mut self, error: RuntimeError) -> Fatal {
        let previous = self.error.replace(error);
        debug_assert!(previous.is_none(), "an error was already recorded");
        Fatal {
            code: FATAL_RECORDED,
            site: 0,
        }
    }
}

/// メッセージの語をworkerが持つpanicを置く。語はworkerの構造体に、`Fault::Engine`は`ctx`に置く。だから
/// `ctx.native.fault`が0でないのは、ちょうど失敗を置いている間である。
///
/// # Safety
/// - `of`と同じ
/// - `message`は、この`ctx`のヒープか、それに付けた塊の生きている文字列である
/// - 呼ぶ側は`message`の参照を1つ持ち、その参照はworkerの構造体へ移る。呼ぶ側はその後、この語を使わず手放さない
/// - 失敗を置いていない。faultの語は0で、workerの構造体はメッセージを持たない。これを破ると前の語が漏れるが、
///   未定義の動作にはならない
pub unsafe fn park_panic<M: Mode>(ctx: &mut Ctx<M>, message: Word) {
    // SAFETY: 呼ぶ側の約束
    unsafe { park_carried(ctx, message, None, None) };
}

/// `park_panic`と同じだが、panicは`at`で最初に上がったもので、`trace`はそこで記録したバックトレースである。上げ直しても、
/// その位置を保つ (docs/spec/native.mdの「externの失敗」、「バックトレース」)。
///
/// # Safety
/// `park_panic`と同じ。
pub unsafe fn park_carried<M: Mode>(
    ctx: &mut Ctx<M>,
    message: Word,
    at: Option<CodeAt>,
    trace: Option<Box<Trace>>,
) {
    // SAFETY: 呼ぶ側の約束
    let previous = unsafe { of(ctx) }
        .panic
        .replace(Parked { message, at, trace });
    debug_assert!(previous.is_none(), "a panic was already parked");
    let previous = ctx.set_fault(Fault::Engine);
    debug_assert!(previous.is_none(), "a fault was already parked");
}

#[cfg(test)]
pub(crate) mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicPtr, Ordering};

    use eml_heap::{Buffering, Fast, HostRef, Owners, StdHost};
    use eml_io::Clock;
    use eml_sched::config::{RunConfig, Seat};
    use eml_sched::core::WorkerCore;
    use eml_sched::exec::{Env, Halt, Place, Workers};
    use eml_sched::policy::Standard;
    use eml_sched::sequence::{self, Start};

    use crate::exec::NativeExec;

    /// 核を1つだけ貸すfactory。`body`は`Option<F>`を指し、`call`はその`F`の型の呼び方である。`run`を呼ばないので、
    /// どの項も動かない。
    struct Lend {
        body: AtomicPtr<()>,
        call: unsafe fn(*mut (), WorkerCore<Standard>),
    }

    /// `body`の`Option<F>`から`F`を取り出して`core`で呼ぶ。
    ///
    /// # Safety
    /// `body`は、生きている`Option<F>`を指し、ほかに借りるものはない。
    unsafe fn call<F: FnOnce(WorkerCore<Standard>)>(body: *mut (), core: WorkerCore<Standard>) {
        // SAFETY: 呼ぶ側の約束
        let f = unsafe { &mut *body.cast::<Option<F>>() }.take();
        if let Some(f) = f {
            f(core);
        }
    }

    impl Workers for Lend {
        type Exec = NativeExec<'static, Fast>;
        type Retired = ();

        fn policy(&self, place: Place) -> Standard {
            Standard::of(Default::default(), matches!(place, Place::Main) as u32)
        }

        unsafe fn on_worker(
            &self,
            mut env: Env<'_, Standard>,
            _run: impl FnOnce(*mut NativeExec<'static, Fast>) -> Result<(), Halt>,
        ) {
            let body = self.body.swap(std::ptr::null_mut(), Ordering::Relaxed);
            if let Some(core) = env.take_core()
                && !body.is_null()
            {
                // SAFETY: `with_core`は、`sequence::run`が戻るまで生きている`Option<F>`を置き、取り出すのはここの1回だけである
                unsafe { (self.call)(body, core) };
            }
        }
    }

    /// runの手順から借りた核で`f`を呼ぶ。核は`sequence::run`の中でしか作れないので、エントリのテストはworkerの構造体を
    /// これで作る。runは合わせた席でworkerを1つ持ち、どの項も動かさないので、`f`は呼ぶスレッドのfactoryの中で動く。
    /// 核は`Send`でないので、`R: Send`は核を結果として返すことを断る。`f`が捕らえた場所に核を書き出すことは断らず、
    /// 核とそれを持つworkerの構造体を`f`の中で落とすのは、使うテストの決まりである。
    pub(crate) fn with_core<R: Send>(f: impl FnOnce(WorkerCore<Standard>) -> R) -> R {
        let mut out = None;
        let mut body = Some(|core: WorkerCore<Standard>| {
            out = Some(catch_unwind(AssertUnwindSafe(|| f(core))));
        });
        let call = call_of(&body);
        let lend = Lend {
            body: AtomicPtr::new((&raw mut body).cast()),
            call,
        };
        let mut config = RunConfig::new(Clock::virtual_time());
        config.seat = Seat::Merged;
        let host = HostRef::new(Arc::new(StdHost::new(
            Box::new(std::io::sink()),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        )));
        let owners = Owners::new();
        let start = Start {
            owners: &owners,
            host: &host,
            config: &config,
            driver: None,
            session: None,
        };
        // SAFETY: factoryは`run`を呼ばず、`Exec`は動かない。`cells`に何も渡さない
        let _ = unsafe { sequence::run(&lend, start) };
        drop(body);
        match out.expect("the run lends its core") {
            Ok(r) => r,
            Err(payload) => resume_unwind(payload),
        }
    }

    fn call_of<F: FnOnce(WorkerCore<Standard>)>(
        _: &Option<F>,
    ) -> unsafe fn(*mut (), WorkerCore<Standard>) {
        call::<F>
    }
}
