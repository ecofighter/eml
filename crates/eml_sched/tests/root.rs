//! 根のスコープとrunの終わり (docs/spec/scheduler.mdの「根」「判定」「workerのループ」)。

// SAFETY: このファイルの`unsafe`の呼び出しは、`Scripts::resuming`、項の`cells`の呼び出しと`WorkerCore::here`、テスト
// が自分の`Ctx`に行うヒープの操作である。`Scripts::resuming`に渡す`Ctx`は、このテストのスレッドで作るか前のrunから
// 取り戻したもので、渡すrunは`Start.session`を持ち、このテストのスレッドで動く。項は、自分が借りた核と`Ctx`の上で、
// `Here`を`cells`の関数にだけ渡し、置く語は即値だけである。例外は`a_boxed_closure_is_released_by_its_item`と
// `a_boxed_closure_left_by_a_halt_stays_counted`である。`main`はその`Ctx`に確保した物体1つを閉包として置き、タスクの
// 項がそれをちょうど1回放すか、誰も放さない。

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eml_heap::{Checked, Control, Ctx, Owners, Word};
use eml_io::{Clock, Timebase};
use eml_sched::cells::{CellRef, WOKE};
use eml_sched::config::RunConfig;
use eml_sched::driver::{RunClock, Signal, VirtualSignal};
use eml_sched::error::RunFault;
use eml_sched::exec::{Halt, Workers};
use eml_sched::job::{EntryKind, Item, Root};
use eml_sched::policy::{InOrder, Point};
use eml_sched::run::{Cause, Stopped};
use eml_sched::script::Scripts;
use eml_sched::sequence::{self, Carried, Outcome, Start};
use eml_steps::Label;
use eml_steps::idle::Effect as Idle;
use eml_steps::verdict::Effect as Verdict;

use crate::clock::{resumed, sleep_for};
use crate::support::{
    Behaviour, Fake, Hook, Latch, control, finish, host, job, many, one, open_root, park, park_op,
    run, run_config, run_then_wait, separate, spawn, spawn_on, spawn_with, started, submit_job,
};

fn fault(fault: RunFault) -> Option<Stopped> {
    Some(Stopped {
        worker: 0,
        cause: Cause::Fault(fault),
    })
}

/// `main`が根のスコープを開いてタスクを1つ置き、そのタスクが終わると、スコープが閉じてrunが終わる。
#[test]
fn the_run_ends_when_the_root_scope_closes() {
    let ran = AtomicU32::new(0);
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                assert_eq!(entry.kind, EntryKind::Start);
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
                ran.fetch_add(1, Ordering::Relaxed);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    });
    let control = control(1);
    let outcome = run(&scripts, &control);
    assert_eq!(outcome.stop, None);
    assert_eq!(ran.load(Ordering::Relaxed), 1);
    assert_eq!(control.worker_bits(0) & Control::END, 0);
}

/// 結果の項は、根のスコープが閉じた後に1回だけ動く。
#[test]
fn the_result_item_runs_after_the_scope_closes() {
    let order = Mutex::new(Vec::new());
    let root = Mutex::new(None::<CellRef>);
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                *root.lock().unwrap() = Some(scope);
                spawn(core, ctx, scope);
                order.lock().unwrap().push("main");
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                let scope = root.lock().unwrap().unwrap();
                assert!(!core.shared().lock().closed(scope).unwrap());
                finish(core, ctx, entry.cell);
                order.lock().unwrap().push("task");
            }
            Item::Root(Root::Result) => {
                let scope = root.lock().unwrap().unwrap();
                assert!(core.shared().lock().closed(scope).unwrap());
                order.lock().unwrap().push("result");
            }
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
    assert_eq!(*order.lock().unwrap(), ["main", "task", "result"]);
}

/// `main`が置いたタスクと、そのタスクが置いたタスクは、どちらも結果の項より先に動く。
#[test]
fn a_task_started_by_main_runs_before_the_end() {
    let order = Mutex::new(Vec::new());
    let first = Mutex::new(None::<CellRef>);
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                *first.lock().unwrap() = Some(spawn(core, ctx, scope));
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                if Some(entry.cell) == *first.lock().unwrap() {
                    let scope = core.shared().lock().current_of(entry.cell).unwrap();
                    spawn(core, ctx, scope);
                    order.lock().unwrap().push("first");
                } else {
                    order.lock().unwrap().push("second");
                }
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => order.lock().unwrap().push("result"),
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
    assert_eq!(*order.lock().unwrap(), ["first", "second", "result"]);
}

