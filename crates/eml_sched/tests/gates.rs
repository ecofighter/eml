//! メインのworkerの`Park`のゲートと`holds` (docs/spec/scheduler.mdの「ゲート」)。

// SAFETY: このファイルの`unsafe`の呼び出しは、項の`cells`の呼び出しと`WorkerCore::here`である。項は`Here`を、借りた核と
// `Ctx`の上の`cells`の関数にだけ渡し、置く語は即値である。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eml_heap::{Checked, Ctx, Word};
use eml_sched::cells::{CellRef, WOKE};
use eml_sched::core::WorkerCore;
use eml_sched::job::{EntryKind, Item, Root};
use eml_sched::park::Progress;
use eml_sched::policy::Point;
use eml_steps::Label;
use eml_steps::verdict::Effect as Verdict;

use crate::support::{
    Hook, Latch, control, finish, many, open_root, park, run_then_wait, separate, spawn_placed,
    started, wait_gate,
};

/// 起こしを待つ上限。起こしが来なければ止まり続けるテストを落とすための見張りで、測った時間 (1つのrunで数ミリ秒) より
/// ずっと長く、nextestがテストを止める60秒より短い。
const WATCH: Duration = Duration::from_secs(20);

/// 固定したタスクが開いたゲート。テストの`Park`が使う。
#[derive(Default)]
struct Gates {
    opened: Mutex<Vec<i64>>,
}

