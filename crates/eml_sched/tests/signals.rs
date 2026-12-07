//! シグナルと監視のスレッド。時刻で予定した仮想のシグナルは、worker 0の区画のタイマーである。監視のスレッドは保留のシグナルを
//! runのmailへ中継し、止めるビットですべてのworkerを起こす (docs/spec/scheduler.mdの「時計」「シグナルと監視のスレッド」)。

// SAFETY: このファイルの`unsafe`の呼び出しは`support`のもので、項の`cells`の呼び出しと`WorkerCore::here`である。項は
// `Here`を、借りた核と`Ctx`の上の`cells`の関数にだけ渡し、渡す語はどれも即値である。

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use eml_heap::{Checked, Control, Ctx, Stop, Word};
use eml_sched::cells::{self, CellRef, WOKE};
use eml_sched::config::{RunConfig, Seat};
use eml_sched::core::WorkerCore;
use eml_sched::doorbell::Doorbell;
use eml_sched::driver::{Clock, Signal, VirtualSignal};
use eml_sched::error::RunFault;
use eml_sched::exec::Halt;
use eml_sched::job::{EntryKind, Item, Root};
use eml_sched::policy::{Point, Policy, ShellPoint};
use eml_sched::run::{Cause, Stopped};
use eml_sched::sequence::Outcome;
use eml_steps::Label;
use eml_steps::idle::Effect as Idle;
use eml_steps::plan::Step;
use eml_steps::verdict::Effect as Verdict;

use crate::clock::{bounded, resumed};
use crate::par::{Got, fork_at, join_of, number, take, until_joining};
use crate::support::{
    Hook, Latch, Opens, control, finish, many, one, open_root, run_config, spawn, spawn_on,
    spawn_placed, started, wait_gate,
};

/// タスク`cell`を、シグナル`signal` (0が`Interrupt`、1が`Terminate`) の待ち手としてparkする。エンジンの行と同じく、
/// 待ち手を載せる登録表の区間で見張りの語を書く (docs/spec/scheduler.mdの「シグナルと監視のスレッド」)。シグナルがまだ
/// 届いていないかを返す。
fn wait_signal<P: Policy>(core: &WorkerCore<P>, signal: i64, cell: CellRef) -> bool {
    let mut registry = core.shared().lock();
    let run = registry.park_signal(signal, cell, Word::imm(1)).unwrap();
    registry.watch(core.control());
    run.is_none()
}

/// タスクが、5 msに予定した`Interrupt`を待つ。worker 0は時計をシグナルの期限まで進め、シグナルを届けてタスクを起こす。
#[test]
fn a_virtual_signal_reaches_its_waiter() {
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
                    assert!(
                        wait_signal(core, 0, entry.cell),
                        "the signal has not been delivered"
                    );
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
    let scripts = many(1, hook, &enter);
    let config = RunConfig::default()
        .with_control(control(1))
        .with_signals(vec![VirtualSignal {
            at_ms: 5,
            signal: Signal::Interrupt,
        }]);
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [5]);
}

/// 分かれた席のrun。メインのworkerに固定したタスクがシグナルを待ち、その項は、シグナルのハンドラと同じく、シグナルを保留
/// にして呼び鈴を鳴らす。監視のスレッドの中継がworker 0を判定の`Wait`から起こし、worker 0がシグナルを届ける。worker 0は
/// 中継の後の`Inbox`を、メインのworkerがparkするまで待たせるので、メインのworkerがmailからシグナルを取れば、タスクは
/// worker 0の`Inbox`より前に再開する。`exit`なら、再開したタスクはその終了コードでrunを終える。
struct Relayed {
    outcome: Outcome<Option<Ctx<Checked>>>,
    /// メインのworkerが中継の後に初めてparkしたときの見張りの語。
    watched: Option<u32>,
    /// タスクの再開が、worker 0の中継の後の`Inbox`より前だった。
    early: bool,
}

