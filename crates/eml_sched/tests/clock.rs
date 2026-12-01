//! タイマーと時計。何も動いていないとき、worker 0は仮想の時計を次の期限まで進める。本物の時計では、各workerは自分の
//! いちばん早い期限までdriverの中で待つ (docs/spec/runtime.mdの「時計」)。

// SAFETY: このファイルの`unsafe`の呼び出しは`support`のもので、項の`cells`の呼び出しと`WorkerCore::here`である。項は
// `Here`を、借りた核と`Ctx`の上の`cells`の関数にだけ渡し、渡す語はどれも即値である。driverの`Clocked`は記憶を借りず、
// 操作を受けない。

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eml_rt::{
    Checked, Completion, Ctx, HandleBin, IoDriver, IoHandle, IoWaker, Op, OpKey, PipePair,
    RawResource, Submit, Word,
};
use eml_sched::cells::{self, CANCELLED, CellRef, MailItem, OUTCOME_OK, Shared, WOKE};
use eml_sched::config::{RunConfig, Seat};
use eml_sched::core::WorkerCore;
use eml_sched::driver::Clock;
use eml_sched::error::RunFault;
use eml_sched::job::{EntryKind, Item, Root};
use eml_sched::park::Progress;
use eml_sched::policy::{InOrder, Point, Policy};
use eml_sched::run::{Cause, Stopped};
use eml_steps::Label;
use eml_steps::idle::Effect as Idle;
use eml_steps::verdict::Effect as Verdict;

use crate::support::{
    Hook, Latch, accept, control, finish, listen, many, open_root, park, park_op, resume_io,
    run_config, separate, spawn, spawn_on, spawn_placed, started, submit, wait_gate,
};

/// このファイルのテストが行う`Advance`の数の上限。
const LIMIT: u32 = 8;

/// タスク`task`が、切り上げた今の時刻から`ms`ミリ秒、継続`k`で眠る。
pub fn sleep_for<P: Policy>(core: &mut WorkerCore<P>, task: CellRef, ms: i64, k: Word) {
    let now = core.now_ceil().unwrap();
    let run = core.shared().lock().park_time(now, ms, task, k).unwrap();
    if let Some(run) = run {
        core.schedule(run);
    }
}

/// タスク`cell`の再開。タスクに再開の印を付け、タスクが受ける起こしを返す。
pub fn resumed<P: Policy>(core: &mut WorkerCore<P>, cell: CellRef, wake: i64) -> i64 {
    core.shared().lock().resumed(cell, wake, false).unwrap()
}

/// どの地点も記録し、worker 0が時計を`LIMIT`回より多く進めたらpanicする方針。時計がタイマーに届かないrunは、回り続け
/// ずにそこで終わる。
pub fn bounded(advances: &AtomicU32) -> Hook<'_> {
    Hook::new(move |_, point| {
        if point == Point::Kernel(Label::Verdict(Verdict::Advance)) {
            let done = advances.fetch_add(1, Ordering::SeqCst);
            assert!(done < LIMIT, "the verdict advances the clock without end");
        }
    })
}

fn count(labels: &[Label], label: Label) -> usize {
    labels.iter().filter(|&&l| l == label).count()
}

/// タスクが仮想の時計で5 ms眠る。worker 0は1回の`Advance`で時計を期限まで進め、タスクは5 msに起きる。
#[test]
fn a_timer_fires_on_the_virtual_clock() {
    let advances = AtomicU32::new(0);
    let hook = bounded(&advances);
    let seen = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    seen.lock()
                        .unwrap()
                        .push(("start", core.now_floor().unwrap()));
                    sleep_for(core, entry.cell, 5, Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    assert_eq!(resumed(core, entry.cell, wake), WOKE);
                    seen.lock()
                        .unwrap()
                        .push(("woke", core.now_floor().unwrap()));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(1, hook.clone(), &enter);
    let config = RunConfig::default().with_control(control(1));
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [("start", 0), ("woke", 5)]);
    assert_eq!(count(&hook.labels(0), Label::Verdict(Verdict::Advance)), 1);
}