/// ゲートを開いてそこで待つ固定したタスクは、`Park`の知らせで起き、メインのworkerで`WOKE`で再開する。
#[test]
fn a_poke_wakes_the_task_at_a_gate() {
    let gates = Arc::new(Gates::default());
    let factory = {
        let gates = gates.clone();
        park(move |pending| {
            loop {
                match pending.run() {
                    Progress::Wait(_) => match gates.opened.lock().unwrap().pop() {
                        Some(g) => pending.poke(g),
                        None => return pending.default_wait(),
                    },
                    Progress::Stopping | Progress::Busy => return Ok(()),
                }
            }
        })
    };
    let resumed = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_placed(core, ctx, scope, true);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    core.swap_holds(true);
                    let g = core.open_gate();
                    wait_gate(core, entry.cell, g, Word::imm(1));
                    gates.opened.lock().unwrap().push(g);
                }
                EntryKind::Resume { wake } => {
                    let wake = core
                        .shared()
                        .lock()
                        .resumed(entry.cell, wake, false)
                        .unwrap();
                    resumed.lock().unwrap().push((core.index(), wake));
                    if core.swap_holds(false) {
                        core.wake(0);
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
    let scripts = many(2, Hook::record(), &enter);
    let outcome = separate(&scripts, &control(1), Some(factory));
    assert_eq!(outcome.stop, None);
    assert_eq!(*resumed.lock().unwrap(), [(1, WOKE)]);
}

/// `Park`が放したゲートは、後の知らせを無視する。知らせは旗を立てず、そのゲートではもう待てない。
#[test]
fn a_released_gate_ignores_a_poke() {
    let gates = Arc::new(Gates::default());
    let factory = {
        let gates = gates.clone();
        park(move |pending| {
            loop {
                match pending.run() {
                    Progress::Wait(_) => {
                        let opened: Vec<i64> = gates.opened.lock().unwrap().drain(..).collect();
                        let [released, waited] = opened[..] else {
                            return pending.default_wait();
                        };
                        pending.release_gate(released);
                        pending.poke(released);
                        pending.poke(waited);
                    }
                    Progress::Stopping | Progress::Busy => return Ok(()),
                }
            }
        })
    };
    let task = Mutex::new(None::<(CellRef, i64)>);
    let parked_again = Mutex::new(None::<bool>);
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_placed(core, ctx, scope, true);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    core.swap_holds(true);
                    let (released, waited) = (core.open_gate(), core.open_gate());
                    wait_gate(core, entry.cell, waited, Word::imm(1));
                    *task.lock().unwrap() = Some((entry.cell, released));
                    gates.opened.lock().unwrap().extend([released, waited]);
                }
                EntryKind::Resume { wake } => {
                    core.shared()
                        .lock()
                        .resumed(entry.cell, wake, false)
                        .unwrap();
                    let (cell, released) = task.lock().unwrap().unwrap();
                    let parked = core.shared().lock().park(released, cell, Word::imm(2));
                    *parked_again.lock().unwrap() = Some(parked.is_ok());
                    if core.swap_holds(false) {
                        core.wake(0);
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
    let scripts = many(2, Hook::record(), &enter);
    let outcome = separate(&scripts, &control(1), Some(factory));
    assert_eq!(outcome.stop, None);
    assert_eq!(*parked_again.lock().unwrap(), Some(false));
}

/// 項から`holds`を下ろすと、判定が待っていたworker 0が起きる。メインのworkerがまだ項の中にいる間に、判定はやり直す。
#[test]
fn lowering_holds_wakes_worker_0() {
    let (waiting, restarted) = (Latch::default(), Latch::default());
    let lowered = AtomicBool::new(false);
    let hook = Hook::new(|k, point| match (k, point) {
        (0, Point::Kernel(Label::Verdict(Verdict::Wait))) => waiting.open(),
        (0, Point::Kernel(Label::Verdict(Verdict::Restart))) if lowered.load(Ordering::SeqCst) => {
            restarted.open()
        }
        _ => {}
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_placed(core, ctx, scope, true);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                assert!(!core.swap_holds(true));
                assert!(core.holds());
                waiting.wait();
                lowered.store(true, Ordering::SeqCst);
                if core.swap_holds(false) {
                    core.wake(0);
                }
                assert!(!core.holds());
                assert!(
                    restarted.wait_for(WATCH),
                    "worker 0 was not woken within {WATCH:?}"
                );
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let outcome = separate(&scripts, &control(1), Some(park(run_then_wait)));
    assert_eq!(outcome.stop, None);
}

/// `holds`を下ろすカーネルの呼び出しは、それだけでworker 0を起こす。項はほかに誰も起こさず、メインのworkerは項の中で
/// 数えられたままなので、`WakeZero`も起きない。判定が待っていたworker 0は起きてやり直す (docs/spec/scheduler.mdの
/// 「ゲート」)。
#[test]
fn lowering_holds_alone_wakes_worker_0() {
    let (waiting, restarted) = (Latch::default(), Latch::default());
    let lowered = AtomicBool::new(false);
    let hook = Hook::new(|k, point| match (k, point) {
        (0, Point::Kernel(Label::Verdict(Verdict::Wait))) => waiting.open(),
        (0, Point::Kernel(Label::Verdict(Verdict::Restart))) if lowered.load(Ordering::SeqCst) => {
            restarted.open()
        }
        _ => {}
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_placed(core, ctx, scope, true);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                assert!(!core.swap_holds(true));
                assert!(core.holds());
                waiting.wait();
                lowered.store(true, Ordering::SeqCst);
                assert!(core.swap_holds(false));
                assert!(!core.holds());
                assert!(
                    restarted.wait_for(WATCH),
                    "worker 0 was not woken within {WATCH:?}"
                );
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let outcome = separate(&scripts, &control(1), Some(park(run_then_wait)));
    assert_eq!(outcome.stop, None);
}

/// 眠ったメインのworkerのタスクを起こす`Park`の知らせは、メインのworkerの眠りをすぐに終える。その後で`Park`は`run`を呼
/// ばずに既定の待ちで待ち、待ちは戻り、タスクは動く。
#[test]
fn a_poke_from_the_park_ends_the_main_workers_sleep() {
    let gates = Arc::new(Gates::default());
    let factory = {
        let gates = gates.clone();
        park(move |pending| match pending.run() {
            Progress::Wait(_) => {
                let opened = gates.opened.lock().unwrap().pop();
                if let Some(g) = opened {
                    pending.poke(g);
                }
                pending.default_wait()
            }
            Progress::Stopping | Progress::Busy => Ok(()),
        })
    };
    let resumed = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_placed(core, ctx, scope, true);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    core.swap_holds(true);
                    let g = core.open_gate();
                    wait_gate(core, entry.cell, g, Word::imm(1));
                    gates.opened.lock().unwrap().push(g);
                }
                EntryKind::Resume { wake } => {
                    let wake = core
                        .shared()
                        .lock()
                        .resumed(entry.cell, wake, false)
                        .unwrap();
                    resumed.lock().unwrap().push((core.index(), wake));
                    if core.swap_holds(false) {
                        core.wake(0);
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
    let scripts = many(2, Hook::record(), &enter);
    let outcome = separate(&scripts, &control(1), Some(factory));
    assert_eq!(outcome.stop, None);
    assert_eq!(*resumed.lock().unwrap(), [(1, WOKE)]);
}
