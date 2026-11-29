//! 分かれた席。worker 0は自分のスレッドで、メインのworkerは呼ぶスレッドでその`Park`とともに動く (docs/spec/runtime.mdの
//! 「メインのworker」「メインのworkerの待ち」)。

// SAFETY: このファイルの`unsafe`の呼び出しは、項の`cells`の呼び出しと`WorkerCore::here`、`fork::fork_cell`と項が自分の
// `Ctx`で行う取り戻し、`Scripts`に渡すテストのfactoryの`on_worker`、呼ぶスレッドの塞ぎを局所の集合に読むだけの
// `pthread_sigmask`である。項は`Here`を、借りた核と`Ctx`の上の`cells`の関数にだけ渡し、置く語は即値である。

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, ThreadId};
use std::time::Duration;

use eml_rt::{Checked, Control, Ctx, IoWaker, Word};
use eml_sched::cells::{CellRef, WOKE};
use eml_sched::core::WorkerCore;
use eml_sched::error::RunFault;
use eml_sched::exec::{Halt, Place};
use eml_sched::job::{EntryKind, Item, Root};
use eml_sched::park::{Park, ParkFactory, Pending, Progress};
use eml_sched::policy::Point;
use eml_sched::run::{Cause, Stopped};
use eml_steps::Label;
use eml_steps::idle::Effect as Idle;
use eml_steps::plan::Step;
use eml_steps::verdict::Effect as Verdict;

use crate::support::{
    Hook, Latch, control, finish, many, open_root, park, park_with, run, run_then_wait, separate,
    spawn, spawn_placed, started, submit, take_end, wait_gate, wait_job,
};
use crate::workers::{UNSATISFIABLE, Wrapped};

/// 呼ぶスレッドの塞ぎにSIGINTがあるか。スケジューラが何も塞がない所 (unixでないか、Miri) では`None`である。
fn blocked() -> Option<bool> {
    #[cfg(all(unix, not(miri)))]
    {
        // SAFETY: このファイルの頭の約束による。
        unsafe {
            let mut set: libc::sigset_t = std::mem::zeroed();
            assert_eq!(
                libc::pthread_sigmask(libc::SIG_BLOCK, std::ptr::null(), &mut set),
                0
            );
            Some(libc::sigismember(&set, libc::SIGINT) == 1)
        }
    }
    #[cfg(not(all(unix, not(miri))))]
    None
}