/// 3つのタスクが同じ期限のタイマーを登録する。最初のタスクは登録の前に譲るので、そのタイマーは最後に登録される。
/// タイマーはタスクの順ではなく、登録の順に満ちる。
#[test]
fn timers_with_one_deadline_fire_in_registration_order() {
    let advances = AtomicU32::new(0);
    let hook = bounded(&advances);
    let tasks = Mutex::new(Vec::new());
    let fired = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        let name = |cell| {
            tasks
                .lock()
                .unwrap()
                .iter()
                .position(|&t| t == cell)
                .unwrap()
        };
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                for _ in 0..3 {
                    let cell = spawn(core, ctx, scope);
                    tasks.lock().unwrap().push(cell);
                }
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    // 譲りは0 msの眠りで、輪に載せずにすぐ再開する
                    let ms = if name(entry.cell) == 0 { 0 } else { 5 };
                    sleep_for(core, entry.cell, ms, Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    resumed(core, entry.cell, wake);
                    if entry.word == Word::imm(1) && name(entry.cell) == 0 {
                        sleep_for(core, entry.cell, 5, Word::imm(2));
                    } else {
                        fired
                            .lock()
                            .unwrap()
                            .push((name(entry.cell), core.now_floor().unwrap()));
                        finish(core, ctx, entry.cell);
                    }
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(1, hook, &enter);
    let config = RunConfig::default().with_control(control(1));
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*fired.lock().unwrap(), [(1, 5), (2, 5), (0, 5)]);
}

/// worker 1のタスクが仮想の時計で眠る。worker 0はworker 1の区画の期限まで時計を進めてworker 1を起こし、worker 1は
/// 自分のタイマーを外してタスクを動かす。
#[test]
fn a_timer_on_a_peer_advances_the_virtual_clock() {
    let advances = AtomicU32::new(0);
    let bound = bounded(&advances);
    let (slept, after) = (AtomicBool::new(false), AtomicU32::new(0));
    // 判定の回数は決まっていない。ほかのworkerからの前の起こしで、driverの待ちは何も進めずに戻りうる。テストが数える
    // のは、タスクが眠った後に`Advance`があることだけである
    let hook = Hook::new(|k, point| {
        bound.at(k, point);
        if (k, point) == (0, Point::Kernel(Label::Verdict(Verdict::Advance)))
            && slept.load(Ordering::SeqCst)
        {
            after.fetch_add(1, Ordering::SeqCst);
        }
    });
    let seen = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    sleep_for(core, entry.cell, 5, Word::imm(1));
                    slept.store(true, Ordering::SeqCst);
                }
                EntryKind::Resume { wake } => {
                    assert_eq!(resumed(core, entry.cell, wake), WOKE);
                    seen.lock()
                        .unwrap()
                        .push((core.index(), core.now_floor().unwrap()));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let config = RunConfig::default().with_control(control(2));
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [(1, 5)]);
    assert!(after.load(Ordering::SeqCst) >= 1);
}