/// タスクが待つタスクが終わると、待つタスクは継続と`WOKE`で再開する。
#[test]
fn a_resumed_task_gets_its_wake() {
    let k = Word::imm(41);
    let tasks = Mutex::new(Vec::<CellRef>::new());
    let resumed = Mutex::new(None);
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                let a = spawn(core, ctx, scope);
                let b = spawn(core, ctx, scope);
                *tasks.lock().unwrap() = vec![a, b];
            }
            Item::Entry(entry) => {
                let [a, b] = tasks.lock().unwrap()[..] else {
                    unreachable!()
                };
                match entry.kind {
                    EntryKind::Start if entry.cell == a => {
                        started(core, a);
                        let run = core.shared().lock().park(b.encode(), a, k).unwrap();
                        assert!(run.is_none(), "b has not finished");
                    }
                    EntryKind::Start => {
                        started(core, b);
                        finish(core, ctx, b);
                    }
                    EntryKind::Resume { wake } => {
                        assert_eq!(entry.cell, a);
                        let wake = core.shared().lock().resumed(a, wake, false).unwrap();
                        *resumed.lock().unwrap() = Some((wake, entry.word));
                        finish(core, ctx, a);
                    }
                    EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
                }
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
    assert_eq!(*resumed.lock().unwrap(), Some((WOKE, k)));
}

/// どの項も、空の`evv`で、yieldの途中でなく、置いた失敗なしに開く。タスクの項はタスクのIDの下で、根の項はworkerの
/// IDの下で動く。
#[test]
fn an_item_opens_with_an_empty_evidence_vector() {
    let home = Mutex::new(None::<u32>);
    let items = AtomicU32::new(0);
    let scripts = one(|core, ctx, item| {
        assert_eq!(ctx.evv_word(), Word::UNIT);
        assert_eq!(ctx.yielding(), 0);
        assert!(ctx.take_fault().is_none());
        items.fetch_add(1, Ordering::Relaxed);
        match item {
            Item::Root(root) => {
                let id = ctx.heap().worker();
                let mut home = home.lock().unwrap();
                assert_eq!(*home.get_or_insert(id), id);
                if root == Root::Main {
                    let scope = open_root(core);
                    spawn(core, ctx, scope);
                }
            }
            Item::Entry(entry) => {
                assert_eq!(ctx.heap().worker(), entry.worker);
                assert_ne!(Some(entry.worker), *home.lock().unwrap());
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
            }
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
    assert_eq!(items.load(Ordering::Relaxed), 3);
}

/// 根のスコープが開いたまま、どのタスクも待っていて、待ちを終わらせるものがない。
#[test]
fn every_task_waiting_is_a_deadlock() {
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                let scope = core.shared().lock().current_of(entry.cell).unwrap();
                let run = core
                    .shared()
                    .lock()
                    .park(scope.encode(), entry.cell, Word::imm(1))
                    .unwrap();
                assert!(run.is_none(), "the scope is open");
            }
            Item::Root(Root::Result) => unreachable!("the scope never closes"),
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    });
    let control = control(1);
    let outcome = run(&scripts, &control);
    assert_eq!(outcome.stop, fault(RunFault::Deadlock));
    assert_eq!(control.worker_bits(0) & Control::END, 0);
}

/// worker 1が持つタスクは、workerが1つのrunでは置けない。知らせを送る先がないので、内部の誤りである。
#[test]
fn a_task_placed_on_another_worker_of_a_run_of_one_is_an_internal_error() {
    let entries = AtomicU32::new(0);
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                let spawner = ctx.heap().worker();
                // SAFETY: このファイルの頭の約束による。
                let here = unsafe { core.here() };
                // SAFETY: このファイルの頭の約束による。閉包は即値である。
                let started = unsafe {
                    core.shared()
                        .lock()
                        .start(ctx, &here, scope, spawner, 1, Word::UNIT, false)
                };
                assert!(matches!(started, Ok(Some((_, None)))));
            }
            _ => {
                entries.fetch_add(1, Ordering::Relaxed);
            }
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(
        outcome.stop,
        fault(RunFault::Internal(
            "a notice is sent to a worker the run does not have"
        ))
    );
    assert_eq!(entries.load(Ordering::Relaxed), 0);
}

