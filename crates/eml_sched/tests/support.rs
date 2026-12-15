//! スケジューラのテストが分け合う道具。どのテストもrunを`sequence::run`で動かす (docs/spec/scheduler.mdの「runの手
//! 順」)。

// SAFETY: このmoduleの`unsafe`の呼び出しは、`sequence::run`、項がタスクの行の代わりに呼ぶ`cells`の関数と
// `WorkerCore::here`、`fork::fork_cell`、項が自分の`Ctx`で行う取り戻しである。渡す`Workers`は`Scripts`か、`Scripts`に任
// せるテストの型である。`Start.owners`はそのrunのために作った表か、`Scripts::resuming`に渡す`Ctx`のヒープの表である。
// 項は`Here`を、借りたcoreと`Ctx`の上で`cells`の関数にだけ渡し、`WorkerCore`を通して置く語は、即値か、項がその`Ctx`に割り当てて
// `spawn_with`、`submit`、`park_op_with`、`WorkerCore::set_end`に渡したオブジェクトである。本物のdriverに貸す記憶は
// `cells`が作る`RawBuf`だけである。

use std::any::Any;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use eml_heap::{
    Buffering, Checked, Completion, Control, Ctx, Done, HandleBin, HostRef, IoDriver, IoHandle,
    IoWaker, Limits, Mode, Op, OpKey, Owners, PipePair, RawResource, StdHost, Submit, Word,
};
use eml_io::Clock;
use eml_sched::cells::{self, CellRef, JobSource, Made, Outcome as Finish};
use eml_sched::config::{RunConfig, Seat};
use eml_sched::core::WorkerCore;
use eml_sched::exec::{Env, Exec, Halt, Place, Workers};
use eml_sched::fork;
use eml_sched::job::{End, Item};
use eml_sched::park::{Park, ParkFactory, Pending, Progress};
use eml_sched::policy::{InOrder, Point, Policy, ShellPoint};
use eml_sched::script::Scripts;
use eml_sched::sequence::{self, Outcome, Start};
use eml_steps::Label;

/// 出力を捨てるhost。
pub fn host() -> HostRef {
    HostRef::new(Arc::new(StdHost::new(
        Box::new(io::sink()),
        Box::new(io::sink()),
        PathBuf::new(),
        Buffering::Block,
    )))
}

/// workerが`workers`個のrunの`Control`。
pub fn control(workers: usize) -> Arc<Control> {
    Arc::new(Control::new(Limits {
        workers,
        ..Limits::default()
    }))
}

/// 設定`config`のrunを、新しい所有者の表で動かす。`driver`はworker 0に渡すdriverである。
pub fn run_config<W: Workers>(
    workers: &W,
    config: &RunConfig,
    driver: Option<Box<dyn IoDriver>>,
) -> Outcome<W::Retired> {
    // SAFETY: このファイルの頭の約束による。渡すdriverは、テストが書いたdriver (`Fake`、`Pool`、`Clocked`) か、それに
    // 任せる包みで、どれもR-3の全体を守る。自分がしたことだけを報告し、受け付けた鍵に完了を高々1つ返し、記憶を貸す
    // 操作を受けず、保留の鍵か完了をまだ集めていない鍵の`submit`を断る (docs/spec/lir.mdの「エンジンの約束」)。
    unsafe {
        sequence::run(
            workers,
            Start {
                owners: &Owners::new(),
                host: &host(),
                config,
                driver,
                session: None,
            },
        )
    }
}

/// 合わせた席のrunを、新しい所有者の表で動かす。
pub fn run<W: Workers>(workers: &W, control: &Arc<Control>) -> Outcome<W::Retired> {
    run_with(workers, control, &Owners::new())
}

