//! runの終わり。どの道でも、ENDはほかのすべてのworkerが去った後に1回だけ下り、最初に記録した止まりと終了コードがすべての
//! `Retired`とともに戻り、確かめて片付けるのは成功したrunだけである (docs/spec/scheduler.mdの「runの終わり」)。

// SAFETY: このファイルの`unsafe`の呼び出しは、`fork::fork`、`pool::submit`、`support`を通した項の`cells`の呼び出しと
// `WorkerCore::here`、`Ends`が`Scripts`に任せる`on_worker`、項が自分の`Ctx`で行うヒープの操作である。項は`Here`を、
// 借りた核と`Ctx`の上の`cells`の関数にだけ渡し、置く語は、即値か、項が自分の`Ctx`に割り当てて`submit`、待ち、
// `WorkerCore::set_end`のどれかに渡したオブジェクトである。`Ends`は、`sequence::run`が渡した`Env`をそのスレッドで渡すか
// 落とし、受け取ったcallbackは多くても1回包む。

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle, ThreadId};
use std::time::Duration;

use eml_heap::{
    Checked, Completion, Control, Ctx, Done, HandleBin, IoDriver, IoHandle, IoWaker, Op, OpKey,
    PagePin, PipePair, RawResource, Stop, Submit, Word, layout,
};
use eml_io::Clock;
use eml_io::Doorbell;
use eml_sched::cells::{self, CellRef, IoWork, JobSource, WOKE, Woken};
use eml_sched::config::{RunConfig, Seat};
use eml_sched::core::WorkerCore;
use eml_sched::error::{KEPT_PENDING, RunFault};
use eml_sched::exec::{Env, Exec, Halt, Place, Workers};
use eml_sched::fork;
use eml_sched::job::EntryKind;
use eml_sched::job::{End, Item, Root};
use eml_sched::park::{Park, ParkFactory, Pending};
use eml_sched::policy::{InOrder, Point, ShellPoint};
use eml_sched::pool;
use eml_sched::run::{Cause, Stopped};
use eml_steps::Label;
use eml_steps::idle::Effect as Idle;
use eml_steps::plan::Step;

use crate::support::{
    After, Behaviour, Fake, Hook, Latch, Opens, control, finish, job, many, one, open_root,
    park_op, park_op_with, run, run_config, run_then_wait, separate, spawn, spawn_on,
    spawn_on_with, spawn_placed, started, submit, submit_job, wait_gate,
};
use crate::workers::{UNSATISFIABLE, Wrapped};

/// `W`に任せるfactory。callbackが戻った各workerについて、そのときそのworkerの止める語にENDが立っていたかを記録し、
/// その後で`after`を呼ぶ。`runs`が断る場所のfactoryは、`run`を呼ばずに戻る。
struct Ends<'a, W> {
    inner: W,
    control: Arc<Control>,
    runs: fn(Place) -> bool,
    after: &'a (dyn Fn(Place) + Sync),
    seen: Mutex<Vec<(Place, bool)>>,
}

impl<'a, W> Ends<'a, W> {
    fn new(inner: W, control: &Arc<Control>) -> Ends<'a, W> {
        Ends {
            inner,
            control: control.clone(),
            runs: |_| true,
            after: &|_| {},
            seen: Mutex::new(Vec::new()),
        }
    }

    fn seen(&self) -> Vec<(Place, bool)> {
        self.seen.lock().unwrap().clone()
    }
}

impl<W: Workers<Retired = Option<R>>, R: Send> Workers for Ends<'_, W> {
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
        if !(self.runs)(place) {
            return None;
        }
        let word = match place {
            Place::Worker(k) => k as usize,
            Place::Main => self.control.limits().workers,
        };
        // SAFETY: このファイルの頭の約束による。
        unsafe {
            self.inner.on_worker(env, |this| {
                let returned = run(this);
                let raised = self.control.worker_bits(word) & Control::END != 0;
                self.seen.lock().unwrap().push((place, raised));
                (self.after)(place);
                returned
            })
        }
    }
}

/// runが終わる道。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Path {
    Success,
    ExitFromMain,
    ExitFromATask,
    AHaltOnWorker0,
    AHaltOnATask,
    AStopBit,
    APanic,
    AFactoryThatNeverRuns,
}

const PATHS: [Path; 8] = [
    Path::Success,
    Path::ExitFromMain,
    Path::ExitFromATask,
    Path::AHaltOnWorker0,
    Path::AHaltOnATask,
    Path::AStopBit,
    Path::APanic,
    Path::AFactoryThatNeverRuns,
];

const SEATS: [Seat; 2] = [Seat::Merged, Seat::Separate];

/// 呼ぶスレッドのworkerの場所。合わせた席ではworker 0、分かれた席ではメインのworkerである。
fn calling(seat: Seat) -> Place {
    match seat {
        Seat::Merged => Place::Worker(0),
        Seat::Separate => Place::Main,
    }
}

/// タスクを動かすworkerの欄。合わせた席ではworker 1、分かれた席ではworkerが1つのrunのメインのworkerである。
const TASK_SLOT: u32 = 1;

/// メインのworkerを動かして待ち、落とすときにpanicする`Park`。
struct PanicsOnDrop;

impl Park for PanicsOnDrop {
    fn wait(
        &mut self,
        _: Option<std::time::Duration>,
        pending: &mut dyn Pending,
    ) -> std::io::Result<()> {
        run_then_wait(pending)
    }

    fn waker(&self) -> Option<Arc<dyn eml_heap::IoWaker>> {
        None
    }
}

impl Drop for PanicsOnDrop {
    fn drop(&mut self) {
        panic!("the toolkit panicked at its end");
    }
}

/// 終わったrunが伝えること。
struct Ended {
    stop: Option<Stopped>,
    exit: Option<i64>,
    places: Vec<Place>,
    /// callbackが戻ったworkerと、そのときその止める語にENDが立っていたか。
    seen: Vec<(Place, bool)>,
    /// `sequence::run`が戻った後の、runのすべての止める語。
    words: Vec<u32>,
    /// 退いた各workerの`driver_kept`。
    kept: Vec<bool>,
}