/// セッションの`Ctx`で動く、根のスコープにタスクを1つ置く`main`の閉包。`halt`ならタスクの項が止まる。
fn session_main(
    halt: bool,
) -> impl Fn(&mut eml_sched::core::WorkerCore<InOrder>, &mut Ctx<Checked>, Item) -> Result<(), Halt>
+ Send
+ Sync {
    move |core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(_) if halt => return Err(Halt::Stopped),
            Item::Entry(entry) => {
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    }
}

/// 1つのセッションの`Ctx`の上で、成功するrun、タスクの項で止まるrun、テストの回復、成功するrunを続ける。どのrunの後
/// も回復の後も`Ctx`は同じIDの下にあり、3つ目のrunの`main`もそのIDで動く。
#[test]
fn two_runs_on_one_ctx_with_a_failure_between() {
    let control = control(1);
    let mut ctx = Ctx::<Checked>::new(control.clone(), host());
    let mut carried = Carried::new(&RunConfig::new(Clock::virtual_time()));
    let first = ctx.heap().worker();
    let mains = Mutex::new(Vec::new());
    for (halt, stop) in [
        (false, None),
        (
            true,
            Some(Stopped {
                worker: 0,
                cause: Cause::Halt,
            }),
        ),
        (false, None),
    ] {
        let owners = ctx.heap().owners();
        {
            let inner = session_main(halt);
            let enter = |core: &mut eml_sched::core::WorkerCore<InOrder>,
                         ctx: &mut Ctx<Checked>,
                         item: Item| {
                if item == Item::Root(Root::Main) {
                    mains.lock().unwrap().push(ctx.heap().worker());
                }
                inner(core, ctx, item)
            };
            // SAFETY: このファイルの頭の約束による。
            let scripts = unsafe { Scripts::resuming(ctx, |_| InOrder, vec![Box::new(enter)]) };
            let outcome = run_session(&scripts, &control, &owners, carried);
            assert_eq!(outcome.stop, stop);
            assert_eq!(outcome.retired.len(), 1);
            carried = outcome.carried.expect("a session run returns its carried");
            ctx = outcome
                .retired
                .into_iter()
                .next()
                .unwrap()
                .retired
                .expect("the resumed Ctx comes back");
        }
        assert_eq!(control.worker_bits(0) & Control::END, 0);
        assert_eq!(ctx.heap().worker(), first);
        if halt {
            // SAFETY: 根の表は空で、ほかのヒープはない。
            unsafe { ctx.recover() }.unwrap();
            assert_eq!(ctx.heap().worker(), first);
        }
    }
    assert_eq!(*mains.lock().unwrap(), [first; 3]);
}

/// タスクの項が`Halt::Stopped`で止まっても、workerはループの始めのIDに戻る。前のrunから続く`Ctx`ではセッションのIDに、作った
/// `Ctx`では0に戻る。
#[test]
fn a_halt_inside_a_task_returns_to_the_home_id() {
    let control = control(1);
    let mut ctx = Ctx::<Checked>::new(control.clone(), host());
    // SAFETY: 切り替えるのは即値の`evv`で、yieldの途中ではない。
    let session = unsafe {
        let id = ctx.heap_mut().fork_worker();
        ctx.switch_task(Word::UNIT, id);
        id
    };
    let owners = ctx.heap().owners();
    let ctx = {
        // SAFETY: このファイルの頭の約束による。
        let scripts =
            unsafe { Scripts::resuming(ctx, |_| InOrder, vec![Box::new(session_main(true))]) };
        let outcome = run_session(
            &scripts,
            &control,
            &owners,
            Carried::new(&RunConfig::new(Clock::virtual_time())),
        );
        assert_eq!(
            outcome.stop,
            Some(Stopped {
                worker: 0,
                cause: Cause::Halt
            })
        );
        outcome.retired.into_iter().next().unwrap().retired.unwrap()
    };
    assert_eq!(ctx.heap().worker(), session);
    let scripts = one(session_main(true));
    let outcome = run(&scripts, &control);
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 0,
            cause: Cause::Halt
        })
    );
    let retired = outcome.retired.into_iter().next().unwrap().retired.unwrap();
    assert_eq!(retired.heap().worker(), 0);
}