/// 合わせた席のrunを、所有者の表`owners`で動かす。
pub fn run_with<W: Workers>(
    workers: &W,
    control: &Arc<Control>,
    owners: &Owners,
) -> Outcome<W::Retired> {
    let config = RunConfig::new(Clock::virtual_time()).with_control(control.clone());
    // SAFETY: このファイルの頭の約束による。
    unsafe {
        sequence::run(
            workers,
            Start {
                owners,
                host: &host(),
                config: &config,
                driver: None,
                session: None,
            },
        )
    }
}

/// 新しい所有者の表で、分かれた席のrunを動かす。worker 0..N-1は`Scripts`の最初のN個の閉包で項を動かし、メインのworkerは
/// 最後の閉包で動かす。`park`はメインのworkerの`Park`を作り、`None`なら`DefaultPark`である。
pub fn separate<W: Workers>(
    workers: &W,
    control: &Arc<Control>,
    park: Option<ParkFactory>,
) -> Outcome<W::Retired> {
    let config = RunConfig::new(Clock::virtual_time())
        .with_control(control.clone())
        .with_seat(Seat::Separate);
    let config = match park {
        Some(park) => config.with_main_park(park),
        None => config,
    };
    // SAFETY: このファイルの頭の約束による。
    unsafe {
        sequence::run(
            workers,
            Start {
                owners: &Owners::new(),
                host: &host(),
                config: &config,
                driver: None,
                session: None,
            },
        )
    }
}

/// `TestPark`の待ち。
type Wait = dyn Fn(&mut dyn Pending) -> io::Result<()> + Send + Sync;

/// `wait`が閉包を呼ぶ`Park`。そのwakerは`waker`である。
pub struct TestPark {
    wait: Arc<Wait>,
    waker: Option<Arc<dyn IoWaker>>,
}

impl Park for TestPark {
    fn wait(&mut self, _: Option<Duration>, pending: &mut dyn Pending) -> io::Result<()> {
        (self.wait)(pending)
    }

    fn waker(&self) -> Option<Arc<dyn IoWaker>> {
        self.waker.clone()
    }
}

/// どの待ちでも`wait`を呼ぶ`Park`を作る。
pub fn park(
    wait: impl Fn(&mut dyn Pending) -> io::Result<()> + Send + Sync + 'static,
) -> ParkFactory {
    park_with(wait, None)
}

/// `park`と同じだが、`Park`のwakerは`waker`である。
pub fn park_with(
    wait: impl Fn(&mut dyn Pending) -> io::Result<()> + Send + Sync + 'static,
    waker: Option<Arc<dyn IoWaker>>,
) -> ParkFactory {
    let wait: Arc<Wait> = Arc::new(wait);
    Arc::new(move || {
        Box::new(TestPark {
            wait: wait.clone(),
            waker: waker.clone(),
        }) as Box<dyn Park>
    })
}

/// メインのworkerに動かせるものを動かさせ、その後で既定の待ちで待つ`Park::wait`。
pub fn run_then_wait(pending: &mut dyn Pending) -> io::Result<()> {
    match pending.run() {
        Progress::Wait(_) => pending.default_wait(),
        Progress::Stopping | Progress::Busy => Ok(()),
    }
}

/// worker 0が閉包`enter`で項を動かす、workerが1つの`Scripts`。
pub fn one<'a>(
    enter: impl Fn(&mut WorkerCore<InOrder>, &mut Ctx<Checked>, Item) -> Result<(), Halt>
    + Send
    + Sync
    + 'a,
) -> Scripts<'a, Checked, InOrder> {
    Scripts::new(|_| InOrder, vec![Box::new(enter)])
}

/// 項を動かす閉包。
pub type Enter<'a, P> =
    dyn Fn(&mut WorkerCore<P>, &mut Ctx<Checked>, Item) -> Result<(), Halt> + Send + Sync + 'a;

