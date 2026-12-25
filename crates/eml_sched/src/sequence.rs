//! runのただ1つの手順。workerを始め、どの道でもrunの終わりを受け持ち、ただ1つの`Control::clear_end`を持つ
//! (docs/spec/scheduler.mdの「runの手順」)。

use std::cell::{Cell, RefCell};
use std::io::{self, Write};
use std::mem::{self, ManuallyDrop};
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar};
use std::thread::{Builder, ScopedJoinHandle};

use eml_heap::{Control, HostRef, IoDriver, IoWaker, MAX_WORKERS, Owners};
use eml_io::Doorbell;

use crate::cells::{self, CellFault, TaskStats};
use crate::config::{RunConfig, Seat};
use crate::core::WorkerCore;
use crate::drive::{Left, Loop, drive};
use crate::driver::{self, DriverKind, MaskGuard, RunClock, Threads};
use crate::error::{KEPT_PENDING, RunFault};
use crate::exec::{Env, Exec, Halt, Place, Workers};
use crate::monitor::{self, Watch};
use crate::park::{DefaultPark, Park};
use crate::policy::{Point, ShellPoint};
use crate::rank::{self, Ranked};
use crate::run::{Cause, PANICKED, Run, Signs, Stopped};

mod main_worker;

/// runを始めるときに渡すもの。runは`config`の`control`、`sched`、`clock`、`signals`、`job_budget`、`seat`、`main_park`を
/// 読む。
/// workerの数は`config.control.limits().workers`である。hostは借りるので、それを落とすのはrunの中ではない。
pub struct Start<'s> {
    /// runのすべての`Ctx`の所有者の表。
    pub owners: &'s Owners,
    pub host: &'s HostRef,
    pub config: &'s RunConfig,
    /// worker 0のdriver。渡すと`config.clock`は読まず、時刻はこのdriverに聞く。そのrunは、合わせた席でworkerを1つだけ
    /// 持つ (docs/spec/scheduler.mdの「I/Oの受け持ち」)。
    pub driver: Option<Box<dyn IoDriver>>,
    /// `Some`なら、runはセッションを続けるrunである。前のrunが返した時計とgenerationから始め、合わせた席でworkerを
    /// 1つだけ持ち、driverを渡さない (docs/spec/scheduler.mdの「runの手順」)。
    pub session: Option<Carried>,
}

/// セッションのrunが次のrunへ渡すもの。時計と、登録表の添字ごとに次に出すgenerationである。同じ時計で続けるので、
/// セッションの時刻は戻らない。generationを続けるので、前のrunの`Scope`と`Chan a`の値は後のrunのセルを指さない
/// (docs/spec/tasks.mdの「セルと登録表」)。
pub struct Carried {
    pub clock: RunClock,
    pub generations: Vec<u32>,
}

impl Carried {
    /// セッションの最初のrunに渡すもの。`config.clock`で始めた時計と、空のgenerationである。
    pub fn new(config: &RunConfig) -> Carried {
        Carried {
            clock: RunClock::start(config.clock),
            generations: Vec::new(),
        }
    }
}

/// workerの`Retired`と、それが動いた場所。
pub struct Retiree<R> {
    pub place: Place,
    pub retired: R,
    /// そのworkerのdriverが静止の後も操作を保留したまま残したか、静止か落とすことがpanicしたときに真である。hostの
    /// driverはほかのworkerのヒープから貸した記憶も持ちうるので、poolやカーネルのスレッドがどのヒープにもまだ書くかも
    /// しれない。そのため、runのどれかの`Retiree`でこれが真なら、呼ぶ側はそのrunのすべての`Retired`を漏らし、その
    /// どのヒープも落とさず、回復せず、確かめない (docs/spec/scheduler.mdの「runの終わり」)。
    pub driver_kept: bool,
}

/// runが数えるもの。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    /// runがworker 1..N-1のために始めたスレッドの数。worker 0もメインのworkerも数えない。
    pub workers: u64,
    /// workerがほかのworkerの開いた一覧から取った仕事。
    pub claims: u64,
    /// 条件変数で待った`fork::wait_join`の呼び出しの数。1回の呼び出しにつき1回数える (docs/spec/scheduler.mdの「runの手順」)。
    pub join_waits: u64,
    /// 準備のできた列の頭でない項の選びの数と、128より短い予算が切れた数 (エントリごとに1回) の和 (docs/spec/scheduler.mdの
    /// 「操作の予算」)。
    pub reorders: u64,
    /// runが、始めたworkerとは別のworkerに置いたタスクの数。
    pub placed_tasks: u64,
    /// runが始めた固定したタスクの数。
    pub pinned_tasks: u64,
    /// `holds`が偽から真に、また真から偽になった数 (docs/spec/scheduler.mdの「ゲート」)。
    pub holds_raised: u64,
    pub holds_lowered: u64,
    /// 登録表が数えたタスクの仕事。runの終わりの値で、片付けるrunでは片付けの後の値である。`RunStats`に写すかは
    /// エンジンが決める。
    pub tasks: TaskStats,
}

/// runの終わり方。`stop`は最初に記録した止まり、`exit`は`Control::exit_code`である。`retired`は、factoryを動かした
/// すべてのworkerを持ち、ループがpanicしたworkerも含む。並びは欄の順で、メインのworkerが最後である。そのヒープは操作
/// の途中かもしれないので、呼ぶ側はその中の何もたどらず、確かめない。
/// 成功したrunの片付けは、呼ぶスレッドで、どのヒープの物体も空けるので、`retired`のヒープは、まだ取り込んでいない、
/// ほかのスレッドが空けたブロックを持ちうる。そのため呼ぶ側は、終わりのどの検査よりも前に、すべての`retired`のヒープで
/// 別のスレッドからの解放を`Ctx::reclaim`で取り込み、呼ぶスレッドのヒープを最後にする。取り込んでいないヒープを、
/// `Owners::check`は`NotQuiescent`で断る (docs/spec/scheduler.mdの「runの終わり」)。
pub struct Outcome<R> {
    pub stop: Option<Stopped>,
    pub exit: Option<i64>,
    pub counts: Counts,
    pub retired: Vec<Retiree<R>>,
    /// セッションのrunでは、次のrunに渡すもの。runが使った時計と、登録表を落とすときに読んだ
    /// `Registry::next_generations`で、断ったrunでは渡された`Carried`そのものである。ほかのrunでは`None`である。
    pub carried: Option<Carried>,
}