/// 分かれた席のrunでは、`main`は2つのシグナルを塞がない`eml-worker-0`という名前の始めたスレッドで動き、固定したタスクは
/// 呼ぶスレッドで動く。呼ぶスレッドはrunの間それらを塞ぎ、runの後で前の塞ぎに戻る。runが数えるスレッドはworker 1..N-1の
/// ものだけである。
#[test]
fn worker_0_is_a_spawned_thread_in_a_separate_run() {
    let caller = thread::current().id();
    let seen = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        let me = thread::current();
        let at = (
            core.index(),
            me.id() == caller,
            me.name().map(str::to_string),
            blocked(),
        );
        match item {
            Item::Root(Root::Main) => {
                seen.lock().unwrap().push(("main", at));
                let scope = open_root(core);
                spawn_placed(core, ctx, scope, true);
            }
            Item::Entry(entry) => {
                seen.lock().unwrap().push(("pinned", at));
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, Hook::record(), &enter);
    let before = blocked();
    let outcome = separate(&scripts, &control(1), None);
    assert_eq!(outcome.stop, None);
    assert_eq!(blocked(), before);
    drop(scripts);
    let seen = seen.into_inner().unwrap();
    let name = thread::current().name().map(str::to_string);
    assert_eq!(
        seen,
        [
            ("main", (0, false, Some("eml-worker-0".to_string()), before)),
            ("pinned", (1, true, name, before.map(|_| true))),
        ]
    );
    let places: Vec<Place> = outcome.retired.iter().map(|r| r.place).collect();
    assert_eq!(places, [Place::Worker(0), Place::Main]);
    assert_eq!(outcome.counts.workers, 0);
}

/// 固定したタスクはメインのworkerに、ほかのタスクはworker 1..N-1に行くので、メインのworkerは固定したタスクだけを動か
/// す。
#[test]
fn the_main_worker_runs_only_pinned_tasks() {
    let ran = Mutex::new(Vec::new());
    let placed = Latch::default();
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                for pinned in [true, false, true, false] {
                    spawn_placed(core, ctx, scope, pinned);
                }
                placed.open();
            }
            Item::Entry(entry) => {
                let pinned = core.shared().lock().pinned(entry.cell).unwrap();
                ran.lock().unwrap().push((pinned, core.index()));
                started(core, entry.cell);
                // 根のスコープは最後のタスクが終わると閉じるので、根がすべてのタスクを置くまでどのタスクも終わらない
                placed.wait();
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(3, Hook::record(), &enter);
    let outcome = separate(&scripts, &control(2), None);
    assert_eq!(outcome.stop, None);
    drop(scripts);
    let mut ran = ran.into_inner().unwrap();
    ran.sort();
    assert_eq!(ran, [(false, 1), (false, 1), (true, 2), (true, 2)]);
    assert_eq!(outcome.counts.placed_tasks, 4);
}

/// 固定したタスクが出した`compute`の仕事は、メインのworkerでなくworker 0で動く。メインのworkerは仕事を取らない。
#[test]
fn a_pinned_compute_runs_off_the_main_worker() {
    let job = Mutex::new(None::<CellRef>);
    let seen = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_placed(core, ctx, scope, true);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    let submitted = submit(core, ctx, entry.cell, Word::UNIT);
                    *job.lock().unwrap() = Some(submitted);
                    wait_job(core, entry.cell, submitted, Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    let wake = core
                        .shared()
                        .lock()
                        .resumed(entry.cell, wake, false)
                        .unwrap();
                    let submitted = job.lock().unwrap().unwrap();
                    take_end(core, ctx, entry.cell, submitted);
                    seen.lock().unwrap().push(("resumed", core.index(), wake));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Job(_) => {
                core.set_end(Word::UNIT);
                seen.lock().unwrap().push(("job", core.index(), 0));
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, Hook::record(), &enter);
    let outcome = separate(&scripts, &control(1), None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [("job", 0, 0), ("resumed", 1, WOKE)]);
}

/// メインのworkerのループが最初の手順を行う前に`Park`が制御を持ち、メインのworkerが`Park`に入るのは準備のできた列が空の
/// ときだけである。最初の`Look`の前にメインのworkerに届いた3つの固定したタスクは、どれも最初の待ちの中で動く。
#[test]
fn the_park_is_entered_only_when_the_main_queue_is_empty() {
    let waits = Arc::new(AtomicU32::new(0));
    let threads = Arc::new(Threads::default());
    let factory: ParkFactory = {
        let (waits, threads) = (waits.clone(), threads.clone());
        let inner = park(move |pending| {
            waits.fetch_add(1, Ordering::SeqCst);
            run_then_wait(pending)
        });
        Arc::new(move || {
            threads.made.lock().unwrap().push(thread::current().id());
            Box::new(Watched {
                inner: inner(),
                threads: threads.clone(),
            })
        })
    };
    let placed = Latch::default();
    let first = AtomicBool::new(true);
    let hook = Hook::new(|k, point| {
        if (k, point) == (1, Point::Kernel(Label::Loop(Step::Look)))
            && first.swap(false, Ordering::SeqCst)
        {
            placed.wait();
        }
    });
    let seen = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                for _ in 0..3 {
                    spawn_placed(core, ctx, scope, true);
                }
                placed.open();
            }
            Item::Entry(entry) => {
                seen.lock().unwrap().push(waits.load(Ordering::SeqCst));
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let outcome = separate(&scripts, &control(1), Some(factory));
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [1, 1, 1]);
    let here = thread::current().id();
    assert_eq!(*threads.made.lock().unwrap(), [here]);
    assert_eq!(*threads.dropped.lock().unwrap(), [here]);
}

/// `Park`を作ったスレッドと落としたスレッド。
#[derive(Default)]
struct Threads {
    made: Mutex<Vec<ThreadId>>,
    dropped: Mutex<Vec<ThreadId>>,
}

/// 落とすときのスレッドを記録する`Park`。
struct Watched {
    inner: Box<dyn Park>,
    threads: Arc<Threads>,
}

impl Park for Watched {
    fn wait(&mut self, timeout: Option<Duration>, pending: &mut dyn Pending) -> io::Result<()> {
        self.inner.wait(timeout, pending)
    }

    fn waker(&self) -> Option<Arc<dyn IoWaker>> {
        self.inner.waker()
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        self.threads
            .dropped
            .lock()
            .unwrap()
            .push(thread::current().id());
    }
}

/// `Park`の区間より前にメインのworkerに届いた起こしは、それを起きたままにする。区間は`woken`を読み、メインのworkerは眠
/// らずにループに戻る。
#[test]
fn a_wake_before_the_main_worker_parks_keeps_it_awake() {
    let (at_park, woke) = (Latch::default(), Latch::default());
    let first = AtomicBool::new(true);
    let hook = Hook::new(|k, point| {
        if (k, point) == (1, Point::Kernel(Label::Idle(Idle::Park)))
            && first.swap(false, Ordering::Relaxed)
        {
            at_park.open();
            woke.wait();
        }
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                at_park.wait();
                core.wake(1);
                woke.open();
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, hook.clone(), &enter);
    let outcome = separate(&scripts, &control(1), None);
    assert_eq!(outcome.stop, None);
    assert_eq!(
        hook.labels(1)[..6],
        [
            Label::Loop(Step::Look),
            Label::Loop(Step::Return),
            Label::Idle(Idle::Park),
            Label::Idle(Idle::Work),
            Label::Loop(Step::Return),
            Label::Idle(Idle::Park),
        ]
    );
}

/// 鳴った数を数えるwaker。
#[derive(Default)]
struct Rings(AtomicU32);

impl IoWaker for Rings {
    fn wake(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// メインのworkerは起きたまま最初の待ちに入るので、その待ちは鳴らされる。`Park`の区間の後、待ちの前にメインのworkerに届
/// いた起こしは`Park`のwakerを鳴らすので、`Park`はそれを逃さない。
#[test]
fn a_wake_after_the_park_section_rings_the_parks_waker() {
    let rings = Arc::new(Rings::default());
    let read = Arc::new(Mutex::new(Vec::new()));
    let factory = {
        let (rings, read) = (rings.clone(), read.clone());
        let waker: Arc<dyn IoWaker> = rings.clone();
        park_with(
            move |pending| {
                read.lock().unwrap().push(rings.0.load(Ordering::SeqCst));
                match pending.run() {
                    Progress::Wait(_) => {
                        read.lock().unwrap().push(rings.0.load(Ordering::SeqCst));
                        pending.default_wait()
                    }
                    Progress::Stopping | Progress::Busy => Ok(()),
                }
            },
            Some(waker),
        )
    };
    let (asleep, woke) = (Latch::default(), Latch::default());
    let first = AtomicBool::new(true);
    let hook = Hook::new(|k, point| {
        if (k, point) == (1, Point::Kernel(Label::Idle(Idle::Sleep)))
            && first.swap(false, Ordering::Relaxed)
        {
            asleep.open();
            woke.wait();
        }
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                asleep.wait();
                core.wake(1);
                woke.open();
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let outcome = separate(&scripts, &control(1), Some(factory));
    assert_eq!(outcome.stop, None);
    assert_eq!(read.lock().unwrap()[..2], [1, 2]);
}

/// 最後にparkするメインのworkerは`running`を0にし、メインのworkerが動く間に判定が待っていたworker 0を起こす。判定はやり
/// 直してデッドロックを見つける。固定したタスクは誰も知らせないゲートで待つので、ほかにworker 0を起こすものはない。
#[test]
fn the_main_worker_parking_last_wakes_worker_0() {
    let waiting = Latch::default();
    let hook = Hook::new(|k, point| {
        if (k, point) == (0, Point::Kernel(Label::Verdict(Verdict::Wait))) {
            waiting.open();
        }
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_placed(core, ctx, scope, true);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                waiting.wait();
                let g = core.open_gate();
                wait_gate(core, entry.cell, g, Word::imm(1));
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, hook.clone(), &enter);
    let outcome = separate(&scripts, &control(1), None);
    assert_eq!(outcome.stop, deadlock());
    let labels = hook.labels(1);
    let parked = [
        Label::Idle(Idle::Park),
        Label::Idle(Idle::WakeZero),
        Label::Idle(Idle::Sleep),
    ];
    assert!(labels.windows(3).any(|w| w == parked), "{labels:?}");
    let verdicts = hook.labels(0);
    let wait = verdicts
        .iter()
        .position(|&l| l == Label::Verdict(Verdict::Wait))
        .unwrap();
    assert_eq!(verdicts[wait + 1], Label::Verdict(Verdict::Restart));
}

fn deadlock() -> Option<Stopped> {
    Some(Stopped {
        worker: 0,
        cause: Cause::Fault(RunFault::Deadlock),
    })
}

/// テストが見る、worker 0の判定の事実。判定の今の回が自分の欄を読んだかである。
#[derive(Default)]
struct Judged {
    owned: AtomicBool,
    latch: Latch,
}

impl Judged {
    /// 自分の欄を読んだ後に決めた最初の待ちかデッドロックで、latchを開く。
    fn at(&self, k: u32, point: Point) {
        match (k, point) {
            (0, Point::Kernel(Label::Verdict(Verdict::Count))) => {
                self.owned.store(false, Ordering::SeqCst)
            }
            (0, Point::Kernel(Label::Verdict(Verdict::Own))) => {
                self.owned.store(true, Ordering::SeqCst)
            }
            (0, Point::Kernel(Label::Verdict(Verdict::Wait | Verdict::Deadlock)))
                if self.owned.load(Ordering::SeqCst) =>
            {
                self.latch.open()
            }
            _ => {}
        }
    }
}

/// `Park`が`holds`を立てている間、どのworkerも眠り、どのタスクも待つと知った判定は、デッドロックを報告せずに待つ。その
/// 後`Park`の知らせがタスクを起こし、runは終わる。
#[test]
fn a_holding_park_defers_the_verdict() {
    let judged = Arc::new(Judged::default());
    let gate = Arc::new(Mutex::new(None::<i64>));
    let factory = {
        let (judged, gate) = (judged.clone(), gate.clone());
        let first = AtomicBool::new(true);
        park(move |pending| {
            if !first.swap(false, Ordering::SeqCst) {
                return run_then_wait(pending);
            }
            pending.set_holds(true);
            assert!(matches!(pending.run(), Progress::Wait(_)));
            judged.latch.wait();
            let g = gate.lock().unwrap().expect("the task waits on its gate");
            pending.poke(g);
            pending.set_holds(false);
            run_then_wait(pending)
        })
    };
    let hook = Hook::new({
        let judged = judged.clone();
        move |k, point| judged.at(k, point)
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    let g = core.open_gate();
                    wait_gate(core, entry.cell, g, Word::imm(1));
                    *gate.lock().unwrap() = Some(g);
                }
                EntryKind::Resume { wake } => {
                    core.shared()
                        .lock()
                        .resumed(entry.cell, wake, false)
                        .unwrap();
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, hook.clone(), &enter);
    let outcome = separate(&scripts, &control(1), Some(factory));
    assert_eq!(outcome.stop, None);
    assert!(!hook.labels(0).contains(&Label::Verdict(Verdict::Deadlock)));
}

/// `Park`の中から`holds`を下ろすと、それを待っていた判定のworker 0が起きる。メインのworkerが`Park`で眠る間に、判定はや
/// り直してデッドロックを見つける。
#[test]
fn lowering_holds_in_the_park_wakes_worker_0() {
    let judged = Arc::new(Judged::default());
    let factory = {
        let judged = judged.clone();
        let first = AtomicBool::new(true);
        park(move |pending| {
            if !first.swap(false, Ordering::SeqCst) {
                return run_then_wait(pending);
            }
            pending.set_holds(true);
            assert!(matches!(pending.run(), Progress::Wait(_)));
            judged.latch.wait();
            pending.set_holds(false);
            run_then_wait(pending)
        })
    };
    let hook = Hook::new({
        let judged = judged.clone();
        move |k, point| judged.at(k, point)
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                let g = core.open_gate();
                wait_gate(core, entry.cell, g, Word::imm(1));
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let outcome = separate(&scripts, &control(1), Some(factory));
    assert_eq!(outcome.stop, deadlock());
}

/// メインのworkerのものも含め、すべてのworkerの`Ctx`ができる前に動く項はない。
#[test]
fn every_ctx_exists_before_the_first_item() {
    let made = [AtomicBool::new(false), AtomicBool::new(false)];
    let enter = |_: &mut WorkerCore<Hook>, _: &mut _, item| {
        if item == Item::Root(Root::Main) {
            assert!(made.iter().all(|flag| flag.load(Ordering::Relaxed)));
        }
        Ok(())
    };
    // メインのworkerは旗を遅れて立てる。worker 0が動こうとした後で、さらに100回yieldした後である
    let late = Latch::default();
    let before = |place: Place| {
        let k = match place {
            Place::Worker(k) => k as usize,
            Place::Main => {
                late.wait();
                for _ in 0..100 {
                    thread::yield_now();
                }
                1
            }
        };
        made[k].store(true, Ordering::Relaxed);
        if k == 0 {
            late.open();
        }
    };
    let mut scripts = Wrapped::new(many(2, Hook::record(), &enter));
    scripts.before = &before;
    let outcome = separate(&scripts, &control(1), None);
    assert_eq!(outcome.stop, None);
}

/// ただ1つのタスクが誰も知らせないゲートで待つrunの、メインのworkerの`Park`。
fn a_run_of_a_waiting_task(
    factory: ParkFactory,
) -> eml_sched::sequence::Outcome<Option<Ctx<Checked>>> {
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                let g = core.open_gate();
                wait_gate(core, entry.cell, g, Word::imm(1));
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, Hook::record(), &enter);
    separate(&scripts, &control(1), Some(factory))
}

fn park_fault(what: &str) -> Option<Stopped> {
    Some(Stopped {
        worker: 1,
        cause: Cause::Fault(RunFault::Park(what.to_string())),
    })
}

/// `Park`の待ちが返す誤りは、メインのworkerが記録する`RunFault::Park`でrunを終える。
#[test]
fn an_error_of_the_park_ends_the_run() {
    let outcome = a_run_of_a_waiting_task(park(|_| Err(io::Error::other("the toolkit is gone"))));
    assert_eq!(outcome.stop, park_fault("the toolkit is gone"));
    assert_eq!(outcome.retired.len(), 2);
}

/// `Park`の待ちのpanicはrunの外に出ない。メインのworkerはそれを`RunFault::Park`として記録し、runは終わる。
#[test]
fn a_panicking_park_ends_the_run() {
    let outcome = a_run_of_a_waiting_task(park(|_| panic!("the toolkit panicked")));
    assert_eq!(outcome.stop, park_fault("the park panicked"));
    assert_eq!(outcome.retired.len(), 2);
}

/// 落とすときにpanicする`Park`。そのpanicは、メインのworkerのループの後に呼ぶスレッドで捕まえる。
struct PanicsOnDrop;

impl Park for PanicsOnDrop {
    fn wait(&mut self, _: Option<Duration>, pending: &mut dyn Pending) -> io::Result<()> {
        run_then_wait(pending)
    }

    fn waker(&self) -> Option<Arc<dyn IoWaker>> {
        None
    }
}

impl Drop for PanicsOnDrop {
    fn drop(&mut self) {
        panic!("the toolkit panicked at its end");
    }
}

/// `Park`を落とすときのpanicもrunの外に出ない。ループが終わった後に`RunFault::Park`として記録する。
#[test]
fn a_park_that_panics_in_its_drop_ends_the_run() {
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        if item == Item::Root(Root::Main) {
            let scope = open_root(core);
            spawn(core, ctx, scope);
        } else if let Item::Entry(entry) = item {
            started(core, entry.cell);
            finish(core, ctx, entry.cell);
        }
        Ok(())
    };
    let scripts = many(2, Hook::record(), &enter);
    let factory: ParkFactory = Arc::new(|| Box::new(PanicsOnDrop));
    let outcome = separate(&scripts, &control(1), Some(factory));
    assert_eq!(outcome.stop, park_fault("the park panicked when dropped"));
}

/// runのworkerへの置き方。固定したタスクはメインのworker (合わせた席ではworker 0) に、ほかのタスクはworker 1..N-1に順番
/// に (それがなければworker 0に) 行き、メインのworkerには行かない。
#[test]
fn placement_never_picks_the_main_worker() {
    let owners = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, _: &mut Ctx<Checked>, item| {
        if item == Item::Root(Root::Main) {
            let unpinned: Vec<u32> = (0..6).map(|_| core.next_owner(false)).collect();
            owners
                .lock()
                .unwrap()
                .push((core.next_owner(true), unpinned));
        }
        Ok(())
    };
    let outcome = separate(&many(4, Hook::record(), &enter), &control(3), None);
    assert_eq!(outcome.stop, None);
    let outcome = separate(&many(2, Hook::record(), &enter), &control(1), None);
    assert_eq!(outcome.stop, None);
    let outcome = run(&many(2, Hook::record(), &enter), &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(
        *owners.lock().unwrap(),
        [
            (3, vec![1, 2, 1, 2, 1, 2]),
            (1, vec![0; 6]),
            (0, vec![1; 6]),
        ]
    );
}

/// worker 0を始められない分かれた席のrunは、どのfactoryも呼ばず、始められなかった誤りで終わる。
#[test]
fn worker_0_that_cannot_start_ends_the_run_before_it_begins() {
    let entered = AtomicU32::new(0);
    let enter = |_: &mut WorkerCore<Hook>, _: &mut _, _| {
        entered.fetch_add(1, Ordering::Relaxed);
        Ok(())
    };
    let mut scripts = Wrapped::new(many(2, Hook::record(), &enter));
    scripts.stack = |place| (place == Place::Worker(0)).then_some(UNSATISFIABLE);
    let before = blocked();
    let control = control(1);
    let outcome = separate(&scripts, &control, None);
    assert!(
        matches!(
            &outcome.stop,
            Some(Stopped { worker: 0, cause: Cause::Fault(RunFault::Driver(what)) })
                if what.starts_with("cannot start a thread: ")
        ),
        "{:?}",
        outcome.stop
    );
    assert!(outcome.retired.is_empty());
    assert_eq!(scripts.calls.load(Ordering::Relaxed), 0);
    assert_eq!(entered.load(Ordering::Relaxed), 0);
    assert_eq!(blocked(), before);
    for k in 0..2 {
        assert_eq!(control.worker_bits(k) & eml_rt::Control::END, 0);
    }
}

/// `Stopping`まで`run`を呼び、呼び出しの間は既定の待ちで待つ`Park`。
fn run_until_stopping(pending: &mut dyn Pending) {
    while let Progress::Wait(_) = pending.run() {
        pending.default_wait().unwrap();
    }
}

/// `factory`の下で、ただ1つのタスクが終わるrun。
fn a_run_of_a_task_that_finishes(factory: ParkFactory) -> Option<Stopped> {
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        if item == Item::Root(Root::Main) {
            let scope = open_root(core);
            spawn(core, ctx, scope);
        } else if let Item::Entry(entry) = item {
            started(core, entry.cell);
            finish(core, ctx, entry.cell);
        }
        Ok(())
    };
    let scripts = many(2, Hook::record(), &enter);
    separate(&scripts, &control(1), Some(factory)).stop
}

/// `run`が`Stopping`と答えた後に`Park`の待ちが返す誤りも、`RunFault::Park`でrunを終える。
#[test]
fn an_error_of_the_park_after_stopping_ends_the_run() {
    let stop = a_run_of_a_task_that_finishes(park(|pending| {
        run_until_stopping(pending);
        Err(io::Error::other("late error"))
    }));
    assert_eq!(stop, park_fault("late error"));
}

/// `run`が`Stopping`と答えた後の`Park`の待ちのpanicも、`RunFault::Park`でrunを終える。
#[test]
fn a_panicking_park_after_stopping_ends_the_run() {
    let stop = a_run_of_a_task_that_finishes(park(|pending| {
        run_until_stopping(pending);
        panic!("late panic")
    }));
    assert_eq!(stop, park_fault("the park panicked"));
}

/// 落とされたときに、そのフレームがpanicで巻き戻されたかを記録する。
struct Unwound<'a>(&'a AtomicBool);

impl Drop for Unwound<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            self.0.store(true, Ordering::SeqCst);
        }
    }
}

/// `Stopping`の後も`run`を呼び続ける`Park`は、どのビルドでも毎回`Stopping`を受け、そのフレームは巻き戻されない。終わり
/// を遅らせるだけである。
#[test]
fn a_park_that_ignores_stopping_only_delays_the_end() {
    let unwound = Arc::new(AtomicBool::new(false));
    let factory = {
        let unwound = unwound.clone();
        park(move |pending| {
            let _guard = Unwound(&unwound);
            run_until_stopping(pending);
            for _ in 0..200 {
                assert!(matches!(pending.run(), Progress::Stopping));
            }
            Ok(())
        })
    };
    let stop = a_run_of_a_task_that_finishes(factory);
    assert!(!unwound.load(Ordering::SeqCst));
    assert_eq!(stop, None);
}

/// `Park`が待てるwaker。鳴らすと旗が立ち、待ちがその旗を取る。
#[derive(Default)]
struct Bell {
    rung: Mutex<bool>,
    ring: Condvar,
}

impl Bell {
    fn wait(&self) {
        let mut rung = self.rung.lock().unwrap();
        while !*rung {
            rung = self.ring.wait(rung).unwrap();
        }
        *rung = false;
    }

    fn clear(&self) {
        *self.rung.lock().unwrap() = false;
    }
}

impl IoWaker for Bell {
    fn wake(&self) {
        *self.rung.lock().unwrap() = true;
        self.ring.notify_all();
    }
}

/// 既定の待ちを使わず、自分のwakerだけで待つ`Park`。最初の`run`が`Wait`と答えたとき、メインのworkerは眠っている。`Park`
/// は鈴を下ろして`asleep`を開くので、その後で`Park`にまた`run`を呼ばせるのは鳴らすことだけである。
fn bell_park(asleep: Arc<Latch>) -> ParkFactory {
    let bell = Arc::new(Bell::default());
    let waker: Arc<dyn IoWaker> = bell.clone();
    let first = AtomicBool::new(true);
    park_with(
        move |pending| {
            loop {
                match pending.run() {
                    Progress::Wait(_) => {
                        if first.swap(false, Ordering::SeqCst) {
                            bell.clear();
                            asleep.open();
                        }
                        bell.wait();
                    }
                    Progress::Stopping | Progress::Busy => return Ok(()),
                }
            }
        },
        Some(waker),
    )
}

/// wakerだけで待つ`Park`でメインのworkerが眠っている間にメインのworkerに置いたタスクは、そのwakerを鳴らし、タスク
/// は動く。
#[test]
fn a_task_placed_on_the_sleeping_main_worker_rings_the_parks_waker() {
    let asleep = Arc::new(Latch::default());
    let scope = Mutex::new(None::<CellRef>);
    let ran = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let root = open_root(core);
                *scope.lock().unwrap() = Some(root);
                spawn(core, ctx, root);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                if core.index() == 0 {
                    asleep.wait();
                    let root = scope.lock().unwrap().unwrap();
                    spawn_placed(core, ctx, root, true);
                } else {
                    ran.lock().unwrap().push(core.index());
                }
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, Hook::record(), &enter);
    let outcome = separate(&scripts, &control(1), Some(bell_park(asleep.clone())));
    assert_eq!(outcome.stop, None);
    assert_eq!(*ran.lock().unwrap(), [1]);
}

/// runの終わりは、wakerだけで待つ`Park`のwakerを鳴らすので、メインのworkerはループを出る。
#[test]
fn the_end_of_the_run_rings_the_parks_waker() {
    let asleep = Arc::new(Latch::default());
    let enter = |_: &mut WorkerCore<Hook>, _: &mut Ctx<Checked>, item| {
        if item == Item::Root(Root::Main) {
            asleep.wait();
        }
        Ok(())
    };
    let scripts = many(2, Hook::record(), &enter);
    let outcome = separate(&scripts, &control(1), Some(bell_park(asleep.clone())));
    assert_eq!(outcome.stop, None);
}

/// テストが構えた後、初めて鳴らされたときにpanicするwaker。
#[derive(Default)]
struct Tripwire {
    armed: AtomicBool,
}

impl IoWaker for Tripwire {
    fn wake(&self) {
        if self.armed.swap(false, Ordering::SeqCst) {
            panic!("the toolkit's waker failed");
        }
    }
}

/// 眠っているメインのworkerに置いた固定したタスクが`Park`のwakerを鳴らし、wakerがpanicすると、そのpanicは鳴らした所で
/// 捕まえ、メインのworkerに記録する。鳴らしたworkerはそのまま進み、runはENDで終わる。
#[test]
fn a_waker_that_panics_when_rung_is_recorded_and_the_ringer_goes_on() {
    let asleep = Arc::new(Latch::default());
    let tripwire = Arc::new(Tripwire::default());
    let factory = {
        let asleep = asleep.clone();
        let first = AtomicBool::new(true);
        let waker: Arc<dyn IoWaker> = tripwire.clone();
        park_with(
            move |pending| match pending.run() {
                Progress::Wait(_) => {
                    if first.swap(false, Ordering::SeqCst) {
                        asleep.open();
                    }
                    pending.default_wait()
                }
                Progress::Stopping | Progress::Busy => Ok(()),
            },
            Some(waker),
        )
    };
    let went_on = AtomicBool::new(false);
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                asleep.wait();
                tripwire.armed.store(true, Ordering::SeqCst);
                let root = open_root(core);
                spawn_placed(core, ctx, root, true);
                went_on.store(true, Ordering::SeqCst);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let control = control(1);
    let scripts = many(2, Hook::record(), &enter);
    let outcome = separate(&scripts, &control, Some(factory));
    assert!(went_on.load(Ordering::SeqCst));
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 1,
            cause: Cause::Fault(RunFault::Park("the park's waker panicked".to_string())),
        })
    );
    assert_eq!(outcome.retired.len(), 2);
    for k in 0..2 {
        assert_eq!(control.worker_bits(k) & Control::END, 0, "worker {k}");
    }
}

