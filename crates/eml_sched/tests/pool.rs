//! プールの仕事。行は閉包をworkerのhostに`Op::Job`として受け付けさせ、タスクのworkerで答えを取り出す
//! (docs/spec/scheduler.mdの「プールの仕事」)。

// SAFETY: このファイルの`unsafe`の呼び出しは、`pool::submit`と`pool::take`、`support`を通した項の`cells`の呼び出しと
// `WorkerCore::here`である。項は`Here`を、借りた核と`Ctx`の上の`cells`の関数にだけ渡し、`pool`はその核と`Ctx`と自分の
// タスクでだけ呼ぶ。仕事は入力を自分で持ってヒープに触れず、その値はどのスレッドで落としても正しい。

use std::io;
use std::panic;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};
use std::time::Duration;

use eml_heap::{
    Checked, Completion, Ctx, HandleBin, IoDriver, IoHandle, IoWaker, Op, OpKey, PipePair,
    RawResource, Submit,
};
use eml_sched::cells::{self, CANCELLED, CellRef, JobSource, WOKE};
use eml_sched::config::RunConfig;
use eml_sched::core::WorkerCore;
use eml_sched::driver::Clock;
use eml_sched::error::RunFault;
use eml_sched::exec::Halt;
use eml_sched::job::{EntryKind, Item, Root};
use eml_sched::policy::{InOrder, Point, Policy};
use eml_sched::pool::{self, Answer};
use eml_sched::run::{Cause, Stopped};

use eml_steps::Label;
use eml_steps::verdict::Effect as Verdict;

use crate::support::{
    Behaviour, Fake, Hook, Latch, Opens, control, finish, many, one, open_root, park_op,
    run_config, spawn, spawn_on, started,
};

/// テストの行の出どころ。
const SOURCE: JobSource = JobSource::Std(0);

/// 仮想の時計の、workerが`n`個の合わせた席のrun。
fn virtual_run(n: usize) -> RunConfig {
    RunConfig::default()
        .with_control(control(n))
        .with_clock(Clock::Virtual)
}

fn halted(worker: u32) -> Option<Stopped> {
    Some(Stopped {
        worker,
        cause: Cause::Halt,
    })
}

/// 自分を落としたスレッドを書く値。
struct Dropped(Arc<Mutex<Option<ThreadId>>>);

impl Drop for Dropped {
    fn drop(&mut self) {
        *self.0.lock().unwrap() = Some(thread::current().id());
    }
}

/// 落とすときに門を開く値。持つ閉包が走らずに落ちても開く。
struct OpensOwned(Arc<Latch>);

impl Drop for OpensOwned {
    fn drop(&mut self) {
        self.0.open();
    }
}

/// 落とすときに、旗を立ててからpanicする値。失敗したテストのpanicが巻き戻す間はpanicしない。
struct Bomb(Arc<AtomicBool>);

impl Drop for Bomb {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
        if !thread::panicking() {
            panic!("a value panics when it is dropped");
        }
    }
}

/// タスク`task`が、`job`を`SOURCE`のプールの仕事として受け付けさせる。tokenを返す。
fn submit<P: Policy, T: Send + 'static>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<Checked>,
    task: CellRef,
    job: impl FnOnce() -> T + Send + 'static,
) -> i64 {
    // SAFETY: このファイルの頭の約束による。
    unsafe { pool::submit(core, ctx, task, SOURCE, job) }.unwrap()
}

/// 操作を待っていたタスク`cell`を`wake`で再開し、`Registry::resumed`が届ける起こしを返す。
fn resumed<P: Policy>(core: &mut WorkerCore<P>, cell: CellRef, wake: i64) -> i64 {
    core.shared().lock().resumed(cell, wake, true).unwrap()
}

/// プールの仕事`token`の答えを、出どころ`from`の行として、`wake`で`T`として取り出す。
fn take<P: Policy, T: Send + 'static>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<Checked>,
    token: i64,
    wake: i64,
    from: JobSource,
) -> Result<Answer<T>, RunFault> {
    // SAFETY: このファイルの頭の約束による。
    unsafe { pool::take(core, ctx, token, wake, from) }
}

/// `one_job`のタスクが再開したときにすること。tokenと届いた起こしを受ける。
type Resume<'a> =
    dyn Fn(&mut WorkerCore<InOrder>, &mut Ctx<Checked>, i64, i64) -> Result<(), Halt> + Sync + 'a;