/// runの確定した終わり。
struct Settled {
    stop: Option<Stopped>,
    exit: Option<i64>,
    counts: Counts,
}

/// runのcallbackと各workerの根元が分け合うもの。`run`のフレームの中にある。
struct Shell<'s> {
    control: &'s Arc<Control>,
    run: Arc<Run>,
    signs: Arc<Signs>,
    /// runの欄の数。Nで、分かれた席のrunではメインのworkerのためにもう1つある。
    workers: usize,
    /// workerごとに、そのcallbackが始まったか。
    entered: Box<[AtomicBool]>,
    /// 門を通ったworker 1..N-1の数。
    started: AtomicUsize,
    /// worker 0のループが、根が終わって`Left::Done`で戻ったか。止まりも終了コードもないのに偽なら、ENDはrunの外から
    /// 立った (docs/spec/scheduler.mdの「runの終わり」)。
    rooted: AtomicBool,
    /// 始めたスレッドが待つ門。すべてのスレッドを始めるまでは`None`で、その後は始めるかどうかである。
    gate: Ranked<Option<bool>>,
    gate_ring: Condvar,
    /// 始まりの柵。そこに着いたworkerと、`run`を呼ばずに去ったworkerの数。
    arrived: Ranked<usize>,
    barrier_ring: Condvar,
    settled: Ranked<Option<Settled>>,
    /// runが監視のスレッドを持つなら、それと、それを止める側が分け合うもの。
    monitor: Option<Arc<Watch>>,
}

/// 始めたworkerのスレッド。`Retired`を返すか、門が始めないと言ったときは何も返さない。
type Thread<'scope, R> = driver::Thread<'scope, Option<ManuallyDrop<R>>>;

/// 呼ぶスレッドがjoinするスレッドと、joinして受け取った`Retired`で、どれも`ManuallyDrop`の中にある。届くのは呼ぶスレッ
/// ドだけである。
struct Joins<'scope, R> {
    handles: RefCell<Vec<(u32, Thread<'scope, R>)>>,
    retired: RefCell<Vec<(Place, ManuallyDrop<R>)>>,
    /// 分かれた席のrunで、runの間の呼ぶスレッドの2つのシグナルの塞ぎ。落とすと前の塞ぎに戻る。
    mask: RefCell<Option<MaskGuard>>,
    monitor: RefCell<Option<Monitor<'scope>>>,
}

/// 始めた監視のスレッド。joinする前に落としたときも止めるので、`thread::scope`がそれを待ち続けることはない。
struct Monitor<'scope> {
    watch: Arc<Watch>,
    control: &'scope Control,
    thread: Option<ScopedJoinHandle<'scope, ()>>,
}

impl Monitor<'_> {
    /// 監視のスレッドを止める。その前に見張りの語に0を書き、保留のシグナルを取るので、workerをjoinした後なら、
    /// 終わったrunのためにシグナルが保留のまま残ることはない (docs/spec/scheduler.mdの「シグナルと監視のスレッド」)。
    fn stop(&self, thread: &ScopedJoinHandle<'_, ()>) {
        self.control.set_watched(0);
        self.control.take_pending();
        self.watch.stop(thread.thread());
    }
}

impl Drop for Monitor<'_> {
    fn drop(&mut self) {
        if let Some(thread) = &self.thread {
            self.stop(thread);
        }
    }
}

/// workerの数が`1..=MAX_WORKERS`の外のrunを断る文。数は`MAX_WORKERS`と同じで、下のassertがそれを確かめる。
const WORKER_RANGE: &str = "a run has from 1 to 1024 workers";
const _: () = assert!(MAX_WORKERS == 1024);

/// メインのworkerのループが取るまでの、その`Park`。届くのは呼ぶスレッドだけである。
type Parking = RefCell<Option<Box<dyn Park>>>;