fn relayed(exit: Option<i64>) -> Relayed {
    const MAIN: u32 = 1;
    let bell = Doorbell::new().unwrap();
    let control = control(1);
    // worker 0が判定の`Wait`にいる。開くのはworker 0である
    let waiting = Latch::default();
    // worker 0がその`Wait`から起きた。開くのはworker 0である
    let relayed = Latch::default();
    // メインのworkerが中継の後にparkしたか、タスクが再開した。開くのはメインのworkerである
    let parked = Latch::default();
    let (waited, after, passed) = (
        AtomicBool::new(false),
        AtomicBool::new(false),
        AtomicBool::new(false),
    );
    let watched = Mutex::new(None);
    let early = AtomicBool::new(false);
    let hook = Hook::new(|k, point| match (k, point) {
        // どの出口でも、ほかのworkerを待たせ続けない
        (0, Point::Shell(ShellPoint::Leave)) => {
            waiting.open();
            relayed.open();
        }
        (MAIN, Point::Shell(ShellPoint::Leave)) => parked.open(),
        (0, Point::Kernel(Label::Verdict(Verdict::Wait))) if !waited.load(Ordering::SeqCst) => {
            waited.store(true, Ordering::SeqCst);
            waiting.open();
        }
        (0, Point::Kernel(Label::Loop(Step::Inbox))) if after.load(Ordering::SeqCst) => {
            parked.wait();
            passed.store(true, Ordering::SeqCst);
        }
        (0, _) if waited.load(Ordering::SeqCst) && !after.load(Ordering::SeqCst) => {
            after.store(true, Ordering::SeqCst);
            relayed.open();
        }
        (MAIN, Point::Kernel(Label::Idle(Idle::Park))) if after.load(Ordering::SeqCst) => {
            watched.lock().unwrap().get_or_insert(control.watched());
            parked.open();
        }
        _ => {}
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_placed(core, ctx, scope, true);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    assert!(wait_signal(core, 0, entry.cell), "no signal is pending yet");
                    waiting.wait();
                    // シグナルのハンドラと同じく、待つタスクのいる種類を保留にして呼び鈴を鳴らす
                    core.control().defer(Control::INTERRUPT);
                    bell.ring();
                    relayed.wait();
                }
                EntryKind::Resume { wake } => {
                    let _release = Opens::always(vec![&parked]);
                    early.store(!passed.load(Ordering::SeqCst), Ordering::SeqCst);
                    assert_eq!(resumed(core, entry.cell, wake), WOKE);
                    if let Some(code) = exit {
                        cells::end_with_exit(core.control(), code);
                        return Err(Halt::Stopped);
                    }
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
        .with_control(control.clone())
        .with_seat(Seat::Separate)
        .with_doorbell(bell.clone());
    let outcome = run_config(&scripts, &config, None);
    let watched = *watched.lock().unwrap();
    Relayed {
        outcome,
        watched,
        early: early.load(Ordering::SeqCst),
    }
}

/// 監視のスレッドが中継したシグナルは、ほかのworkerで待つタスクを起こす。届けるのはworker 0で、メインのworkerはmailから
/// シグナルを取らない。仮想の時計のrunは中継しないので、待つタスクがいても見張りの語は0のままである。
#[test]
#[cfg_attr(
    miri,
    ignore = "Miri does not support the doorbell's `fcntl` and `poll`"
)]
fn a_relayed_signal_wakes_a_waiter_on_another_worker() {
    let relayed = relayed(None);
    assert_eq!(relayed.outcome.stop, None);
    assert!(
        !relayed.early,
        "the main worker took the relayed signal from the mail"
    );
    assert_eq!(relayed.watched, Some(0));
}

/// 中継したシグナルで起きたタスクの`exit`は、runの終了コードになる。
#[test]
#[cfg_attr(
    miri,
    ignore = "Miri does not support the doorbell's `fcntl` and `poll`"
)]
fn end_sets_the_exit_code() {
    let relayed = relayed(Some(130));
    assert_eq!(relayed.outcome.exit, Some(130));
    assert_eq!(
        relayed.outcome.stop,
        Some(Stopped {
            worker: 1,
            cause: Cause::Halt,
        })
    );
    assert!(!relayed.early);
}