/// 期限で眠るタスクは、待ちを終わらせる源を持つので、デッドロックではない。
#[test]
fn a_task_parked_on_a_deadline_is_not_a_deadlock() {
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    let run = core
                        .shared()
                        .lock()
                        .park_time(0, 5, entry.cell, Word::imm(1))
                        .unwrap();
                    assert!(run.is_none(), "the deadline has not passed");
                }
                _ => {
                    core.shared()
                        .lock()
                        .resumed(entry.cell, WOKE, false)
                        .unwrap();
                    finish(core, ctx, entry.cell);
                }
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_ne!(outcome.stop, fault(RunFault::Deadlock));
}

/// `main`は自分の`Ctx`に確保した物体を閉包とするタスクを置き、タスクの項がそれをタスクのIDの下で放す。runの後、ヒープ
/// に物体は残らない。
#[test]
fn a_boxed_closure_is_released_by_its_item() {
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                // SAFETY: 物体はこの項が作り、その唯一の参照を始まりの項に渡す。
                let closure = unsafe { ctx.heap_mut() }.alloc_data(0, 1, 0, false);
                spawn_with(core, ctx, scope, closure);
            }
            Item::Entry(entry) => {
                assert_eq!(ctx.heap().worker(), entry.worker);
                started(core, entry.cell);
                // SAFETY: 始まりの項は閉包への参照を1つ持ち、タスクの行と同じく、タスクのIDの下でそれを1回放す。
                unsafe { ctx.heap_mut().decref(entry.word) }.unwrap();
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
    let mut ctx = outcome.retired.into_iter().next().unwrap().retired.unwrap();
    ctx.reclaim();
    assert!(ctx.leaks().is_empty(), "{:?}", ctx.leaks());
}

/// `main`が物体を閉包とするタスクを置いてから止まると、一度も動かなかったエントリは語に触れずに落ち、物体はヒープに
/// 数えられたまま残る。
#[test]
fn a_boxed_closure_left_by_a_halt_stays_counted() {
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                // SAFETY: 物体はこの項が作り、その唯一の参照を始まりの項に渡す。
                let closure = unsafe { ctx.heap_mut() }.alloc_data(0, 1, 0, false);
                spawn_with(core, ctx, scope, closure);
                Err(Halt::Stopped)
            }
            _ => unreachable!("main halts before any task runs"),
        }
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 0,
            cause: Cause::Halt
        })
    );
    let mut ctx = outcome.retired.into_iter().next().unwrap().retired.unwrap();
    ctx.reclaim();
    let leaks = ctx.leaks();
    assert_eq!(leaks.values().sum::<u64>(), 1, "{leaks:?}");
}

/// ループは根のスコープを、`main`が戻ったときに1回だけ読む。後の`set_root`は何も変えない。
#[test]
fn the_root_scope_is_read_once() {
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                core.set_root(entry.cell);
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
}

/// 前のrunから続く`Ctx`のworkerは、runの始めのIDで項の間を過ごし、runの後もそのIDにいる。
#[test]
fn a_resumed_ctx_returns_to_the_sessions_id() {
    let control = control(1);
    let mut ctx = Ctx::<Checked>::new(control.clone(), host());
    // SAFETY: 切り替えるのは即値の`evv`で、yieldの途中ではない。
    let session = unsafe {
        let id = ctx.heap_mut().fork_worker();
        ctx.switch_task(Word::UNIT, id);
        id
    };
    assert_ne!(session, 0);
    let seen = Mutex::new(Vec::new());
    let owners = ctx.heap().owners();
    let ctx = {
        let enter = |core: &mut eml_sched::core::WorkerCore<InOrder>,
                     ctx: &mut Ctx<Checked>,
                     item: Item| {
            seen.lock().unwrap().push(ctx.heap().worker());
            session_main(false)(core, ctx, item)
        };
        // SAFETY: このファイルの頭の約束による。
        let scripts = unsafe { Scripts::resuming(ctx, |_| InOrder, vec![Box::new(enter)]) };
        let outcome = run_session(
            &scripts,
            &control,
            &owners,
            Carried::new(&RunConfig::new(Clock::virtual_time())),
        );
        assert_eq!(outcome.stop, None);
        outcome.retired.into_iter().next().unwrap().retired.unwrap()
    };
    let seen = seen.into_inner().unwrap();
    assert_eq!(seen.len(), 3);
    assert_eq!(seen[0], session);
    assert_ne!(seen[1], session, "the task runs under its own ID");
    assert_eq!(seen[2], session);
    assert_eq!(ctx.heap().worker(), session);
}

