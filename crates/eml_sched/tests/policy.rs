//! スケジュールの方針、項の操作の予算、runの数 (docs/spec/scheduler.mdの「workerのループ」「操作の予算」)。

// SAFETY: このファイルの`unsafe`の呼び出しは、項の`cells`の呼び出しと`WorkerCore::here`、`fork::fork`と`fork::join`、
// 項が自分の`Ctx`で行う取り戻しである。項は`Here`を、借りた核と`Ctx`の上の`cells`の関数にだけ渡し、置く語は即値か、
// 項がその`Ctx`に割り当てて`fork`と`WorkerCore::set_end`に渡したオブジェクトである。

use std::num::NonZeroU32;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use eml_heap::{Checked, Ctx};
use eml_sched::cells::CellRef;
use eml_sched::config::Sched;
use eml_sched::core::WorkerCore;
use eml_sched::error::RunFault;
use eml_sched::exec::Place;
use eml_sched::job::{EntryKind, Item, Root};
use eml_sched::policy::{InOrder, Point, Policy, Seeded, ShellPoint, Standard};
use eml_sched::run::{Cause, Stopped};
use eml_sched::script::Scripts;
use eml_sched::sequence::Outcome;

use crate::par::{Got, fork_at, join_of, number, take, until_joining};
use crate::support::{
    Enter, Latch, Opens, control, finish, open_root, run, separate, spawn, spawn_on, spawn_placed,
    started,
};

/// 根が置くタスクの数。
const TASKS: usize = 8;

/// どのworkerも、`sched`がそのworkerのために選ぶ方針の下で、閉包`enter`で項を動かす、workerが`n`個の`Scripts`。分かれた
/// 席のrunでは、最後の閉包がメインのworkerのものである。
fn standard<'a>(
    n: usize,
    sched: Sched,
    enter: &'a Enter<'a, Standard>,
) -> Scripts<'a, Checked, Standard> {
    let scripts = (0..n)
        .map(|_| {
            Box::new(
                move |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item: Item| {
                    enter(core, ctx, item)
                },
            ) as Box<Enter<'a, Standard>>
        })
        .collect();
    let workers = n as u32;
    Scripts::new(
        move |place| {
            let k = match place {
                Place::Worker(k) => k,
                Place::Main => workers - 1,
            };
            Standard::of(sched, k)
        },
        scripts,
    )
}

/// `main`が根のスコープに`TASKS`個のタスクを置き、workerが1つのrunでそれらが動いた順を返す。各タスクは自分の始まりの
/// 項で`spend`を`spends`回呼び、偽が返ったことを確かめる。
fn order_of(sched: Sched, spends: usize) -> (Vec<usize>, Outcome<Option<Ctx<Checked>>>) {
    let cells = Mutex::new(Vec::<CellRef>::new());
    let ran = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                for _ in 0..TASKS {
                    let cell = spawn(core, ctx, scope);
                    cells.lock().unwrap().push(cell);
                }
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                for _ in 0..spends {
                    assert!(!core.spend(), "a budget runs out under a plain policy");
                }
                let at = cells.lock().unwrap().iter().position(|&c| c == entry.cell);
                ran.lock()
                    .unwrap()
                    .push(at.expect("a task the root placed"));
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = standard(1, sched, &enter);
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
    drop(scripts);
    (ran.into_inner().unwrap(), outcome)
}

/// 準備のできた列を`order`の順に取ったとして数えた、頭でないものを取った選びの数。
fn out_of_head(order: &[usize]) -> u64 {
    let mut queue: Vec<usize> = (0..order.len()).collect();
    let mut picks = 0;
    for task in order {
        let at = queue.iter().position(|t| t == task).unwrap();
        picks += u64::from(at != 0);
        queue.remove(at);
    }
    picks
}

/// `Seeded`は、準備のできた列の頭でない項を取り、その選びを`reorders`に数える。項は予算を使わないので、数はその選び
/// だけである。
#[test]
fn seeded_picks_an_entry_other_than_the_head() {
    let (order, outcome) = order_of(Sched::Seeded(7), 0);
    let mut sorted = order.clone();
    sorted.sort();
    assert_eq!(sorted, (0..TASKS).collect::<Vec<_>>());
    assert_ne!(order, (0..TASKS).collect::<Vec<_>>());
    assert!(out_of_head(&order) > 0);
    assert_eq!(outcome.counts.reorders, out_of_head(&order));
}