/// 仮想の時計の、workerが1つの合わせた席のrunで、1つのタスクが`job`を受け付けさせて待ち、再開したら`resume`を呼ぶ。
/// `driver`はrunに渡すdriverである。止まりと終了コードを返す。
fn one_job<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
    resume: &Resume<'_>,
    driver: Option<Box<dyn IoDriver>>,
) -> (Option<Stopped>, Option<i64>) {
    let job = Mutex::new(Some(job));
    let token = Mutex::new(0);
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    let job = job.lock().unwrap().take().unwrap();
                    let t = submit(core, ctx, entry.cell, job);
                    *token.lock().unwrap() = t;
                    park_op(core, ctx, entry.cell, t);
                }
                EntryKind::ResumeIo { wake, .. } => {
                    let wake = resumed(core, entry.cell, wake);
                    resume(core, ctx, *token.lock().unwrap(), wake)?;
                    finish(core, ctx, entry.cell);
                }
                EntryKind::Resume { .. } => unreachable!("the task waits only for its job"),
            },
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    });
    let outcome = run_config(&scripts, &virtual_run(1), driver);
    (outcome.stop, outcome.exit)
}

/// 終わった仕事は、返した値でタスクを起こす。仕事は値をテストが持つchannelから取り、driverが待つときにworker 0で走る。
#[test]
fn a_finished_job_wakes_with_its_value() {
    let (send, receive) = mpsc::channel::<u64>();
    send.send(42).unwrap();
    let woke = Mutex::new(None);
    let ended = one_job(
        move || receive.recv().unwrap(),
        &|core, ctx, token, wake| {
            *woke.lock().unwrap() = Some(take::<_, u64>(core, ctx, token, wake, SOURCE).unwrap());
            Ok(())
        },
        None,
    );
    assert_eq!(ended, (None, None));
    assert!(matches!(*woke.lock().unwrap(), Some(Answer::Woke(42))));
}

/// panicする仕事は、panicの文言で失敗し、文を持たないpayloadでは文言だけになる。payloadが落とされるときにpanicしても、
/// runは続く。
#[test]
fn a_panicking_job_fails_with_the_panic_text() {
    let payload_dropped = Arc::new(AtomicBool::new(false));
    let bomb = Bomb(payload_dropped.clone());
    type Job = Box<dyn FnOnce() -> u64 + Send>;
    let jobs: [(Job, &str); 4] = [
        (
            Box::new(|| -> u64 { panic!("boom") }),
            "a job panicked: boom",
        ),
        (
            Box::new(|| -> u64 { panic!("{} {}", "no", "roots") }),
            "a job panicked: no roots",
        ),
        (
            Box::new(|| -> u64 { panic::panic_any(7i32) }),
            "a job panicked",
        ),
        (
            Box::new(move || -> u64 { panic::panic_any(bomb) }),
            "a job panicked",
        ),
    ];
    for (job, message) in jobs {
        let failed = Mutex::new(None);
        let ended = one_job(
            job,
            &|core, ctx, token, wake| {
                match take::<_, u64>(core, ctx, token, wake, SOURCE).unwrap() {
                    Answer::Failed(e) => *failed.lock().unwrap() = Some((e.kind(), e.to_string())),
                    _ => panic!("expected a failure"),
                }
                Ok(())
            },
            None,
        );
        assert_eq!(ended, (None, None), "{message}");
        assert_eq!(
            *failed.lock().unwrap(),
            Some((io::ErrorKind::Other, message.to_string()))
        );
    }
    assert!(payload_dropped.load(Ordering::SeqCst));
}

