//! I/Oの受け持ち。仮想の時計ではworker 0のdriverがrunのすべての操作を受け持ち、本物の時計では各workerが自分のdriverを
//! 要る時に作り、渡されたdriverはworker 0のものである (docs/spec/scheduler.mdの「I/Oの受け持ち」)。

// SAFETY: このファイルの`unsafe`の呼び出しは、`support`を通した項の`cells`の呼び出しと`WorkerCore::here`、項が自分の
// `Ctx`で行うヒープの操作である。項は`Here`を、借りた核と`Ctx`の上の`cells`の関数にだけ渡し、渡す語は即値か、項が自分の
// `Ctx`に割り当てて`cells`の関数に渡したオブジェクトか、`cells`が項の`Ctx`に作り、項がその唯一の参照をタスクの閉包と
// して渡した待ち受けかストリームである。本物のdriverに貸す記憶は`cells`が作る`RawBuf`だけである。

use std::io::Write;
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};
use std::time::Duration;

use std::any::Any;

use eml_heap::{Checked, Ctx, Op, Word};
use eml_sched::cells::{self, CellRef, Made};
use eml_sched::config::{RunConfig, Seat};
use eml_sched::core::WorkerCore;
use eml_sched::driver::Clock;
use eml_sched::error::RunFault;
use eml_sched::job::{EntryKind, Item, Root};
use eml_sched::policy::{InOrder, Point, ShellPoint};
use eml_sched::run::{Cause, Stopped};
use eml_steps::Label;
use eml_steps::idle::Effect as Idle;
use eml_steps::plan::Step;
use eml_steps::verdict::Effect as Verdict;

use crate::support::{
    Behaviour, Fake, Hook, Latch, Opens, accept, control, finish, job, listen, many, one,
    open_root, park_op, read, resume_io, run_config, spawn, spawn_on, spawn_on_with, started,
    submit_job, take_answer, take_read,
};

/// 仕事が返す答え。
const ANSWER: u64 = 7;

fn stopped(worker: u32, fault: RunFault) -> Option<Stopped> {
    Some(Stopped {
        worker,
        cause: Cause::Fault(fault),
    })
}

/// workerが`n`個の、合わせた席の設定。
fn merged(n: usize, clock: Clock) -> RunConfig {
    RunConfig::default()
        .with_control(control(n))
        .with_clock(clock)
}

/// 渡されたdriverのrunのタスクの操作は、worker 0の核が持つそのdriverに出し、`Look`がそこから完了を集める。
#[test]
fn an_injected_driver_hosts_on_worker_0() {
    let (driver, seen) = Fake::make(Behaviour {
        runs_jobs: true,
        ..Behaviour::default()
    });
    let (ran, answered) = (Arc::new(AtomicBool::new(false)), AtomicBool::new(false));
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
                    assert_eq!(core.host(), 0);
                    let t = submit_job(core, ctx, entry.cell, job(ANSWER, &ran));
                    *token.lock().unwrap() = t;
                    park_op(core, ctx, entry.cell, t);
                }
                EntryKind::ResumeIo { wake, .. } => {
                    resume_io(core, entry.cell, wake);
                    let t = *token.lock().unwrap();
                    assert_eq!(take_answer(core, ctx, t), ANSWER);
                    answered.store(true, Ordering::SeqCst);
                    finish(core, ctx, entry.cell);
                }
                EntryKind::Resume { .. } => unreachable!("the task waits only for its op"),
            },
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    });
    let outcome = run_config(&scripts, &merged(1, Clock::Virtual), Some(driver));
    assert_eq!(outcome.stop, None);
    assert!(answered.load(Ordering::SeqCst));
    assert_eq!(seen.submits.load(Ordering::SeqCst), 1);
    assert!(seen.dropped.load(Ordering::SeqCst));
    assert!(!outcome.retired[0].driver_kept);
}

/// 渡されたdriverは時刻を自分で答え、それを持つのはworker 0だけなので、ほかのworkerのあるrunは何も始めず、driverを
/// 落とす。
#[test]
fn an_injected_driver_with_two_workers_does_not_start() {
    for (n, seat) in [(2, Seat::Merged), (1, Seat::Separate)] {
        let (driver, seen) = Fake::make(Behaviour::default());
        let called = AtomicBool::new(false);
        let enter = |_: &mut WorkerCore<InOrder>, _: &mut Ctx<Checked>, _: Item| {
            called.store(true, Ordering::SeqCst);
            Ok(())
        };
        let scripts = many(n + 1, InOrder, &enter);
        let config = merged(n, Clock::Virtual).with_seat(seat);
        let outcome = run_config(&scripts, &config, Some(driver));
        assert_eq!(
            outcome.stop,
            stopped(0, RunFault::Internal("an injected driver runs one worker")),
            "{seat:?}"
        );
        assert!(outcome.retired.is_empty());
        assert!(!called.load(Ordering::SeqCst));
        assert!(seen.dropped.load(Ordering::SeqCst));
    }
}