/// セッションのrunは、workerを1つだけ持つ。2つのworkerのrunは何も始めない。
#[test]
fn a_session_run_with_two_workers_does_not_start() {
    let control = control(2);
    let ctx = Ctx::<Checked>::new(control.clone(), host());
    let owners = ctx.heap().owners();
    let calls = AtomicU32::new(0);
    let enter = |_: &mut eml_sched::core::WorkerCore<InOrder>, _: &mut Ctx<Checked>, _: Item| {
        calls.fetch_add(1, Ordering::Relaxed);
        Ok(())
    };
    // SAFETY: このファイルの頭の約束による。
    let scripts =
        unsafe { Scripts::resuming(ctx, |_| InOrder, vec![Box::new(enter), Box::new(enter)]) };
    let config = RunConfig::new(Clock::virtual_time()).with_control(control.clone());
    // SAFETY: このファイルの頭の約束による。
    let outcome = unsafe {
        sequence::run(
            &scripts,
            Start {
                owners: &owners,
                host: &host(),
                config: &config,
                driver: None,
                session: Some(Carried::new(&config)),
            },
        )
    };
    assert_eq!(
        outcome.stop,
        fault(RunFault::Internal("a session run has one worker"))
    );
    assert!(outcome.retired.is_empty());
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    assert_eq!(control.worker_bits(0) & Control::END, 0);
}

/// 所有者の表`owners`で、`carried`から続けるセッションのrunを動かす。
fn run_session<W: Workers>(
    workers: &W,
    control: &Arc<Control>,
    owners: &Owners,
    carried: Carried,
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
                session: Some(carried),
            },
        )
    }
}

/// 仮想の時計で始めた`Carried`と、その時間の基準。
fn virtual_carried(generations: Vec<u32>) -> (Carried, Arc<dyn Timebase>) {
    let clock = Clock::virtual_time().start();
    let carried = Carried {
        clock: RunClock::Made(Arc::clone(&clock)),
        generations,
    };
    (carried, clock)
}

/// `carried`の時計が、時間の基準`clock`か。
fn same_clock(carried: &Carried, clock: &Arc<dyn Timebase>) -> bool {
    matches!(&carried.clock, RunClock::Made(c) if Arc::ptr_eq(c, clock))
}

/// 根のスコープを開いた時刻を`roots`に積み、タスクが仮想の時計で5 ms眠ってから終わるセッションのrunの項。基準は
/// 外から進められないので、runの中から時計を進める。
fn sleeping_main(
    roots: &Mutex<Vec<(i64, u64)>>,
) -> impl Fn(&mut eml_sched::core::WorkerCore<InOrder>, &mut Ctx<Checked>, Item) -> Result<(), Halt>
+ Send
+ Sync
+ '_ {
    move |core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                roots
                    .lock()
                    .unwrap()
                    .push((scope.encode(), core.now_floor().unwrap()));
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    sleep_for(core, entry.cell, 5, Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    assert_eq!(resumed(core, entry.cell, wake), WOKE);
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    }
}