/// 席`seat`の、道`path`で終わるrun。`main`はrunを自分で終わらせるか、根のスコープを開いてrunのもう1つのworkerに
/// タスクを1つ始め、そのタスクがrunを終わらせる。
fn ended(seat: Seat, path: Path) -> Ended {
    let n = match seat {
        Seat::Merged => 2,
        Seat::Separate => 1,
    };
    let control = control(n);
    // 止めるビットは、もう1つのworkerが眠った後にだけ立てる。そこにはrunを終わらせる出来事の起こしも、止めるビットに対する
    // 監視のスレッドの`wake_all`も届くので、下の待たせがworker 0をビットを記録するworkerにする
    let asleep = Latch::default();
    let slept = AtomicBool::new(false);
    let worker_0_left = Latch::default();
    // 止めるビットに対する監視のスレッドの`wake_all`は、worker 0が止まりを記録する前に、タスクの欄のworkerを起こしうる。
    // そのためそのworkerは、眠った後、worker 0がループを出るまで次の地点で待たされる
    let hook = Hook::new(|k, point| {
        if path != Path::AStopBit {
            return;
        }
        match (k, point) {
            (TASK_SLOT, Point::Kernel(Label::Idle(Idle::Sleep)))
                if !slept.swap(true, Ordering::SeqCst) =>
            {
                asleep.open();
            }
            (TASK_SLOT, _) if slept.load(Ordering::SeqCst) => worker_0_left.wait(),
            (0, Point::Shell(ShellPoint::Leave)) => worker_0_left.open(),
            _ => {}
        }
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| -> Result<(), Halt> {
        match item {
            Item::Root(Root::Main) => match path {
                Path::ExitFromMain => {
                    cells::end_with_exit(core.control(), 3);
                    Ok(())
                }
                Path::AHaltOnWorker0 => Err(Halt::Stopped),
                Path::AStopBit => {
                    asleep.wait();
                    core.control().interrupt();
                    Ok(())
                }
                Path::AFactoryThatNeverRuns => Ok(()),
                Path::Success | Path::ExitFromATask | Path::AHaltOnATask | Path::APanic => {
                    let scope = crate::support::open_root(core);
                    match seat {
                        Seat::Merged => {
                            spawn_on(core, ctx, scope, 1);
                        }
                        Seat::Separate => {
                            spawn_placed(core, ctx, scope, true);
                        }
                    }
                    Ok(())
                }
            },
            Item::Entry(entry) => {
                assert_eq!(core.index(), TASK_SLOT);
                match path {
                    Path::ExitFromATask => {
                        started(core, entry.cell);
                        cells::end_with_exit(core.control(), 4);
                        Err(Halt::Stopped)
                    }
                    Path::AHaltOnATask => Err(Halt::Stopped),
                    Path::APanic => panic!("a task panics"),
                    _ => {
                        started(core, entry.cell);
                        finish(core, ctx, entry.cell);
                        Ok(())
                    }
                }
            }
            Item::Root(Root::Result) => Ok(()),
            Item::Job(_) => unreachable!("no job is listed"),
        }
    };
    let mut scripts = Ends::new(many(n + 1, hook, &enter), &control);
    if path == Path::AFactoryThatNeverRuns {
        scripts.runs = match calling(seat) {
            Place::Main => |place| place != Place::Main,
            Place::Worker(_) => |place| place != Place::Worker(0),
        };
    }
    let outcome = match seat {
        Seat::Merged => run(&scripts, &control),
        Seat::Separate => {
            // 動かないメインのworkerのfactoryは、落とすときにpanicする`Park`を残す (docs/spec/scheduler.mdの「メインの
            // workerの待ち」)
            let park: Option<ParkFactory> = (path == Path::AFactoryThatNeverRuns)
                .then(|| Arc::new(|| Box::new(PanicsOnDrop) as Box<dyn Park>) as ParkFactory);
            separate(&scripts, &control, park)
        }
    };
    Ended {
        stop: outcome.stop,
        exit: outcome.exit,
        places: outcome
            .retired
            .iter()
            .map(|retiree| retiree.place)
            .collect(),
        seen: scripts.seen(),
        words: (0..=n).map(|k| control.worker_bits(k)).collect(),
        kept: outcome
            .retired
            .iter()
            .map(|retiree| retiree.driver_kept)
            .collect(),
    }
}

fn stopped(worker: u32, cause: Cause) -> Option<Stopped> {
    Some(Stopped { worker, cause })
}

fn internal(what: &'static str) -> Cause {
    Cause::Fault(RunFault::Internal(what))
}

const PANICKED: &str = "a worker thread panicked";
const NEVER_RAN: &str = "a worker left without running";

/// どの道にも共通することを確かめる。すべてのworkerの`Retired`が欄の順に戻り、どの止める語でもENDは下りている。
fn assert_ended(ended: &Ended, seat: Seat) {
    let all = match seat {
        Seat::Merged => vec![Place::Worker(0), Place::Worker(1)],
        Seat::Separate => vec![Place::Worker(0), Place::Main],
    };
    assert_eq!(ended.places, all);
    assert!(
        ended.words.iter().all(|bits| bits & Control::END == 0),
        "{:?}",
        ended.words
    );
}

mod merged {
    use super::*;

    fn ends(path: Path) -> Ended {
        let ended = ended(Seat::Merged, path);
        assert_ended(&ended, Seat::Merged);
        ended
    }

    #[test]
    fn success() {
        let ended = ends(Path::Success);
        assert_eq!((ended.stop, ended.exit), (None, None));
        assert_eq!(ended.kept, [false, false]);
    }

    #[test]
    fn exit_from_main() {
        let ended = ends(Path::ExitFromMain);
        assert_eq!((ended.stop, ended.exit), (None, Some(3)));
    }

    #[test]
    fn exit_from_a_peer() {
        let ended = ends(Path::ExitFromATask);
        assert_eq!((ended.stop, ended.exit), (stopped(1, Cause::Halt), Some(4)));
    }

    #[test]
    fn a_halt_on_worker_0() {
        let ended = ends(Path::AHaltOnWorker0);
        assert_eq!((ended.stop, ended.exit), (stopped(0, Cause::Halt), None));
    }

    #[test]
    fn a_halt_on_a_peer() {
        let ended = ends(Path::AHaltOnATask);
        assert_eq!((ended.stop, ended.exit), (stopped(1, Cause::Halt), None));
    }

    #[test]
    fn a_stop_bit() {
        let ended = ends(Path::AStopBit);
        let cause = Cause::Fault(RunFault::Stopped(Stop::Interrupted));
        assert_eq!((ended.stop, ended.exit), (stopped(0, cause), None));
    }

    #[test]
    fn a_panic() {
        let ended = ends(Path::APanic);
        assert_eq!(
            (ended.stop, ended.exit),
            (stopped(1, internal(PANICKED)), None)
        );
    }

    #[test]
    fn a_factory_that_never_runs() {
        let ended = ends(Path::AFactoryThatNeverRuns);
        assert_eq!(
            (ended.stop, ended.exit),
            (stopped(0, internal(NEVER_RAN)), None)
        );
    }
}

mod separate {
    use super::*;

    fn ends(path: Path) -> Ended {
        let ended = ended(Seat::Separate, path);
        assert_ended(&ended, Seat::Separate);
        ended
    }

    #[test]
    fn success() {
        let ended = ends(Path::Success);
        assert_eq!((ended.stop, ended.exit), (None, None));
        assert_eq!(ended.kept, [false, false]);
    }

    #[test]
    fn exit_from_main() {
        let ended = ends(Path::ExitFromMain);
        assert_eq!((ended.stop, ended.exit), (None, Some(3)));
    }

    #[test]
    fn exit_from_a_pinned_task() {
        let ended = ends(Path::ExitFromATask);
        assert_eq!((ended.stop, ended.exit), (stopped(1, Cause::Halt), Some(4)));
    }

    #[test]
    fn a_halt_on_worker_0() {
        let ended = ends(Path::AHaltOnWorker0);
        assert_eq!((ended.stop, ended.exit), (stopped(0, Cause::Halt), None));
    }

    #[test]
    fn a_halt_on_the_main_worker() {
        let ended = ends(Path::AHaltOnATask);
        assert_eq!((ended.stop, ended.exit), (stopped(1, Cause::Halt), None));
    }

    #[test]
    fn a_stop_bit() {
        let ended = ends(Path::AStopBit);
        let cause = Cause::Fault(RunFault::Stopped(Stop::Interrupted));
        assert_eq!((ended.stop, ended.exit), (stopped(0, cause), None));
    }

    #[test]
    fn a_panic() {
        let ended = ends(Path::APanic);
        assert_eq!(
            (ended.stop, ended.exit),
            (stopped(1, internal(PANICKED)), None)
        );
    }

    /// メインのworkerのfactoryが、落とすときにpanicする`Park`の下で、`run`を呼ばずに戻る。止まりはそれでもfactoryの
    /// もので、ENDは下り、`sequence::run`の外に出るpanicはない。
    #[test]
    fn a_factory_that_never_runs() {
        let ended = ends(Path::AFactoryThatNeverRuns);
        assert_eq!(
            (ended.stop, ended.exit),
            (stopped(1, internal(NEVER_RAN)), None)
        );
    }
}

/// ループを出るworker 0は、眠ったほかのworkerを起こす (`Run::leave`が欄ごとに呼ぶカーネルの`close`、
/// docs/spec/scheduler.mdの「眠りと起こし」)。
/// 呼び鈴のある監視のスレッドは鳴らされるまで起きず、ENDを立てても呼び鈴は鳴らないので、この起こしのほかにworker 1を
/// 起こすものはない。worker 0の`main`は、worker 1が`Sleep`を知らせるのを待ってから止まる。起こしがなければworker 1は
/// 眠り続け、見張りがプロセスを落とす。
#[test]
#[cfg_attr(
    miri,
    ignore = "Miri does not support the doorbell's `fcntl` and `poll`"
)]
fn a_leaving_worker_wakes_a_sleeping_peer() {
    let asleep = Latch::default();
    let hook = Hook::new(|k, point| {
        if (k, point) == (1, Point::Kernel(Label::Idle(Idle::Sleep))) {
            asleep.open();
        }
    });
    let enter = |_: &mut WorkerCore<Hook>, _: &mut Ctx<Checked>, item| -> Result<(), Halt> {
        match item {
            Item::Root(Root::Main) => {
                asleep.wait();
                Err(Halt::Stopped)
            }
            _ => unreachable!("worker 0 stops in main and nothing else runs"),
        }
    };
    let config = RunConfig::new(Clock::virtual_time())
        .with_control(control(2))
        .with_doorbell(Doorbell::new().unwrap());
    let (done, watched) = mpsc::channel::<()>();
    let watchdog = thread::spawn(move || {
        if let Err(RecvTimeoutError::Timeout) = watched.recv_timeout(WATCH) {
            eprintln!("the sleeping peer was not woken within {WATCH:?}");
            std::process::abort();
        }
    });
    let outcome = run_config(&many(2, hook, &enter), &config, None);
    drop(done);
    watchdog.join().unwrap();
    assert_eq!(outcome.stop, stopped(0, Cause::Halt));
}

