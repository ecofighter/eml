//! 眠りと起こし。知らせで起きたworkerが誰も起こさないこと、判定が渡りかけの起こしを待つこと、最後に眠るworkerがworker 0
//! を起こすこと (docs/spec/scheduler.mdの「眠りと起こし」「判定」)。

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use eml_heap::Word;
use eml_sched::cells::CellRef;
use eml_sched::core::WorkerCore;
use eml_sched::exec::Halt;
use eml_sched::job::{End, EntryKind, Item, Root};
use eml_sched::policy::{Point, Policy};
use eml_steps::Label;
use eml_steps::idle::Effect as Idle;
use eml_steps::plan::Step;
use eml_steps::verdict::Effect as Verdict;

use crate::support::{
    Hook, Latch, control, finish, many, open_root, run, spawn, spawn_on, started, submit, take_end,
    wait_job,
};

/// `labels`の中で、`at`番目の後に初めて`label`が来る位置。
fn after(labels: &[Label], at: usize, label: Label) -> usize {
    at + 1
        + labels[at + 1..]
            .iter()
            .position(|&l| l == label)
            .unwrap_or_else(|| panic!("no {label:?} after {at} in {labels:?}"))
}

/// 眠っていたworker 1は`Place`の知らせで起き、ほかのworkerを起こさない。知らせはworkerを眠りの集合から出さないので、
/// worker 1に渡す起こしはない。worker 2はENDまで眠ったままである。
#[test]
fn a_notice_woken_worker_wakes_nobody() {
    let (one, two) = (Latch::default(), Latch::default());
    let hook = Hook::new(|k, point| match (k, point) {
        (1, Point::Kernel(Label::Idle(Idle::Sleep))) => one.open(),
        (2, Point::Kernel(Label::Idle(Idle::Sleep))) => two.open(),
        _ => {}
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                one.wait();
                two.wait();
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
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
    let scripts = many(3, hook.clone(), &enter);
    let outcome = run(&scripts, &control(3));
    assert_eq!(outcome.stop, None);
    let first = hook.labels(1);
    let slept = after(&first, 0, Label::Idle(Idle::Sleep));
    assert_eq!(
        first[slept + 1..slept + 5],
        [
            Label::Idle(Idle::Gate),
            Label::Idle(Idle::Delist),
            Label::Idle(Idle::DecSleepers),
            Label::Idle(Idle::Work),
        ]
    );
    let second = hook.labels(2);
    let slept = after(&second, 0, Label::Idle(Idle::Sleep));
    assert_eq!(
        second[slept + 1..],
        [
            Label::Idle(Idle::Gate),
            Label::Idle(Idle::Delist),
            Label::Idle(Idle::DecSleepers),
            Label::Idle(Idle::Work),
            Label::Loop(Step::Stop),
        ]
    );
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
            Item::Job(_) => unreachable!("no job is listed"),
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
            Item::Job(_) => unreachable!("no job is listed"),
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
    // worker 0はworker 1の`WakeZero`で1回だけ眠りを抜ける。`PassOn`が眠りの集合から出したのではないので起こしを渡さず、
    // 判定は1回だけ`Restart`する
    let restarts = zero
        .iter()
        .filter(|&&l| l == Label::Verdict(Verdict::Restart))
        .count();
    assert_eq!(restarts, 1, "{zero:?}");
    assert_eq!(zero.last(), Some(&Label::Loop(Step::Return)));
}

/// worker 1のタスクは自分の根のスコープを取り消して項の中に留まるので、その`Cancel`はmailで待ち、それを取ってよいのは
/// worker 1だけである。pushまで最初の手順で止めたworker 2は`Inbox`を取らずに眠り、worker 1は自分の`Cancel`を`Look`
/// で集めてから空きになる。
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
            Item::Job(_) => unreachable!("no job is listed"),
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
            Label::Loop(Step::Idle),
        ]
    );
}