/// `Seeded`の下で、項の予算は128回の操作より前に切れる。切れた後は、項が終わるまで`spend`は真を返す。予算が128より
/// 前に切れた項は、`reorders`に1つ数える。ほかの項の予算は切れず、エントリで切れた予算は次の項に持ち越さない。
#[test]
fn a_short_budget_yields_before_128_operations() {
    let spent = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(root) => {
                for _ in 0..1000 {
                    assert!(!core.spend(), "the budget of {root:?} runs out");
                }
                if root == Root::Main {
                    let scope = open_root(core);
                    spawn(core, ctx, scope);
                }
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                let n = (1..=128).find(|_| core.spend());
                assert!(
                    core.spend(),
                    "a budget that ran out is refilled inside its entry"
                );
                spent.lock().unwrap().push(n);
                finish(core, ctx, entry.cell);
            }
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = standard(1, Sched::Seeded(3), &enter);
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
    drop(scripts);
    let spent = spent.into_inner().unwrap();
    assert_eq!(spent.len(), 1);
    let n = spent[0].expect("the budget runs out within 128 operations");
    assert!(n < 128, "the budget ran out at {n}");
    assert_eq!(outcome.counts.reorders, 1);
}

/// 列の頭を取り、項ごとに128回の操作の予算を引く方針。
struct FullBudget;

impl Policy for FullBudget {
    fn budget(&mut self) -> Option<NonZeroU32> {
        NonZeroU32::new(128)
    }
}