/// どのworkerも方針`policy`の写しの下で、閉包`enter`で項を動かす、workerが`n`個の`Scripts`。
pub fn many<'a, P: Policy + Clone + Sync + 'a>(
    n: usize,
    policy: P,
    enter: &'a Enter<'a, P>,
) -> Scripts<'a, Checked, P> {
    let scripts = (0..n)
        .map(|_| {
            Box::new(
                move |core: &mut WorkerCore<P>, ctx: &mut Ctx<Checked>, item: Item| {
                    enter(core, ctx, item)
                },
            ) as Box<Enter<'a, P>>
        })
        .collect();
    Scripts::new(move |_| policy.clone(), scripts)
}

/// 開くまで待たせる門。テストのスレッドの間の順を決める。
#[derive(Default)]
pub struct Latch {
    open: Mutex<bool>,
    ring: Condvar,
}

impl Latch {
    pub fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.ring.notify_all();
    }

    pub fn wait(&self) {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.ring.wait(open).unwrap();
        }
    }

    /// 開くまで高々`bound`待ち、開いたかを返す。起こしが来なければ止まり続ける待ちを、落ちるテストにするためにある。
    pub fn wait_for(&self, bound: Duration) -> bool {
        let open = self.open.lock().unwrap();
        let (open, _) = self
            .ring
            .wait_timeout_while(open, bound, |open| !*open)
            .unwrap();
        *open
    }
}

/// 落とすときに`latches`を開くguard。項かフックのどの出口でも、それを待つほかのworkerを放すためにある。`on_panic`の
/// guardは、巻き戻しのときだけ開く。
pub struct Opens<'a> {
    latches: Vec<&'a Latch>,
    on_panic: bool,
}

impl<'a> Opens<'a> {
    pub fn always(latches: Vec<&'a Latch>) -> Opens<'a> {
        Opens {
            latches,
            on_panic: false,
        }
    }

    pub fn on_panic(latches: Vec<&'a Latch>) -> Opens<'a> {
        Opens {
            latches,
            on_panic: true,
        }
    }
}

impl Drop for Opens<'_> {
    fn drop(&mut self) {
        if !self.on_panic || std::thread::panicking() {
            for latch in &self.latches {
                latch.open();
            }
        }
    }
}

/// 地点をworkerごとに記録してから`then`を呼ぶ方針。テストは`then`の中で止まり、地点の順を決める。
#[derive(Clone)]
pub struct Hook<'a> {
    seen: Arc<Mutex<Vec<(u32, Point)>>>,
    then: Arc<dyn Fn(u32, Point) + Send + Sync + 'a>,
}

impl<'a> Hook<'a> {
    pub fn new(then: impl Fn(u32, Point) + Send + Sync + 'a) -> Hook<'a> {
        Hook {
            seen: Arc::new(Mutex::new(Vec::new())),
            then: Arc::new(then),
        }
    }

    /// `new`と同じだが、`leaves`の各worker `k`は、自分の`ShellPoint::Leave`でまず自分のlatchを開く。ループはworkerの
    /// どの出口 (記録した止まり、`Halt`、panic、END) でも`Leave`を知らせるので、worker `k`が開くlatchは、`k`がテストの
    /// 意味する地点より前に止まっても開き、それを待つworkerは取り残されない。
    pub fn opening(
        leaves: Vec<(u32, Vec<&'a Latch>)>,
        then: impl Fn(u32, Point) + Send + Sync + 'a,
    ) -> Hook<'a> {
        Hook::new(move |k, point| {
            if point == Point::Shell(ShellPoint::Leave) {
                for (_, latches) in leaves.iter().filter(|(opener, _)| *opener == k) {
                    latches.iter().for_each(|latch| latch.open());
                }
            }
            then(k, point)
        })
    }

    /// 何もしない、記録するだけの方針。
    pub fn record() -> Hook<'a> {
        Hook::new(|_, _| {})
    }

    /// worker `k`が知らせたカーネルの手順と効果。知らせた順である。
    pub fn labels(&self, k: u32) -> Vec<Label> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .filter_map(|&(worker, point)| match point {
                Point::Kernel(label) if worker == k => Some(label),
                _ => None,
            })
            .collect()
    }
}