/// 何も起きていないのにまた`run`を呼ぶ`Park`は、メインのworkerを眠らせたままにする。2回目の`run`は`Wait`と答え、メイン
/// のworkerは手順を行わない。
#[test]
fn a_park_that_runs_with_nothing_new_leaves_the_main_worker_asleep() {
    let held = Arc::new(Latch::default());
    let hook = Hook::record();
    let between = Arc::new(Mutex::new(None::<(Vec<Label>, Vec<Label>)>));
    let factory = {
        let (held, hook, between) = (held.clone(), hook.clone(), between.clone());
        let first = AtomicBool::new(true);
        park(move |pending| {
            if !first.swap(false, Ordering::SeqCst) {
                return run_then_wait(pending);
            }
            assert!(matches!(pending.run(), Progress::Wait(None)));
            let once = hook.labels(1);
            assert!(matches!(pending.run(), Progress::Wait(None)));
            let twice = hook.labels(1);
            *between.lock().unwrap() = Some((once, twice));
            held.open();
            pending.default_wait()
        })
    };
    let enter = |_: &mut WorkerCore<Hook>, _: &mut Ctx<Checked>, item| {
        if item == Item::Root(Root::Main) {
            held.wait();
        }
        Ok(())
    };
    let scripts = many(2, hook.clone(), &enter);
    let outcome = separate(&scripts, &control(1), Some(factory));
    assert_eq!(outcome.stop, None);
    let (once, twice) = between.lock().unwrap().take().unwrap();
    assert_eq!(once.last(), Some(&Label::Idle(Idle::Sleep)));
    assert_eq!(once, twice);
}