/// 取り消しは、仕事を待つタスクの待ちを外さない。タスクは仕事が終わった後に`Cancelled`で再開し、取り出しは値を、仕事を
/// 走らせたworkerでなく、タスクのworkerで落とす。
#[test]
fn a_cancelled_take_drops_the_value() {
    let root = Mutex::new(None::<CellRef>);
    let parked = Latch::default();
    let token = Mutex::new(0);
    let dropped_on = Arc::new(Mutex::new(None::<ThreadId>));
    let ran_on = Arc::new(Mutex::new(None::<ThreadId>));
    let owner = Mutex::new(None::<ThreadId>);
    let wakes = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                *root.lock().unwrap() = Some(scope);
                spawn_on(core, ctx, scope, 1);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) if core.index() == 0 => {
                started(core, entry.cell);
                parked.wait();
                let scope = root.lock().unwrap().unwrap();
                // SAFETY: このファイルの頭の約束による。
                let here = unsafe { core.here() };
                core.shared()
                    .lock()
                    .cancel_scope(&here, scope.encode())
                    .unwrap();
                finish(core, ctx, entry.cell);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    // worker 0は項の中でこの門を待つので、この腕のどの出口でも開く
                    let _parked = Opens::always(vec![&parked]);
                    started(core, entry.cell);
                    let (dropped_on, ran_on) = (dropped_on.clone(), ran_on.clone());
                    let t = submit(core, ctx, entry.cell, move || {
                        *ran_on.lock().unwrap() = Some(thread::current().id());
                        Dropped(dropped_on)
                    });
                    *token.lock().unwrap() = t;
                    park_op(core, ctx, entry.cell, t);
                }
                EntryKind::ResumeIo { wake, .. } => {
                    let wake = resumed(core, entry.cell, wake);
                    wakes.lock().unwrap().push(wake);
                    *owner.lock().unwrap() = Some(thread::current().id());
                    assert_eq!(*dropped_on.lock().unwrap(), None);
                    let answer =
                        take::<_, Dropped>(core, ctx, *token.lock().unwrap(), wake, SOURCE);
                    assert!(matches!(answer, Ok(Answer::Cancelled)));
                    assert_eq!(*dropped_on.lock().unwrap(), *owner.lock().unwrap());
                    finish(core, ctx, entry.cell);
                }
                EntryKind::Resume { .. } => unreachable!("a job wait is not unparked"),
            },
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    };
    let outcome = run_config(&many(2, InOrder, &enter), &virtual_run(2), None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*wakes.lock().unwrap(), [CANCELLED]);
    let (ran_on, owner) = (*ran_on.lock().unwrap(), *owner.lock().unwrap());
    assert!(ran_on.is_some() && owner.is_some());
    assert_ne!(ran_on, owner);
}

/// 通りの中で積んだ取り消しは、その通りの`Look`が当てる完了より先に取る。workerは1つで、タスクAは仕事を出してそれを
/// 待ち、同じ通りで後に動くタスクBが根のスコープのタスクを取り消す。仕事は`Look`で終わるが、Aは`Cancelled`で再開し、
/// 取り出しは`Cancelled`を返す (docs/spec/scheduler.mdの「workerのループ」)。
#[test]
fn a_cancel_posted_in_the_pass_is_taken_before_the_completion() {
    let root = Mutex::new(None::<CellRef>);
    let first = Mutex::new(None::<CellRef>);
    let token = Mutex::new(0);
    let wakes = Mutex::new(Vec::new());
    let answer = Mutex::new(None);
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                *root.lock().unwrap() = Some(scope);
                *first.lock().unwrap() = Some(spawn(core, ctx, scope));
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) if Some(entry.cell) == *first.lock().unwrap() => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    let t = submit(core, ctx, entry.cell, || 7u64);
                    *token.lock().unwrap() = t;
                    park_op(core, ctx, entry.cell, t);
                }
                EntryKind::ResumeIo { wake, .. } => {
                    let wake = resumed(core, entry.cell, wake);
                    wakes.lock().unwrap().push(wake);
                    let taken = take::<_, u64>(core, ctx, *token.lock().unwrap(), wake, SOURCE);
                    *answer.lock().unwrap() = Some(matches!(taken, Ok(Answer::Cancelled)));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::Resume { .. } => unreachable!("the task waits only for its job"),
            },
            Item::Entry(entry) => {
                started(core, entry.cell);
                let scope = root.lock().unwrap().unwrap();
                // SAFETY: このファイルの頭の約束による。
                let here = unsafe { core.here() };
                core.shared()
                    .lock()
                    .cancel_members(&here, scope.encode())
                    .unwrap();
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    });
    let outcome = run_config(&scripts, &virtual_run(1), None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*wakes.lock().unwrap(), [CANCELLED]);
    assert_eq!(*answer.lock().unwrap(), Some(true));
}