/// runを終わりまで動かす。合わせた席では呼ぶスレッドがworker 0で、分かれた席では呼ぶスレッドがメインのworkerで、worker
/// 0は自分のスレッドで動く。ほかのworkerはそれぞれ自分のスレッドで動く。
///
/// このrunが動く間に、ほかのrunかほかのスレッドが`start.config.control`を使うことはありうる (docs/spec/lir.mdの
/// 「エンジンの約束」のR-1)。そのときは止まり、終了コード、`NOTICE`が狂い、runは早く終わるか、違う誤りで止まるか、
/// 終わらないことがある。外から立てたENDは、どのworkerもコードの中でそれに当たらなければ、runを内部の誤りで終わらせる
/// (docs/spec/scheduler.mdの「runの終わり」)。`Control`をそう使わせないのは呼ぶ側の振る舞いの務めで、安全の約束には入らない。スケジューラの
/// どの`unsafe`の操作も、`Control`から読んだ値では守っていない。
///
/// # Safety
/// `W`は`Exec`と`Workers`の約束を守る (docs/spec/scheduler.mdの「信頼の一覧」のSM-5とSM-9)。runのエンジンが`WorkerCore`を
/// 通して行うことはどれも`cells`の「呼ぶ側の約束」を守る (SM-7)。置く語と、`Here`とともに`cells`の関数に渡す語はC2を、
/// それを渡す`Ctx`はC1を守り、runの登録表はC3を守る呼ぶ側だけが動かし、渡すdriverはC4を守る。
/// `WorkerCore`に対するどの呼び出しもスケジューラの不変条件を守る。`start.owners`は、runのすべての`Ctx`の所有者の表で、
/// 前のrunから続く`Ctx`の表も含む。`start.session`は、前のrunの値をまだ持ちうる`Ctx`で動くrunでは、そのセッションの
/// 前のrunが`Outcome.carried`で返したもの (最初のrunでは`Carried::new`) で、断られたrunの後も同じである。前のrunの
/// `Chan a`の値が、別の型の品物を持つこのrunのchannelを指さないためである (docs/spec/tasks.mdの「セルと登録表」)。
/// `start.driver`は、渡されたなら、
/// スケジューラが作っていないdriverで、R-3の全体 (docs/spec/lir.mdの「エンジンの約束」) を守る。報告すること、貸された
/// bufferに触れてよい時、保留の鍵をどう扱うかである。
pub unsafe fn run<W: Workers>(workers: &W, start: Start<'_>) -> Outcome<W::Retired> {
    let Start {
        owners,
        host,
        config,
        driver: injected,
        session,
    } = start;
    let control = &config.control;
    let n = control.limits().workers;
    let merged = config.seat == Seat::Merged;
    let continues = session.is_some();
    if continues {
        // 生き残るヒープの物体がほかのworkerのページにあると、後の回復がほかのヒープのページを読むことになる。渡された
        // driverは自分の時間の基準を持つが、セッションの時間の基準は`Carried`にある
        let refusal = if !(n == 1 && merged) {
            Some("a session run has one worker")
        } else if injected.is_some() {
            Some("a session run makes its own driver")
        } else {
            None
        };
        if let Some(what) = refusal {
            let _ = catch(|| drop(injected));
            return Outcome {
                carried: session,
                ..refused(what)
            };
        }
    }
    // 渡されたdriverは時刻を自分で答え、それを持つのはworker 0だけなので、ほかのworkerは時刻を読めない
    if injected.is_some() && !(n == 1 && merged) {
        let _ = catch(|| drop(injected));
        return refused("an injected driver runs one worker");
    }
    // 共有のrcの境目の幅は、1つの数を同時に動かすスレッドが`MAX_WORKERS + 1`個までのときにだけ足りる。runのスレッドの
    // うちヒープを持つのはworkerとメインのworkerだけなので、ここでworkerの数を抑える。カーネルの`waiting`が32ビット
    // ずつで数える欄の数も、これで収まる(docs/spec/scheduler.mdの「runの手順」、docs/spec/object-model.mdの「上限」)
    if !(1..=MAX_WORKERS).contains(&n) {
        return refused(WORKER_RANGE);
    }
    let first = usize::from(merged);
    let stacks = match catch(|| {
        (first..n)
            .map(|k| (k as u32, workers.stack(Place::Worker(k as u32))))
            .collect::<Vec<_>>()
    }) {
        Some(stacks) => stacks,
        None => set_up_panicked(),
    };
    // `Park`は、runのどのスレッドもまだないうちに呼ぶスレッドで作り、メインのworkerのループの後にそこで落とす
    let park = match config.seat {
        Seat::Merged => None,
        Seat::Separate => match make_park(config) {
            Some(made) => Some(made),
            None => return refused_park(n),
        },
    };
    control.begin_run();
    let (clock, generations) = match (&injected, session) {
        (Some(_), _) => (RunClock::Injected, Vec::new()),
        (None, Some(Carried { clock, generations })) => (clock, generations),
        (None, None) => (RunClock::start(config.clock), Vec::new()),
    };
    // OSのシグナルを待つタスクへ中継するのは、本物の時計のrunだけである。テストのdriverと渡されたdriverのrunでは、見張り
    // の語は0のままで、OSのシグナルは既定の動きをする (docs/spec/scheduler.mdの「シグナルと監視のスレッド」)
    let relays = clock.kind() == DriverKind::Real;
    let io = (clock, config.sched.seed(), config.job_budget);
    // `Shell::new`と`schedule_signals`はcatchの外で動く。どちらも、どの入力でもpanicしないからである。`Control::new`が
    // もう語を作ったworkerの数だけrunの状態を確保し、使う添字はどれも範囲の中にあり (登録表には区画が1つはある)、タイ
    // マーの通し番号は新しい区画で0から始まる。`rank::registry`が表明するのは、呼ぶスレッドがスケジューラのlockを持た
    // ないことだけで、それらのlockは`eml_sched`の外に見えない
    let (shell, parking, waker) = match park {
        None => (
            Shell::new(
                control,
                n,
                io,
                generations,
                config.seat,
                None,
                &config.doorbell,
            ),
            RefCell::new(None),
            None,
        ),
        Some((park, waker)) => (
            Shell::new(
                control,
                n,
                io,
                generations,
                config.seat,
                waker.clone(),
                &config.doorbell,
            ),
            RefCell::new(Some(park)),
            waker,
        ),
    };
    // 予定は最初の項の前に、どのタイマーよりも先に載せるので、同じ期限ではプログラムのタイマーより先に満ちる
    // (docs/spec/scheduler.mdの「時計」)
    {
        let mut registry = rank::registry(shell.run.shared());
        registry.schedule_signals(
            config
                .signals
                .iter()
                .map(|signal| (signal.at_ms, signal.signal.bit())),
        );
        registry.relay = relays;
    }
    let injected = RefCell::new(injected);
    // SAFETY: この関数の`# Safety`による。ここは呼ぶスレッドである。
    let mut outcome = driver::thread_scope(|threads| unsafe {
        calling_thread(
            workers, &shell, threads, owners, host, &stacks, &parking, &injected,
        )
    });
    // 渡されたdriverがまだここにあるのは、`own_worker`に届かなかった道だけである。`own_worker`はfactoryが核を受け取る
    // かによらずそれを核に移し、`Env`を落とすfactoryは自分のフレームでdriverを落とす
    let _ = catch(|| drop(injected.take()));
    // 次のrunに渡すgenerationは、すべてのスレッドをjoinした後、登録表を落とす直前に読む。登録表のlockを持つものはもう
    // なく、読むのは添字の列だけなので、catchの外で動く
    if continues {
        outcome.carried = Some(Carried {
            clock: shell.run.clock().clone(),
            generations: rank::registry(shell.run.shared()).next_generations(),
        });
    }
    // runの状態はほかのコードの`Drop` (driverのwakerや仕事の値) に届きうるので、catchの下で落とし、そのpanicも
    // `sequence::run`の外に出ない。確定した`Outcome`はcatchの外にある
    let _ = catch(|| drop(shell));
    // `Park`のwakerへのrunの最後の参照はこれで、`Shell`の後にcatchの下で落とすので、落とすときにpanicするwakerも
    // `sequence::run`の外に出ない
    if catch(|| drop(waker)).is_none() && outcome.stop.is_none() {
        outcome.stop = Some(Stopped {
            worker: n as u32,
            cause: Cause::Fault(RunFault::Park("the park panicked when dropped".to_string())),
        });
    }
    outcome
}

/// `config`のfactoryか`DefaultPark`で作ったメインのworkerの`Park`と、そのwaker。factoryかwakerがpanicしたら`None`であ
/// る。factory、waker、wakerがpanicした`Park`を落とすことは、それぞれ自分のcatchの下で動く (docs/spec/scheduler.mdの「メ
/// インのworkerの待ち」)。
fn make_park(config: &RunConfig) -> Option<MadePark> {
    let park = catch(|| match &config.main_park {
        Some(factory) => factory(),
        None => Box::new(DefaultPark),
    })?;
    // wakerがpanicした`Park`は自分のcatchの下で落とすので、落とすときにもpanicしてもプロセスは中止しない
    let Some(waker) = catch(|| park.waker()) else {
        let _ = catch(|| drop(park));
        return None;
    };
    Some((park, waker))
}