/// wakerがpanicし、落とすときにもpanicする`Park`。
struct BrokenWaker;

impl Park for BrokenWaker {
    fn wait(&mut self, _: Option<Duration>, pending: &mut dyn Pending) -> io::Result<()> {
        run_then_wait(pending)
    }

    fn waker(&self) -> Option<Arc<dyn IoWaker>> {
        panic!("the toolkit has no waker")
    }
}

impl Drop for BrokenWaker {
    fn drop(&mut self) {
        panic!("the toolkit panicked at its end");
    }
}

/// factoryがpanicするか、`Park`のwakerがpanicする (落とすときにもpanicする) ので`Park`を作れないrunは、何も始めない。
/// workerのfactoryは呼ばれず、何も`Retired`に残らない。
#[test]
fn a_park_that_cannot_be_made_starts_nothing() {
    let refused = Some(Stopped {
        worker: 1,
        cause: Cause::Fault(RunFault::Park("the park could not be made".to_string())),
    });
    let enter = |_: &mut WorkerCore<Hook>, _: &mut Ctx<Checked>, _| Ok(());
    let panics: ParkFactory = Arc::new(|| panic!("the toolkit cannot start"));
    let broken: ParkFactory = Arc::new(|| Box::new(BrokenWaker));
    for factory in [panics, broken] {
        let scripts = Wrapped::new(many(2, Hook::record(), &enter));
        let outcome = separate(&scripts, &control(1), Some(factory));
        assert_eq!(outcome.stop, refused);
        assert!(outcome.retired.is_empty());
        assert_eq!(scripts.calls.load(Ordering::Relaxed), 0);
    }
}