impl Hook<'_> {
    /// worker `k`が知らせたすべての地点。知らせた順である。
    pub fn points(&self, k: u32) -> Vec<Point> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .filter_map(|&(worker, point)| (worker == k).then_some(point))
            .collect()
    }

    /// worker `k`が知らせたシェルの地点。知らせた順である。
    pub fn shell(&self, k: u32) -> Vec<ShellPoint> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .filter_map(|&(worker, point)| match point {
                Point::Shell(shell) if worker == k => Some(shell),
                _ => None,
            })
            .collect()
    }
}

impl Policy for Hook<'_> {
    fn at(&self, worker: u32, point: Point) {
        self.seen.lock().unwrap().push((worker, point));
        (self.then)(worker, point);
    }
}

/// 根のスコープを開き、runの根にする。`main`の項が呼ぶ。
pub fn open_root<P: Policy>(core: &mut WorkerCore<P>) -> CellRef {
    let scope = core.shared().lock().open_root().unwrap();
    core.set_root(scope);
    scope
}

/// `scope`にこのworkerが持つタスクを置き、その始まりを準備のできた列に積む。閉包は即値である。
pub fn spawn<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    scope: CellRef,
) -> CellRef {
    spawn_with(core, ctx, scope, Word::UNIT)
}

/// `spawn`と同じだが、タスクの閉包は`closure`である。`closure`の参照は始まりの項に移る。
pub fn spawn_with<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    scope: CellRef,
    closure: Word,
) -> CellRef {
    ctx.reclaim_if_due();
    let spawner = ctx.heap().worker();
    let (cell, start) = {
        // SAFETY: このファイルの頭の約束による。
        let here = unsafe { core.here() };
        // SAFETY: このファイルの頭の約束による。
        unsafe {
            core.shared()
                .lock()
                .start(ctx, &here, scope, spawner, core.index(), closure, false)
        }
        .unwrap()
        .expect("the scope is open")
    };
    core.schedule(start.expect("the task is this worker's"));
    cell
}

/// `scope`に、worker `owner`が持つタスクを置く。持ち主がこのworkerなら始まりを準備のできた列に積み、ほかのworkerなら
/// `cells`がその受け箱に`Place`を送る。閉包は即値である。
pub fn spawn_on<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    scope: CellRef,
    owner: u32,
) -> CellRef {
    spawn_on_with(core, ctx, scope, owner, Word::UNIT)
}

/// `spawn_on`と同じだが、タスクの閉包は`closure`である。`closure`の参照は始まりの項に移り、`cells`はそれをタスクの
/// 論理的なIDへ共有にする。
pub fn spawn_on_with<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    scope: CellRef,
    owner: u32,
    closure: Word,
) -> CellRef {
    ctx.reclaim_if_due();
    let spawner = ctx.heap().worker();
    let (cell, start) = {
        // SAFETY: このファイルの頭の約束による。
        let here = unsafe { core.here() };
        // SAFETY: このファイルの頭の約束による。
        unsafe {
            core.shared()
                .lock()
                .start(ctx, &here, scope, spawner, owner, closure, false)
        }
        .unwrap()
        .expect("the scope is open")
    };
    if let Some(start) = start {
        core.schedule(start);
    }
    cell
}

/// 始める項のタスクを動かし始めた印を付ける。
pub fn started<P: Policy>(core: &mut WorkerCore<P>, cell: CellRef) {
    core.shared().lock().started(cell).unwrap();
}

/// `WorkerCore::next_owner`が選ぶworkerを持ち主とするタスクを`scope`で始める。`pinned`ならタスクはメインのworkerに固定する。
/// 持ち主がこのworkerなら、始める項は準備のできた列に入る。閉包は即値である。
pub fn spawn_placed<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    scope: CellRef,
    pinned: bool,
) -> CellRef {
    ctx.reclaim_if_due();
    let spawner = ctx.heap().worker();
    let owner = core.next_owner(pinned);
    let (cell, start) = {
        // SAFETY: このファイルの頭の約束による。
        let here = unsafe { core.here() };
        // SAFETY: このファイルの頭の約束による。
        unsafe {
            core.shared()
                .lock()
                .start(ctx, &here, scope, spawner, owner, Word::UNIT, pinned)
        }
        .unwrap()
        .expect("the scope is open")
    };
    if let Some(start) = start {
        core.schedule(start);
    }
    cell
}