/// ほかのworkerが仕事の終わる前に送った取り消しは、その仕事の完了より先に取る。workerは2つで、worker 0のタスクAは
/// 仕事を出してそれを待つ。worker 0のタスクCは、worker 1のタスクBが根のスコープのタスクを取り消すまで、項の中で
/// worker 0を止めておく。その後のworker 0の`Look`で仕事は終わるが、Aは`Cancelled`で再開し、取り出しは`Cancelled`を
/// 返す (docs/spec/scheduler.mdの「workerのループ」)。
#[test]
fn a_cancel_from_another_worker_is_taken_before_the_completion() {
    let root = Mutex::new(None::<CellRef>);
    let first = Mutex::new(None::<CellRef>);
    let held = Latch::default();
    let cancelled = Latch::default();
    let token = Mutex::new(0);
    let wakes = Mutex::new(Vec::new());
    let answer = Mutex::new(None);
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                *root.lock().unwrap() = Some(scope);
                *first.lock().unwrap() = Some(spawn(core, ctx, scope));
                spawn(core, ctx, scope);
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) if Some(entry.cell) == *first.lock().unwrap() => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    let t = submit(core, ctx, entry.cell, || 7u64);
                    *token.lock().unwrap() = t;
                    park_op(core, ctx, entry.cell, t);
                }
                EntryKind::ResumeIo { wake, .. } => {
                    let wake = resumed(core, entry.cell, wake);
                    wakes.lock().unwrap().push(wake);
                    let taken = take::<_, u64>(core, ctx, *token.lock().unwrap(), wake, SOURCE);
                    *answer.lock().unwrap() = Some(matches!(taken, Ok(Answer::Cancelled)));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::Resume { .. } => unreachable!("the task waits only for its job"),
            },
            Item::Entry(entry) if core.index() == 0 => {
                // worker 1は項の中でこの門を待つので、この腕のどの出口でも開く
                let _held = Opens::always(vec![&held]);
                started(core, entry.cell);
                held.open();
                cancelled.wait();
                finish(core, ctx, entry.cell);
            }
            Item::Entry(entry) => {
                // worker 0は項の中でこの門を待つので、この腕のどの出口でも開く
                let _cancelled = Opens::always(vec![&cancelled]);
                started(core, entry.cell);
                held.wait();
                let scope = root.lock().unwrap().unwrap();
                // SAFETY: このファイルの頭の約束による。
                let here = unsafe { core.here() };
                core.shared()
                    .lock()
                    .cancel_members(&here, scope.encode())
                    .unwrap();
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    };
    let outcome = run_config(&many(2, InOrder, &enter), &virtual_run(2), None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*wakes.lock().unwrap(), [CANCELLED]);
    assert_eq!(*answer.lock().unwrap(), Some(true));
}

/// worker 0が判定する間に受け箱に届いた取り消しは、判定のdriverの待ちの後の集めが、その待ちが見つけた完了より先に
/// 取る。workerは2つで、時計は本物である。worker 0のタスクAは仕事を出してそれを待つ。worker 1のタスクBが項の中に
/// いる間にworker 0は判定するので、判定はworker 0のdriverで待つ (`WaitUntil`)。その待ちの直前に、Bは根のスコープの
/// タスクを取り消してから仕事を終わらせ、worker 0は仕事が走り終わるまで待つ。待ちの後の集めは知らせと完了を両方
/// 見つけ、Aは`Cancelled`で再開する (docs/spec/scheduler.mdの「I/Oの受け持ち」)。集めで受け箱を取らない誤りでこの
/// テストが落ちるのは、待ちが同じ回で完了を見つけたときだけである。仕事の閉包が戻ってから完了がdriverに届くまでの
/// 間に待ちが戻ると、完了は後の集めに回り、そのときもAは`Cancelled`で再開する。
#[test]
#[cfg_attr(miri, ignore = "the real driver makes OS calls Miri does not support")]
fn a_cancel_that_arrives_while_worker_0_judges_is_taken_before_the_completion() {
    let (judging, go, done) = (
        Latch::default(),
        Arc::new(Latch::default()),
        Arc::new(Latch::default()),
    );
    let held = AtomicBool::new(false);
    let hook = Hook::opening(vec![(0, vec![&judging])], |k, point| {
        if (k, point) == (0, Point::Kernel(Label::Verdict(Verdict::WaitUntil)))
            && !held.swap(true, Ordering::SeqCst)
        {
            judging.open();
            done.wait();
        }
    });
    let root = Mutex::new(None::<CellRef>);
    let first = Mutex::new(None::<CellRef>);
    let token = Mutex::new(0);
    let wakes = Mutex::new(Vec::new());
    let answer = Mutex::new(None);
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                *root.lock().unwrap() = Some(scope);
                *first.lock().unwrap() = Some(spawn(core, ctx, scope));
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) if Some(entry.cell) == *first.lock().unwrap() => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    // worker 0は判定の地点でこの門を待つので、仕事が門を開く値を持つ。走らずに落ちた仕事も開く
                    let (go, done) = (go.clone(), OpensOwned(done.clone()));
                    let t = submit(core, ctx, entry.cell, move || {
                        go.wait();
                        drop(done);
                        7u64
                    });
                    *token.lock().unwrap() = t;
                    park_op(core, ctx, entry.cell, t);
                }
                EntryKind::ResumeIo { wake, .. } => {
                    let wake = resumed(core, entry.cell, wake);
                    wakes.lock().unwrap().push(wake);
                    let taken = take::<_, u64>(core, ctx, *token.lock().unwrap(), wake, SOURCE);
                    *answer.lock().unwrap() = Some(matches!(taken, Ok(Answer::Cancelled)));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::Resume { .. } => unreachable!("the task waits only for its job"),
            },
            Item::Entry(entry) => {
                // 仕事はこの門を待つので、この腕のどの出口でも開く
                let _go = Opens::always(vec![&*go]);
                started(core, entry.cell);
                judging.wait();
                let scope = root.lock().unwrap().unwrap();
                // SAFETY: このファイルの頭の約束による。
                let here = unsafe { core.here() };
                core.shared()
                    .lock()
                    .cancel_members(&here, scope.encode())
                    .unwrap();
                go.open();
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    };
    let config = RunConfig::default()
        .with_control(control(2))
        .with_clock(Clock::Real);
    let outcome = run_config(&many(2, hook, &enter), &config, None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*wakes.lock().unwrap(), [CANCELLED]);
    assert_eq!(*answer.lock().unwrap(), Some(true));
}