/// 作った`Park`と、そのwaker。
type MadePark = (Box<dyn Park>, Option<Arc<dyn IoWaker>>);

/// `Park`を作れなかったrun。factoryか`Park`のwakerがpanicした。何も始めない。
fn refused_park<R>(n: usize) -> Outcome<R> {
    Outcome {
        stop: Some(Stopped {
            worker: n as u32,
            cause: Cause::Fault(RunFault::Park("the park could not be made".to_string())),
        }),
        exit: None,
        counts: Counts::default(),
        retired: Vec::new(),
        carried: None,
    }
}

/// 何も始めずに、`what`で終わるrun。
fn refused<R>(what: &'static str) -> Outcome<R> {
    Outcome {
        stop: Some(Stopped {
            worker: 0,
            cause: Cause::Fault(RunFault::Internal(what)),
        }),
        exit: None,
        counts: Counts::default(),
        retired: Vec::new(),
        carried: None,
    }
}

/// 渡されたdriverの、worker 0の核が受け取るまでの置き場所。届くのは呼ぶスレッドだけである。
type Injected = RefCell<Option<Box<dyn IoDriver>>>;

/// 呼ぶスレッドのrun。合わせた席ではworker 0、分かれた席ではメインのworkerである。門の後ろでほかのすべてのスレッドを始
/// め、自分のworkerのfactoryを動かし、`Outcome`を返す。始められないスレッドがあると、どのfactoryも動く前にrunは終わる。
/// 渡されたdriver `injected`は、合わせた席のworker 0の核が持つ。
///
/// # Safety
/// `run`と同じ。ここは呼ぶスレッドである。
#[allow(clippy::too_many_arguments)]
unsafe fn calling_thread<'scope, 'env, W: Workers>(
    workers: &'env W,
    shell: &'env Shell<'env>,
    threads: &Threads<'scope, 'env>,
    owners: &'env Owners,
    host: &'env HostRef,
    stacks: &[(u32, Option<usize>)],
    parking: &'env Parking,
    injected: &Injected,
) -> Outcome<W::Retired> {
    let joins = Joins {
        handles: RefCell::new(Vec::new()),
        retired: RefCell::new(Vec::new()),
        mask: RefCell::new(None),
        monitor: RefCell::new(None),
    };
    let started = catch(|| {
        // SAFETY: この関数の`# Safety`による。
        unsafe { start_threads(threads, workers, shell, owners, host, stacks, &joins) }
    });
    let Some(true) = started else {
        return unstarted(shell, joins, parking, started.is_none());
    };
    let (k, place) = shell.calling_place();
    // SAFETY: この関数の`# Safety`による。
    let retired = unsafe {
        own_worker(
            workers,
            shell,
            owners,
            host,
            place,
            Some(&joins),
            parking,
            injected,
        )
    };
    let _ = catch(|| {
        if !shell.entered(k) {
            shell.never_ran(k, &joins);
        }
    });
    let _ = catch(|| drop(parking.take()));
    let settled = catch(|| shell.settled());
    outcome(settled, k, Some((place, retired)), joins, &shell.run)
}

/// 呼ぶスレッドのほかの、runのすべてのスレッドを門の後ろで始める。分かれた席ではworker 0、次にworker 1..N-1、そして
/// runが持つなら監視のスレッドで、それぞれに名前とスタックの大きさを付ける。分かれた席のrunのworker 0は、呼ぶスレッドが
/// 2つのシグナルを塞ぐ前に始めるので、それらを塞がない。その後で呼ぶスレッドはrunの残りの間それらを塞ぎ、worker 1..N-1と
/// 監視のスレッドは自分で塞ぐ。始められなかったら、その理由を記録し、「始めない」で門を開いてfalseを返す。始められない
/// 監視のスレッドの理由は、worker 0に記録する。
///
/// # Safety
/// `run`と同じ。
unsafe fn start_threads<'scope, 'env, W: Workers>(
    threads: &Threads<'scope, 'env>,
    workers: &'env W,
    shell: &'env Shell<'env>,
    owners: &'env Owners,
    host: &'env HostRef,
    stacks: &[(u32, Option<usize>)],
    joins: &Joins<'scope, W::Retired>,
) -> bool {
    for &(k, stack) in stacks {
        // SAFETY: `run`の`# Safety`による。スレッドはworker `k`のもので、門が開くまでfactoryを呼ばない。
        let body = move || unsafe { peer(workers, shell, owners, host, k) };
        match threads.spawn(format!("eml-worker-{k}"), stack, k != 0, body) {
            Ok(handle) => {
                joins.handles.borrow_mut().push((k, handle));
                if k == 0 {
                    *joins.mask.borrow_mut() = Some(driver::mask_calling_thread());
                }
            }
            Err(error) => return shell.cannot_start(k, error),
        }
    }
    if let Some(watch) = &shell.monitor {
        let builder = Builder::new()
            .name("eml-monitor".to_string())
            .stack_size(monitor::STACK);
        match driver::spawn_masked(threads.std(), builder, move || watched(shell)) {
            Ok(thread) => {
                *joins.monitor.borrow_mut() = Some(Monitor {
                    watch: watch.clone(),
                    control: shell.control,
                    thread: Some(thread),
                })
            }
            Err(error) => return shell.cannot_start(0, error),
        }
    }
    shell.open_gate(true);
    true
}

/// 監視のスレッドの根元。門で待ち、runが始まれば止められるまで見張る。門の待ちか見張りがpanicしたら、それをworker 0に
/// 記録してすべてのworkerを起こすので、worker 0は次の手順で、`wait_join`で待っていればそのjoinが戻った後で、ループを出て
/// runを終える。監視のスレッドのないrunが眠ることはない (docs/spec/scheduler.mdの「シグナルと監視のスレッド」)。
fn watched(shell: &Shell<'_>) {
    let Some(watch) = &shell.monitor else {
        return;
    };
    let watched = match catch(|| shell.gate()) {
        Some(false) => return,
        Some(true) => catch(|| watch.watch(shell.control, &shell.run)),
        None => None,
    };
    if watched.is_none() {
        let _ = catch(|| {
            // 記録は起こすより前に行う。起こしの区間の後にparkするworker 0は記録を読み、その前にparkしたworker 0は起こさ
            // れる
            shell.run.record(0, PANICKED);
            shell.run.wake_all();
        });
    }
}