/// タスク`task`が、継続`k`でゲート`gate`を待つ。旗が立っていれば、タスクを再開する項は準備のできた列に入る。
pub fn wait_gate<P: Policy>(core: &mut WorkerCore<P>, task: CellRef, gate: i64, k: Word) {
    let run = core.shared().lock().park(gate, task, k).unwrap();
    if let Some(run) = run {
        core.schedule(run);
    }
}

/// タスク`cell`を`()`で終え、それが起こすタスクを準備のできた列に積む。
pub fn finish<M: Mode, P: Policy>(core: &mut WorkerCore<P>, ctx: &mut Ctx<M>, cell: CellRef) {
    let mut out = Vec::new();
    {
        // SAFETY: このファイルの頭の約束による。
        let here = unsafe { core.here() };
        // SAFETY: このファイルの頭の約束による。
        unsafe {
            cells::finish(
                core.shared(),
                &here,
                ctx,
                cell,
                Finish::Value(Word::UNIT),
                &mut out,
            )
        }
        .unwrap();
    }
    for run in out {
        core.schedule(run);
    }
}

/// タスク`task`が、閉包`g`の`compute`の仕事を出す。仕事のセルを返す。
pub fn submit<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    task: CellRef,
    g: Word,
) -> CellRef {
    // SAFETY: このファイルの頭の約束による。
    unsafe { fork::fork_cell(core, ctx, g, 0, task) }.unwrap()
}

/// タスク`task`が、終わった仕事`job`の終わりを取り、`compute`の終わりを取る行と同じく、今のIDに戻して仕事のIDを退かせ
/// る。値の終わりの語を返す。
pub fn take_end<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    task: CellRef,
    job: CellRef,
) -> Word {
    match take_whole_end(core, ctx, task, job) {
        End::Value(word) => word,
        End::Panic { .. } => panic!("the job ends with a panic"),
    }
}

/// `take_end`と同じ取り方で、値かpanicかの終わりをそのまま返す。
pub fn take_whole_end<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    task: CellRef,
    job: CellRef,
) -> End {
    let (id, end) = core.shared().lock().take_job(job.encode(), task).unwrap();
    // SAFETY: このファイルの頭の約束による。終わりの語は仕事のIDのオブジェクトで、この行がその参照を受けた。
    let heap = unsafe { ctx.heap_mut() };
    unsafe { heap.transfer_back(end.word(), id) }.unwrap();
    heap.retire_worker(id).unwrap();
    end
}

/// タスク`task`が、継続`k`で仕事`job`の終わりを待つ。仕事がもう終わっていれば、タスクを再開する項は準備のできた列に入
/// る。
pub fn wait_job<P: Policy>(core: &mut WorkerCore<P>, task: CellRef, job: CellRef, k: Word) {
    let run = core.shared().lock().park(job.encode(), task, k).unwrap();
    if let Some(run) = run {
        core.schedule(run);
    }
}

/// 走るときに`ran`を立て、答え`answer`を返すプールの仕事。
pub fn job(answer: u64, ran: &Arc<AtomicBool>) -> Op {
    let ran = ran.clone();
    Op::Job(Box::new(move || {
        ran.store(true, Ordering::SeqCst);
        Box::new(answer) as Box<dyn Any + Send>
    }))
}