/// どの道でも、ENDは、ほかの各workerのcallbackが戻るときには立っていて、呼ぶスレッドのcallbackが戻るときには下りてい
/// て、`sequence::run`の後も下りたままである。だから、ENDはほかのすべてのworkerが去った後に、呼ぶスレッドで1回だけ
/// 下りる。
#[test]
fn end_is_cleared_once_on_every_path() {
    for seat in SEATS {
        for path in PATHS {
            let ended = ended(seat, path);
            assert!(
                ended.words.iter().all(|bits| bits & Control::END == 0),
                "{seat:?} {path:?}: {:?}",
                ended.words
            );
            let callbacks = if path == Path::AFactoryThatNeverRuns {
                1
            } else {
                2
            };
            assert_eq!(ended.seen.len(), callbacks, "{seat:?} {path:?}");
            for (place, raised) in ended.seen {
                assert_eq!(
                    raised,
                    place != calling(seat),
                    "{seat:?} {path:?} {place:?}"
                );
            }
        }
    }
}

/// 開いた一覧に仕事を残した成功したrunは、内部の誤りで終わる。`main`は、根のスコープを置かずにタスクを始め (その始まり
/// はworker 0の準備のできた列に残る)、そのタスクのために`compute`の仕事を出して戻る。
#[test]
fn an_open_list_left_at_a_successful_end_is_an_error() {
    let scripts = one(|core, ctx, item| {
        if item == Item::Root(Root::Main) {
            let scope = core.shared().lock().open_root().unwrap();
            let task = spawn(core, ctx, scope);
            submit(core, ctx, task, Word::UNIT);
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(
        outcome.stop,
        stopped(0, internal("an open job is left at the end"))
    );
}

/// ほかのworkerがまだ持つforkをjoinせずに`Ok`で戻る項は、内部の誤りである。そのforkは取られて片付いていないので、
/// deckの語は0でなく、項を閉じる確かめがそれを見つける。分かれた席で、workerは2つである。worker 0の`main`はforkし、
/// joinせずに戻る。worker 1は子を取り、worker 0のcallbackが戻った後にだけそれを終えるので、その`Joined`はworker 0の
/// 最後の取り出しの後に届き、止まりを変えない。
#[test]
fn an_item_that_returns_with_a_fork_still_lent_is_an_internal_error() {
    let (taken, left) = (Latch::default(), Latch::default());
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                // SAFETY: このファイルの頭の約束による。閉包は即値である。
                unsafe { fork::fork(core, ctx, Word::UNIT, 0) }.unwrap();
                taken.wait();
            }
            Item::Job(job) => {
                assert_eq!(core.index(), 1);
                taken.open();
                left.wait();
                core.set_end(End::Value(job.g.into_word()));
            }
            Item::Entry(_) | Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let control = control(2);
    let after = |place: Place| {
        if place == Place::Worker(0) {
            left.open();
        }
    };
    let mut scripts = Ends::new(many(3, InOrder, &enter), &control);
    scripts.after = &after;
    let outcome = separate(&scripts, &control, None);
    assert_eq!(
        outcome.stop,
        stopped(0, internal("an item returns with a fork it did not join"))
    );
    assert_eq!(outcome.counts.claims, 1);
}

/// 動くはずの知らせが、workerの最後の`Inbox`の手順の後に届くと、その最後の取り出しが数え、それを数えた成功したrunは
/// `a task is left at the end`で終わる。合わせた席で、workerは2つである。`main`の後でworker 0が`Leave`の地点で待つ間
/// に、worker 1のタスクがworker 0にタスクを置き、worker 0はworker 1の次の地点の後にだけ先へ進む。
#[test]
fn a_notice_left_after_the_last_pass_is_counted() {
    let (inside, leaving, sent) = (Latch::default(), Latch::default(), Latch::default());
    let placed = AtomicBool::new(false);
    let hook = Hook::new(|k, point| match (k, point) {
        (0, Point::Shell(ShellPoint::Leave)) => {
            leaving.open();
            sent.wait();
        }
        (1, Point::Kernel(_)) if placed.load(Ordering::SeqCst) => sent.open(),
        _ => {}
    });
    let scope = Mutex::new(None::<CellRef>);
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                // このスコープは根のスコープではないので、worker 0のループは`main`の後で戻る
                let opened = core.shared().lock().open_root().unwrap();
                *scope.lock().unwrap() = Some(opened);
                spawn_on(core, ctx, opened, 1);
                inside.wait();
            }
            Item::Entry(entry) => {
                assert_eq!(core.index(), 1);
                started(core, entry.cell);
                inside.open();
                leaving.wait();
                let opened = scope.lock().unwrap().unwrap();
                spawn_on(core, ctx, opened, 0);
                finish(core, ctx, entry.cell);
                placed.store(true, Ordering::SeqCst);
            }
            Item::Root(Root::Result) | Item::Job(_) => unreachable!("no root scope is set"),
        }
        Ok(())
    };
    let outcome = run(&many(2, hook, &enter), &control(2));
    assert_eq!(
        outcome.stop,
        stopped(0, internal("a task is left at the end"))
    );
}