/// driverの待ちの誤りはrunを`RunFault::Driver`で終える。判定はそれをデッドロックと取り違えない。
#[test]
fn a_driver_failure_ends_the_run() {
    let (driver, _) = Fake::make(Behaviour {
        fails_wait: true,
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
                let t = submit_job(core, ctx, entry.cell, job(ANSWER, &ran));
                park_op(core, ctx, entry.cell, t);
            }
            Item::Root(Root::Result) | Item::Job(_) => unreachable!("the root never closes"),
        }
        Ok(())
    });
    let outcome = run_config(&scripts, &merged(1, Clock::Virtual), Some(driver));
    assert_eq!(
        outcome.stop,
        stopped(0, RunFault::Driver("the fake driver failed".to_string()))
    );
}

/// runの終わりの静止は、runの`job_budget`をdriverに渡す。最初の静止が期限を決め、渡されたdriverの時刻は0である。
#[test]
fn quiescence_waits_for_the_job_budget() {
    let (driver, seen) = Fake::make(Behaviour::default());
    let ran = Arc::new(AtomicBool::new(false));
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                // 仕事を待たずに終わるので、仕事はdriverに残ったまま根が閉じる
                submit_job(core, ctx, entry.cell, job(ANSWER, &ran));
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    });
    let config = merged(1, Clock::Virtual).with_job_budget(Duration::from_millis(123));
    let outcome = run_config(&scripts, &config, Some(driver));
    assert_eq!(outcome.stop, None);
    assert_eq!(
        *seen.budget.lock().unwrap(),
        Some(Duration::from_millis(123))
    );
    assert!(!ran.load(Ordering::SeqCst));
}

/// 仮想の時計では、worker 1のタスクの操作はworker 0のdriverに出し、その仕事はworker 0のスレッドで走る。worker 1は
/// driverを持たない。
#[test]
fn the_virtual_driver_lives_on_worker_0() {
    let ran = Arc::new(AtomicBool::new(false));
    let host = Mutex::new(None::<ThreadId>);
    let ran_on = Arc::new(Mutex::new(None::<ThreadId>));
    let token = Mutex::new(0);
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                *host.lock().unwrap() = Some(thread::current().id());
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
                // SAFETY: 借用はすぐに落とし、driverのメソッドを呼ばない。
                assert!(unsafe { core.own_driver() }.unwrap().is_some());
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    assert_eq!((core.index(), core.host()), (1, 0));
                    // SAFETY: 借用はすぐに落とし、driverのメソッドを呼ばない。
                    assert!(unsafe { core.own_driver() }.unwrap().is_none());
                    let t = submit_job_on(core, ctx, entry.cell, &ran, &ran_on);
                    *token.lock().unwrap() = t;
                    park_op(core, ctx, entry.cell, t);
                }
                EntryKind::ResumeIo { wake, .. } => {
                    resume_io(core, entry.cell, wake);
                    take_answer(core, ctx, *token.lock().unwrap());
                    finish(core, ctx, entry.cell);
                }
                EntryKind::Resume { .. } => unreachable!("the task waits only for its op"),
            },
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    };
    let outcome = run_config(&many(2, InOrder, &enter), &merged(2, Clock::Virtual), None);
    assert_eq!(outcome.stop, None);
    assert!(ran.load(Ordering::SeqCst));
    assert_eq!(*ran_on.lock().unwrap(), *host.lock().unwrap());
}

/// `submit_job`と同じだが、仕事は自分が走ったスレッドを`ran_on`に書く。
fn submit_job_on(
    core: &mut WorkerCore<InOrder>,
    ctx: &mut Ctx<Checked>,
    task: CellRef,
    ran: &Arc<AtomicBool>,
    ran_on: &Arc<Mutex<Option<ThreadId>>>,
) -> i64 {
    let (ran, ran_on) = (ran.clone(), ran_on.clone());
    let job = Op::Job(Box::new(move || {
        *ran_on.lock().unwrap() = Some(thread::current().id());
        ran.store(true, Ordering::SeqCst);
        Box::new(ANSWER) as Box<dyn Any + Send>
    }));
    submit_job(core, ctx, task, job)
}

/// worker 1のタスクの操作の結果は、host (worker 0) が`Completion`で持ち主のworker 1へ送り、タスクはworker 1で再開する。
#[test]
fn a_hosted_operation_completes_on_its_owner() {
    let ran = Arc::new(AtomicBool::new(false));
    let token = Mutex::new(0);
    let resumed_on = AtomicU32::new(u32::MAX);
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    let t = submit_job(core, ctx, entry.cell, job(ANSWER, &ran));
                    *token.lock().unwrap() = t;
                    park_op(core, ctx, entry.cell, t);
                }
                EntryKind::ResumeIo { wake, .. } => {
                    resumed_on.store(core.index(), Ordering::SeqCst);
                    resume_io(core, entry.cell, wake);
                    assert_eq!(take_answer(core, ctx, *token.lock().unwrap()), ANSWER);
                    finish(core, ctx, entry.cell);
                }
                EntryKind::Resume { .. } => unreachable!("the task waits only for its op"),
            },
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    };
    let outcome = run_config(&many(2, InOrder, &enter), &merged(2, Clock::Virtual), None);
    assert_eq!(outcome.stop, None);
    assert!(ran.load(Ordering::SeqCst));
    assert_eq!(resumed_on.load(Ordering::SeqCst), 1);
}