/// タスク`task`が、プールの仕事`job`を、このworkerのタスクとして受け付けさせる。hostがこのworkerなら自分のdriverに
/// 出し、ほかのworkerならそのhostに`Submit`を送る。tokenを返す。
pub fn submit_job<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    task: CellRef,
    job: Op,
) -> i64 {
    let worker = ctx.heap().worker();
    // SAFETY: このファイルの頭の約束による。
    let here = unsafe { core.here() };
    // SAFETY: 借用は`cells`の関数にだけ渡す。
    let mut driver = unsafe { core.own_driver() }.unwrap();
    // SAFETY: このファイルの頭の約束による。仕事はヒープの記憶に触れない。
    unsafe {
        cells::submit_job(
            core.shared(),
            &here,
            ctx,
            driver.as_deref_mut(),
            worker,
            task,
            JobSource::Std(0),
            job,
        )
    }
    .unwrap()
}

/// タスク`task`が、即値の継続でtoken `token`の操作を待つ。操作がもう終わっていれば、再開する項は準備のできた列に入る。
pub fn park_op<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    task: CellRef,
    token: i64,
) {
    park_op_with(core, ctx, task, token, Word::imm(1));
}

/// `park_op`と同じだが、継続は`k`である。`k`の参照は待ちに移る。
pub fn park_op_with<M: Mode, P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<M>,
    task: CellRef,
    token: i64,
    k: Word,
) {
    let run = {
        // SAFETY: このファイルの頭の約束による。
        let here = unsafe { core.here() };
        // SAFETY: 借用は`cells`の関数にだけ渡す。
        let mut driver = unsafe { core.own_driver() }.unwrap();
        // SAFETY: このファイルの頭の約束による。
        unsafe {
            cells::park_io(
                core.shared(),
                &here,
                ctx,
                driver.as_deref_mut(),
                token,
                task,
                k,
            )
        }
        .unwrap()
    };
    if let Some(run) = run {
        core.schedule(run);
    }
}

/// 終わったプールの仕事`token`の答えを取り出す。
pub fn take_answer<M: Mode, P: Policy>(core: &WorkerCore<P>, ctx: &mut Ctx<M>, token: i64) -> u64 {
    let worker = ctx.heap().worker();
    // SAFETY: このファイルの頭の約束による。
    let taken = unsafe { cells::take_job(core.shared(), ctx, token, worker) }.unwrap();
    taken.answer::<u64>().unwrap().unwrap()
}

/// `Fake`のふるまい。
#[derive(Clone, Copy, Default)]
pub struct Behaviour {
    /// 期限のある`wait`も期限のない`wait`も、受け付けた仕事を走らせて終える。
    pub runs_jobs: bool,
    /// `quiesce`は保留の仕事を捨てずに残す。
    pub keeps: bool,
    /// 今以前の期限でない`wait`は`Err`を返す。
    pub fails_wait: bool,
    /// 今以前の期限でない`wait`はpanicする。
    pub polls_only: bool,
    /// `quiesce`はpanicする。
    pub quiesce_panics: bool,
    /// 落とすときにpanicする。
    pub drop_panics: bool,
}

/// `Fake`がしたこと。テストが読む。
#[derive(Default)]
pub struct FakeSeen {
    /// `quiesce`が受け取った、仕事を待つ予算。
    pub budget: Mutex<Option<Duration>>,
    pub dropped: AtomicBool,
    pub submits: AtomicU32,
}

/// テストが書いた、runに渡すdriver。仕事だけを受け付け、時刻はいつも0である。記憶を貸す操作は受けない。
pub struct Fake {
    how: Behaviour,
    seen: Arc<FakeSeen>,
    jobs: Vec<(OpKey, Op)>,
    done: Vec<Completion>,
    bin: Arc<HandleBin>,
}

impl Fake {
    pub fn make(how: Behaviour) -> (Box<dyn IoDriver>, Arc<FakeSeen>) {
        let seen = Arc::new(FakeSeen::default());
        let fake = Fake {
            how,
            seen: seen.clone(),
            jobs: Vec::new(),
            done: Vec::new(),
            bin: Arc::default(),
        };
        (Box::new(fake), seen)
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.seen.dropped.store(true, Ordering::SeqCst);
        if self.how.drop_panics {
            panic!("the fake driver panics in its drop");
        }
    }
}