/// 上の役を入れ替えた形。worker 2はタスクを終わりまで動かしてmailを見る借りを負い、その後でworker 1のタスクが自分の
/// 根のスコープを取り消して項の中に留まるので、その`Cancel`はmailで待ち、それを取ってよいのはworker 1だけである。
/// worker 2の`Look`はmailを処理して何も取らずに借りを返すので、worker 2はその後に`Inbox`を取らずに空きになる
/// (docs/spec/scheduler.mdの「workerのループ」)。
#[test]
fn a_look_pays_the_mail_debt_past_another_workers_own_cancel() {
    let (ended, pushed, seen) = (Latch::default(), Latch::default(), Latch::default());
    let ran = AtomicBool::new(false);
    let held = AtomicBool::new(false);
    let root = Mutex::new(None::<CellRef>);
    let hook = Hook::new(|k, point| match (k, point) {
        // worker 2の項が閉じた後の最初の`Detached`で、worker 1に取り消しを積ませる
        (2, Point::Kernel(Label::Loop(Step::Detached)))
            if ran.load(Ordering::SeqCst) && !held.swap(true, Ordering::SeqCst) =>
        {
            ended.open();
            pushed.wait()
        }
        (2, Point::Kernel(Label::Idle(Idle::Sleep) | Label::Loop(Step::Inbox)))
            if held.load(Ordering::SeqCst) =>
        {
            seen.open()
        }
        _ => {}
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                *root.lock().unwrap() = Some(scope);
                // worker 1のタスクを先に置き、worker 2のタスクが終わっても根のスコープが開いたままであるようにする
                spawn_on(core, ctx, scope, 1);
                spawn_on(core, ctx, scope, 2);
            }
            Item::Entry(entry) if core.index() == 2 => {
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
                ran.store(true, Ordering::SeqCst);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                ended.wait();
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
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(3, hook.clone(), &enter);
    let outcome = run(&scripts, &control(3));
    assert_eq!(outcome.stop, None);
    let looker = hook.labels(2);
    let ran = looker
        .iter()
        .rposition(|&l| l == Label::Loop(Step::Ready))
        .unwrap();
    assert_eq!(
        looker[ran + 1..ran + 5],
        [
            Label::Loop(Step::Detached),
            Label::Loop(Step::Foreign),
            Label::Loop(Step::Look),
            Label::Loop(Step::Idle),
        ]
    );
}

/// 仕事を出したタスクと、仕事のセル。
#[derive(Default)]
struct Submitted {
    task: Option<CellRef>,
    job: Option<CellRef>,
}

/// 仕事を1つ出し、それを待って終わりを取る`main`のタスクと、終わりとして`()`を置く仕事の項。`before`は出す前のタスクの
/// 最初のエントリの中で、`after`は出した後でタスクが待つ前に、`ran`は仕事の項の中で動く。
fn submitting<'a, P: Policy>(
    submitted: &'a Mutex<Submitted>,
    before: impl Fn() + Send + Sync + 'a,
    after: impl Fn() + Send + Sync + 'a,
    ran: impl Fn(u32) + Send + Sync + 'a,
) -> impl Fn(&mut WorkerCore<P>, &mut eml_heap::Ctx<eml_heap::Checked>, Item) -> Result<(), Halt>
+ Send
+ Sync
+ 'a {
    move |core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                submitted.lock().unwrap().task = Some(spawn(core, ctx, scope));
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    before();
                    let job = submit(core, ctx, entry.cell, Word::UNIT);
                    submitted.lock().unwrap().job = Some(job);
                    after();
                    wait_job(core, entry.cell, job, Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    core.shared()
                        .lock()
                        .resumed(entry.cell, wake, false)
                        .unwrap();
                    let job = submitted.lock().unwrap().job.unwrap();
                    assert_eq!(take_end(core, ctx, entry.cell, job), Word::UNIT);
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Job(job) => {
                ran(core.index());
                core.set_end(End::Value(job.g.into_word()));
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    }
}

/// worker 1は走査して何も見つけず、`Park`の前で止められている。そこでworker 0のタスクが仕事を出す。出す側の`Push`は眠
/// ったworkerがいて探すworkerがいないのを読んでworker 1を起こすので、`Park`は`woken`を読み、worker 1は探し、仕事を取り、
/// 眠らずにそれを動かす。
#[test]
fn a_publish_between_scan_and_sleep_wakes() {
    let submitted = Mutex::new(Submitted::default());
    let (scanned, published, ran) = (Latch::default(), Latch::default(), Latch::default());
    let held = AtomicBool::new(false);
    let ran_on = Mutex::new(Vec::new());
    let hook = Hook::new(|k, point| {
        if (k, point) == (1, Point::Kernel(Label::Idle(Idle::Park)))
            && !held.swap(true, Ordering::Relaxed)
        {
            scanned.open();
            published.wait();
        }
    });
    let enter = submitting(
        &submitted,
        || scanned.wait(),
        || {
            published.open();
            ran.wait();
        },
        |k| {
            ran_on.lock().unwrap().push(k);
            ran.open();
        },
    );
    let scripts = many(2, hook.clone(), &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*ran_on.lock().unwrap(), [1]);
    let publisher = hook.labels(0);
    let pushed = after(&publisher, 0, Label::Idle(Idle::Push));
    assert_eq!(
        publisher[pushed..pushed + 4],
        [
            Label::Idle(Idle::Push),
            Label::Idle(Idle::PassOn),
            Label::Idle(Idle::Wake),
            Label::Idle(Idle::Work),
        ]
    );
    let taker = hook.labels(1);
    let park = after(&taker, 0, Label::Idle(Idle::Park));
    assert_eq!(
        taker[park - 1..park + 8],
        [
            Label::Idle(Idle::Scan),
            Label::Idle(Idle::Park),
            Label::Idle(Idle::Delist),
            Label::Idle(Idle::DecSleepers),
            Label::Idle(Idle::IncSearching),
            Label::Idle(Idle::Scan),
            Label::Idle(Idle::DecSearching),
            Label::Idle(Idle::PassOn),
            Label::Idle(Idle::Work),
        ]
    );
    assert_eq!(outcome.counts.claims, 1);
}

/// worker 0のタスクが、起こす相手のいないまま仕事を出した後、worker 1と2が一緒に空きになる。worker 1は止まる前の最初の
/// 走査で仕事を取り、眠りの集合にいるworker 2に起こしを渡す。worker 1自身もまだ集合にいたので、仕事を取ったから起こしを
/// 渡す。
#[test]
fn a_take_before_sleep_passes_the_wake_on() {
    let submitted = Mutex::new(Submitted::default());
    let (one_idle, two_idle, published) = (Latch::default(), Latch::default(), Latch::default());
    let (two_listed, passed, ran) = (Latch::default(), Latch::default(), Latch::default());
    let firsts = [
        AtomicBool::new(false),
        AtomicBool::new(false),
        AtomicBool::new(false),
        AtomicBool::new(false),
    ];
    let first = |n: usize| !firsts[n].swap(true, Ordering::Relaxed);
    let ran_on = Mutex::new(Vec::new());
    let hook = Hook::new(|k, point| match (k, point) {
        (1, Point::Kernel(Label::Idle(Idle::IncSleepers))) if first(0) => {
            one_idle.open();
            published.wait();
        }
        (2, Point::Kernel(Label::Idle(Idle::IncSleepers))) if first(1) => {
            two_idle.open();
            published.wait();
        }
        (1, Point::Kernel(Label::Idle(Idle::Scan))) if first(2) => two_listed.wait(),
        (2, Point::Kernel(Label::Idle(Idle::Scan))) if first(3) => {
            two_listed.open();
            passed.wait();
        }
        (1, Point::Kernel(Label::Idle(Idle::Work))) => passed.open(),
        _ => {}
    });
    let enter = submitting(
        &submitted,
        || {
            one_idle.wait();
            two_idle.wait();
        },
        || {
            published.open();
            ran.wait();
        },
        |k| {
            ran_on.lock().unwrap().push(k);
            ran.open();
        },
    );
    let scripts = many(3, hook.clone(), &enter);
    let outcome = run(&scripts, &control(3));
    assert_eq!(outcome.stop, None);
    assert_eq!(*ran_on.lock().unwrap(), [1]);
    let publisher = hook.labels(0);
    let pushed = after(&publisher, 0, Label::Idle(Idle::Push));
    assert_eq!(
        publisher[pushed..pushed + 2],
        [Label::Idle(Idle::Push), Label::Idle(Idle::Work),]
    );
    let taker = hook.labels(1);
    let scan = after(&taker, 0, Label::Idle(Idle::Scan));
    assert_eq!(
        taker[scan..scan + 6],
        [
            Label::Idle(Idle::Scan),
            Label::Idle(Idle::Delist),
            Label::Idle(Idle::DecSleepers),
            Label::Idle(Idle::PassOn),
            Label::Idle(Idle::Wake),
            Label::Idle(Idle::Work),
        ]
    );
    let woken = hook.labels(2);
    let scan = after(&woken, 0, Label::Idle(Idle::Scan));
    assert_eq!(
        woken[scan..scan + 4],
        [
            Label::Idle(Idle::Scan),
            Label::Idle(Idle::Park),
            Label::Idle(Idle::Delist),
            Label::Idle(Idle::DecSleepers),
        ]
    );
}

/// 出すことが眠ったworker 1を起こし、起こしの後の最初の点で止められたworker 1が見る前に、worker 0が自分の一覧から仕事を
/// 取る。worker 1は探し、何も見つけず、また集合に入り、止まる前にもう1回走査する。
#[test]
fn a_searcher_that_gives_up_rescans() {
    let submitted = Mutex::new(Submitted::default());
    let (asleep, taken) = (Latch::default(), Latch::default());
    let held = AtomicBool::new(false);
    let ran_on = Mutex::new(Vec::new());
    let hook = Hook::new(|k, point| match (k, point) {
        (1, Point::Kernel(Label::Idle(Idle::Sleep))) => asleep.open(),
        (1, Point::Kernel(Label::Idle(Idle::Delist))) if !held.swap(true, Ordering::Relaxed) => {
            taken.wait()
        }
        _ => {}
    });
    let enter = submitting(
        &submitted,
        || asleep.wait(),
        || {},
        |k| {
            ran_on.lock().unwrap().push(k);
            taken.open();
        },
    );
    let scripts = many(2, hook.clone(), &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*ran_on.lock().unwrap(), [0]);
    let searcher = hook.labels(1);
    let slept = after(&searcher, 0, Label::Idle(Idle::Sleep));
    assert_eq!(
        searcher[slept + 1..slept + 11],
        [
            Label::Idle(Idle::Gate),
            Label::Idle(Idle::Delist),
            Label::Idle(Idle::DecSleepers),
            Label::Idle(Idle::IncSearching),
            Label::Idle(Idle::Scan),
            Label::Idle(Idle::IncSleepers),
            Label::Idle(Idle::Enlist),
            Label::Idle(Idle::DecSearching),
            Label::Idle(Idle::Scan),
            Label::Idle(Idle::Park),
        ]
    );
    assert_eq!(outcome.counts.claims, 0);
}

/// worker 1のタスクは根のスコープを閉じてから仕事を一覧に載せ、`Push`の後で止められる。その間にworker 0の判定は数えよう
/// としている。判定はworker 1が動いているのを見て待ち、仕事が載っている間は閉じた根でrunを終えない。出すことがworker 0
/// を起こし、仕事は結果の項の前に動く。
#[test]
fn the_verdict_waits_for_a_listed_job() {
    let (counting, listed, waited) = (Latch::default(), Latch::default(), Latch::default());
    let firsts = [AtomicBool::new(false), AtomicBool::new(false)];
    let first = |n: usize| !firsts[n].swap(true, Ordering::Relaxed);
    let pushed = AtomicBool::new(false);
    let order = Mutex::new(Vec::new());
    let hook = Hook::new(|k, point| match (k, point) {
        (0, Point::Kernel(Label::Verdict(Verdict::Count))) if first(0) => {
            counting.open();
            listed.wait();
        }
        (1, Point::Kernel(Label::Idle(Idle::Push))) => pushed.store(true, Ordering::Relaxed),
        (1, Point::Kernel(Label::Idle(Idle::PassOn | Idle::Work)))
            if pushed.load(Ordering::Relaxed) && first(1) =>
        {
            listed.open();
            waited.wait();
        }
        (0, Point::Kernel(Label::Verdict(Verdict::Wait))) => waited.open(),
        _ => {}
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                counting.wait();
                // タスクは根のスコープの最後のものなので、仕事を載せる前に、スコープはここで閉じる。
                finish(core, ctx, entry.cell);
                submit(core, ctx, entry.cell, Word::UNIT);
            }
            Item::Job(job) => {
                order.lock().unwrap().push("job");
                core.set_end(End::Value(job.g.into_word()));
            }
            Item::Root(Root::Result) => order.lock().unwrap().push("result"),
        }
        Ok(())
    };
    let scripts = many(2, hook.clone(), &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*order.lock().unwrap(), ["job", "result"]);
    let verdicts: Vec<Label> = hook
        .labels(0)
        .into_iter()
        .filter(|label| matches!(label, Label::Verdict(_)))
        .collect();
    assert_eq!(
        verdicts[..3],
        [
            Label::Verdict(Verdict::Count),
            Label::Verdict(Verdict::Wait),
            Label::Verdict(Verdict::Restart),
        ]
    );
}