/// worker 1のタスクが、hostのworker 0がdriverに出した受けを期限0で待つと、取り消しは`CancelIo`でhostに届き、受けは
/// 取り消しで終わる。届かなければ、受けは終わらずにrunはデッドロックで止まる。
#[test]
fn a_forwarded_cancel_reaches_the_host() {
    // worker 0が受けを出した後の最初の地点で開く
    let (submitted, submits) = (Latch::default(), AtomicU32::new(0));
    let hook = Hook::opening(vec![(0, vec![&submitted])], |k, point| {
        if k != 0 {
            return;
        }
        match point {
            Point::Shell(ShellPoint::Submit) => {
                submits.fetch_add(1, Ordering::SeqCst);
            }
            Point::Kernel(_) if submits.load(Ordering::SeqCst) == 2 => submitted.open(),
            _ => {}
        }
    });
    let token = Mutex::new(0);
    let phase = AtomicU32::new(0);
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) => {
                match entry.kind {
                    EntryKind::Start => {
                        started(core, entry.cell);
                        let t = listen(core, ctx, "127.0.0.1");
                        *token.lock().unwrap() = t;
                        park_op(core, ctx, entry.cell, t);
                        return Ok(());
                    }
                    EntryKind::ResumeIo { wake, .. } => resume_io(core, entry.cell, wake),
                    EntryKind::Resume { .. } => unreachable!("the task waits only for its ops"),
                }
                let t = *token.lock().unwrap();
                let worker = ctx.heap().worker();
                match phase.fetch_add(1, Ordering::SeqCst) {
                    0 => {
                        // SAFETY: このファイルの頭の約束による。
                        let listener = unsafe {
                            cells::take_made(core.shared(), ctx, t, worker, Made::Listener)
                        }
                        .unwrap();
                        // SAFETY: このファイルの頭の約束による。
                        let here = unsafe { core.here() };
                        let accept = unsafe {
                            cells::submit_accept(
                                core.shared(),
                                &here,
                                ctx,
                                None,
                                worker,
                                0,
                                listener,
                            )
                        }
                        .unwrap();
                        *token.lock().unwrap() = accept;
                        submitted.wait();
                        // SAFETY: このファイルの頭の約束による。
                        let run = unsafe {
                            cells::park_io_until(
                                core.shared(),
                                &here,
                                ctx,
                                None,
                                0,
                                0,
                                0,
                                accept,
                                entry.cell,
                                Word::imm(1),
                            )
                        }
                        .unwrap();
                        assert!(run.is_none(), "the accept is still in the host's driver");
                    }
                    _ => {
                        // SAFETY: このファイルの頭の約束による。
                        let taken =
                            unsafe { cells::take_op(core.shared(), ctx, t, worker) }.unwrap();
                        assert!(taken.result.is_err(), "the accept ends cancelled");
                        finish(core, ctx, entry.cell);
                    }
                }
            }
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    };
    let outcome = run_config(&many(2, hook, &enter), &merged(2, Clock::Virtual), None);
    assert_eq!(outcome.stop, None);
}

/// hostのループが戻った後にhostへ送られた操作は、どのdriverにも貸さない。hostは最後の取り出しで`Submit`を知らせとともに
/// 落とし、操作は記録に残る。runはそれを残ったものとして数えない。
#[test]
fn a_forward_after_the_hosts_loop_is_never_lent() {
    let (leaving, sent) = (Latch::default(), Latch::default());
    let hook = Hook::new(|k, point| {
        if (k, point) == (0, Point::Shell(ShellPoint::Leave)) {
            leaving.open();
            sent.wait();
        }
    });
    let ran = Arc::new(AtomicBool::new(false));
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                // このスコープは根のスコープではないので、worker 0のループは`main`の後で戻る
                let scope = core.shared().lock().open_root().unwrap();
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) => {
                // worker 0は自分の`Leave`でこれを待つので、この項のどの出口でも開く
                let _sent = Opens::always(vec![&sent]);
                started(core, entry.cell);
                leaving.wait();
                submit_job(core, ctx, entry.cell, job(ANSWER, &ran));
            }
            Item::Root(Root::Result) | Item::Job(_) => unreachable!("no root scope is set"),
        }
        Ok(())
    };
    let outcome = run_config(&many(2, hook, &enter), &merged(2, Clock::Virtual), None);
    assert_eq!(outcome.stop, None);
    assert!(!ran.load(Ordering::SeqCst));
    assert_eq!(outcome.retired.len(), 2);
}