/// 最初の待ちはすぐに戻り、落とすときにpanicする`Park`。
struct ReturnsThenPanicsOnDrop(bool);

impl Park for ReturnsThenPanicsOnDrop {
    fn wait(&mut self, _: Option<Duration>, pending: &mut dyn Pending) -> io::Result<()> {
        if std::mem::replace(&mut self.0, false) {
            return Ok(());
        }
        run_then_wait(pending)
    }

    fn waker(&self) -> Option<Arc<dyn IoWaker>> {
        None
    }
}

impl Drop for ReturnsThenPanicsOnDrop {
    fn drop(&mut self) {
        panic!("the toolkit panicked at its end");
    }
}

/// `Pending`の呼び出しの外でのメインのworkerのループのpanicは、`Park`を落とすときのpanicに勝つ。ループのpanicを先に記録
/// するからである。
#[test]
fn a_loop_panic_wins_over_a_panic_of_the_parks_drop() {
    let reached = Latch::default();
    let hook = Hook::new(|k, point| {
        if (k, point) == (1, Point::Kernel(Label::Idle(Idle::Park))) {
            reached.open();
            panic!("the main worker's loop panicked");
        }
    });
    // メインのworkerのループがpanicするまで`main`は終わらないので、runの終わりが先に来ることはない
    let enter = |_: &mut WorkerCore<Hook>, _: &mut Ctx<Checked>, item| {
        if item == Item::Root(Root::Main) {
            reached.wait();
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let factory: ParkFactory = Arc::new(|| Box::new(ReturnsThenPanicsOnDrop(true)));
    let outcome = separate(&scripts, &control(1), Some(factory));
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 1,
            cause: Cause::Fault(RunFault::Internal("a worker thread panicked")),
        })
    );
}