/// worker 1が仕事を動かす間、worker 0のタイマーが待っていても、worker 0は判定の中で待ち、時計を進めない。タイマーが
/// 満ちるのは仕事が終わった後だけである。
#[test]
fn the_clock_does_not_advance_while_a_job_runs() {
    let (asleep, inside, waiting) = (Latch::default(), Latch::default(), Latch::default());
    let advanced = AtomicBool::new(false);
    let advances = AtomicU32::new(0);
    let bound = bounded(&advances);
    let leaves = vec![(0, vec![&waiting]), (1, vec![&asleep, &inside])];
    let hook = Hook::opening(leaves, |k, point| match (k, point) {
        (1, Point::Kernel(Label::Idle(Idle::Sleep))) => asleep.open(),
        (0, Point::Kernel(Label::Verdict(Verdict::Wait))) => waiting.open(),
        (0, Point::Kernel(Label::Verdict(Verdict::Advance))) => {
            advanced.store(true, Ordering::SeqCst);
            bound.at(k, point);
        }
        // 仕事が動く間に時計を進めたworker 0も、待ちの後の次の地点で仕事を進ませるので、そのような誤りは止まったまま
        // にならずに表明で落ちる
        (0, _) if advanced.load(Ordering::SeqCst) => waiting.open(),
        _ => {}
    });
    let seen = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
                asleep.wait();
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    submit(core, ctx, entry.cell, Word::UNIT);
                    // worker 1が仕事を取るまでタスクは項の中にいるので、worker 0は自分の一覧からそれを取らない
                    inside.wait();
                    sleep_for(core, entry.cell, 5, Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    assert_eq!(resumed(core, entry.cell, wake), WOKE);
                    seen.lock()
                        .unwrap()
                        .push(("timer", core.index(), core.now_floor().unwrap()));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Job(job) => {
                inside.open();
                waiting.wait();
                seen.lock()
                    .unwrap()
                    .push(("job", core.index(), core.now_floor().unwrap()));
                core.set_end(job.g.into_word());
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, hook.clone(), &enter);
    let config = RunConfig::default().with_control(control(2));
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [("job", 1, 0), ("timer", 0, 5)]);
    let labels = hook.labels(0);
    let wait = labels
        .iter()
        .position(|&l| l == Label::Verdict(Verdict::Wait));
    let advance = labels
        .iter()
        .position(|&l| l == Label::Verdict(Verdict::Advance));
    assert!(wait.unwrap() < advance.unwrap());
}

/// 1つのタスクは誰も開かないゲートで待ち、もう1つは5 ms眠る。タイマーは満ちるまで判定を延ばす。その後はどのタスクも
/// タイマーなしで待つので、runはデッドロックで終わる。
#[test]
fn every_task_waiting_without_a_timer_is_a_deadlock() {
    let advances = AtomicU32::new(0);
    let hook = bounded(&advances);
    let sleeper = Mutex::new(None::<CellRef>);
    let fired = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
                *sleeper.lock().unwrap() = Some(spawn(core, ctx, scope));
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start if Some(entry.cell) == *sleeper.lock().unwrap() => {
                    started(core, entry.cell);
                    sleep_for(core, entry.cell, 5, Word::imm(1));
                }
                EntryKind::Start => {
                    started(core, entry.cell);
                    let gate = core.open_gate();
                    wait_gate(core, entry.cell, gate, Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    assert_eq!(resumed(core, entry.cell, wake), WOKE);
                    fired.lock().unwrap().push(core.now_floor().unwrap());
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => unreachable!("the root does not close"),
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(1, hook.clone(), &enter);
    let config = RunConfig::default().with_control(control(1));
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 0,
            cause: Cause::Fault(RunFault::Deadlock),
        })
    );
    assert_eq!(*fired.lock().unwrap(), [5]);
    let labels = hook.labels(0);
    let advance = labels
        .iter()
        .position(|&l| l == Label::Verdict(Verdict::Advance));
    let deadlock = labels
        .iter()
        .position(|&l| l == Label::Verdict(Verdict::Deadlock));
    assert!(advance.unwrap() < deadlock.unwrap());
}