/// 本物の時計では、各workerは自分のdriverを要る時に自分のスレッドで作る。worker 1のタスクは自分のdriverで待ち受けて受け、
/// worker 0は自分のdriverを作ってから空きになる。worker 0の判定は、worker 1のdriverに保留の受けがある間、自分のdriverが
/// 空でもそれをデッドロックと決めない。接続は判定の待ちの地点でテストのスレッドが行う。
#[test]
#[cfg_attr(miri, ignore = "the real driver makes OS calls Miri does not support")]
fn each_worker_makes_its_driver_on_first_need() {
    let (port, accepting, asleep) = (Mutex::new(0u16), AtomicBool::new(false), Latch::default());
    let client = Mutex::new(None::<TcpStream>);
    let (listener, peer) = (Mutex::new(0), Latch::default());
    let hook = Hook::opening(vec![(1, vec![&peer, &asleep])], |k, point| {
        match (k, point) {
            (1, Point::Kernel(Label::Idle(Idle::Sleep))) if accepting.load(Ordering::SeqCst) => {
                asleep.open();
            }
            (0, Point::Kernel(Label::Verdict(Verdict::WaitUntil))) => {
                let mut client = client.lock().unwrap();
                let port = *port.lock().unwrap();
                if client.is_none() && port != 0 {
                    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
                    stream.write_all(b"x").unwrap();
                    *client = Some(stream);
                }
            }
            _ => {}
        }
    });
    // 各workerが`own_driver`でdriverを得たか。項の中では確かめず、runの後に確かめる。項の中のpanicは、ほかのworkerを
    // latchで待たせたままにするからである
    let made = [AtomicBool::new(false), AtomicBool::new(false)];
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) if core.index() == 0 => {
                started(core, entry.cell);
                peer.wait();
                // SAFETY: 借用はすぐに落とし、driverのメソッドを呼ばない。
                made[0].store(
                    unsafe { core.own_driver() }.unwrap().is_some(),
                    Ordering::SeqCst,
                );
                asleep.wait();
                finish(core, ctx, entry.cell);
            }
            Item::Entry(entry) => {
                let _latches = Opens::on_panic(vec![&peer, &asleep]);
                let worker = ctx.heap().worker();
                match entry.kind {
                    EntryKind::Start => {
                        started(core, entry.cell);
                        // SAFETY: 借用はすぐに落とし、driverのメソッドを呼ばない。
                        let has = unsafe { core.own_driver() }.unwrap().is_some();
                        made[1].store(has, Ordering::SeqCst);
                        if !has {
                            peer.open();
                            asleep.open();
                            finish(core, ctx, entry.cell);
                            return Ok(());
                        }
                        let t = listen(core, ctx, "127.0.0.1");
                        *listener.lock().unwrap() = t;
                        park_op(core, ctx, entry.cell, t);
                    }
                    EntryKind::ResumeIo { wake, op } => {
                        resume_io(core, entry.cell, wake);
                        if op == *listener.lock().unwrap() {
                            // SAFETY: このファイルの頭の約束による。
                            let l = unsafe {
                                cells::take_made(core.shared(), ctx, op, worker, Made::Listener)
                            }
                            .unwrap();
                            // SAFETY: このファイルの頭の約束による。
                            *port.lock().unwrap() =
                                unsafe { cells::local_port(ctx, l) }.unwrap() as u16;
                            // SAFETY: このファイルの頭の約束による。
                            let here = unsafe { core.here() };
                            // SAFETY: 借用は`cells`の関数にだけ渡す。
                            let mut driver = unsafe { core.own_driver() }.unwrap();
                            let t = unsafe {
                                cells::submit_accept(
                                    core.shared(),
                                    &here,
                                    ctx,
                                    driver.as_deref_mut(),
                                    worker,
                                    0,
                                    l,
                                )
                            }
                            .unwrap();
                            drop(driver);
                            accepting.store(true, Ordering::SeqCst);
                            peer.open();
                            park_op(core, ctx, entry.cell, t);
                        } else {
                            // SAFETY: このファイルの頭の約束による。
                            let stream = unsafe {
                                cells::take_made(core.shared(), ctx, op, worker, Made::Stream)
                            }
                            .unwrap();
                            // SAFETY: このファイルの頭の約束による。
                            unsafe { ctx.heap_mut().decref(stream) }.unwrap();
                            finish(core, ctx, entry.cell);
                        }
                    }
                    EntryKind::Resume { .. } => unreachable!("the task waits only for its ops"),
                }
            }
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    };
    let outcome = run_config(
        &many(2, hook.clone(), &enter),
        &merged(2, Clock::Real),
        None,
    );
    assert!(made.iter().all(|made| made.load(Ordering::SeqCst)));
    // ほかの欄のあるrunでは、worker 0は保留がなくても戻らない待ちで待つので、`WaitUntil`の待ちが`stalled`を答えて判定を
    // やり直させることはない
    let verdict: Vec<Verdict> = hook
        .labels(0)
        .into_iter()
        .filter_map(|label| match label {
            Label::Verdict(effect) => Some(effect),
            _ => None,
        })
        .collect();
    assert!(verdict.contains(&Verdict::WaitUntil));
    for pair in verdict.windows(2) {
        if pair[0] == Verdict::WaitUntil {
            assert_eq!(pair[1], Verdict::Restart, "{verdict:?}");
        }
    }
    assert_eq!(outcome.stop, None);
    assert!(client.lock().unwrap().is_some());
}