/// 落とすときにpanicするwaker。
struct PanicsWhenDropped;

impl IoWaker for PanicsWhenDropped {
    fn wake(&self) {}
}

impl Drop for PanicsWhenDropped {
    fn drop(&mut self) {
        panic!("the waker panicked when dropped");
    }
}

/// 自分のwakerへの参照を持たない`Park`。
struct LendsItsWaker;

impl Park for LendsItsWaker {
    fn wait(&mut self, _: Option<Duration>, pending: &mut dyn Pending) -> io::Result<()> {
        run_then_wait(pending)
    }

    fn waker(&self) -> Option<Arc<dyn IoWaker>> {
        Some(Arc::new(PanicsWhenDropped))
    }
}

/// runが最後の参照を持つ`Park`のwakerを落とすときのpanicは、`sequence::run`の外に出ない。`RunFault::Park`として記録し、
/// どのworkerも`Retired`に残る。
#[test]
fn a_waker_that_panics_in_its_drop_does_not_leave_the_run() {
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        if item == Item::Root(Root::Main) {
            let scope = open_root(core);
            spawn(core, ctx, scope);
        } else if let Item::Entry(entry) = item {
            started(core, entry.cell);
            finish(core, ctx, entry.cell);
        }
        Ok(())
    };
    let scripts = many(2, Hook::record(), &enter);
    let factory: ParkFactory = Arc::new(|| Box::new(LendsItsWaker));
    let outcome = separate(&scripts, &control(1), Some(factory));
    assert_eq!(outcome.stop, park_fault("the park panicked when dropped"));
    assert_eq!(outcome.retired.len(), 2);
}