/// 知らせは届いた順に処理するので、ほかのhostが取り消しより前に送った完了は取り消しに勝つ。workerは3つで、時計は
/// 仮想である。worker 1のタスクAは、worker 0がhostする仕事を出してそれを待ち、worker 1のタスクCは項の中でworker 1を
/// 止めておく。worker 0のタスクは、仕事が走り、worker 0がその完了をworker 1に渡すまで (`Registry::in_flight`が0に
/// なるまで)、次のタスクを始めて自分は終わることを繰り返す。その後でworker 2のタスクBが根のスコープのタスクを取り
/// 消し、worker 1を放す。worker 1は1回の取り出しで完了と取り消しをこの順に処理するので、Aは`Woke`で再開し、取り
/// 出しは仕事の値を返す (docs/spec/scheduler.mdの「workerのループ」)。
#[test]
fn a_completion_that_arrived_before_a_cancel_still_wins() {
    let (handed, sent) = (Latch::default(), Latch::default());
    // worker 2は項の中でこの門を待つので、worker 0のどの出口でも開く
    let hook = Hook::opening(vec![(0, vec![&handed])], |_, _| {});
    let ran = Arc::new(AtomicBool::new(false));
    let parked = Arc::new(Latch::default());
    let root = Mutex::new(None::<CellRef>);
    // worker 1はRoot(Main)が戻る前にタスクを始めうるので、腕はセルでなく、worker 1が始めた順で選ぶ。`Place`は届いた
    // 順に処理するので、最初がA、次がCである
    let starts = AtomicUsize::new(0);
    let token = Mutex::new(0);
    let wakes = Mutex::new(Vec::new());
    let answer = Mutex::new(None);
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                *root.lock().unwrap() = Some(scope);
                spawn_on(core, ctx, scope, 1);
                spawn_on(core, ctx, scope, 1);
                spawn_on(core, ctx, scope, 2);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) if core.index() == 1 => match entry.kind {
                EntryKind::Start if starts.fetch_add(1, Ordering::SeqCst) == 0 => {
                    // 仕事はAが待ち始めるまで終わらないので、hostは完了を`Completion`で送る。仕事を走らせるworker 0は
                    // この門を待つので、この腕のどの出口でも開く
                    let _parked = Opens::always(vec![&*parked]);
                    started(core, entry.cell);
                    let (ran, parked) = (ran.clone(), parked.clone());
                    let t = submit(core, ctx, entry.cell, move || {
                        parked.wait();
                        ran.store(true, Ordering::SeqCst);
                        7u64
                    });
                    *token.lock().unwrap() = t;
                    park_op(core, ctx, entry.cell, t);
                }
                EntryKind::ResumeIo { wake, .. } => {
                    let wake = resumed(core, entry.cell, wake);
                    wakes.lock().unwrap().push(wake);
                    let taken = take::<_, u64>(core, ctx, *token.lock().unwrap(), wake, SOURCE);
                    *answer.lock().unwrap() = Some(matches!(taken, Ok(Answer::Woke(7))));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::Start => {
                    started(core, entry.cell);
                    sent.wait();
                    finish(core, ctx, entry.cell);
                }
                EntryKind::Resume { .. } => unreachable!("the task waits only for its job"),
            },
            Item::Entry(entry) if core.index() == 0 => {
                started(core, entry.cell);
                // hostの区画の数は、完了を持ち主に送る区間で減る
                let handed_back =
                    ran.load(Ordering::SeqCst) && core.shared().lock().in_flight(0) == 0;
                if handed_back {
                    handed.open();
                } else {
                    let scope = root.lock().unwrap().unwrap();
                    spawn(core, ctx, scope);
                }
                finish(core, ctx, entry.cell);
            }
            Item::Entry(entry) => {
                // worker 1は項の中でこの門を待つので、この腕のどの出口でも開く
                let _sent = Opens::always(vec![&sent]);
                started(core, entry.cell);
                handed.wait();
                let scope = root.lock().unwrap().unwrap();
                // SAFETY: このファイルの頭の約束による。
                let here = unsafe { core.here() };
                core.shared()
                    .lock()
                    .cancel_members(&here, scope.encode())
                    .unwrap();
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    };
    let outcome = run_config(&many(3, hook, &enter), &virtual_run(3), None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*wakes.lock().unwrap(), [WOKE]);
    assert_eq!(*answer.lock().unwrap(), Some(true));
}