/// 始まらなかったrun。門は始めないと言い、始めたスレッドをすべてjoinし、どのfactoryも動かないまま`finish`がrunを終える
/// 。
fn unstarted<R>(
    shell: &Shell<'_>,
    joins: Joins<'_, R>,
    parking: &Parking,
    panicked: bool,
) -> Outcome<R> {
    let _ = catch(|| shell.open_gate(false));
    let joined = catch(|| joins.join(shell));
    let _ = catch(|| drop(parking.take()));
    let _ = catch(|| shell.finish(shell.calling_place().0, panicked || joined.is_none(), None));
    let settled = catch(|| shell.settled());
    outcome(settled, shell.calling_place().0, None, joins, &shell.run)
}

/// 始めたworkerのスレッドの根元。門で待ち、workerのfactoryを動かし、その`Retired`を返す。`Retired`は`Outcome`が受け取る
/// まで`ManuallyDrop`の中にある。
///
/// # Safety
/// `run`と同じ。ここはworker `k`のスレッドである。
unsafe fn peer<W: Workers>(
    workers: &W,
    shell: &Shell<'_>,
    owners: &Owners,
    host: &HostRef,
    k: u32,
) -> Option<ManuallyDrop<W::Retired>> {
    let true = shell.pass_gate(k) else {
        return None;
    };
    let (place, parking, injected) = (Place::Worker(k), RefCell::new(None), RefCell::new(None));
    let retired =
        // SAFETY: この関数の`# Safety`による。
        unsafe { own_worker(workers, shell, owners, host, place, None, &parking, &injected) };
    let _ = catch(|| {
        if !shell.entered(k) {
            shell.left_without_running(k);
        }
    });
    Some(retired)
}

/// worker `k`のfactoryをこのスレッドで動かす。その`Retired`は受け取る式から`ManuallyDrop`の中にあるので、巻き戻しはそ
/// れをリークする。factoryから出る巻き戻しはプロセスを中止する。`joins`は呼ぶスレッドのworkerにだけある。`parking`が
/// `Park`を持つのはメインのworkerだけで、`injected`が渡されたdriverを持つのは合わせた席のworker 0だけである。
///
/// # Safety
/// `run`と同じ。ここは`place`のworkerのスレッドである。
#[allow(clippy::too_many_arguments)]
unsafe fn own_worker<'s, W: Workers>(
    workers: &W,
    shell: &'s Shell<'s>,
    owners: &Owners,
    host: &HostRef,
    place: Place,
    joins: Option<&Joins<'_, W::Retired>>,
    parking: &Parking,
    injected: &Injected,
) -> ManuallyDrop<W::Retired> {
    let k = shell.slot(place);
    // SAFETY: `this`はfactoryが`run`に渡すポインタで (SM-9)、`run`の`# Safety`が成り立つ。
    let run = |this| unsafe { callback(shell, k, this, joins, parking) };
    match catch(|| {
        // SAFETY: `run`の`# Safety`による (SM-9)。ここはworker `k`のスレッドで、`sequence::run`はfactoryを1回呼ぶ。
        ManuallyDrop::new(unsafe {
            workers.on_worker(
                Env::new(
                    place,
                    shell.control,
                    owners,
                    host,
                    WorkerCore::new(
                        k,
                        workers.policy(place),
                        shell.control.clone(),
                        shell.run.clone(),
                        shell.signs.clone(),
                    )
                    .with_driver(injected.take()),
                ),
                run,
            )
        })
    }) {
        Some(retired) => retired,
        None => set_up_panicked(),
    }
}

/// worker `k`の`run`のcallback。各段階は自分のcatchの下にあるので、どれかのpanicは記録され、後の段階もそのまま動く。
/// 段階は、始まりの柵とループ、ループの終わり、最後の取り出し、driverの静止とそれを落とすこと、呼ぶスレッドではほかの
/// スレッドのjoinと`finish`である。静止はほかのworkerを待たない。ループの後はどのworkerもdriverに何も出さないので、
/// driverが持つのは自分のループが出したものだけである (docs/spec/scheduler.mdの「runの終わり」)。
///
/// # Safety
/// `this`は、factoryがworker `k`のスレッドで`run`に渡したポインタで、`run`の`# Safety`が成り立つ。
unsafe fn callback<E: Exec, R>(
    shell: &Shell<'_>,
    k: u32,
    this: *mut E,
    joins: Option<&Joins<'_, R>>,
    parking: &Parking,
) -> Result<(), Halt> {
    let ran = catch(|| match shell.arrive(k) {
        // SAFETY: この関数の`# Safety`による (SM-5)。
        true => unsafe { work(this, parking, &shell.rooted) },
        false => Err(Halt::Panicked),
    });
    let ended = catch(|| {
        // SAFETY: この関数の`# Safety`による。
        unsafe { shell.end_of_loop(k, ran.is_none(), this) }
    });
    let passed = catch(|| {
        // SAFETY: この関数の`# Safety`による。`ready_len`は借用を残さない (SM-5)。
        let ready = k != 0 && unsafe { E::with(this, |core, _| core.ready_len() != 0) };
        shell.run.last_pass(k, ready)
    });
    // 静止がpanicしても、driverは次の段階で落とす。どちらかがpanicしたdriverは、保留を残したものとして数える
    // SAFETY: この関数の`# Safety`による。閉包は核だけに触れ、借用を残さない (SM-5)。
    let quiesced = catch(|| unsafe { E::with(this, |core, _| core.quiesce_driver()) });
    // SAFETY: この関数の`# Safety`による。閉包は核だけに触れ、借用を残さない (SM-5)。
    let retired = catch(|| unsafe { E::with(this, |core, _| core.retire_driver()) });
    let kept = catch(|| {
        if quiesced.is_none() || retired.is_none() {
            shell.run.keep(k);
        }
    });
    // どのworkerも、自分の終わりの手順のpanicをここで記録する。ほかのworkerは呼ぶスレッドのjoinより前に戻るので、呼ぶ
    // スレッドの`finish`がその記録を読む
    let recorded = catch(|| {
        if ended != Some(Some(()))
            || passed.is_none()
            || quiesced.is_none()
            || retired.is_none()
            || kept.is_none()
        {
            shell.run.record(k, PANICKED);
        }
    });
    let joined = catch(|| joins.map(|joins| joins.join(shell)));
    let finished = catch(|| {
        joins.map(|_| {
            let panicked = recorded.is_none() || joined.is_none();
            let mut sweep = || {
                // SAFETY: この関数の`# Safety`による。`with`が貸す`Ctx`は呼ぶスレッドのworkerのもので (SM-5)、C1を守る。
                // ヒープは操作の間にある。片付けは、このworkerのループが`Ok`を返し、止まりが記録されていないrunでだけ動く。
                // どのworkerもどの段階のpanicも記録するので、記録そのものが巻き戻らない限り、`Halt::Panicked`を返した
                // workerはない。それは起こらない。`Run::record`が巻き戻るのはdebugのビルドの順位の表明を通してだけで、
                // callbackは記録する所で順位のあるlockを持たない。
                // C3は`run`の`# Safety`による。C4も守る。どのworkerのdriverも、自分のcallbackの静止の後に落としてあり、
                // 保留を残したdriverのあるrunは`end_checks`が片付けない。runのほかのスレッドはどれもjoinしてある。
                unsafe {
                    E::with(this, |core, ctx| {
                        rank::cells(|| cells::sweep_all(core.shared(), ctx))
                    })
                }
            };
            let sweep: Option<Sweep<'_>> = (ran == Some(Ok(()))).then_some(&mut sweep);
            shell.finish(k, panicked, sweep)
        })
    });
    catch(|| {
        match (
            ran, ended, passed, quiesced, retired, kept, recorded, joined, finished,
        ) {
            (
                Some(ran),
                Some(Some(())),
                Some(()),
                Some(()),
                Some(()),
                Some(()),
                Some(()),
                Some(_),
                Some(None | Some(Some(()))),
            ) => ran,
            _ => Err(Halt::Panicked),
        }
    })
    .unwrap_or(Err(Halt::Panicked))
}