/// 何もしないwaker。
struct Silent;

impl IoWaker for Silent {
    fn wake(&self) {}
}

impl IoDriver for Fake {
    fn now(&self) -> Duration {
        Duration::ZERO
    }

    fn wait(&mut self, deadline_ms: Option<u64>) -> io::Result<bool> {
        let poll = deadline_ms == Some(0);
        if !poll && self.how.polls_only {
            panic!("the fake driver is asked to wait");
        }
        if !poll && self.how.fails_wait {
            return Err(io::Error::other("the fake driver failed"));
        }
        if self.how.runs_jobs {
            for (key, op) in self.jobs.drain(..) {
                let Op::Job(job) = op else {
                    unreachable!("the fake driver takes only jobs")
                };
                self.done.push(Completion {
                    key,
                    result: Ok(Done::Job(job())),
                    cancelled: false,
                });
            }
        }
        Ok(!self.done.is_empty() || deadline_ms.is_some())
    }

    fn submit(&mut self, key: OpKey, op: Op) -> Submit {
        assert!(matches!(op, Op::Job(_)), "the fake driver takes only jobs");
        // `eml_io`のdriverと同じく、保留の鍵か完了をまだ集めていない鍵をどのビルドでも断るので、テストのdriverもR-3を守る
        assert!(
            self.jobs.iter().all(|(k, _)| *k != key) && self.done.iter().all(|c| c.key != key),
            "a pending key is submitted again"
        );
        self.seen.submits.fetch_add(1, Ordering::SeqCst);
        self.jobs.push((key, op));
        Submit::Pending
    }

    fn cancel(&mut self, _key: OpKey) {}

    fn completions(&mut self, out: &mut Vec<Completion>) {
        out.append(&mut self.done);
    }

    fn pending(&self) -> usize {
        self.jobs.len() + self.done.len()
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        Arc::new(Silent)
    }

    fn bin(&self) -> Arc<HandleBin> {
        self.bin.clone()
    }

    fn close(&mut self, _handle: IoHandle) {}

    fn adopt(&mut self, _res: RawResource) -> io::Result<IoHandle> {
        Err(io::Error::other("the fake driver adopts nothing"))
    }

    fn pipe(&mut self, _parent_reads: bool) -> io::Result<PipePair> {
        Err(io::Error::other("the fake driver makes no pipes"))
    }

    fn quiesce(&mut self, jobs: Duration) {
        *self.seen.budget.lock().unwrap() = Some(jobs);
        if self.how.quiesce_panics {
            panic!("the fake driver panics in quiesce");
        }
        if !self.how.keeps {
            self.jobs.clear();
            self.done.clear();
        }
    }
}

/// `W`に任せるfactory。callbackが戻った後、factoryが`Retired`を作る前に、その場所で`after`を呼ぶ。
pub struct After<'a, W> {
    pub inner: W,
    pub after: &'a (dyn Fn(Place) + Sync),
}

impl<W: Workers> Workers for After<'_, W> {
    type Exec = W::Exec;
    type Retired = W::Retired;

    fn policy(&self, place: Place) -> <W::Exec as Exec>::P {
        self.inner.policy(place)
    }

    unsafe fn on_worker(
        &self,
        env: Env<'_, <W::Exec as Exec>::P>,
        run: impl FnOnce(*mut W::Exec) -> Result<(), Halt>,
    ) -> W::Retired {
        let place = env.place();
        // SAFETY: このファイルの頭の約束による。
        unsafe {
            self.inner.on_worker(env, |this| {
                let returned = run(this);
                (self.after)(place);
                returned
            })
        }
    }
}

/// 待っていた操作の項を`ResumeIo`として再開する。
pub fn resume_io<P: Policy>(core: &mut WorkerCore<P>, entry_cell: CellRef, wake: i64) {
    core.shared()
        .lock()
        .resumed(entry_cell, wake, true)
        .unwrap();
}