/// `main`がforkしてjoinしない右の子をworker 1が取り、`main`が5でexitした後、worker 0が`Leave`の地点で待つ間に、その
/// `Joined`を送るrun。worker 0はworker 1の次の地点の後にだけ先へ進むので、その最後の取り出しは知らせのある受け箱に会う。
fn a_late_joined() -> (Option<Stopped>, Option<i64>) {
    let (taken, leaving, sent) = (Latch::default(), Latch::default(), Latch::default());
    let closed = AtomicBool::new(false);
    let hook = Hook::new(|k, point| match (k, point) {
        (0, Point::Shell(ShellPoint::Leave)) => {
            leaving.open();
            sent.wait();
        }
        (1, Point::Kernel(_)) if closed.load(Ordering::SeqCst) => sent.open(),
        _ => {}
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                // SAFETY: このファイルの頭の約束による。閉包は即値である。
                unsafe { fork::fork(core, ctx, Word::UNIT, 0) }.unwrap();
                taken.wait();
                // 生成したコードと同じく、exitした項は`Halt::Stopped`で戻る
                cells::end_with_exit(core.control(), 5);
                Err(Halt::Stopped)
            }
            Item::Job(job) => {
                taken.open();
                leaving.wait();
                core.set_end(End::Value(job.g.into_word()));
                closed.store(true, Ordering::SeqCst);
                Ok(())
            }
            Item::Entry(_) | Item::Root(Root::Result) => unreachable!("no root scope is set"),
        }
    };
    let outcome = run(&many(2, hook, &enter), &control(2));
    (outcome.stop, outcome.exit)
}

/// 取られたforkをjoinせずに`exit`した項の止まりは、最後の取り出しより先に記録される。forkを残したworkerの最後の取り出し
/// はカーネルが断り、遅れて届いた`Joined`の知らせを取らないので、runは項の止まりと終了コードを保つ。
#[test]
fn a_late_joined_notice_does_not_fail_an_exit() {
    assert_eq!(a_late_joined(), (stopped(0, Cause::Halt), Some(5)));
}

/// forkを2つ残した項が`Halt::Stopped`で戻っても、止まりは項の`Cause::Halt`のままである。そのworkerの最後の取り出しは、
/// forkが残っているのでカーネルが断り、その内部の誤りは先に記録された止まりを置き換えない。
#[test]
fn a_cut_with_forks_pending_keeps_its_cause() {
    let scripts = one(|core, ctx, item| {
        if item == Item::Root(Root::Main) {
            // SAFETY: このファイルの頭の約束による。閉包は即値である。
            unsafe { fork::fork(core, ctx, Word::UNIT, 0) }.unwrap();
            // SAFETY: 同じ。
            unsafe { fork::fork(core, ctx, Word::UNIT, 1) }.unwrap();
            return Err(Halt::Stopped);
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, stopped(0, Cause::Halt));
    assert_eq!(outcome.exit, None);
}

/// 登録表を片付けるのは成功したrunだけである。タスクは`compute`の仕事を出し、その終わりを取らずに終わる。worker 0が仕事
/// を動かし、その終わりは仕事のIDの下で仕事のセルに残る。成功したrunの後では、片付けが終わりを落としてIDを退かせてい
/// る。結果の項が止まったrunの後でも、結果の項がexitしたrunの後でも、終わりはまだ数えられている。
#[test]
fn the_registry_is_swept_only_after_a_success() {
    for end in [Swept::Success, Swept::Halt, Swept::Exit] {
        let job = AtomicU32::new(0);
        let scripts = one(|core, ctx, item| {
            match item {
                Item::Root(Root::Main) => {
                    let scope = crate::support::open_root(core);
                    spawn(core, ctx, scope);
                }
                Item::Entry(entry) => {
                    started(core, entry.cell);
                    submit(core, ctx, entry.cell, Word::UNIT);
                    finish(core, ctx, entry.cell);
                }
                Item::Job(taken) => {
                    job.store(taken.id, Ordering::Relaxed);
                    // SAFETY: このファイルの頭の約束による。オブジェクトはこの項が仕事のIDの下で作ったもので、その1つの
                    // 参照は仕事のセルに渡る。
                    let end = unsafe { ctx.heap_mut() }.alloc_data(0, 0, 1, false);
                    core.set_end(End::Value(end));
                }
                Item::Root(Root::Result) => match end {
                    Swept::Success => {}
                    Swept::Halt => return Err(Halt::Stopped),
                    Swept::Exit => {
                        cells::end_with_exit(core.control(), 6);
                    }
                },
            }
            Ok(())
        });
        let outcome = run(&scripts, &control(1));
        let expected = match end {
            Swept::Success => (None, None),
            Swept::Halt => (stopped(0, Cause::Halt), None),
            Swept::Exit => (None, Some(6)),
        };
        assert_eq!((outcome.stop, outcome.exit), expected);
        let ctx = outcome.retired.into_iter().next().unwrap().retired.unwrap();
        let job = job.load(Ordering::Relaxed);
        assert_ne!(job, 0);
        let swept = end == Swept::Success;
        assert_eq!(ctx.heap().owned_by(job), u64::from(!swept), "{end:?}");
    }
}

/// `the_registry_is_swept_only_after_a_success`のrunの終わり方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Swept {
    Success,
    Halt,
    Exit,
}

/// worker 0でないworkerは、最後の取り出しで空でない実行待ちの列を残ったものとして数える。分かれた席で、workerは2つ
/// で、根のスコープはない。`main`はworker 1にタスクを2つ置き、worker 1のフックは両方が置かれるまでそれを`Inbox`の地点で
/// 止めるので、1つの手順が両方を取る。最初のタスクはworker 0のcallbackが戻った後にだけ戻るので、ENDは立っていて、2つ
/// 目はworker 1の実行待ちの列に残る。
#[test]
fn a_ready_entry_left_on_a_peer_is_counted() {
    let (placed, running, ended) = (Latch::default(), Latch::default(), Latch::default());
    let hook = Hook::new(|k, point| {
        if (k, point) == (1, Point::Kernel(Label::Loop(Step::Inbox))) {
            placed.wait();
        }
    });
    let ran = AtomicU32::new(0);
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                // このスコープは根のスコープではないので、worker 0のループは`main`の後で戻る
                let scope = core.shared().lock().open_root().unwrap();
                spawn_on(core, ctx, scope, 1);
                spawn_on(core, ctx, scope, 1);
                placed.open();
                running.wait();
            }
            Item::Entry(entry) => {
                assert_eq!(core.index(), 1);
                ran.fetch_add(1, Ordering::SeqCst);
                started(core, entry.cell);
                running.open();
                ended.wait();
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) | Item::Job(_) => unreachable!("no root scope is set"),
        }
        Ok(())
    };
    let control = control(2);
    let after = |place: Place| {
        if place == Place::Worker(0) {
            ended.open();
        }
    };
    let mut scripts = Ends::new(many(3, hook, &enter), &control);
    scripts.after = &after;
    let outcome = separate(&scripts, &control, None);
    assert_eq!(
        outcome.stop,
        stopped(1, internal("a task is left at the end"))
    );
    assert_eq!(ran.load(Ordering::SeqCst), 1);
}

/// 根のスコープがないとき、`main`はworker 0自身の実行待ちの列に項を置いて戻るので、worker 0のループはそれが実行待ちの
/// ままで戻る。worker 0の実行待ちの列は残ったものとして数えないので、runは成功する。それが残したタスクは、エンジンの登録
/// 表の確かめが見つける。合わせた席で、workerは1つと2つである。
#[test]
fn a_ready_entry_left_on_worker_0_is_not_counted() {
    for n in [1, 2] {
        let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
            match item {
                Item::Root(Root::Main) => {
                    // このスコープは根のスコープではないので、worker 0のループは`main`の後で戻る
                    let scope = core.shared().lock().open_root().unwrap();
                    spawn_on(core, ctx, scope, 0);
                }
                Item::Entry(_) | Item::Root(Root::Result) | Item::Job(_) => {
                    unreachable!("worker 0 returns after main")
                }
            }
            Ok(())
        };
        let outcome = run(&many(n, InOrder, &enter), &control(n));
        assert_eq!(outcome.stop, None, "{n} workers");
    }
}