/// 本物の時計で受けたストリームは、まだどのdriverにも縛られず、最初にそれを引く操作を受け付けたworkerのdriverが取り込む。
/// worker 1のタスクが待ち受けて受け、ストリームを閉包としてworker 0のタスクに渡し、そのタスクがそれから読む。読みのhost
/// はworker 0で、そのdriverがストリームを取り込んだ。相手は読みが出た後に書くので、読みは出たときには終わらない。
#[test]
#[cfg_attr(miri, ignore = "the real driver makes OS calls Miri does not support")]
fn an_accepted_stream_is_adopted_by_its_first_user() {
    let port = Mutex::new(0u16);
    let client = Mutex::new(None::<TcpStream>);
    let (connect, write) = (Latch::default(), Latch::default());
    let tokens = Mutex::new(Vec::<i64>::new());
    let got = Mutex::new(Vec::<u8>::new());
    let scope = Mutex::new(None::<CellRef>);
    // 読む前のストリームが縛られていなかったか、worker 0がdriverを持っていたか、読みを出した直後の区画0の`in_flight`。
    // 項の中では確かめず、runの後に確かめる。項の中のpanicは、ほかのworkerをlatchで待たせたままにするからである
    let seen = Mutex::new(None::<(bool, bool, usize)>);
    let hook = Hook::opening(vec![(0, vec![&write]), (1, vec![&connect])], |_, _| {});
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let root = open_root(core);
                *scope.lock().unwrap() = Some(root);
                spawn_on(core, ctx, root, 1);
            }
            Item::Entry(entry) if core.index() == 0 => {
                let _write = Opens::on_panic(vec![&write]);
                let worker = ctx.heap().worker();
                match entry.kind {
                    EntryKind::Start => {
                        started(core, entry.cell);
                        let s = entry.word;
                        // SAFETY: このファイルの頭の約束による。閉包は始まりの項が持つストリームの唯一の参照である。
                        let unbound = unsafe { cells::stream_unbound(ctx, s) }.unwrap();
                        // SAFETY: このファイルの頭の約束による。
                        let buf = unsafe { ctx.heap_mut() }.alloc_bytes_room(16);
                        // SAFETY: このファイルの頭の約束による。
                        let here = unsafe { core.here() };
                        // SAFETY: 借用は`cells`の関数にだけ渡す。
                        let mut driver = unsafe { core.own_driver() }.unwrap();
                        let made = driver.is_some();
                        // SAFETY: このファイルの頭の約束による。
                        let t = unsafe {
                            cells::submit_read(
                                core.shared(),
                                &here,
                                ctx,
                                driver.as_deref_mut(),
                                worker,
                                0,
                                buf,
                                s,
                            )
                        }
                        .unwrap();
                        drop(driver);
                        let hosted = core.shared().lock().in_flight(0);
                        *seen.lock().unwrap() = Some((unbound, made, hosted));
                        write.open();
                        park_op(core, ctx, entry.cell, t);
                    }
                    EntryKind::ResumeIo { wake, op } => {
                        resume_io(core, entry.cell, wake);
                        // SAFETY: このファイルの頭の約束による。
                        let bytes =
                            unsafe { cells::take_bytes(core.shared(), ctx, op, worker) }.unwrap();
                        // SAFETY: このファイルの頭の約束による。
                        let heap = unsafe { ctx.heap_mut() };
                        got.lock()
                            .unwrap()
                            .extend_from_slice(unsafe { &*heap.bytes(bytes).unwrap() });
                        // SAFETY: このファイルの頭の約束による。
                        unsafe { heap.decref(bytes) }.unwrap();
                        finish(core, ctx, entry.cell);
                    }
                    EntryKind::Resume { .. } => unreachable!("the task waits only for its op"),
                }
            }
            Item::Entry(entry) => {
                let _connect = Opens::on_panic(vec![&connect]);
                let worker = ctx.heap().worker();
                let step = tokens.lock().unwrap().len();
                match entry.kind {
                    EntryKind::Start => {
                        started(core, entry.cell);
                        let t = listen(core, ctx, "127.0.0.1");
                        tokens.lock().unwrap().push(t);
                        park_op(core, ctx, entry.cell, t);
                        return Ok(());
                    }
                    EntryKind::ResumeIo { wake, .. } => resume_io(core, entry.cell, wake),
                    EntryKind::Resume { .. } => unreachable!("the task waits only for its ops"),
                }
                let last = *tokens.lock().unwrap().last().unwrap();
                if step == 2 {
                    // SAFETY: このファイルの頭の約束による。
                    let s =
                        unsafe { cells::take_made(core.shared(), ctx, last, worker, Made::Stream) }
                            .unwrap();
                    let root = scope.lock().unwrap().unwrap();
                    spawn_on_with(core, ctx, root, 0, s);
                    finish(core, ctx, entry.cell);
                    return Ok(());
                }
                // SAFETY: このファイルの頭の約束による。
                let l =
                    unsafe { cells::take_made(core.shared(), ctx, last, worker, Made::Listener) }
                        .unwrap();
                *port.lock().unwrap() = unsafe { cells::local_port(ctx, l) }.unwrap() as u16;
                connect.open();
                // SAFETY: このファイルの頭の約束による。
                let here = unsafe { core.here() };
                // SAFETY: 借用は`cells`の関数にだけ渡す。
                let mut driver = unsafe { core.own_driver() }.unwrap();
                // SAFETY: このファイルの頭の約束による。
                let next = unsafe {
                    cells::submit_accept(
                        core.shared(),
                        &here,
                        ctx,
                        driver.as_deref_mut(),
                        worker,
                        0,
                        l,
                    )
                }
                .unwrap();
                drop(driver);
                tokens.lock().unwrap().push(next);
                park_op(core, ctx, entry.cell, next);
            }
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    };
    // 接続はrunの外のスレッドが行う。worker 0の項が接続を待つと、worker 0が受け持つ操作の完了を止めるからである。runが
    // 接続の前に終わったら、ポートのないままそのスレッドを放す
    let outcome = thread::scope(|s| {
        s.spawn(|| {
            connect.wait();
            let port = *port.lock().unwrap();
            if port != 0 {
                let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
                write.wait();
                c.write_all(b"x").unwrap();
                *client.lock().unwrap() = Some(c);
            }
        });
        let outcome = run_config(&many(2, hook, &enter), &merged(2, Clock::Real), None);
        connect.open();
        write.open();
        outcome
    });
    assert_eq!(outcome.stop, None);
    let (unbound, made, hosted) = seen.lock().unwrap().expect("worker 0's task read");
    assert_eq!(hosted, 1, "worker 0 hosts the read");
    assert!(made, "worker 0 has a driver for the read");
    assert!(unbound, "the stream was unbound before the read");
    assert_eq!(*got.lock().unwrap(), b"x");
}