/// ほかの出どころの記録は内部の誤りである。
#[test]
fn a_job_of_another_source_is_an_internal_error() {
    let taken = Mutex::new(None);
    let ended = one_job(
        || 1u64,
        &|core, ctx, token, wake| {
            let answer = take::<_, u64>(core, ctx, token, wake, JobSource::Std(1));
            *taken.lock().unwrap() = Some(answer.err());
            Ok(())
        },
        None,
    );
    assert_eq!(ended, (None, None));
    assert_eq!(
        *taken.lock().unwrap(),
        Some(Some(RunFault::Internal(
            "an op is taken by another function"
        )))
    );
}

/// `Woke`と`Cancelled`のほかの起こしと、違う型の答えは内部の誤りである。
#[test]
fn a_job_taken_with_another_wake_or_kind_is_an_internal_error() {
    let errors = Mutex::new(Vec::new());
    for wrong_wake in [true, false] {
        let ended = one_job(
            || 1u64,
            &|core, ctx, token, wake| {
                assert_eq!(wake, WOKE);
                let error = match wrong_wake {
                    true => take::<_, u64>(core, ctx, token, 7, SOURCE).err(),
                    false => take::<_, String>(core, ctx, token, wake, SOURCE).err(),
                };
                errors.lock().unwrap().push(error);
                Ok(())
            },
            None,
        );
        assert_eq!(ended, (None, None));
    }
    assert_eq!(
        *errors.lock().unwrap(),
        [
            Some(RunFault::Internal("an op is taken with another wake")),
            Some(RunFault::Internal(
                "an op completes with another kind of result"
            )),
        ]
    );
}

/// タスクが、仕事を走らせない渡されたdriverに`job`を受け付けさせ、`exit 9`でrunを終える。止まり、終了コード、driverが
/// 操作を保留のまま残したか、静止が受け取った仕事の予算を返す。
fn exit_with_a_queued_job<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
) -> (Option<Stopped>, Option<i64>, bool, Option<Duration>) {
    let (driver, seen) = Fake::make(Behaviour::default());
    let job = Mutex::new(Some(job));
    let scripts = one(|core, ctx, item| match item {
        Item::Root(Root::Main) => {
            let scope = open_root(core);
            spawn(core, ctx, scope);
            Ok(())
        }
        Item::Entry(entry) => {
            started(core, entry.cell);
            let job = job.lock().unwrap().take().unwrap();
            submit(core, ctx, entry.cell, job);
            cells::end_with_exit(core.control(), 9);
            Err(Halt::Stopped)
        }
        Item::Root(Root::Result) | Item::Job(_) => unreachable!("the task exits"),
    });
    let config = virtual_run(1).with_job_budget(Duration::from_millis(5));
    let outcome = run_config(&scripts, &config, Some(driver));
    let budget = *seen.budget.lock().unwrap();
    (
        outcome.stop,
        outcome.exit,
        outcome.retired[0].driver_kept,
        budget,
    )
}