/// このworkerのタスクとして`host`のポート0で待ち受ける操作を受け付けさせ、tokenを返す。
pub fn listen<P: Policy>(core: &mut WorkerCore<P>, ctx: &mut Ctx<Checked>, host: &str) -> i64 {
    let worker = ctx.heap().worker();
    // SAFETY: このmoduleの頭の約束による。
    let addr = unsafe { ctx.heap_mut() }.alloc_string(host);
    // SAFETY: このmoduleの頭の約束による。
    let here = unsafe { core.here() };
    // SAFETY: 借用は`cells`の関数にだけ渡す。
    let mut driver = unsafe { core.own_driver() }.unwrap();
    // SAFETY: このmoduleの頭の約束による。
    unsafe {
        cells::submit_listen(
            core.shared(),
            &here,
            ctx,
            driver.as_deref_mut(),
            worker,
            addr,
            0,
        )
    }
    .unwrap()
    .unwrap()
}

/// 操作`listened`が作ったlistenerを取り、そのポートと、それで受ける操作のtokenを返す。
pub fn accept<P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<Checked>,
    listened: i64,
) -> (u16, i64) {
    let worker = ctx.heap().worker();
    // SAFETY: このmoduleの頭の約束による。
    let l =
        unsafe { cells::take_made(core.shared(), ctx, listened, worker, Made::Listener) }.unwrap();
    // SAFETY: このmoduleの頭の約束による。
    let port = unsafe { cells::local_port(ctx, l) }.unwrap() as u16;
    // SAFETY: このmoduleの頭の約束による。
    let here = unsafe { core.here() };
    // SAFETY: 借用は`cells`の関数にだけ渡す。
    let mut driver = unsafe { core.own_driver() }.unwrap();
    // SAFETY: このmoduleの頭の約束による。
    let t = unsafe {
        cells::submit_accept(core.shared(), &here, ctx, driver.as_deref_mut(), worker, l)
    }
    .unwrap();
    (port, t)
}

/// 操作`accepted`が作ったストリームを取り、それから16バイトまで読む操作のtokenを返す。
pub fn read<P: Policy>(core: &mut WorkerCore<P>, ctx: &mut Ctx<Checked>, accepted: i64) -> i64 {
    let worker = ctx.heap().worker();
    // SAFETY: このmoduleの頭の約束による。
    let s =
        unsafe { cells::take_made(core.shared(), ctx, accepted, worker, Made::Stream) }.unwrap();
    // SAFETY: このmoduleの頭の約束による。
    let buf = unsafe { ctx.heap_mut() }.alloc_bytes_room(16);
    // SAFETY: このmoduleの頭の約束による。
    let here = unsafe { core.here() };
    // SAFETY: 借用は`cells`の関数にだけ渡す。
    let mut driver = unsafe { core.own_driver() }.unwrap();
    // SAFETY: このmoduleの頭の約束による。
    unsafe {
        cells::submit_read(
            core.shared(),
            &here,
            ctx,
            driver.as_deref_mut(),
            worker,
            buf,
            s,
        )
    }
    .unwrap()
}

/// 操作`read`が読んだバイトを取って返す。
pub fn take_read<P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<Checked>,
    read: i64,
) -> Vec<u8> {
    let worker = ctx.heap().worker();
    // SAFETY: このmoduleの頭の約束による。
    let bytes = unsafe { cells::take_bytes(core.shared(), ctx, read, worker) }.unwrap();
    // SAFETY: このmoduleの頭の約束による。
    let heap = unsafe { ctx.heap_mut() };
    // SAFETY: このmoduleの頭の約束による。
    let got = unsafe { &*heap.bytes(bytes).unwrap() }.to_vec();
    // SAFETY: このmoduleの頭の約束による。
    unsafe { heap.decref(bytes) }.unwrap();
    got
}