/// タスクが誰も開かないゲートで待つ。worker 0の最初の`Own`の直前に、そのタスクの落ちたハンドルがmailに届く。判定は
/// 待っているmailを読み、デッドロックと決めずにやり直し、ループの`Inbox`がその項を取ってタスクを取り消す。
#[test]
fn mail_pending_at_the_verdict_defers_it() {
    let waiter = Mutex::new(None::<(Arc<Shared>, CellRef)>);
    let dropped = AtomicBool::new(false);
    let hook = Hook::new(|k, point| {
        if (k, point) == (0, Point::Kernel(Label::Verdict(Verdict::Own)))
            && !dropped.swap(true, Ordering::SeqCst)
        {
            // runの外のスレッドで落ちたハンドルと同じく、項はどのworkerも動いていない間にmailに届く
            let (shared, cell) = waiter.lock().unwrap().clone().unwrap();
            shared.mail.push(MailItem::HandleDropped(cell));
        }
    });
    let seen = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    let gate = core.open_gate();
                    wait_gate(core, entry.cell, gate, Word::imm(1));
                    *waiter.lock().unwrap() = Some((core.shared().clone(), entry.cell));
                }
                EntryKind::Resume { wake } => {
                    seen.lock().unwrap().push(resumed(core, entry.cell, wake));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(1, hook.clone(), &enter);
    let config = RunConfig::default().with_control(control(1));
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [CANCELLED]);
    let labels = hook.labels(0);
    let own = labels
        .iter()
        .position(|&l| l == Label::Verdict(Verdict::Own))
        .unwrap();
    assert_eq!(labels[own + 1], Label::Verdict(Verdict::Restart));
}

/// worker 1のタスクが本物の時計で5 ms眠る。worker 1はparkする前にdriverを作って自分の期限までその中で眠り、それから
/// タスクを動かす。期限より前には動かさない。テストは長さではなく順を確かめる。
#[test]
#[cfg_attr(miri, ignore = "the real driver makes OS calls Miri does not support")]
fn a_real_timer_fires_on_a_peer() {
    let deadline = AtomicU64::new(0);
    let seen = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    deadline.store(core.now_ceil().unwrap() + 5, Ordering::SeqCst);
                    sleep_for(core, entry.cell, 5, Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    assert_eq!(resumed(core, entry.cell, wake), WOKE);
                    let early = core.now_floor().unwrap() < deadline.load(Ordering::SeqCst);
                    seen.lock().unwrap().push((core.index(), early));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, InOrder, &enter);
    let config = RunConfig::default()
        .with_control(control(2))
        .with_clock(Clock::Real);
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [(1, false)]);
}

/// 渡されたdriverの上では、判定は`WaitUntil`でworker 0自身の期限まで待つ。driverは数から0.5ミリ秒進んだ時刻に自分で
/// 答え、数を各待ちの期限へ進め、期限のない待ちではpanicする。タスクは切り上げた今の1で登録するので期限は6で、切り捨てた
/// 今の6で再開する。
#[test]
fn an_injected_driver_wakes_worker_0_at_its_own_deadline() {
    let (driver, waits) = Clocked::make();
    let seen = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    sleep_for(core, entry.cell, 5, Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    assert_eq!(resumed(core, entry.cell, wake), WOKE);
                    seen.lock().unwrap().push(core.now_floor().unwrap());
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let hook = Hook::record();
    let scripts = many(1, hook.clone(), &enter);
    let config = RunConfig::default().with_control(control(1));
    let outcome = run_config(&scripts, &config, Some(driver));
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [6]);
    assert_eq!(*waits.lock().unwrap(), [6]);
    assert!(hook.labels(0).contains(&Label::Verdict(Verdict::WaitUntil)));
}