/// 5 msに予定した`Interrupt`を待つタスクはいない。もう1つのタスクは誰も開かないゲートを待つので、シグナルがなければrun
/// は行き詰まる。worker 0は時計をシグナルまで進めてそれを届け、聞く者のいなかったシグナルがrunを止める。そのビットは、
/// すべてのworkerの止める語に立つ。
#[test]
fn an_unheard_signal_stops_every_worker() {
    let advances = AtomicU32::new(0);
    let hook = bounded(&advances);
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                let gate = core.open_gate();
                wait_gate(core, entry.cell, gate, Word::imm(1));
            }
            Item::Root(Root::Result) => unreachable!("the root never closes"),
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let control = control(2);
    let config = RunConfig::default()
        .with_control(control.clone())
        .with_signals(vec![VirtualSignal {
            at_ms: 5,
            signal: Signal::Interrupt,
        }]);
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 0,
            cause: Cause::Fault(RunFault::Stopped(Stop::Interrupted)),
        })
    );
    for k in 0..=2 {
        assert_ne!(control.worker_bits(k) & Control::INTERRUPT, 0, "worker {k}");
    }
    control.clear();
}

/// `slot`がまだ空なら`word`を入れ、入れたかどうかを返す。判定を通る回数は規則ではないので、テストは最初に見た語を持つ。
fn first(slot: &Mutex<Option<u32>>, word: u32) -> bool {
    let mut slot = slot.lock().unwrap();
    let first = slot.is_none();
    slot.get_or_insert(word);
    first
}

/// 本物の時計のrunはOSのシグナルを中継するので、シグナルを待つタスクは判定にデッドロックを決めさせず、worker 0は期限なし
/// に待つ。runの外で立てた止めるビットは誰も起こさない。呼び鈴のない監視のスレッドが次の刻みでそれを見て、worker 0を
/// 起こす。
#[test]
fn an_interrupt_wakes_a_parked_worker_without_a_doorbell() {
    let control = control(1);
    let watched = Mutex::new(None);
    let hook = Hook::new(|k, point| {
        if (k, point) == (0, Point::Kernel(Label::Verdict(Verdict::WaitUntil)))
            && first(&watched, control.watched())
        {
            control.interrupt();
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
                assert!(wait_signal(core, 1, entry.cell), "no signal is pending");
            }
            Item::Root(Root::Result) => unreachable!("the root never closes"),
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(1, hook, &enter);
    let config = RunConfig::default()
        .with_control(control.clone())
        .with_clock(Clock::Real);
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 0,
            cause: Cause::Fault(RunFault::Stopped(Stop::Interrupted)),
        })
    );
    assert_eq!(*watched.lock().unwrap(), Some(Control::TERMINATE));
    assert_eq!(control.watched(), 0);
    control.clear();
}