/// 成功したrunの片付け。呼ぶスレッドのworkerの`Ctx`の上で動く (docs/spec/scheduler.mdの「runの終わり」)。
type Sweep<'a> = &'a mut dyn FnMut() -> Result<(), CellFault>;

/// worker `this`のループ。`drive`か、メインのworkerでは`Park`を囲むループで、それは`parking`から`Park`を取る。
/// `Left::Done`で戻るのは根を動かすworker 0のループだけなので、そのときに`rooted`を立てる。
///
/// # Safety
/// `callback`と同じ。
unsafe fn work<E: Exec>(this: *mut E, parking: &Parking, rooted: &AtomicBool) -> Result<(), Halt> {
    // SAFETY: この関数の`# Safety`による (SM-5)。
    let mut state = unsafe { Loop::start(this) };
    let park = parking.take();
    match park {
        // SAFETY: この関数の`# Safety`による (SM-5)。
        Some(park) => unsafe { main_worker::run(this, &mut state, park) },
        // SAFETY: この関数の`# Safety`による (SM-5)。
        None => unsafe { drive(this, &mut state) }.map(|left| {
            if left == Left::Done {
                // 読むのは呼ぶスレッドの`finish`で、worker 0をjoinした後か、worker 0そのものである
                rooted.store(true, Ordering::Relaxed);
            }
        }),
    }
}