/// 動くはずの知らせが、workerの最後の取り出しの後にその受け箱に届くと、確定の受け箱の確かめがそれを見つける。合わせた
/// 席で、workerは3つで、根のスコープはない。worker 2のタスクは、worker 1のcallbackが戻るまで待ち、その後でworker 1に
/// タスクを置く。
#[test]
fn a_notice_that_arrives_after_the_last_pass_is_counted() {
    let (inside, gone) = (Latch::default(), Latch::default());
    let scope = Mutex::new(None::<CellRef>);
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                // このスコープは根のスコープではないので、worker 0のループは`main`の後で戻る
                let opened = core.shared().lock().open_root().unwrap();
                *scope.lock().unwrap() = Some(opened);
                spawn_on(core, ctx, opened, 2);
                inside.wait();
            }
            Item::Entry(entry) => {
                assert_eq!(core.index(), 2);
                started(core, entry.cell);
                inside.open();
                gone.wait();
                let opened = scope.lock().unwrap().unwrap();
                spawn_on(core, ctx, opened, 1);
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) | Item::Job(_) => unreachable!("no root scope is set"),
        }
        Ok(())
    };
    let control = control(3);
    let after = |place: Place| {
        if place == Place::Worker(1) {
            gone.open();
        }
    };
    let mut scripts = Ends::new(many(3, InOrder, &enter), &control);
    scripts.after = &after;
    let outcome = run(&scripts, &control);
    assert_eq!(
        outcome.stop,
        stopped(1, internal("a task is left at the end"))
    );
}

/// worker 1が、ループの後の`Leave`の地点で止められている間に、worker 2のタスクが、worker 1でゲートを待つ
/// タスクへ起こしを送るrun。worker 1はworker 2が`Leave`の地点に来た後にだけ先へ進むので、その最後の取り出しが起こしに会う。
/// `runs`なら、起こしはゲートへの知らせで、タスクを動かす。そうでなければ、まだゲートを待つタスクへの起こしで、それは
/// 動かない。
fn a_wake_at_the_last_pass(runs: bool) -> Option<Stopped> {
    let (inside, parked, leaving, sent) = (
        Latch::default(),
        Latch::default(),
        Latch::default(),
        Latch::default(),
    );
    let hook = Hook::new(|k, point| match (k, point) {
        (1, Point::Shell(ShellPoint::Leave)) => {
            leaving.open();
            sent.wait();
        }
        (2, Point::Shell(ShellPoint::Leave)) => sent.open(),
        _ => {}
    });
    let (gate, waiter) = (Mutex::new(None::<CellRef>), Mutex::new(None::<CellRef>));
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                // このスコープは根のスコープではないので、worker 0のループは`main`の後で戻る
                let scope = core.shared().lock().open_root().unwrap();
                *gate.lock().unwrap() = Some(core.shared().lock().open_gate());
                spawn_on(core, ctx, scope, 2);
                *waiter.lock().unwrap() = Some(spawn_on(core, ctx, scope, 1));
                inside.wait();
                parked.wait();
            }
            Item::Entry(entry) if core.index() == 2 => {
                started(core, entry.cell);
                inside.open();
                leaving.wait();
                let (gate, b) = (
                    gate.lock().unwrap().unwrap(),
                    waiter.lock().unwrap().unwrap(),
                );
                let mut woken = Vec::new();
                if runs {
                    core.shared()
                        .lock()
                        .poke_gate(gate.encode(), &mut woken)
                        .unwrap();
                } else {
                    // まだゲートを待つタスクへの起こし。転送される起こしと同じく、持ち主へ送る
                    woken.push(Woken::Task {
                        cell: b,
                        wake: WOKE,
                        op: None,
                    });
                }
                assert_eq!(woken.len(), 1);
                {
                    // SAFETY: このファイルの頭の約束による。
                    let here = unsafe { core.here() };
                    let mut out = Vec::new();
                    let routed = core.shared().lock().route(&mut woken, &here, &mut out);
                    routed.unwrap();
                    assert!(out.is_empty(), "the task is worker 1's");
                }
                finish(core, ctx, entry.cell);
            }
            Item::Entry(entry) => {
                assert_eq!(core.index(), 1);
                assert!(matches!(entry.kind, EntryKind::Start));
                started(core, entry.cell);
                let gate = gate.lock().unwrap().unwrap();
                wait_gate(core, entry.cell, gate.encode(), Word::imm(1));
                parked.open();
            }
            Item::Root(Root::Result) | Item::Job(_) => unreachable!("no root scope is set"),
        }
        Ok(())
    };
    run(&many(3, hook, &enter), &control(3)).stop
}

/// 最後の取り出しは、そのworkerのタスクを再開する起こしを数え、そのような起こしだけを数える。
#[test]
fn a_wake_at_the_last_pass_is_counted() {
    assert_eq!(
        a_wake_at_the_last_pass(true),
        stopped(1, internal("a task is left at the end"))
    );
    assert_eq!(a_wake_at_the_last_pass(false), None);
}

/// スレッドを始められなかったrunも、ENDを残さない。runの前に立っていたENDも、runの始めに下りたままである。
#[test]
#[cfg_attr(
    miri,
    ignore = "Miri does not fail a spawn with an unsatisfiable stack size"
)]
fn a_start_failure_clears_end() {
    let enter = |_: &mut eml_sched::core::WorkerCore<Hook>, _: &mut _, _| Ok(());
    let mut scripts = Wrapped::new(many(2, Hook::record(), &enter));
    scripts.stack = |place| (place == Place::Worker(1)).then_some(UNSATISFIABLE);
    let control = control(2);
    control.end_run();
    let outcome = run(&scripts, &control);
    assert!(matches!(
        outcome.stop.map(|stop| stop.cause),
        Some(Cause::Fault(RunFault::Spawn(_)))
    ));
    for k in 0..3 {
        assert_eq!(control.worker_bits(k) & Control::END, 0, "worker {k}");
    }
}

/// 静止の後も保留を残したdriverは、成功したrunを`RunFault::Driver`で終え、ループの後、factoryが`Retired`を作る前に、
/// そのworkerのスレッドで落ちている。runは何も片付けず、`driver_kept`が立つ (docs/spec/scheduler.mdの「runの終わり」)。
#[test]
fn a_driver_left_pending_is_dropped_before_the_heaps() {
    let (driver, seen) = Fake::make(Behaviour {
        keeps: true,
        ..Behaviour::default()
    });
    let ran = Arc::new(AtomicBool::new(false));
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                submit_job(core, ctx, entry.cell, job(1, &ran));
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    });
    let dropped_before = AtomicBool::new(false);
    let after = |_: Place| {
        dropped_before.store(seen.dropped.load(Ordering::SeqCst), Ordering::SeqCst);
    };
    let wrapped = After {
        inner: scripts,
        after: &after,
    };
    let config = RunConfig::new(Clock::virtual_time()).with_control(control(1));
    let outcome = run_config(&wrapped, &config, Some(driver));
    assert_eq!(
        outcome.stop,
        stopped(0, Cause::Fault(RunFault::Driver(KEPT_PENDING.to_string())))
    );
    assert!(dropped_before.load(Ordering::SeqCst));
    assert!(outcome.retired[0].driver_kept);
}