/// ほかのworkerのただの起こし (知らせのない`WorkerCore::wake`) で戻ったdriverの待ちが、同じ待ちで読みの完了も集めたら、
/// worker 1はまた眠らずに、その完了が再開したタスクを動かす。読みの準備と起こしは、worker 1がdriverで待つ前に、その
/// `Sleep`の地点で揃える。起こすタスクは、読みを出したタスクがworker 0に置く。接続はrunの外のスレッドが行い、どのlatch
/// も、それを開く項かフックのどの出口でも開く。待つのは接続の完了とlatchだけで、時間は待たない。
#[test]
#[cfg_attr(miri, ignore = "the real driver makes OS calls Miri does not support")]
fn a_completion_collected_after_a_plain_wake_is_run() {
    let (port, reading) = (Mutex::new(0u16), AtomicBool::new(false));
    let (connect, connected) = (Latch::default(), Latch::default());
    let (go, rung) = (Latch::default(), Latch::default());
    let client = Mutex::new(None::<TcpStream>);
    let got = Mutex::new(Vec::<u8>::new());
    let scope = Mutex::new(None::<CellRef>);
    let leaves = vec![(0, vec![&rung]), (1, vec![&go, &connect])];
    let hook = Hook::opening(leaves, |k, point| {
        if (k, point) == (1, Point::Kernel(Label::Idle(Idle::Sleep)))
            && reading.swap(false, Ordering::SeqCst)
        {
            let _go = Opens::always(vec![&go]);
            connected.wait();
            if let Some(client) = client.lock().unwrap().as_mut() {
                client.write_all(b"x").unwrap();
            }
            go.open();
            rung.wait();
        }
    });
    let tokens = Mutex::new(Vec::<i64>::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let root = open_root(core);
                *scope.lock().unwrap() = Some(root);
                spawn_on(core, ctx, root, 1);
            }
            Item::Entry(entry) if core.index() == 0 => {
                let _rung = Opens::always(vec![&rung]);
                started(core, entry.cell);
                go.wait();
                // worker 1の眠った形を終え、driverのwakerを鳴らす。知らせは送らない
                core.wake(1);
                rung.open();
                finish(core, ctx, entry.cell);
            }
            Item::Entry(entry) => {
                let _latches = Opens::on_panic(vec![&go, &connect]);
                let step = tokens.lock().unwrap().len();
                match entry.kind {
                    EntryKind::Start => {
                        started(core, entry.cell);
                        let t = listen(core, ctx, "127.0.0.1");
                        tokens.lock().unwrap().push(t);
                        park_op(core, ctx, entry.cell, t);
                        return Ok(());
                    }
                    EntryKind::ResumeIo { wake, .. } => resume_io(core, entry.cell, wake),
                    EntryKind::Resume { .. } => unreachable!("the task waits only for its ops"),
                }
                let last = *tokens.lock().unwrap().last().unwrap();
                let next = match step {
                    1 => {
                        let (p, t) = accept(core, ctx, last);
                        *port.lock().unwrap() = p;
                        connect.open();
                        t
                    }
                    2 => {
                        let t = read(core, ctx, last);
                        // 起こすタスクは、worker 1が読みを待つようになってから置く。worker 0の項が先にlatchで待つと、
                        // worker 0が受け持つかもしれない操作を止めるからである
                        let root = scope.lock().unwrap().unwrap();
                        spawn_on(core, ctx, root, 0);
                        reading.store(true, Ordering::SeqCst);
                        t
                    }
                    _ => {
                        got.lock().unwrap().extend(take_read(core, ctx, last));
                        finish(core, ctx, entry.cell);
                        return Ok(());
                    }
                };
                tokens.lock().unwrap().push(next);
                park_op(core, ctx, entry.cell, next);
            }
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    };
    let outcome = thread::scope(|s| {
        s.spawn(|| {
            connect.wait();
            let port = *port.lock().unwrap();
            if port != 0 {
                *client.lock().unwrap() = TcpStream::connect(("127.0.0.1", port)).ok();
            }
            connected.open();
        });
        let outcome = run_config(&many(2, hook, &enter), &merged(2, Clock::Real), None);
        connect.open();
        outcome
    });
    assert_eq!(outcome.stop, None);
    assert_eq!(*got.lock().unwrap(), b"x");
}