/// `exit`では、静止はrunの仕事の予算を受け取り、まだ列にある仕事は静止するworkerのスレッドで走らずに落ちる。仕事は走れば
/// テストが持つchannelで待つが、runはそれを待たず、driverは何も保留に残さない。
#[test]
fn exit_abandons_a_queued_job() {
    let (send, receive) = mpsc::channel::<()>();
    let ran = Arc::new(AtomicBool::new(false));
    let dropped_on = Arc::new(Mutex::new(None::<ThreadId>));
    let (job_ran, held) = (ran.clone(), Dropped(dropped_on.clone()));
    let ended = exit_with_a_queued_job(move || {
        let _held = held;
        receive.recv().unwrap();
        job_ran.store(true, Ordering::SeqCst);
    });
    drop(send);
    assert_eq!(
        ended,
        (halted(0), Some(9), false, Some(Duration::from_millis(5)))
    );
    assert!(!ran.load(Ordering::SeqCst));
    assert_eq!(*dropped_on.lock().unwrap(), Some(thread::current().id()));
}

/// 閉包が持つものが落とすときにpanicする、列にある仕事は、静止でpanicなしに落ちるので、driverは何も保留に残さない。
#[test]
fn a_queued_job_that_panics_when_dropped_does_not_unwind() {
    let dropped = Arc::new(AtomicBool::new(false));
    let bomb = Bomb(dropped.clone());
    let ended = exit_with_a_queued_job(move || {
        let _bomb = bomb;
    });
    assert_eq!(
        ended,
        (halted(0), Some(9), false, Some(Duration::from_millis(5)))
    );
    assert!(dropped.load(Ordering::SeqCst));
}

/// 値が落とすときにpanicする答えは、成功したrunの片付けからも、`exit`の後に登録表を落とすことからも出ない。`exit`の腕
/// は、包みと`sequence::run`のcatchの2つが守るので、包みを外した変異で落ちるのは片付けの腕だけである。
#[test]
fn an_answer_that_panics_when_dropped_does_not_unwind() {
    for exits in [false, true] {
        let dropped = Arc::new(AtomicBool::new(false));
        let bomb = dropped.clone();
        let ended = one_job(
            move || Bomb(bomb),
            &|core, _, _, _| match exits {
                true => {
                    cells::end_with_exit(core.control(), 8);
                    Err(Halt::Stopped)
                }
                false => Ok(()),
            },
            None,
        );
        let expected = match exits {
            true => (halted(0), Some(8)),
            false => (None, None),
        };
        assert_eq!(ended, expected, "exits: {exits}");
        assert!(dropped.load(Ordering::SeqCst), "exits: {exits}");
    }
}

/// すべてを`inner`に任せるdriver。違うのは2つで、`bomb`があればwakerが落とされるときにpanicし、`lazy_polls`なら期限が
/// 今の待ちは何も走らせないので、仕事はブロックする待ちまでdriverに残る。
struct Wrapped {
    inner: Box<dyn IoDriver>,
    bomb: Option<Arc<AtomicBool>>,
    lazy_polls: bool,
}

/// 落とされるときに、旗を立ててからpanicするwaker。失敗したテストのpanicが巻き戻す間はpanicしない。
struct BombWaker(Arc<AtomicBool>);

impl IoWaker for BombWaker {
    fn wake(&self) {}
}

impl Drop for BombWaker {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
        if !thread::panicking() {
            panic!("a waker panics when it is dropped");
        }
    }
}

impl IoDriver for Wrapped {
    fn now(&self) -> Duration {
        self.inner.now()
    }

    fn wait(&mut self, deadline_ms: Option<u64>) -> io::Result<bool> {
        if self.lazy_polls && deadline_ms == Some(0) {
            return Ok(false);
        }
        self.inner.wait(deadline_ms)
    }

    fn submit(&mut self, key: OpKey, op: Op) -> Submit {
        self.inner.submit(key, op)
    }

    fn cancel(&mut self, key: OpKey) {
        self.inner.cancel(key)
    }

    fn completions(&mut self, out: &mut Vec<Completion>) {
        self.inner.completions(out)
    }

    fn pending(&self) -> usize {
        self.inner.pending()
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        match &self.bomb {
            Some(dropped) => Arc::new(BombWaker(dropped.clone())),
            None => self.inner.waker(),
        }
    }

    fn bin(&self) -> Arc<HandleBin> {
        self.inner.bin()
    }

