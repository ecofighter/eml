//! 眠りと起こし。知らせで起きたworkerが起こしを渡すこと、判定が渡りかけの起こしを待つこと、最後に眠るworkerがworker 0
//! を起こすこと (docs/spec/runtime.mdの「眠りと起こし」「判定」)。

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use eml_sched::cells::CellRef;
use eml_sched::core::WorkerCore;
use eml_sched::job::{Item, Root};
use eml_sched::policy::Point;
use eml_steps::Label;
use eml_steps::idle::Effect as Idle;
use eml_steps::plan::Step;
use eml_steps::verdict::Effect as Verdict;

use crate::support::{Hook, Latch, control, finish, many, open_root, run, spawn_on, started};

/// `labels`の中で、`at`番目の後に初めて`label`が来る位置。
fn after(labels: &[Label], at: usize, label: Label) -> usize {
    at + 1
        + labels[at + 1..]
            .iter()
            .position(|&l| l == label)
            .unwrap_or_else(|| panic!("no {label:?} after {at} in {labels:?}"))
}

/// 眠っていたworker 1は`Place`の知らせで起き、ほかに眠るworker 2に起こしを渡す。起こされたworker 2は仕事を探し、何も
/// 見つけずにまた眠る。
#[test]
fn a_notice_woken_worker_passes_the_wake_on() {
    let (one, two, worked) = (Latch::default(), Latch::default(), Latch::default());
    let hook = Hook::new(|k, point| match (k, point) {
        (1, Point::Kernel(Label::Idle(Idle::Sleep))) => one.open(),
        (2, Point::Kernel(Label::Idle(Idle::Sleep))) => two.open(),
        (1, Point::Kernel(Label::Idle(Idle::Work))) => worked.open(),
        _ => {}
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                one.wait();
                two.wait();
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
                // worker 0が眠りの集合に入る前に、worker 1が起こしを渡し終える
                worked.wait();
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(3, hook.clone(), &enter);
    let outcome = run(&scripts, &control(3));
    assert_eq!(outcome.stop, None);
    let first = hook.labels(1);
    let slept = after(&first, 0, Label::Idle(Idle::Sleep));
    assert_eq!(
        first[slept + 1..slept + 6],
        [
            Label::Idle(Idle::Delist),
            Label::Idle(Idle::DecSleepers),
            Label::Idle(Idle::PassOn),
            Label::Idle(Idle::Wake),
            Label::Idle(Idle::Work),
        ]
    );
    let second = hook.labels(2);
    let slept = after(&second, 0, Label::Idle(Idle::Sleep));
    assert_eq!(
        second[slept + 1..slept + 5],
        [
            Label::Idle(Idle::Delist),
            Label::Idle(Idle::DecSleepers),
            Label::Idle(Idle::IncSearching),
            Label::Idle(Idle::Scan),
        ]
    );
    after(&second, slept, Label::Idle(Idle::Sleep));
}

/// 知らせで起こされ、`running`に数えられたがまだ何もしていないworker 1がいる間、worker 0の判定は終わりを決めずに待つ。
/// worker 1は起きた後の最初の地点で、worker 0が待つまで止まる。
#[test]
fn the_verdict_waits_for_a_wake_in_flight() {
    let (asleep, waited) = (Latch::default(), Latch::default());
    let woke = std::sync::atomic::AtomicBool::new(false);
    let hook = Hook::new(|k, point| match (k, point) {
        (1, Point::Kernel(Label::Idle(Idle::Sleep))) => asleep.open(),
        (1, Point::Kernel(Label::Idle(Idle::Delist)))
            if !woke.swap(true, std::sync::atomic::Ordering::Relaxed) =>
        {
            waited.wait()
        }
        (0, Point::Kernel(Label::Verdict(Verdict::Wait))) => waited.open(),
        _ => {}
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                asleep.wait();
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, hook.clone(), &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    let labels = hook.labels(0);
    let count = after(&labels, 0, Label::Verdict(Verdict::Count));
    assert_eq!(labels[count + 1], Label::Verdict(Verdict::Wait));
    assert!(!labels.contains(&Label::Verdict(Verdict::Deadlock)));
}

/// worker 0の判定が待つ間に最後のタスクを終えたworker 1は、眠るときに`running`を0にし、worker 0を起こす。worker 0は根の
/// 閉じたことを読んでrunを終える。`main`はworker 1がタスクの中に入るまで戻らないので、worker 1が起こしを渡すとき、
/// worker 0は眠りの集合にいない。
#[test]
fn the_last_sleeper_wakes_worker_0() {
    let (inside, waited) = (Latch::default(), Latch::default());
    let hook = Hook::new(|k, point| {
        if (k, point) == (0, Point::Kernel(Label::Verdict(Verdict::Wait))) {
            waited.open();
        }
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
                inside.wait();
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                inside.open();
                waited.wait();
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, hook.clone(), &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    let peer = hook.labels(1);
    let park = peer
        .windows(3)
        .position(|w| {
            w == [
                Label::Idle(Idle::Park),
                Label::Idle(Idle::WakeZero),
                Label::Idle(Idle::Sleep),
            ]
        })
        .unwrap_or_else(|| panic!("worker 1 does not wake worker 0: {peer:?}"));
    assert!(park > 0);
    let zero = hook.labels(0);
    assert!(zero.contains(&Label::Verdict(Verdict::RootClosed)));
    assert_eq!(zero.last(), Some(&Label::Loop(Step::Return)));
}

/// worker 1のタスクは自分の根のスコープを取り消して項の中に留まるので、その`Cancel`はmailで待ち、それを取ってよいのは
/// worker 1だけである。pushまで最初の手順で止めたworker 2は`Inbox`を取らずに眠り、worker 1は空きになる前に自分の
/// `Cancel`を集める。
#[test]
fn an_idle_worker_sleeps_past_another_workers_own_cancel() {
    let (pushed, seen) = (Latch::default(), Latch::default());
    let held = AtomicBool::new(false);
    let root = Mutex::new(None::<CellRef>);
    let hook = Hook::new(|k, point| match (k, point) {
        (2, Point::Kernel(Label::Loop(Step::Detached))) if !held.swap(true, Ordering::Relaxed) => {
            pushed.wait()
        }
        (2, Point::Kernel(Label::Idle(Idle::Sleep) | Label::Loop(Step::Inbox))) => seen.open(),
        _ => {}
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                *root.lock().unwrap() = Some(scope);
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                let scope = root.lock().unwrap().unwrap();
                // SAFETY: 項は`Here`を、自分が借りた核の`cells`の関数にだけ渡す (SM-7)。
                let here = unsafe { core.here() };
                core.shared()
                    .lock()
                    .cancel_scope(&here, scope.encode())
                    .unwrap();
                pushed.open();
                seen.wait();
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(3, hook.clone(), &enter);
    let outcome = run(&scripts, &control(3));
    assert_eq!(outcome.stop, None);
    let idle = hook.labels(2);
    assert!(
        !idle.contains(&Label::Loop(Step::Inbox)),
        "worker 2 reads another worker's mail: {idle:?}"
    );
    let owner = hook.labels(1);
    let ran = owner
        .iter()
        .rposition(|&l| l == Label::Loop(Step::Ready))
        .unwrap();
    assert_eq!(
        owner[ran + 1..ran + 5],
        [
            Label::Loop(Step::Detached),
            Label::Loop(Step::Foreign),
            Label::Loop(Step::Look),
            Label::Loop(Step::Inbox),
        ]
    );
}