/// `points`のうち、`first`が`then`より前に来るか。`first`がなければ偽である。
fn before(points: &[Point], first: Point, then: Point) -> bool {
    let at = |wanted: Point| points.iter().position(|&point| point == wanted);
    match (at(first), at(then)) {
        (Some(a), Some(b)) => a < b,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// 起きているhostに届いたbinのための起こしは、ただの起こしで`woken`だけを運ぶ。それを下ろす静かでない`Park`は集める
/// ので、ほかのworkerが落としたハンドルは、hostが次に眠る前に閉じる。worker 1のタスクが待ち受けを作ってworker 0の
/// タスクに渡し、worker 1の`Park`の地点で、worker 0がそれを落として起こしを鳴らし終えるまで待つ。読むのはworker 1の
/// 自分の地点の順だけである。
#[test]
#[cfg_attr(miri, ignore = "the real driver makes OS calls Miri does not support")]
fn a_handle_dropped_for_an_awake_host_is_closed() {
    let (armed, dropped, inboxed) = (
        AtomicBool::new(false),
        AtomicBool::new(false),
        AtomicBool::new(false),
    );
    let (go, rung) = (Latch::default(), Latch::default());
    let after = Mutex::new(Vec::<Point>::new());
    let hook = Hook::opening(vec![(0, vec![&rung]), (1, vec![&go])], |k, point| {
        if k == 1 && dropped.load(Ordering::SeqCst) {
            after.lock().unwrap().push(point);
        }
        match (k, point) {
            (1, Point::Kernel(Label::Idle(Idle::Park))) if armed.swap(false, Ordering::SeqCst) => {
                let _go = Opens::always(vec![&go]);
                go.open();
                rung.wait();
            }
            (0, Point::Kernel(Label::Loop(Step::Inbox | Step::Look)))
                if dropped.load(Ordering::SeqCst) =>
            {
                inboxed.store(true, Ordering::SeqCst);
            }
            // `Inbox`か`Look`の手順の後の最初の地点。その手順の`ring_hosts`は終わっている
            (0, _) if inboxed.swap(false, Ordering::SeqCst) => rung.open(),
            _ => {}
        }
    });
    let scope = Mutex::new(None::<CellRef>);
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let root = open_root(core);
                *scope.lock().unwrap() = Some(root);
                spawn_on(core, ctx, root, 1);
            }
            Item::Entry(entry) if core.index() == 0 => {
                let _rung = Opens::on_panic(vec![&rung]);
                started(core, entry.cell);
                go.wait();
                // SAFETY: このファイルの頭の約束による。閉包は始まりの項が持つ待ち受けの唯一の参照である。
                unsafe { ctx.heap_mut().decref(entry.word) }.unwrap();
                dropped.store(true, Ordering::SeqCst);
                finish(core, ctx, entry.cell);
            }
            Item::Entry(entry) => {
                let _go = Opens::on_panic(vec![&go]);
                let worker = ctx.heap().worker();
                match entry.kind {
                    EntryKind::Start => {
                        started(core, entry.cell);
                        let t = listen(core, ctx, "127.0.0.1");
                        park_op(core, ctx, entry.cell, t);
                    }
                    EntryKind::ResumeIo { wake, op } => {
                        resume_io(core, entry.cell, wake);
                        // SAFETY: このファイルの頭の約束による。
                        let l = unsafe {
                            cells::take_made(core.shared(), ctx, op, worker, Made::Listener)
                        }
                        .unwrap();
                        let root = scope.lock().unwrap().unwrap();
                        spawn_on_with(core, ctx, root, 0, l);
                        armed.store(true, Ordering::SeqCst);
                        finish(core, ctx, entry.cell);
                    }
                    EntryKind::Resume { .. } => unreachable!("the task waits only for its ops"),
                }
            }
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    };
    let outcome = run_config(&many(2, hook, &enter), &merged(2, Clock::Real), None);
    let after = after.lock().unwrap();
    assert!(
        before(
            &after,
            Point::Shell(ShellPoint::HandBack),
            Point::Kernel(Label::Idle(Idle::Sleep))
        ),
        "{after:?}"
    );
    assert_eq!(outcome.stop, None);
}