    fn close(&mut self, handle: IoHandle) {
        self.inner.close(handle)
    }

    fn adopt(&mut self, res: RawResource) -> io::Result<IoHandle> {
        self.inner.adopt(res)
    }

    fn pipe(&mut self, parent_reads: bool) -> io::Result<PipePair> {
        self.inner.pipe(parent_reads)
    }

    fn quiesce(&mut self, jobs: Duration) {
        self.inner.quiesce(jobs)
    }
}

/// runの状態はcatchの下で落とすので、それが届く`Drop` (ここではrunの欄が最後に持つwaker) のpanicは`sequence::run`の
/// 外に出ない。
#[test]
fn a_panic_dropping_the_runs_state_does_not_leave_the_run() {
    let dropped = Arc::new(AtomicBool::new(false));
    let driver = Box::new(Wrapped {
        inner: Fake::make(Behaviour::default()).0,
        bomb: Some(dropped.clone()),
        lazy_polls: false,
    });
    let scripts = one(|core, _, item| {
        assert!(matches!(item, Item::Root(Root::Main)));
        // SAFETY: 借用はすぐに落とし、driverのメソッドを呼ばない。
        assert!(unsafe { core.own_driver() }.unwrap().is_some());
        Ok(())
    });
    let outcome = run_config(&scripts, &virtual_run(1), Some(driver));
    assert_eq!((outcome.stop, outcome.exit), (None, None));
    assert!(dropped.load(Ordering::SeqCst));
}

/// 仕事がdriverにある間、判定はそれを待ち、デッドロックと決めない。渡されたdriverはブロックする待ちでだけ仕事を走らせる
/// ので、worker 0が判定に着いたとき、仕事はまだdriverにある。
#[test]
fn a_job_in_a_driver_defers_the_verdict() {
    let (inner, seen) = Fake::make(Behaviour {
        runs_jobs: true,
        ..Behaviour::default()
    });
    let driver = Box::new(Wrapped {
        inner,
        bomb: None,
        lazy_polls: true,
    });
    let woke = Mutex::new(None);
    let ended = one_job(
        || 5u64,
        &|core, ctx, token, wake| {
            *woke.lock().unwrap() = Some(take::<_, u64>(core, ctx, token, wake, SOURCE).unwrap());
            Ok(())
        },
        Some(driver),
    );
    assert_eq!(ended, (None, None));
    assert!(matches!(*woke.lock().unwrap(), Some(Answer::Woke(5))));
    assert_eq!(seen.submits.load(Ordering::SeqCst), 1);
}

/// 取り消されたタスクが受け付けさせた仕事は、取り消しの地点で、登録表のlockの下で走らずに落ちる。閉包が持つものの`Drop`
/// のpanicはそこから出ず、届いた起こしでの取り出しは`Cancelled`を返す。
#[test]
fn a_job_submitted_by_a_cancelled_task_is_dropped_unrun() {
    let ran = Arc::new(AtomicBool::new(false));
    let dropped = Arc::new(AtomicBool::new(false));
    let job = Mutex::new(Some((ran.clone(), Bomb(dropped.clone()))));
    let token = Mutex::new(0);
    let answer = Mutex::new(None);
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
                // SAFETY: このファイルの頭の約束による。
                let here = unsafe { core.here() };
                core.shared()
                    .lock()
                    .cancel_scope(&here, scope.encode())
                    .unwrap();
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    let (job_ran, bomb) = job.lock().unwrap().take().unwrap();
                    let t = submit(core, ctx, entry.cell, move || {
                        let _bomb = bomb;
                        job_ran.store(true, Ordering::SeqCst);
                    });
                    *token.lock().unwrap() = t;
                    park_op(core, ctx, entry.cell, t);
                }
                EntryKind::ResumeIo { wake, .. } => {
                    let wake = resumed(core, entry.cell, wake);
                    let taken = take::<_, ()>(core, ctx, *token.lock().unwrap(), wake, SOURCE);
                    *answer.lock().unwrap() = Some(matches!(taken, Ok(Answer::Cancelled)));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::Resume { .. } => unreachable!("the task waits only for its job"),
            },
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    });
    let outcome = run_config(&scripts, &virtual_run(1), None);
    assert_eq!(outcome.stop, None);
    assert!(!ran.load(Ordering::SeqCst));
    assert!(dropped.load(Ordering::SeqCst));
    assert_eq!(*answer.lock().unwrap(), Some(true));
}