impl<'s> Shell<'s> {
    /// 分かれた席では、`waker`はメインのworkerの`Park`のwakerである。`io`は、runの時間の基準、テストのdriverのseed、
    /// 静止の仕事の予算である。`generations`は、登録表が添字ごとに最初に出すgenerationである。
    fn new(
        control: &'s Arc<Control>,
        n: usize,
        (clock, seed, job_budget): (RunClock, Option<u64>, std::time::Duration),
        generations: Vec<u32>,
        seat: Seat,
        waker: Option<Arc<dyn IoWaker>>,
        doorbell: &Option<Arc<Doorbell>>,
    ) -> Shell<'s> {
        let run = match seat {
            Seat::Merged => Run::new(control.clone(), n, clock),
            Seat::Separate => Run::separate(control.clone(), n, clock, waker),
        }
        .with_io(seed, job_budget)
        .with_generations(generations);
        let workers = run.workers() as usize;
        // 監視のスレッドのないrunは、仮想の時計でworkerが1つの、合わせた席のrunだけである。そのworker 0は、外から止めるビッ
        // トが届きうる間に眠ることがない (docs/spec/scheduler.mdの「シグナルと監視のスレッド」)
        let monitor =
            (workers >= 2 || !run.virtual_clock()).then(|| Arc::new(Watch::new(doorbell.clone())));
        Shell {
            control,
            run: Arc::new(run),
            signs: Arc::new(Signs::new(workers)),
            workers,
            entered: (0..workers).map(|_| AtomicBool::new(false)).collect(),
            started: AtomicUsize::new(0),
            rooted: AtomicBool::new(false),
            gate: Ranked::new(None),
            gate_ring: Condvar::new(),
            arrived: Ranked::new(0),
            barrier_ring: Condvar::new(),
            settled: Ranked::new(None),
            monitor,
        }
    }

    fn entered(&self, k: u32) -> bool {
        self.entered[k as usize].load(Ordering::Relaxed)
    }

    /// `place`の欄。
    fn slot(&self, place: Place) -> u32 {
        match place {
            Place::Worker(k) => k,
            Place::Main => self.run.main_worker().unwrap_or(0),
        }
    }

    /// 呼ぶスレッドのworker。合わせた席のrunではworker 0、分かれた席のrunではメインのworkerである。
    fn calling_place(&self) -> (u32, Place) {
        match self.run.main_worker() {
            None => (0, Place::Worker(0)),
            Some(k) => (k, Place::Main),
        }
    }

    fn open_gate(&self, start: bool) {
        let mut gate = self.gate.hold();
        if gate.is_none() {
            *gate = Some(start);
        }
        self.gate_ring.notify_all();
    }

    /// worker `k`のスレッドが門で待ち、始めるかどうかを返す。待ちがpanicしたら、それはfactoryが動かなかったときのrunを
    /// 終わらせる出来事である。
    fn pass_gate(&self, k: u32) -> bool {
        match catch(|| self.wait_gate(k)) {
            Some(start) => start,
            None => {
                let _ = catch(|| self.left_without_running(k));
                false
            }
        }
    }

    fn wait_gate(&self, k: u32) -> bool {
        let start = self.gate();
        if start && k != 0 {
            self.started.fetch_add(1, Ordering::Relaxed);
        }
        start
    }

    /// 門が開くまで待ち、始めるかどうかを返す。
    fn gate(&self) -> bool {
        let mut gate = self.gate.hold();
        loop {
            match *gate {
                Some(start) => return start,
                None => gate.wait(&self.gate_ring),
            }
        }
    }

    /// スレッドを始められなかった。その理由をworker `k`に記録し、「始めない」で門を開く。falseを返す。
    fn cannot_start(&self, k: u32, error: io::Error) -> bool {
        self.run
            .record(k, Cause::Fault(RunFault::Spawn(error.to_string())));
        self.open_gate(false);
        false
    }

    /// worker `k`のcallbackが始まった。runのすべてのworkerが着くか`run`を呼ばずに去るまで始まりの柵で待つので、すべての
    /// `Ctx`ができる前に動く項はない。
    /// 待ちがpanicしたら、それをworkerのpanicとして記録し、偽を返す。workerを数える前に巻き戻ったときは、`pass_gate`が
    /// 門でするのと同じく、workerを去ったものとして数えるので、ほかのworkerが柵で待ち続けることはない。
    fn arrive(&self, k: u32) -> bool {
        self.entered[k as usize].store(true, Ordering::Relaxed);
        let counted = Cell::new(false);
        if catch(|| self.meet(&counted)).is_some() {
            return true;
        }
        if !counted.get() {
            let _ = catch(|| self.depart());
        }
        let _ = catch(|| self.run.record(k, PANICKED));
        false
    }

    /// このworkerを柵で数え、runのすべてのworkerが着くか去るまで待つ。
    fn meet(&self, counted: &Cell<bool>) {
        let mut arrived = self.arrived.hold();
        *arrived += 1;
        counted.set(true);
        self.barrier_ring.notify_all();
        while *arrived < self.workers {
            arrived.wait(&self.barrier_ring);
        }
    }

    /// workerが`run`を呼ばずに去った。ほかのworkerが通れるように、柵で数える。
    fn depart(&self) {
        let mut arrived = self.arrived.hold();
        *arrived += 1;
        self.barrier_ring.notify_all();
    }

    /// runを終わらせる出来事。理由によらず、worker `k`のループが戻った。ループのpanicを記録し、方針に`Leave`を知らせ、
    /// ENDを立て、手のkitを席に戻し、すべての欄を終えてすべてのworkerを起こし、`k`を`running`から抜く。ENDは記録と
    /// 知らせのcatchの後で立てるので、そのどちらがpanicしてもENDは立つ。どれかがpanicしたら`None`を返す。
    ///
    /// # Safety
    /// `this`は`callback`が受け取ったポインタで、`callback`の`# Safety`が成り立つ。
    unsafe fn end_of_loop<E: Exec>(&self, k: u32, panicked: bool, this: *mut E) -> Option<()> {
        let recorded = catch(|| {
            if panicked {
                self.run.record(k, PANICKED);
            }
        });
        let reported = catch(|| {
            // SAFETY: この関数の`# Safety`による。`at`は借用を残さない (SM-5)。
            unsafe { E::with(this, |core, _| core.at(Point::Shell(ShellPoint::Leave))) }
        });
        let noted = catch(|| {
            if reported.is_none() {
                self.run.record(k, PANICKED);
            }
        });
        self.control.end_run();
        // `leave`はworkerの位置を選ぶので、項が持ち上げたままにしたkitを先に席に戻す (docs/spec/scheduler.mdの「runの
        // 終わり」)
        // SAFETY: この関数の`# Safety`による。閉包は借用を残さない (SM-5)。
        let laid = catch(|| unsafe { E::with(this, |core, _| core.hand().lay()) });
        let woke = catch(|| {
            if let Err(fault) = self.run.leave(k) {
                self.run.record(k, Cause::Fault(fault));
            }
        });
        recorded.and(reported).and(noted).and(laid).and(woke)
    }

    /// worker `k`のfactoryが`run`を呼ばずに戻った。それがrunを終わらせる出来事である。どれかがpanicしたら`None`を返す。
    fn left_without_running(&self, k: u32) -> Option<()> {
        let recorded = catch(|| {
            self.run.record(
                k,
                Cause::Fault(RunFault::Internal("a worker left without running")),
            );
        });
        self.control.end_run();
        let woke = catch(|| {
            if let Err(fault) = self.run.leave(k) {
                self.run.record(k, Cause::Fault(fault));
            }
            self.depart();
        });
        recorded.and(woke)
    }

    /// 呼ぶスレッドのfactoryが`run`を呼ばずに戻った。runを終わらせる出来事、join、`finish`は`sequence::run`から動く。
    fn never_ran<R>(&self, k: u32, joins: &Joins<'_, R>) {
        let left = catch(|| self.left_without_running(k));
        let joined = catch(|| joins.join(self));
        self.finish(k, left != Some(Some(())) || joined.is_none(), None);
    }

    /// 呼ぶスレッドで、ほかのすべてのスレッドをjoinした後に、runを確定させる。最初に記録した止まりが勝ち、終了コードは
    /// `Control::exit_code`である。確定はcatchの下で動き、ENDはcatchが何を返してもその後で下ろすので、確定の中のpanicは
    /// ENDを残さない。確定がpanicしたら`None`を返す。
    /// 止まりが記録されておらず、終了コードもないrunは、worker 0の根が終わっていれば成功で、`end_checks`が確かめ、
    /// 確かめが通れば`sweep`で片付ける。根が終わっていなければ、ENDはrunの外から立ったので、worker 0に内部の誤りを
    /// 記録し、確かめも片付けもしない。呼ぶスレッドのcallbackが動かなかったか、そのループが`Ok`を返さなかった所では
    /// `sweep`は`None`で、そのrunは片付けない。
    fn finish(&self, k: u32, panicked: bool, sweep: Option<Sweep<'_>>) -> Option<()> {
        let settled = catch(|| {
            if panicked {
                self.run.record(k, PANICKED);
            }
            if !self.run.has_stop() && self.control.exit_code().is_none() {
                if self.rooted.load(Ordering::Relaxed) {
                    self.end_checks(k, sweep);
                } else {
                    self.run.record(
                        0,
                        Cause::Fault(RunFault::Internal("a run was ended from outside")),
                    );
                }
            }
            // 片付けは残ったchannelを`channels_swept`に数えるので、登録表の数はその後に読む
            let (placed_tasks, pinned_tasks, tasks) = {
                let registry = rank::registry(self.run.shared());
                (registry.placed_tasks, registry.pinned_tasks, registry.stats)
            };
            let (holds_raised, holds_lowered) = self.run.holds_edges();
            let counts = Counts {
                workers: self.started.load(Ordering::Relaxed) as u64,
                claims: self.run.claims(),
                join_waits: self.run.join_waits(),
                reorders: self.run.reorders(),
                placed_tasks,
                pinned_tasks,
                holds_raised,
                holds_lowered,
                tasks,
            };
            let settled = Settled {
                stop: self.run.take_stop(),
                exit: self.control.exit_code(),
                counts,
            };
            *self.settled.hold() = Some(settled);
        });
        self.control.clear_end();
        settled
    }

    /// 成功したrunの、どのビルドでも行う確かめ。保留を残したdriverはなく、どのworkerの最後の取り出しも何も残ったもの
    /// として数えず、どの開いた一覧も空で、どの受け箱も動くはずの知らせを持たない。保留を残したdriverは
    /// `RunFault::Driver`として、ほかの最初に通らなかった確かめは内部の誤りとして、それが名指すworkerに記録する。すべて
    /// 通れば`sweep`が動き、その誤りは呼ぶスレッドのworker `k`に記録する (docs/spec/scheduler.mdの「runの終わり」)。
    fn end_checks(&self, k: u32, sweep: Option<Sweep<'_>>) {
        // 保留を残したdriverはまだヒープに書きうるので、片付けはどのヒープにも触れない
        if let Some(worker) = self.run.first_kept() {
            self.run.record(
                worker,
                Cause::Fault(RunFault::Driver(KEPT_PENDING.to_string())),
            );
            return;
        }
        let left = self
            .run
            .counted_left()
            .map(|worker| (worker, "a task is left at the end"))
            .or_else(|| {
                self.run
                    .open_left()
                    .map(|worker| (worker, "an open job is left at the end"))
            })
            .or_else(|| {
                self.run.inbox_left().map(|(worker, joined)| match joined {
                    true => (worker, "a joined notice is left at the end"),
                    false => (worker, "a task is left at the end"),
                })
            });
        match (left, sweep) {
            (Some((worker, what)), _) => self
                .run
                .record(worker, Cause::Fault(RunFault::Internal(what))),
            (None, Some(sweep)) => {
                if let Err(fault) = sweep() {
                    self.run.record(k, Cause::Fault(fault.into()));
                }
            }
            (None, None) => {}
        }
    }

    /// 確定した終わり。`finish`がそれを書けなかったときは、止まりの記録と`Control`にまだ残っているもの。
    fn settled(&self) -> Settled {
        let stored = self.settled.hold().take();
        stored.unwrap_or_else(|| Settled {
            stop: self.run.take_stop().or(Some(Stopped {
                worker: self.calling_place().0,
                cause: PANICKED,
            })),
            exit: self.control.exit_code(),
            counts: Counts::default(),
        })
    }
}