/// 出す側の`PassOn`がworker 3を眠りの集合から取り出し、その`Wake`が届く前に、知らせがworker 3をほかの仕事とともに起こ
/// す。worker 3はもう集合にいないことを読み、タスクを動かす前に起こしをworker 2に渡す。出す側の遅れた`Wake`は`woken`を
/// 立てるだけである。
#[test]
fn a_worker_a_pass_on_took_out_passes_it_on() {
    let submitted = Mutex::new(Submitted::default());
    let (one_asleep, two_asleep, three_asleep) =
        (Latch::default(), Latch::default(), Latch::default());
    let (popped, passed) = (Latch::default(), Latch::default());
    let firsts = [
        AtomicBool::new(false),
        AtomicBool::new(false),
        AtomicBool::new(false),
    ];
    let first = |n: usize| !firsts[n].swap(true, Ordering::Relaxed);
    let hook = Hook::new(|k, point| match (k, point) {
        (1, Point::Kernel(Label::Idle(Idle::Sleep))) => one_asleep.open(),
        (2, Point::Kernel(Label::Idle(Idle::Sleep))) => two_asleep.open(),
        (3, Point::Kernel(Label::Idle(Idle::Sleep))) => three_asleep.open(),
        // worker 3はworker 2の後に集合に入るので、出す側の`PassOn`はworker 3を取り出す。
        (3, Point::Kernel(Label::Loop(Step::Detached))) if first(0) => two_asleep.wait(),
        (1, Point::Kernel(Label::Idle(Idle::Wake))) if first(1) => {
            popped.open();
            passed.wait();
        }
        (3, Point::Kernel(Label::Idle(Idle::Work))) if first(2) => passed.open(),
        _ => {}
    });
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                one_asleep.wait();
                three_asleep.wait();
                let scope = open_root(core);
                submitted.lock().unwrap().task = Some(spawn_on(core, ctx, scope, 1));
                popped.wait();
                spawn_on(core, ctx, scope, 3);
                // worker 3が起こしを渡すまでworker 0は`main`の中にいるので、そのときworker 0は眠りの集合にいない。
                passed.wait();
            }
            Item::Entry(entry) if core.index() == 3 => {
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    let job = submit(core, ctx, entry.cell, Word::UNIT);
                    submitted.lock().unwrap().job = Some(job);
                    wait_job(core, entry.cell, job, Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    core.shared()
                        .lock()
                        .resumed(entry.cell, wake, false)
                        .unwrap();
                    let job = submitted.lock().unwrap().job.unwrap();
                    assert_eq!(take_end(core, ctx, entry.cell, job), Word::UNIT);
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Job(job) => core.set_end(End::Value(job.g.into_word())),
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(4, hook.clone(), &enter);
    let outcome = run(&scripts, &control(4));
    assert_eq!(outcome.stop, None);
    let noticed = hook.labels(3);
    let slept = after(&noticed, 0, Label::Idle(Idle::Sleep));
    assert_eq!(
        noticed[slept + 1..slept + 7],
        [
            Label::Idle(Idle::Gate),
            Label::Idle(Idle::Delist),
            Label::Idle(Idle::DecSleepers),
            Label::Idle(Idle::PassOn),
            Label::Idle(Idle::Wake),
            Label::Idle(Idle::Work),
        ]
    );
    let passed_to = hook.labels(2);
    let slept = after(&passed_to, 0, Label::Idle(Idle::Sleep));
    assert_eq!(
        passed_to[slept + 1..slept + 5],
        [
            Label::Idle(Idle::Gate),
            Label::Idle(Idle::Delist),
            Label::Idle(Idle::DecSleepers),
            Label::Idle(Idle::IncSearching),
        ]
    );
}