/// 本物の時計のrunで、タスクがシグナルだけを待つ。runはOSのシグナルを中継するので、worker 0はデッドロックにならずに判定の
/// 待ちを取り、見張りの語はシグナルの種類を持つ。その後でフックが、シグナルのハンドラと同じく、シグナルを保留にして呼び鈴
/// を鳴らす。監視のスレッドがそれを中継し、タスクは再開し、runは成功する。runの後で見張りの語は0である。
#[test]
#[cfg_attr(
    miri,
    ignore = "Miri does not support the doorbell's `fcntl` and `poll`"
)]
fn a_signal_waiter_defers_the_verdict_on_the_real_clock() {
    let bell = Doorbell::new().unwrap();
    let control = control(1);
    let watched = Mutex::new(None);
    let resumed_once = AtomicBool::new(false);
    let hook = Hook::new(|k, point| {
        if (k, point) == (0, Point::Kernel(Label::Verdict(Verdict::WaitUntil)))
            && first(&watched, control.watched())
        {
            // シグナルのハンドラと同じく、シグナルを保留にして呼び鈴を鳴らす
            control.defer(Control::INTERRUPT);
            bell.ring();
        }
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
                    assert!(wait_signal(core, 0, entry.cell), "no signal is pending");
                    // 行は待ち手と同じ区間で見張りの語を書いたので、どの集めより前にビットがある
                    assert_eq!(core.control().watched(), Control::INTERRUPT);
                }
                EntryKind::Resume { wake } => {
                    assert_eq!(resumed(core, entry.cell, wake), WOKE);
                    resumed_once.store(true, Ordering::SeqCst);
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(1, hook, &enter);
    let config = RunConfig::default()
        .with_control(control.clone())
        .with_clock(Clock::Real)
        .with_doorbell(bell.clone());
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    assert!(resumed_once.load(Ordering::SeqCst), "the waiter resumed");
    assert_eq!(*watched.lock().unwrap(), Some(Control::INTERRUPT));
    assert_eq!(control.watched(), 0);
    assert_eq!(control.pending_signals(), 0);
}

/// 本物の時計で、タスクがシグナルだけを待つ。フックは、シグナルのハンドラと同じく、シグナルを保留にして呼び鈴を鳴らし、
/// 中継したシグナルがタスクを再開させる。そのとき待ち手の一覧は空だが、見張りの語はまだシグナルの種類を持つ。parkした
/// 行がそれを書いたからである。それをまた書くのは集めだけなので、worker 0の次の`Look`の後の最初の地点で見張りの語は0
/// であり、runはまだ続いている。
#[test]
#[cfg_attr(
    miri,
    ignore = "Miri does not support the doorbell's `fcntl` and `poll`"
)]
fn a_collect_keeps_the_watched_word_in_step() {
    let bell = Doorbell::new().unwrap();
    let control = control(1);
    let (rung, resumed_once, looked) = (
        AtomicBool::new(false),
        AtomicBool::new(false),
        AtomicBool::new(false),
    );
    let after = Mutex::new(None);
    let hook = Hook::new(|k, point| {
        if k != 0 {
            return;
        }
        match point {
            Point::Kernel(Label::Verdict(Verdict::WaitUntil))
                if !rung.swap(true, Ordering::SeqCst) =>
            {
                // シグナルのハンドラと同じく、シグナルを保留にして呼び鈴を鳴らす
                control.defer(Control::INTERRUPT);
                bell.ring();
            }
            Point::Kernel(Label::Loop(Step::Look)) if resumed_once.load(Ordering::SeqCst) => {
                looked.store(true, Ordering::SeqCst);
            }
            // 再開の後の`Look`に続く最初の地点。その手順の集めは終わっている
            _ if looked.load(Ordering::SeqCst) => {
                first(&after, control.watched());
            }
            _ => {}
        }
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
                    assert!(wait_signal(core, 0, entry.cell), "no signal is pending");
                }
                EntryKind::Resume { wake } => {
                    assert_eq!(resumed(core, entry.cell, wake), WOKE);
                    resumed_once.store(true, Ordering::SeqCst);
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(1, hook, &enter);
    let config = RunConfig::default()
        .with_control(control.clone())
        .with_clock(Clock::Real)
        .with_doorbell(bell.clone());
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    assert!(resumed_once.load(Ordering::SeqCst), "the waiter resumed");
    assert_eq!(*after.lock().unwrap(), Some(0));
}

/// worker 1か2が右の子を持つ間、worker 0はjoinで待ち、もう一方のworkerのタスクがシグナルを待って、そのworkerは眠る。
/// 取ったworkerはシグナルを保留にして呼び鈴を鳴らす。joinにいるworker 0はmailを取らないので、中継は眠っている持ち主を
/// 起こさなければならず、持ち主がシグナルを届ける。再開したタスクが、取ったworkerを先へ進ませる。runは止まらずに終わり、
/// 持ち主の上で待ち手は、そのworkerが眠った後に再開する。
#[test]
#[cfg_attr(
    miri,
    ignore = "Miri does not support the doorbell's `fcntl` and `poll`"
)]
fn a_relayed_signal_reaches_a_sleeping_owner_while_worker_0_joins() {
    let bell = Doorbell::new().unwrap();
    let control = control(3);
    let taker = AtomicU32::new(0);
    let owner = AtomicU32::new(u32::MAX);
    let parked = AtomicBool::new(false);
    let taken = Latch::default();
    let asleep = Latch::default();
    let release = Latch::default();
    let order = Mutex::new(Vec::new());
    // 取るworkerと持ち主は1か2のどちらかで、どちらがどちらかは前もって決まらないので、両方の`Leave`で3つとも開く
    let opened = vec![&taken, &asleep, &release];
    let hook = Hook::opening(vec![(1, opened.clone()), (2, opened)], |k, point| {
        if k == owner.load(Ordering::SeqCst)
            && parked.load(Ordering::SeqCst)
            && point == Point::Kernel(Label::Idle(Idle::Sleep))
        {
            order.lock().unwrap().push("sleep");
            asleep.open();
        }
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                let forked = fork_at(core, ctx, 0);
                taken.wait();
                let w = 3 - taker.load(Ordering::SeqCst);
                owner.store(w, Ordering::SeqCst);
                spawn_on(core, ctx, scope, w);
                let (value, got) = join_of(core, ctx, forked, 2);
                assert_eq!((number(ctx, value), got), (2, Got::Taken));
            }
            Item::Job(job) => {
                taker.store(core.index(), Ordering::SeqCst);
                taken.open();
                asleep.wait();
                until_joining(core.signs(), 0);
                // シグナルのハンドラと同じく、worker 0がjoinで待つ間に、シグナルを保留にして呼び鈴を鳴らす
                control.defer(Control::INTERRUPT);
                bell.ring();
                release.wait();
                take(core, ctx, job.g.into_word(), job.id, 2);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    assert!(wait_signal(core, 0, entry.cell), "no signal is pending");
                    parked.store(true, Ordering::SeqCst);
                }
                EntryKind::Resume { wake } => {
                    assert_eq!(resumed(core, entry.cell, wake), WOKE);
                    order.lock().unwrap().push("resumed");
                    release.open();
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(3, hook, &enter);
    let config = RunConfig::default()
        .with_control(control.clone())
        .with_clock(Clock::Real)
        .with_doorbell(bell.clone());
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    let order = order.lock().unwrap();
    let resumed_at = order.iter().position(|seen| *seen == "resumed");
    assert!(
        matches!(resumed_at, Some(at) if at > 0 && order[..at].iter().all(|seen| *seen == "sleep")),
        "the waiter's points on its owner: {order:?}"
    );
}

/// runの終わりに、監視のスレッドは止められ、joinされる。その前に見張りの語は0になり、最後の集める地点の後に保留になった
/// シグナルは捨てられる。
#[test]
#[cfg_attr(
    miri,
    ignore = "Miri does not support the doorbell's `fcntl` and `poll`"
)]
fn the_monitor_stops_with_the_run() {
    let bell = Doorbell::new().unwrap();
    let control = control(2);
    let hook = Hook::new(|k, point| {
        // シグナルはENDの後、worker 1の`Leave`で保留にする。worker 0の残りの手順はmailを取らず、タイマーも外さないので、
        // それを届けうるworkerはもういない
        if (k, point) == (1, Point::Shell(ShellPoint::Leave)) {
            control.set_watched(Control::INTERRUPT);
            control.defer(Control::INTERRUPT);
            // 呼び鈴は鳴らさない。監視のスレッドは、runが止めるまで待ちから出ず、止められると中継せずに戻るので、保留
            // のシグナルを消せるのは終わりの取り出しだけである
        }
    });
    let scripts = many(2, hook, &|_, _, _| Ok(()));
    let config = RunConfig::default()
        .with_control(control.clone())
        .with_doorbell(bell.clone());
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    assert_eq!(control.watched(), 0);
    assert_eq!(control.pending_signals(), 0);
}

/// 仮想の時計でworkerが1つの、合わせた席のrunには、監視のスレッドがない。runの中で保留にしたシグナルは中継されず、run
/// の終わりにも捨てられずに残る。
#[test]
#[cfg_attr(
    miri,
    ignore = "Miri does not support the doorbell's `fcntl` and `poll`"
)]
fn a_run_without_peers_on_the_virtual_clock_has_no_monitor() {
    let bell = Doorbell::new().unwrap();
    let control = control(1);
    let scripts = one(|core, _, _| {
        core.control().defer(Control::INTERRUPT);
        bell.ring();
        Ok(())
    });
    let config = RunConfig::default()
        .with_control(control.clone())
        .with_doorbell(bell.clone());
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    assert_eq!(control.pending_signals(), Control::INTERRUPT);
    control.clear();
}