impl<R> Joins<'_, R> {
    /// 始めたすべてのスレッドをjoinし、それぞれが返した`Retired`を持つ。panicしたスレッドは、根元の中止があるのでありえ
    /// ないが、panicとして記録する。
    fn join(&self, shell: &Shell<'_>) {
        let handles = mem::take(&mut *self.handles.borrow_mut());
        for (k, handle) in handles {
            match handle.join() {
                Ok(Some(retired)) => self.retired.borrow_mut().push((Place::Worker(k), retired)),
                Ok(None) => {}
                Err(payload) => {
                    forget_payload(payload);
                    shell.run.record(k, PANICKED);
                }
            }
        }
        // 監視のスレッドは、すべてのworkerが去った後に止める。最後の集める地点の後に保留になったシグナルは、runが終わること
        // で消費する (docs/spec/scheduler.mdの「シグナルと監視のスレッド」)
        if let Some(mut monitor) = self.monitor.take()
            && let Some(thread) = monitor.thread.take()
        {
            monitor.stop(&thread);
            if let Err(payload) = thread.join() {
                forget_payload(payload);
                shell.run.record(0, PANICKED);
            }
        }
    }
}

/// すべての`Retired`を`ManuallyDrop`から出して`Outcome`に移す。欄の順で、worker 0のものとjoinしたものをworkerの順に、メ
/// インのworkerのものを最後に移す。`own`は呼ぶスレッドのものである。`settled`が`None`のときは、止まりを
/// 呼ぶスレッドのworker `k`のものとする。
fn outcome<R>(
    settled: Option<Settled>,
    k: u32,
    own: Option<(Place, ManuallyDrop<R>)>,
    joins: Joins<'_, R>,
    run: &Run,
) -> Outcome<R> {
    let Settled { stop, exit, counts } = settled.unwrap_or(Settled {
        stop: Some(Stopped {
            worker: k,
            cause: PANICKED,
        }),
        exit: None,
        counts: Counts::default(),
    });
    let (first, last) = match own {
        Some((Place::Main, retired)) => (None, Some((Place::Main, retired))),
        own => (own, None),
    };
    let retired = first
        .into_iter()
        .chain(joins.retired.into_inner())
        .chain(last)
        .map(|(place, retired)| Retiree {
            place,
            retired: ManuallyDrop::into_inner(retired),
            driver_kept: run.kept(match place {
                Place::Worker(k) => k,
                Place::Main => run.main_worker().unwrap_or(0),
            }),
        })
        .collect();
    Outcome {
        stop,
        exit,
        counts,
        retired,
        carried: None,
    }
}

/// `f`を動かし、panicしたら`None`を返す。payloadの落とし方もpanicしうるので、payloadは自分のcatchの下で落とし、その2
/// 度目のpanicのpayloadは忘れる。
fn catch<R>(f: impl FnOnce() -> R) -> Option<R> {
    // 捕まえたpanicの後でシェルが読むのは、順位の付いた値 (止まりの記録、確定した終わり、門と柵) とアトミックな値だけ
    // である。どの値も、panicしても1回の代入が残すとおりに残る
    match panic::catch_unwind(AssertUnwindSafe(f)) {
        Ok(value) => Some(value),
        Err(payload) => {
            forget_payload(payload);
            None
        }
    }
}

fn forget_payload(payload: Box<dyn std::any::Any + Send>) {
    if let Err(again) = panic::catch_unwind(AssertUnwindSafe(|| drop(payload))) {
        mem::forget(again);
    }
}

/// factoryがループの外で巻き戻った。`Workers`の約束により、巻き戻しは`Ctx`をリークしたので、中止の前にほかのスレッド
/// が解放した記憶を読むことはない。
#[cold]
fn set_up_panicked() -> ! {
    let _ = writeln!(
        io::stderr(),
        "eml: a worker's set-up panicked outside its loop; aborting"
    );
    std::process::abort()
}