/// 128の予算は128回目の操作で切れ、その項は`reorders`に数えない。数えるのは、128より短い予算が切れたときだけである。
#[test]
fn a_full_budget_that_runs_out_is_not_counted() {
    let spent = Mutex::new(None);
    let scripts = Scripts::new(
        |_| FullBudget,
        vec![Box::new(
            |core: &mut WorkerCore<FullBudget>, ctx: &mut Ctx<Checked>, item| {
                match item {
                    Item::Root(Root::Main) => {
                        let scope = open_root(core);
                        spawn(core, ctx, scope);
                    }
                    Item::Entry(entry) => {
                        started(core, entry.cell);
                        *spent.lock().unwrap() = Some((1..=1000).find(|_| core.spend()));
                        finish(core, ctx, entry.cell);
                    }
                    Item::Root(Root::Result) => {}
                    Item::Job(_) => unreachable!("no job is listed"),
                }
                Ok(())
            },
        ) as Box<Enter<'_, FullBudget>>],
    );
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
    drop(scripts);
    assert_eq!(spent.into_inner().unwrap(), Some(Some(128)));
    assert_eq!(outcome.counts.reorders, 0);
}

/// `Seeded`の下でも、選びは通りに残る項の中にとどまる。通りのタスクが置いたタスクは、通りのどのタスクよりも後に動く。
#[test]
fn a_seeded_pick_stays_inside_the_pass() {
    let first = Mutex::new(Vec::<CellRef>::new());
    let ran = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                for _ in 0..TASKS {
                    let cell = spawn(core, ctx, scope);
                    first.lock().unwrap().push(cell);
                }
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                let of_the_pass = first.lock().unwrap().contains(&entry.cell);
                if of_the_pass {
                    let scope = core.shared().lock().current_of(entry.cell).unwrap();
                    spawn(core, ctx, scope);
                }
                ran.lock().unwrap().push(of_the_pass);
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = standard(1, Sched::Seeded(7), &enter);
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
    drop(scripts);
    let ran = ran.into_inner().unwrap();
    let expected: Vec<bool> = [true; TASKS].into_iter().chain([false; TASKS]).collect();
    assert_eq!(ran, expected);
    assert!(outcome.counts.reorders > 0);
}

/// 同じseedの2つのrunは、項を同じ順に動かす。
#[test]
fn the_same_seed_gives_the_same_order() {
    let (first, _) = order_of(Sched::Seeded(11), 0);
    let (second, _) = order_of(Sched::Seeded(11), 0);
    assert_eq!(first, second);
    assert_ne!(first, (0..TASKS).collect::<Vec<_>>());
}

/// worker `k`の`Seeded`は、seedと`k`で決まる自分の擬似乱数の列から引く。同じseedの2つのworkerは同じ予算の列を引か
/// ず、runでも2つのworkerの項の予算は違う所で切れる。
#[test]
fn each_worker_has_its_own_stream() {
    let draws = |k: u32| {
        let mut seeded = Seeded::new(5, k);
        let budgets: Vec<Option<NonZeroU32>> = (0..16).map(|_| seeded.budget()).collect();
        let picks: Vec<usize> = (0..16).map(|_| seeded.pick(TASKS)).collect();
        (budgets, picks)
    };
    assert_eq!(draws(0), draws(0));
    assert_ne!(draws(0), draws(1));
    for (budgets, picks) in [draws(0), draws(1)] {
        assert!(
            budgets
                .iter()
                .all(|b| b.is_some_and(|b| (1..=128).contains(&b.get())))
        );
        assert!(picks.iter().all(|&p| p < TASKS));
    }

    let spent = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                let n = (1..=128).find(|_| core.spend());
                spent.lock().unwrap().push((core.index(), n));
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let spent_of = |sched| {
        spent.lock().unwrap().clear();
        let scripts = standard(2, sched, &enter);
        let outcome = run(&scripts, &control(2));
        assert_eq!(outcome.stop, None);
        let mut spent = spent.lock().unwrap().clone();
        spent.sort();
        spent
    };
    let first = spent_of(Sched::Seeded(5));
    assert_eq!(first.len(), 2);
    assert_ne!(first[0].1, first[1].1);
    assert_eq!(spent_of(Sched::Seeded(5)), first);
}

/// `Sched::Normal`と`Sched::Sequential`はどちらも`InOrder`を選ぶ。項は置いた順に動き、予算は切れず、何も数えない。
#[test]
fn both_plain_sched_variants_run_in_order() {
    for sched in [Sched::Normal, Sched::Sequential] {
        assert!(matches!(Standard::of(sched, 0), Standard::InOrder(InOrder)));
        let (order, outcome) = order_of(sched, 1000);
        assert_eq!(order, (0..TASKS).collect::<Vec<_>>(), "{sched:?}");
        assert_eq!(outcome.counts.reorders, 0, "{sched:?}");
    }
    let mut in_order = InOrder;
    assert_eq!(in_order.pick(TASKS), 0);
    assert_eq!(in_order.budget(), None);
}

/// workerに`Standard`が選ぶ方針。ただし`leaves`の各worker `k`は、`Hook::opening`と同じく、自分の`ShellPoint::Leave`で
/// まず自分のlatchを開く。runの数のテストには`Seeded`の頭でない選びが要るので、`Hook`の下では動かせない。
struct Opening<'a> {
    inner: Standard,
    leaves: &'a [(u32, Vec<&'a Latch>)],
}

impl Policy for Opening<'_> {
    fn pick(&mut self, len: usize) -> usize {
        self.inner.pick(len)
    }

    fn budget(&mut self) -> Option<NonZeroU32> {
        self.inner.budget()
    }

    fn at(&self, worker: u32, point: Point) {
        if point == Point::Shell(ShellPoint::Leave) {
            for (_, latches) in self.leaves.iter().filter(|(opener, _)| *opener == worker) {
                latches.iter().for_each(|latch| latch.open());
            }
        }
        self.inner.at(worker, point)
    }
}