/// 最後の取り出しは、そのworkerのタスクの操作の結果を当てさせる`Completion`を、動くはずの知らせとして数える。hostの
/// worker 0は`main`の項の中で、エンジンの行と同じ`cells`の関数で操作を出して完了を集め、`main`が戻るとrunは終わる。
/// worker 1は、worker 0のcallbackが戻るまで別のタスクの項の中にとどまるので、`Completion`を取らずに最後の取り出しに会う。
#[test]
fn a_completion_at_the_last_pass_is_counted() {
    let (parked, inside, gone) = (Latch::default(), Latch::default(), Latch::default());
    let token = Mutex::new(0);
    let (waiter, ran) = (
        Mutex::new(None::<CellRef>),
        Arc::new(AtomicBool::new(false)),
    );
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                // このスコープは根のスコープではないので、worker 0のループは`main`の後で戻る
                let scope = core.shared().lock().open_root().unwrap();
                // `spawn_on`は戻る前に`Place`を送るので、タスクの項が`waiter`を読む前に入れておくよう、ロックを持ったまま始める
                let mut first = waiter.lock().unwrap();
                *first = Some(spawn_on(core, ctx, scope, 1));
                drop(first);
                spawn_on(core, ctx, scope, 1);
                parked.wait();
                inside.wait();
                let op = CellRef::decode(*token.lock().unwrap());
                let mut work = IoWork::default();
                core.shared().lock().take_submit(op, 0, &mut work).unwrap();
                let mut out = Vec::new();
                // SAFETY: このファイルの頭の約束による。
                let here = unsafe { core.here() };
                // SAFETY: 借用は`cells`の関数にだけ渡す。ただしテストはdriverの`wait`を自分で呼ぶ。ここではそれでよい。仮想の時計
                // ではworker 0のdriverがrunの唯一のdriverで、`wait`は完了を取らず、それを取るのは`cells::complete`である。
                let mut driver = unsafe { core.own_driver() }
                    .unwrap()
                    .expect("worker 0 hosts");
                // SAFETY: このファイルの頭の約束による。
                unsafe {
                    cells::run_io(
                        core.shared(),
                        &here,
                        ctx,
                        Some(&mut *driver),
                        &mut work,
                        &mut out,
                    )
                }
                .unwrap();
                assert!(driver.wait(None).unwrap());
                // SAFETY: このファイルの頭の約束による。
                unsafe {
                    cells::complete(
                        core.shared(),
                        &here,
                        ctx,
                        &mut *driver,
                        &mut Vec::new(),
                        &mut out,
                    )
                }
                .unwrap();
                assert!(out.is_empty(), "the task is worker 1's");
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                if Some(entry.cell) == *waiter.lock().unwrap() {
                    let t = submit_job(core, ctx, entry.cell, job(1, &ran));
                    *token.lock().unwrap() = t;
                    park_op(core, ctx, entry.cell, t);
                    parked.open();
                } else {
                    inside.open();
                    gone.wait();
                    finish(core, ctx, entry.cell);
                }
            }
            Item::Root(Root::Result) | Item::Job(_) => unreachable!("no root scope is set"),
        }
        Ok(())
    };
    let control = control(2);
    let after = |place: Place| {
        if place == Place::Worker(0) {
            gone.open();
        }
    };
    let mut scripts = Ends::new(many(3, InOrder, &enter), &control);
    scripts.after = &after;
    let outcome = separate(&scripts, &control, None);
    assert!(ran.load(Ordering::SeqCst));
    assert_eq!(
        outcome.stop,
        stopped(1, internal("a task is left at the end"))
    );
}

/// `a_foreign_end`のrunを待つ時間。止まったrunを待ち続けないための見張りで、測った時間の10倍より長く、nextestがテストを
/// 止める60秒より短い。測った時間は、1つのrunで数ミリ秒、Miriの下では`recv_timeout`が読むMiriの時計で0.7秒までである。
const WATCH: Duration = Duration::from_secs(20);

/// `a_foreign_end`のrunの終わり。止まり、終了コード、runの後で回収したすべてのヒープに残った物体の数である。
type ForeignEnd = (Option<Stopped>, Option<i64>, u64);

/// runの外のスレッドが、`Control`を通して`raise`で終わりを書くrun。合わせた席で、workerは2つである。`main`は根の
/// スコープを開いてworker 1にタスクを置き、そのタスクはどこからも開かないゲートを待つ。`boxed`なら、タスクの閉包は
/// worker 0のヒープに作った物体で、タスクはそれを自分のIDの局所に戻して継続の物体に入れ、その継続で待つ。だから待つ
/// タスクは、ほかのworkerのヒープから来た物体を持つ。そうでなければ、閉包も継続も即値である。タスクが待ち始めた後の
/// worker 1の最初の地点で、方針はテストのスレッドに`raise`を頼み、それが済むまで待つ。どの`raise`でも、runは誤りか
/// 終わりで戻り、止まったままにはならない (docs/spec/scheduler.mdの「runの手順」)。
fn a_foreign_end(boxed: bool, raise: fn(&Control)) -> ForeignEnd {
    let (parked, asked, raised) = (AtomicBool::new(false), Latch::default(), Latch::default());
    let control = control(2);
    let hook = Hook::new(|k, point| {
        if k == 1 && matches!(point, Point::Kernel(_)) && parked.swap(false, Ordering::SeqCst) {
            asked.open();
            raised.wait();
        }
    });
    let gate = Mutex::new(None::<CellRef>);
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                *gate.lock().unwrap() = Some(core.shared().lock().open_gate());
                let closure = if boxed {
                    // SAFETY: このファイルの頭の約束による。物体はこの項が作り、その唯一の参照を始まりの項に渡す。
                    unsafe { ctx.heap_mut() }.alloc_data(0, 1, 0, false)
                } else {
                    Word::UNIT
                };
                spawn_on_with(core, ctx, scope, 1, closure);
            }
            Item::Entry(entry) => {
                assert_eq!(core.index(), 1);
                let spawner = core.shared().lock().started(entry.cell).unwrap();
                let k = if boxed {
                    let first = layout::data_first(1, false);
                    // SAFETY: このファイルの頭の約束による。閉包は`Registry::start`がこのタスクのIDへ共有にした参照で、
                    // この項だけが持ち、タスクの行と同じく今のIDの局所に戻す。継続はこの項がタスクのIDの下で作り、閉包
                    // の参照はその欄へ、継続の唯一の参照はゲートの待ちへ移る。
                    unsafe {
                        let heap = ctx.heap_mut();
                        heap.transfer_back(entry.word, spawner).unwrap();
                        let k = heap.alloc_data(0, 1, 0, false);
                        heap.set_field(k, first, entry.word).unwrap();
                        k
                    }
                } else {
                    Word::imm(1)
                };
                let gate = gate.lock().unwrap().unwrap();
                wait_gate(core, entry.cell, gate.encode(), k);
                parked.store(true, Ordering::SeqCst);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is forked"),
        }
        Ok(())
    };
    let (done, watched) = mpsc::channel::<()>();
    let outcome = std::thread::scope(|scope| {
        scope.spawn(|| {
            asked.wait();
            raise(&control);
            raised.open();
        });
        // 終わらないrunのworkerは起こされずに眠り続けうるので、テストを止める道はプロセスを落とすことだけである
        scope.spawn(move || {
            if let Err(RecvTimeoutError::Timeout) = watched.recv_timeout(WATCH) {
                eprintln!("the run did not end within {WATCH:?}");
                std::process::abort();
            }
        });
        // 方針がテストのスレッドに頼まないまま戻ったrunでも、runが巻き戻っても、テストのスレッドを放す
        let _release = Opens::always(vec![&asked]);
        let outcome = run(&many(2, hook, &enter), &control);
        drop(done);
        outcome
    });
    control.clear();
    let left = outcome
        .retired
        .into_iter()
        .map(|retiree| {
            let mut ctx = retiree.retired.expect("every worker retires its ctx");
            ctx.reclaim();
            ctx.leaks().values().sum::<u64>()
        })
        .sum();
    (outcome.stop, outcome.exit, left)
}