/// セッションのrunは、渡された時計で動き、同じ時計と、登録表の添字ごとの次のgenerationを返す。どのrunのタスクも
/// 5 ms眠るので、次のrunは前のrunが進めた時刻から始まり、時刻は戻らない。次のrunの根のスコープは、前のrunの根の
/// スコープと同じ添字を、より大きいgenerationで使う。セッションでないrunは何も返さない
/// (docs/spec/tasks.mdの「セルと登録表」)。
#[test]
fn a_session_run_returns_its_generations_and_clock() {
    let control = control(1);
    let roots = Mutex::new(Vec::new());
    let enter = sleeping_main(&roots);
    let (mut carried, clock) = virtual_carried(Vec::new());
    let mut ctx = Ctx::<Checked>::new(control.clone(), host());
    for _ in 0..2 {
        let owners = ctx.heap().owners();
        // SAFETY: このファイルの頭の約束による。
        let scripts = unsafe { Scripts::resuming(ctx, |_| InOrder, vec![Box::new(&enter)]) };
        let outcome = run_session(&scripts, &control, &owners, carried);
        assert_eq!(outcome.stop, None);
        carried = outcome.carried.expect("a session run returns its carried");
        assert!(same_clock(&carried, &clock));
        ctx = outcome.retired.into_iter().next().unwrap().retired.unwrap();
    }
    // 根のスコープとタスクの2つの添字はどちらも放したので、generationを1つ進めて返す
    assert_eq!(carried.generations, [2, 2]);
    // 番号は`(generation << 32) | index`である
    drop(enter);
    assert_eq!(roots.into_inner().unwrap(), [(0, 0), (1 << 32, 5)]);
    assert_eq!(clock.now(), Duration::from_millis(10));
    let outcome = run(&one(session_main(false)), &control);
    assert_eq!(outcome.stop, None);
    assert!(outcome.carried.is_none());
}

/// 何も始めずに断られたセッションのrunは、渡された`Carried`をそのまま返す。時計は前のrunが進めた時刻のままである。
#[test]
fn a_refused_session_run_returns_its_carried() {
    let control = control(2);
    let calls = AtomicU32::new(0);
    let enter = |_: &mut eml_sched::core::WorkerCore<InOrder>, _: &mut Ctx<Checked>, _: Item| {
        calls.fetch_add(1, Ordering::Relaxed);
        Ok(())
    };
    let scripts = many(2, InOrder, &enter);
    let (carried, clock) = virtual_carried(Vec::new());
    let roots = Mutex::new(Vec::new());
    let before = run_session(
        &one(sleeping_main(&roots)),
        &crate::support::control(1),
        &Owners::new(),
        carried,
    );
    assert_eq!(before.stop, None);
    let mut carried = before.carried.expect("a session run returns its carried");
    carried.generations = vec![4, u32::MAX, 9];
    let outcome = run_session(&scripts, &control, &Owners::new(), carried);
    assert_eq!(
        outcome.stop,
        fault(RunFault::Internal("a session run has one worker"))
    );
    let carried = outcome.carried.expect("a refused run returns its carried");
    assert!(same_clock(&carried, &clock));
    assert_eq!(carried.generations, [4, u32::MAX, 9]);
    assert_eq!(clock.now(), Duration::from_millis(5));
    assert_eq!(calls.load(Ordering::Relaxed), 0);
}

/// セッションのrunは自分のdriverを作る。driverを渡したセッションのrunは何も始めず、driverを落とし、渡された
/// `Carried`を返す。
#[test]
fn a_session_run_with_a_driver_is_refused() {
    let control = control(1);
    let calls = AtomicU32::new(0);
    let enter = |_: &mut eml_sched::core::WorkerCore<InOrder>, _: &mut Ctx<Checked>, _: Item| {
        calls.fetch_add(1, Ordering::Relaxed);
        Ok(())
    };
    let scripts = one(enter);
    let (driver, seen) = Fake::make(Behaviour::default());
    let (carried, clock) = virtual_carried(vec![1]);
    let config = RunConfig::new(Clock::virtual_time()).with_control(control.clone());
    // SAFETY: このファイルの頭の約束による。`Fake`はR-3の全体を守る。
    let outcome = unsafe {
        sequence::run(
            &scripts,
            Start {
                owners: &Owners::new(),
                host: &host(),
                config: &config,
                driver: Some(driver),
                session: Some(carried),
            },
        )
    };
    assert_eq!(
        outcome.stop,
        fault(RunFault::Internal("a session run makes its own driver"))
    );
    assert!(outcome.retired.is_empty());
    let carried = outcome.carried.expect("a refused run returns its carried");
    assert!(same_clock(&carried, &clock));
    assert_eq!(carried.generations, [1]);
    assert!(seen.dropped.load(Ordering::Relaxed));
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    assert_eq!(control.worker_bits(0) & Control::END, 0);
}