/// メインのworkerに固定したタスクが仮想の時計で眠る。worker 0は時計を進めてメインのworkerを起こし、メインのworkerの
/// 番がタイマーを外してタスクを動かす。
#[test]
fn a_timer_on_the_main_worker_advances_the_virtual_clock() {
    let advances = AtomicU32::new(0);
    let hook = bounded(&advances);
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
                    sleep_for(core, entry.cell, 5, Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    assert_eq!(resumed(core, entry.cell, wake), WOKE);
                    seen.lock()
                        .unwrap()
                        .push((core.index(), core.now_floor().unwrap()));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let outcome = separate(&scripts, &control(1), None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [(1, 5)]);
}

/// テストが書いたdriver。数は待ちの期限へだけ進み、時刻はその数から0.5ミリ秒進んだところを答えるので、切り上げた今と
/// 切り捨てた今は異なる。操作を受けず、期限のない待ちと`LIMIT`回を超える待ちはpanicする。
struct Clocked {
    now: AtomicU64,
    waits: Arc<Mutex<Vec<u64>>>,
    bin: Arc<HandleBin>,
}

impl Clocked {
    fn make() -> (Box<dyn IoDriver>, Arc<Mutex<Vec<u64>>>) {
        let waits = Arc::new(Mutex::new(Vec::new()));
        let driver = Clocked {
            now: AtomicU64::new(0),
            waits: waits.clone(),
            bin: Arc::default(),
        };
        (Box::new(driver), waits)
    }
}

/// 何もしないwaker。
struct Silent;

impl IoWaker for Silent {
    fn wake(&self) {}
}

impl IoDriver for Clocked {
    fn now(&self) -> Duration {
        Duration::from_millis(self.now.load(Ordering::SeqCst)) + Duration::from_micros(500)
    }

    fn wait(&mut self, deadline_ms: Option<u64>) -> io::Result<bool> {
        let deadline = deadline_ms.expect("the clocked driver is asked to wait without a deadline");
        let mut waits = self.waits.lock().unwrap();
        assert!(
            waits.len() < LIMIT as usize,
            "the clocked driver waits without end"
        );
        waits.push(deadline);
        self.now.fetch_max(deadline, Ordering::SeqCst);
        Ok(true)
    }

    fn submit(&mut self, _key: OpKey, _op: Op) -> Submit {
        unreachable!("the clocked driver takes no operation")
    }

    fn cancel(&mut self, _key: OpKey) {}

    fn completions(&mut self, _out: &mut Vec<Completion>) {}

    fn pending(&self) -> usize {
        0
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        Arc::new(Silent)
    }

    fn bin(&self) -> Arc<HandleBin> {
        self.bin.clone()
    }

    fn close(&mut self, _handle: IoHandle) {}

    fn adopt(&mut self, _res: RawResource) -> io::Result<IoHandle> {
        Err(io::Error::other("the clocked driver adopts nothing"))
    }

    fn pipe(&mut self, _parent_reads: bool) -> io::Result<PipePair> {
        Err(io::Error::other("the clocked driver makes no pipes"))
    }

    fn quiesce(&mut self, _jobs: Duration) {}
}

/// タスクが、切り上げた今の時刻から`ms`ミリ秒の期限を付けて、token `token`の操作を継続1で待つ。
fn park_until<P: Policy>(
    core: &mut WorkerCore<P>,
    ctx: &mut Ctx<Checked>,
    task: CellRef,
    ms: i64,
    token: i64,
) {
    // 渡されたdriverの時計はdriverを借りる間は読めないので、先に読む
    let now = core.now_ceil().unwrap();
    let run = {
        // SAFETY: このファイルの頭の約束による。
        let here = unsafe { core.here() };
        // SAFETY: 借用は`cells`の関数にだけ渡す。
        let mut driver = unsafe { core.own_driver() }.unwrap();
        // SAFETY: このファイルの頭の約束による。
        unsafe {
            cells::park_io_until(
                core.shared(),
                &here,
                ctx,
                driver.as_deref_mut(),
                0,
                now,
                ms,
                token,
                task,
                Word::imm(1),
            )
        }
        .unwrap()
    };
    if let Some(run) = run {
        core.schedule(run);
    }
}

/// タスクが、相手の来ない受け付けを5 msの期限で待つ。worker 0は時計を期限まで進め、満期は操作のhostであるworker 0の
/// driverに取り消しを頼む。タスクは取り消しの完了で、5 msに期限切れの結果とともに再開する。
#[test]
fn an_operation_with_a_deadline_times_out() {
    let advances = AtomicU32::new(0);
    let hook = bounded(&advances);
    let listened = Mutex::new(0);
    let seen = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    let t = listen(core, ctx, "127.0.0.1");
                    *listened.lock().unwrap() = t;
                    park_op(core, ctx, entry.cell, t);
                }
                EntryKind::ResumeIo { wake, op } if op == *listened.lock().unwrap() => {
                    resume_io(core, entry.cell, wake);
                    let (_, t) = accept(core, ctx, op);
                    park_until(core, ctx, entry.cell, 5, t);
                }
                EntryKind::ResumeIo { wake, op } => {
                    resume_io(core, entry.cell, wake);
                    let worker = ctx.heap().worker();
                    // SAFETY: このファイルの頭の約束による。
                    let taken = unsafe { cells::take_op(core.shared(), ctx, op, worker) }.unwrap();
                    for word in [taken.buf, taken.made].into_iter().flatten() {
                        // SAFETY: このファイルの頭の約束による。
                        unsafe { ctx.heap_mut().decref(word) }.unwrap();
                    }
                    seen.lock().unwrap().push((
                        taken.timed_out,
                        taken.outcome() != OUTCOME_OK,
                        core.now_floor().unwrap(),
                    ));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::Resume { .. } => unreachable!("the task waits only for its ops"),
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(1, hook, &enter);
    let config = RunConfig::default().with_control(control(1));
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [(true, true, 5)]);
}