/// 外から立てたENDは理由にならず、どのworkerも止まりを記録しない。worker 0の根は終わっていないので、runはworker 0の
/// 内部の誤りで終わり、確かめも片付けもしない。止まったrunと同じく、継続とその中の閉包はヒープに残る
/// (docs/spec/scheduler.mdの「runの終わり」)。
#[test]
fn a_foreign_end_with_a_task_suspended_on_objects_fails_the_run() {
    assert_eq!(
        a_foreign_end(true, |control| control.end_run()),
        (stopped(0, internal(ENDED_OUTSIDE)), None, LEFT)
    );
}

/// 待つタスクが物体を持たなくても、外から立てたENDのrunは同じ内部の誤りで終わる。ヒープには何も残らない。
#[test]
fn a_foreign_end_with_a_task_suspended_on_immediates_fails_the_run() {
    assert_eq!(
        a_foreign_end(false, |control| control.end_run()),
        (stopped(0, internal(ENDED_OUTSIDE)), None, 0)
    );
}

/// 外から立てたENDで終わったrunの内部の誤り。
const ENDED_OUTSIDE: &str = "a run was ended from outside";

/// 外から書いた終了コードだけでは、どのworkerもループを出ない。runは待つタスクを残したまま進み、デッドロックで止まる。
/// 終了コードはそのまま戻る。止まったrunは片付けないので、継続と閉包はヒープに数えられたまま残る。
#[test]
fn a_foreign_exit_code_with_a_task_suspended_does_not_end_the_run() {
    let ended = a_foreign_end(true, |control| {
        control.exit(7);
    });
    assert_eq!(
        ended,
        (stopped(0, Cause::Fault(RunFault::Deadlock)), Some(7), LEFT)
    );
}

/// 外から終了コードを書いてENDを立てると、runは`exit`で終わったrunと同じく、止まりなしに終了コードを持って終わる。
/// 終了コードで終わったrunは片付けないので、継続と閉包は残る。
#[test]
fn a_foreign_exit_code_and_end_with_a_task_suspended_end_the_run() {
    let ended = a_foreign_end(true, |control| {
        control.exit(7);
        control.end_run();
    });
    assert_eq!(ended, (None, Some(7), LEFT));
}

/// 片付けなかったrunに残る物体の数。継続と、その欄の物体 (閉包か貸した物体) である。
const LEFT: u64 = 2;

/// 貸す`Raw`の物体の要素の数。ブロックは小さいブロックの語数を超えるので、物体は大きい物体のページに載る。
const LENT: usize = 128;

/// 落としたスレッドを書く留め。
struct Pinned {
    _pin: PagePin,
    dropped_on: Arc<Mutex<Option<ThreadId>>>,
}

impl Drop for Pinned {
    fn drop(&mut self) {
        *self.dropped_on.lock().unwrap() = Some(thread::current().id());
    }
}

/// 仕事が持つもの。貸した物体の要素0の位置と、そのページの留めである。
struct Lent {
    at: *mut u64,
    _pin: Pinned,
}

// SAFETY: 仕事が戻るまで、その位置から読み書きするのは仕事だけで、留めたページの中だけである。
unsafe impl Send for Lent {}

/// `Pool`とテストが分け合う状態。
#[derive(Default)]
struct PoolState {
    /// 走っていて、見捨てていない仕事の数。
    running: usize,
    /// 保留の鍵と、完了をまだ集めていない鍵。
    keys: Vec<OpKey>,
    done: Vec<Completion>,
    rung: bool,
    abandoned: bool,
}

#[derive(Default)]
struct PoolShared {
    state: Mutex<PoolState>,
    ring: Condvar,
    threads: Mutex<Vec<JoinHandle<()>>>,
    quiesced: AtomicBool,
}

/// 受け付けたプールの仕事を、すぐにそれぞれのスレッドで走らせるdriver。静止は走っている仕事をすべてその場で見捨て、
/// それを保留に数えない。runの仕事の予算を過ぎた本物のdriverと同じである (docs/spec/scheduler.mdの「プールの仕事」)。
/// 見捨てた仕事の遅れた答えは、そのスレッドで落とす。`wait`は完了が届くか、wakerが鳴ると戻る。
struct Pool {
    shared: Arc<PoolShared>,
    bin: Arc<HandleBin>,
}

/// `Pool`の`wait`を起こすwaker。
struct Ring(Arc<PoolShared>);

impl IoWaker for Ring {
    fn wake(&self) {
        self.0.state.lock().unwrap().rung = true;
        self.0.ring.notify_all();
    }
}

impl IoDriver for Pool {
    fn now(&self) -> Duration {
        Duration::ZERO
    }

    fn wait(&mut self, deadline_ms: Option<u64>) -> io::Result<bool> {
        let mut state = self.shared.state.lock().unwrap();
        if deadline_ms != Some(0) {
            if deadline_ms.is_none() && state.running == 0 && state.done.is_empty() && !state.rung {
                return Ok(false);
            }
            while state.done.is_empty() && !state.rung {
                match deadline_ms {
                    // 時刻はいつも0なので、期限は今からのミリ秒である
                    Some(ms) if ms != u64::MAX => {
                        let (next, timeout) = self
                            .shared
                            .ring
                            .wait_timeout(state, Duration::from_millis(ms))
                            .unwrap();
                        state = next;
                        if timeout.timed_out() {
                            break;
                        }
                    }
                    _ => state = self.shared.ring.wait(state).unwrap(),
                }
            }
        }
        state.rung = false;
        Ok(true)
    }

    fn submit(&mut self, key: OpKey, op: Op) -> Submit {
        let Op::Job(job) = op else {
            unreachable!("the pool driver takes only jobs")
        };
        {
            let mut state = self.shared.state.lock().unwrap();
            // `Fake`と同じく、保留の鍵か完了をまだ集めていない鍵を断るので、このdriverもR-3を守る
            assert!(
                !state.keys.contains(&key),
                "a pending key is submitted again"
            );
            state.keys.push(key);
            state.running += 1;
        }
        let shared = self.shared.clone();
        let thread = thread::spawn(move || {
            let answer = job();
            let mut state = shared.state.lock().unwrap();
            if state.abandoned {
                drop(state);
                drop(answer);
                return;
            }
            state.running -= 1;
            state.done.push(Completion {
                key,
                result: Ok(Done::Job(answer)),
                cancelled: false,
            });
            shared.ring.notify_all();
        });
        self.shared.threads.lock().unwrap().push(thread);
        Submit::Pending
    }

    fn cancel(&mut self, _key: OpKey) {}

    fn completions(&mut self, out: &mut Vec<Completion>) {
        let mut state = self.shared.state.lock().unwrap();
        let state = &mut *state;
        state
            .keys
            .retain(|key| state.done.iter().all(|c| c.key != *key));
        out.append(&mut state.done);
    }

    fn pending(&self) -> usize {
        let state = self.shared.state.lock().unwrap();
        state.running + state.done.len()
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        Arc::new(Ring(self.shared.clone()))
    }

    fn bin(&self) -> Arc<HandleBin> {
        self.bin.clone()
    }

    fn close(&mut self, _handle: IoHandle) {}

    fn adopt(&mut self, _res: RawResource) -> io::Result<IoHandle> {
        Err(io::Error::other("the pool driver adopts nothing"))
    }

    fn pipe(&mut self, _parent_reads: bool) -> io::Result<PipePair> {
        Err(io::Error::other("the pool driver makes no pipes"))
    }

    fn quiesce(&mut self, _jobs: Duration) {
        self.shared.quiesced.store(true, Ordering::SeqCst);
        let mut state = self.shared.state.lock().unwrap();
        state.abandoned = true;
        state.running = 0;
        state.keys.clear();
        state.done.clear();
    }
}