/// runの数は、ほかのworkerの一覧から取った仕事、`wait_join`の待ち、頭でない選びを数える。worker 0は右の子をforkし、
/// worker 1がそれを取り、worker 0はjoinで待つ。その後で`main`は根に`TASKS`個のタスクを置き、`Seeded`がその中から選ぶ。
#[test]
fn the_counts_report_claims_join_waits_and_reorders() {
    let taken = Latch::default();
    let cells = Mutex::new(Vec::<CellRef>::new());
    let ran = Mutex::new(Vec::new());
    let joined = Mutex::new(None);
    let enter = |core: &mut WorkerCore<Opening>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let forked = fork_at(core, ctx, 0);
                taken.wait();
                let (value, got) = join_of(core, ctx, forked, 5);
                *joined.lock().unwrap() = Some((number(ctx, value), got));
                let scope = open_root(core);
                for _ in 0..TASKS {
                    let cell = spawn(core, ctx, scope);
                    cells.lock().unwrap().push(cell);
                }
            }
            Item::Job(job) => {
                taken.open();
                for _ in 0..1000 {
                    assert!(!core.spend(), "the budget of a job runs out");
                }
                until_joining(core.signs(), 0);
                take(core, ctx, job.g.into_word(), job.id, 5);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                let at = cells.lock().unwrap().iter().position(|&c| c == entry.cell);
                ran.lock()
                    .unwrap()
                    .push(at.expect("a task the root placed"));
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let leaves = [(1, vec![&taken])];
    let scripts = Scripts::new(
        |place| match place {
            Place::Worker(k) => Opening {
                inner: Standard::of(Sched::Seeded(7), k),
                leaves: &leaves,
            },
            Place::Main => unreachable!("the seat is merged"),
        },
        (0..2)
            .map(|_| Box::new(&enter) as Box<Enter<'_, Opening>>)
            .collect(),
    );
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*joined.lock().unwrap(), Some((5, Got::Taken)));
    drop(scripts);
    let ran = ran.into_inner().unwrap();
    assert_eq!(ran.len(), TASKS);
    assert_eq!(outcome.counts.workers, 1);
    assert_eq!(outcome.counts.claims, 1);
    assert_eq!(outcome.counts.join_waits, 1);
    assert!(out_of_head(&ran) > 0);
    assert_eq!(outcome.counts.reorders, out_of_head(&ran));
}

/// runの数は、固定したタスクと、`holds`を立てた数と下ろした数を数える。今の値と同じ値への`swap_holds`は数えない。
#[test]
fn the_counts_report_pinned_tasks_and_holds() {
    let placed = Latch::default();
    let enter = |core: &mut WorkerCore<Standard>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let _placed = Opens::always(vec![&placed]);
                let scope = open_root(core);
                for pinned in [true, false, true] {
                    spawn_placed(core, ctx, scope, pinned);
                }
            }
            Item::Entry(entry) => {
                assert_eq!(entry.kind, EntryKind::Start);
                started(core, entry.cell);
                // 根のスコープは最後のタスクが終わると閉じるので、根がすべてのタスクを置くまでどのタスクも終わらない
                placed.wait();
                if core.shared().lock().pinned(entry.cell).unwrap() {
                    assert!(!core.swap_holds(true));
                    assert!(core.swap_holds(true));
                    assert!(core.swap_holds(false));
                    assert!(!core.swap_holds(false));
                    core.wake(0);
                }
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = standard(3, Sched::Sequential, &enter);
    let outcome = separate(&scripts, &control(2), None);
    assert_eq!(outcome.stop, None);
    assert_eq!(outcome.counts.pinned_tasks, 2);
    assert_eq!(outcome.counts.placed_tasks, 3);
    assert_eq!(outcome.counts.holds_raised, 2);
    assert_eq!(outcome.counts.holds_lowered, 2);
}

/// 通りの外の位置を選ぶ方針。
struct PastThePass;

impl Policy for PastThePass {
    fn pick(&mut self, len: usize) -> usize {
        len
    }
}

/// 通りに残る項の外を選ぶ方針は、runを内部の誤りで止める。項は動かない。
#[test]
fn a_pick_past_the_pass_is_an_internal_error() {
    let ran = AtomicBool::new(false);
    let scripts = Scripts::new(
        |_| PastThePass,
        vec![Box::new(
            |core: &mut WorkerCore<PastThePass>, ctx: &mut Ctx<Checked>, item| {
                match item {
                    Item::Root(Root::Main) => {
                        let scope = open_root(core);
                        spawn(core, ctx, scope);
                    }
                    Item::Entry(_) => ran.store(true, Ordering::Relaxed),
                    Item::Root(Root::Result) | Item::Job(_) => {}
                }
                Ok(())
            },
        ) as Box<Enter<'_, PastThePass>>],
    );
    let outcome = run(&scripts, &control(1));
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 0,
            cause: Cause::Fault(RunFault::Internal("the policy picks past the ready pass")),
        })
    );
    assert!(!ran.load(Ordering::Relaxed));
}