/// `Pending::run`の下のpanicはそこで捕まえる。workerのpanicとして記録し、`Park`のフレームは巻き戻されず、その待ちの後の
/// `run`はどれも`Stopping`と答え、`default_wait`はすぐに戻り、メインのworkerのループはpanicで終わる。
#[test]
fn a_panic_under_pending_run_does_not_cross_the_park() {
    let unwound = Arc::new(AtomicBool::new(false));
    let answers = Arc::new(Mutex::new(Vec::new()));
    let factory = {
        let (unwound, answers) = (unwound.clone(), answers.clone());
        let first = AtomicBool::new(true);
        park(move |pending| {
            if !first.swap(false, Ordering::SeqCst) {
                return run_then_wait(pending);
            }
            let _guard = Unwound(&unwound);
            let mut answers = answers.lock().unwrap();
            answers.push(matches!(pending.run(), Progress::Stopping));
            pending.poke(0);
            pending.release_gate(0);
            pending.set_holds(false);
            answers.push(matches!(pending.run(), Progress::Stopping));
            answers.push(pending.default_wait().is_ok());
            Ok(())
        })
    };
    let (panicked, reached) = (AtomicBool::new(false), Latch::default());
    let hook = Hook::new(|k, point| {
        if (k, point) == (1, Point::Kernel(Label::Idle(Idle::Park)))
            && !panicked.swap(true, Ordering::SeqCst)
        {
            reached.open();
            panic!("the main worker's park panicked");
        }
    });
    // メインのworkerがpanicするまで`main`は終わらないので、runの終わりが先に来ることはない
    let enter = |_: &mut WorkerCore<Hook>, _: &mut Ctx<Checked>, item| {
        if item == Item::Root(Root::Main) {
            reached.wait();
        }
        Ok(())
    };
    let scripts = Wrapped::new(many(2, hook, &enter));
    let outcome = separate(&scripts, &control(1), Some(factory));
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 1,
            cause: Cause::Fault(RunFault::Internal("a worker thread panicked")),
        })
    );
    assert!(!unwound.load(Ordering::SeqCst));
    assert_eq!(*answers.lock().unwrap(), [true, true, true]);
    assert_eq!(outcome.retired.len(), 2);
    // メインのworkerのループはpanicで終わり、そのcallbackはfactoryにそう返した
    let returned = scripts.returned.lock().unwrap();
    assert!(
        returned.contains(&(Place::Main, Err(Halt::Panicked))),
        "{returned:?}"
    );
}