/// worker 0が`Advance`の地点にいる間に、メインのworkerの`Park`がworker 0のタスクのゲートを知らせ、`holds`を下ろして
/// worker 0を起こす。タイマーはメインのworkerの区画にあるが、worker 0は判定が期限を読んだ所でdriverを作っているので、
/// その起こしは時計を進めずに待ちを終わらせる。ゲートのタスクは0 msに再開し、固定したタスクはその後の`Advance`で5 msに
/// 再開する。
#[test]
fn a_wake_before_the_advance_stops_it() {
    let advances = AtomicU32::new(0);
    let bound = bounded(&advances);
    let (advancing, poked) = (Arc::new(Latch::default()), Arc::new(Latch::default()));
    let (gate, slept) = (
        Arc::new(Mutex::new(None::<i64>)),
        Arc::new(AtomicBool::new(false)),
    );
    let factory = {
        let (advancing, poked, gate, slept) = (
            advancing.clone(),
            poked.clone(),
            gate.clone(),
            slept.clone(),
        );
        let held = AtomicBool::new(false);
        park(move |pending| {
            if !held.swap(true, Ordering::SeqCst) {
                pending.set_holds(true);
            }
            loop {
                match pending.run() {
                    // 固定したタスクが眠ったら1回だけ、worker 0が`Advance`に来るのを待つ
                    Progress::Wait(_) if slept.swap(false, Ordering::SeqCst) => {
                        advancing.wait();
                        pending.poke(gate.lock().unwrap().expect("the gate is open"));
                        pending.set_holds(false);
                        poked.open();
                    }
                    Progress::Wait(_) => return pending.default_wait(),
                    Progress::Stopping | Progress::Busy => return Ok(()),
                }
            }
        })
    };
    let first = AtomicBool::new(true);
    let leaves = vec![(0, vec![&*advancing]), (1, vec![&*poked])];
    let hook = Hook::opening(leaves, |k, point| {
        bound.at(k, point);
        if (k, point) == (0, Point::Kernel(Label::Verdict(Verdict::Advance)))
            && first.swap(false, Ordering::SeqCst)
        {
            advancing.open();
            poked.wait();
        }
    });
    let seen = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_placed(core, ctx, scope, true);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start if core.index() == 0 => {
                    started(core, entry.cell);
                    let g = core.open_gate();
                    wait_gate(core, entry.cell, g, Word::imm(1));
                    *gate.lock().unwrap() = Some(g);
                }
                EntryKind::Start => {
                    started(core, entry.cell);
                    sleep_for(core, entry.cell, 5, Word::imm(1));
                    slept.store(true, Ordering::SeqCst);
                }
                EntryKind::Resume { wake } => {
                    assert_eq!(resumed(core, entry.cell, wake), WOKE);
                    seen.lock()
                        .unwrap()
                        .push((core.index(), core.now_floor().unwrap()));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let config = RunConfig::default()
        .with_control(control(1))
        .with_seat(Seat::Separate)
        .with_main_park(factory);
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [(0, 0), (1, 5)]);
}