/// 根のスコープの最後のタスクがworker 1で終わると、worker 0の判定がスコープの閉じたことを読み、結果の項を動かしてrunを
/// 終える。
#[test]
fn the_run_ends_when_the_last_task_ends_on_a_peer() {
    let order = Mutex::new(Vec::new());
    let enter = |core: &mut eml_sched::core::WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
                order.lock().unwrap().push(("task", core.index()));
            }
            Item::Root(Root::Result) => order.lock().unwrap().push(("result", core.index())),
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, Hook::record(), &enter);
    let control = control(2);
    let outcome = run(&scripts, &control);
    assert_eq!(outcome.stop, None);
    assert_eq!(*order.lock().unwrap(), [("task", 1), ("result", 0)]);
    for k in 0..2 {
        assert_eq!(control.worker_bits(k) & Control::END, 0);
    }
}

/// メインのworkerの`Park`が`holds`を立てている間に閉じた根のスコープも、runを終える。判定は`holds`より先に閉じた根を決
/// める。
#[test]
fn a_closed_root_ends_the_run_under_a_holding_park() {
    let factory = {
        let first = Arc::new(std::sync::atomic::AtomicBool::new(true));
        park(move |pending| {
            if first.swap(false, Ordering::SeqCst) {
                pending.set_holds(true);
            }
            run_then_wait(pending)
        })
    };
    let asleep = Latch::default();
    let hook = Hook::new(|k, point| {
        if (k, point) == (1, Point::Kernel(Label::Idle(Idle::Sleep))) {
            asleep.open();
        }
    });
    let enter = |core: &mut eml_sched::core::WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                asleep.wait();
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, hook.clone(), &enter);
    let outcome = separate(&scripts, &control(1), Some(factory));
    assert_eq!(outcome.stop, None);
    assert!(
        hook.labels(0)
            .contains(&Label::Verdict(Verdict::RootClosed))
    );
}

/// 閉じた根のスコープは、driverに操作が残っていてもrunを終える。判定は期限なしのdriverの待ちに入らない。渡したdriverは、
/// OSを見る期限のほかの待ちを求められるとpanicする。
#[test]
fn a_closed_root_ends_the_run_with_an_operation_left_in_a_driver() {
    let (driver, seen) = Fake::make(Behaviour {
        polls_only: true,
        ..Behaviour::default()
    });
    let ran = Arc::new(AtomicBool::new(false));
    let waiter = Mutex::new(None::<CellRef>);
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                // 操作を待つタスクは根のスコープの外に置くので、根はそのタスクを待たずに閉じる
                let other = core.shared().lock().open_root().unwrap();
                *waiter.lock().unwrap() = Some(spawn(core, ctx, other));
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                if Some(entry.cell) == *waiter.lock().unwrap() {
                    let t = submit_job(core, ctx, entry.cell, job(1, &ran));
                    park_op(core, ctx, entry.cell, t);
                } else {
                    finish(core, ctx, entry.cell);
                }
            }
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    });
    let config = RunConfig::new(Clock::virtual_time()).with_control(control(1));
    let outcome = run_config(&scripts, &config, Some(driver));
    assert_eq!(outcome.stop, None);
    assert_eq!(seen.submits.load(Ordering::SeqCst), 1);
    assert!(!ran.load(Ordering::SeqCst));
}

/// 閉じた根のスコープは、後にシグナルが予定されていてもrunを終える。判定は閉じた根を先に決めるので、時計はシグナルまで
/// 進まず、runは聞く者のいなかったシグナルで失敗しない。
#[test]
fn a_closed_root_ends_the_run_with_a_later_signal_scheduled() {
    let seen = Mutex::new(Vec::new());
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {
                let deadline = core.shared().lock().next_deadline(0);
                seen.lock()
                    .unwrap()
                    .push((core.now_floor().unwrap(), deadline));
            }
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    });
    let config = RunConfig::new(Clock::virtual_time())
        .with_control(control(1))
        .with_signals(vec![VirtualSignal {
            at_ms: 1000,
            signal: Signal::Interrupt,
        }]);
    let outcome = run_config(&scripts, &config, None);
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [(0, Some(1000))]);
}