/// 継続に物体を持つタスクが、その物体に留めを通して書くプールの仕事を待つ間に、外から立てたENDでrunが終わる。タスクは
/// 最後のworkerにある。静止は走っている仕事を見捨て、runは内部の誤りで終わって何も片付けないので、継続と貸した物体は
/// ヒープに残り、そのヒープは仕事がまだ走っている間に落ちる。ヒープを落とすことはペイロードに書かず、留めは仕事が
/// 自分のスレッドで落とすまでページを残す (docs/spec/object-model.mdの「`unsafe`の核」のT16と「ページの留め」)。
/// `driver`はworker 0に渡すdriverである。
fn a_foreign_end_with_a_pinned_job(config: &RunConfig, driver: Option<Box<dyn IoDriver>>) {
    let control = config.control.clone();
    let last = control.limits().workers as u32 - 1;
    let (parked, asked, raised) = (AtomicBool::new(false), Latch::default(), Latch::default());
    let (writing, go, ended) = (
        Arc::new(Latch::default()),
        Arc::new(Latch::default()),
        Arc::new(Latch::default()),
    );
    let (kept, landed) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let (ran_on, dropped_on) = (
        Arc::new(Mutex::new(None::<ThreadId>)),
        Arc::new(Mutex::new(None::<ThreadId>)),
    );
    let page = Mutex::new(0usize);
    let hook = Hook::new(|k, point| {
        if k == last && matches!(point, Point::Kernel(_)) && parked.swap(false, Ordering::SeqCst) {
            asked.open();
            raised.wait();
        }
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_on(core, ctx, scope, last);
            }
            Item::Entry(entry) => {
                assert_eq!(core.index(), last);
                started(core, entry.cell);
                // SAFETY: このファイルの頭の約束による。物体と継続はこの項がタスクのIDの下で作る。物体の唯一の参照は
                // 継続の欄へ、継続の唯一の参照は待ちへ移る。
                let (k, at, pin) = unsafe {
                    let heap = ctx.heap_mut();
                    let w = heap.alloc_unboxed(LENT, 0, false);
                    let at = heap.unboxed_ptr_mut(w).unwrap();
                    let pin = heap.pin(w).unwrap().expect("a large object is pinned");
                    let k = heap.alloc_data(0, 1, 0, false);
                    heap.set_field(k, layout::data_first(1, false), w).unwrap();
                    (k, at, pin)
                };
                *page.lock().unwrap() = at.addr();
                let lent = Lent {
                    at,
                    _pin: Pinned {
                        _pin: pin,
                        dropped_on: dropped_on.clone(),
                    },
                };
                let (writing, go, ended) = (writing.clone(), go.clone(), ended.clone());
                let (kept, landed, ran_on) = (kept.clone(), landed.clone(), ran_on.clone());
                let job = move || {
                    // 欄ごとに捕まえると生のポインタだけが移り、閉包が`Send`でなくなるので、包みごと移す
                    let lent = lent;
                    let at = lent.at;
                    let pass = |base: u64| {
                        // SAFETY: `Lent`の`Send`の約束による。位置は留めたページの中の要素の範囲である。
                        (0..LENT).for_each(|i| unsafe { at.add(i).write(base + i as u64) })
                    };
                    let all = |base: u64| {
                        // SAFETY: `pass`と同じである。
                        (0..LENT).all(|i| unsafe { at.add(i).read() } == base + i as u64)
                    };
                    *ran_on.lock().unwrap() = Some(thread::current().id());
                    pass(1);
                    writing.open();
                    go.wait();
                    // runが物体を空け、どのヒープも落とした後にも、1回目に書いたものは残っている
                    kept.store(all(1), Ordering::SeqCst);
                    pass(1 + LENT as u64);
                    landed.store(all(1 + LENT as u64), Ordering::SeqCst);
                    drop(lent);
                    ended.open();
                };
                // SAFETY: `pool::submit`の`# Safety`による。留めはこの呼び出しの前にこのworkerで取った。仕事が読み書き
                // するのは留めたページの物体だけで、その参照は継続だけが持ち、ほかの誰もそれを読み書きしない。
                let token =
                    unsafe { pool::submit(core, ctx, entry.cell, JobSource::Std(0), job) }.unwrap();
                park_op_with(core, ctx, entry.cell, token, k);
                parked.store(true, Ordering::SeqCst);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is forked"),
        }
        Ok(())
    };
    // 見張りは仕事が終わるまで続ける。仕事が始まらないか終わらないrunでも、テストを止めずに落とすためである
    let (done, watched) = mpsc::channel::<()>();
    let watchdog = thread::spawn(move || {
        if let Err(RecvTimeoutError::Timeout) = watched.recv_timeout(WATCH) {
            eprintln!("the run or its job did not end within {WATCH:?}");
            std::process::abort();
        }
    });
    let outcome = std::thread::scope(|scope| {
        // ENDは、タスクが待ち始め、仕事が書き始めた後に立てる
        scope.spawn(|| {
            asked.wait();
            writing.wait();
            control.end_run();
            raised.open();
        });
        // 仕事が書き始める前にrunが戻っても、ENDを立てるスレッドを放す
        let _release = Opens::always(vec![&asked, &writing]);
        run_config(&many(last as usize + 1, hook, &enter), config, driver)
    });
    control.clear();
    let left: u64 = outcome
        .retired
        .into_iter()
        .map(|retiree| {
            let mut ctx = retiree.retired.expect("every worker retires its ctx");
            ctx.reclaim();
            ctx.leaks().values().sum::<u64>()
        })
        .sum();
    assert_eq!(
        (outcome.stop, outcome.exit, left),
        (stopped(0, internal(ENDED_OUTSIDE)), None, LEFT)
    );
    // 仕事はまだ`go`を待っている。どのヒープも落とした後も、留めがページを残している
    let page = *page.lock().unwrap();
    assert!(PagePin::parked(page));
    go.open();
    ended.wait();
    drop(done);
    watchdog.join().unwrap();
    // 重みがあるのは`kept`である。`landed`は仕事が同じスレッドで書いた直後に読むので、2回目の書き込みが生きた記憶に
    // 届いたことを確かめるのはMiriとASanである
    assert!(kept.load(Ordering::SeqCst));
    assert!(landed.load(Ordering::SeqCst));
    let ran_on = *ran_on.lock().unwrap();
    assert!(ran_on.is_some_and(|ran_on| ran_on != thread::current().id()));
    assert_eq!(*dropped_on.lock().unwrap(), ran_on);
    assert!(!PagePin::parked(page));
}

/// 渡されたdriverを持つworkerが1つのrun。driverは静止で仕事を見捨てる。
#[test]
fn a_foreign_end_fails_a_run_waiting_on_a_pinned_job() {
    let pool = Arc::new(PoolShared::default());
    let driver = Box::new(Pool {
        shared: pool.clone(),
        bin: Arc::default(),
    });
    a_foreign_end_with_a_pinned_job(
        &RunConfig::new(Clock::virtual_time()).with_control(control(1)),
        Some(driver),
    );
    assert!(pool.quiesced.load(Ordering::SeqCst));
    for thread in std::mem::take(&mut *pool.threads.lock().unwrap()) {
        thread.join().unwrap();
    }
}

/// 本物の時計の、workerが2つのrun。worker 1のdriverは静止で仕事の予算を待ってから仕事を見捨てる。物体は持ち主で
/// ないworkerのヒープに残り、そのヒープとともに落ちる。
#[test]
#[cfg_attr(miri, ignore = "the real driver makes OS calls Miri does not support")]
fn a_foreign_end_fails_a_run_waiting_on_a_pinned_job_on_another_worker() {
    let config = RunConfig::new(Clock::real())
        .with_control(control(2))
        .with_job_budget(Duration::from_millis(5));
    a_foreign_end_with_a_pinned_job(&config, None);
}