/// 判定の`Restart`は`woken`を下ろすので、worker 0は空きの手順に戻る前に集める。仮想の時計ではworker 0がすべての
/// ハンドルを受け持つ。worker 1のタスクが待ち受けを持ち、worker 0の判定が`Wait`で待つ地点で、worker 1がそれを落として
/// 起こしを鳴らし終えるまで待つ。読むのはworker 0の自分の地点の順だけである。
#[test]
fn a_handle_dropped_during_the_verdict_is_closed() {
    let (submitted, held, dropped) = (
        AtomicBool::new(false),
        AtomicBool::new(false),
        AtomicBool::new(false),
    );
    let (waiting, parked) = (Latch::default(), Latch::default());
    let after = Mutex::new(Vec::<Point>::new());
    let hook = Hook::opening(vec![(0, vec![&waiting, &parked])], |k, point| {
        if k == 0 && dropped.load(Ordering::SeqCst) {
            after.lock().unwrap().push(point);
        }
        match (k, point) {
            // 待ち受けを自分のdriverに出した。仮想のdriverはそれをすぐに終え、完了をworker 1に送る
            (0, Point::Shell(ShellPoint::Submit)) if !dropped.load(Ordering::SeqCst) => {
                submitted.store(true, Ordering::SeqCst)
            }
            // その後の判定の待ち。worker 0は眠った形のまま、worker 1が起こすまでそこを出ない
            (0, Point::Kernel(Label::Verdict(Verdict::Wait)))
                if submitted.load(Ordering::SeqCst) =>
            {
                waiting.open()
            }
            (0, Point::Kernel(Label::Idle(Idle::Park))) if dropped.load(Ordering::SeqCst) => {
                parked.open()
            }
            _ => {}
        }
    });
    let scope = Mutex::new(None::<CellRef>);
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let root = open_root(core);
                *scope.lock().unwrap() = Some(root);
                spawn_on(core, ctx, root, 1);
            }
            Item::Entry(entry) => {
                let _latches = Opens::on_panic(vec![&waiting, &parked]);
                let worker = ctx.heap().worker();
                match entry.kind {
                    EntryKind::Start if entry.word == Word::UNIT && held_once(&held, &dropped) => {
                        started(core, entry.cell);
                        let t = listen(core, ctx, "127.0.0.1");
                        park_op(core, ctx, entry.cell, t);
                    }
                    EntryKind::Start => {
                        // 落とした後に置いたタスク。worker 0が次の`Park`に来るまで、根のスコープを開けておく
                        started(core, entry.cell);
                        parked.wait();
                        finish(core, ctx, entry.cell);
                    }
                    EntryKind::ResumeIo { wake, op } => {
                        resume_io(core, entry.cell, wake);
                        // SAFETY: このファイルの頭の約束による。
                        let l = unsafe {
                            cells::take_made(core.shared(), ctx, op, worker, Made::Listener)
                        }
                        .unwrap();
                        held.store(true, Ordering::SeqCst);
                        waiting.wait();
                        // SAFETY: このファイルの頭の約束による。待ち受けの唯一の参照を、このタスクのIDの下で放す。
                        unsafe { ctx.heap_mut().decref(l) }.unwrap();
                        dropped.store(true, Ordering::SeqCst);
                        let root = scope.lock().unwrap().unwrap();
                        spawn(core, ctx, root);
                        finish(core, ctx, entry.cell);
                    }
                    EntryKind::Resume { .. } => unreachable!("the task waits only for its ops"),
                }
            }
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    };
    let outcome = run_config(&many(2, hook, &enter), &merged(2, Clock::Virtual), None);
    let after = after.lock().unwrap();
    assert!(
        before(
            &after,
            Point::Shell(ShellPoint::HandBack),
            Point::Kernel(Label::Idle(Idle::Park))
        ),
        "{after:?}"
    );
    assert_eq!(outcome.stop, None);
}

/// 最初のタスクの始まりか。落とす前に置いたタスクはそれだけである。
fn held_once(held: &AtomicBool, dropped: &AtomicBool) -> bool {
    !held.load(Ordering::SeqCst) && !dropped.load(Ordering::SeqCst)
}
