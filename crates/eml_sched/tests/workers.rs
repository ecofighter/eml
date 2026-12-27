//! runのほかのworker。始め方、置いたタスク、知らせ、最初の止まり (docs/spec/scheduler.mdの「runの手順」「眠りと起こし」)。

// SAFETY: このファイルの`unsafe`の呼び出しは、項の`cells`の呼び出し (`Depot::open`を含む) と`WorkerCore::here`、
// テストのfactoryが`Scripts`に任せる`on_worker`である。項は、自分が借りた核と`Ctx`の上で、`Here`を`cells`の関数に
// だけ渡し、置く語は即値だけである。テストのfactoryは、`sequence::run`が渡した`Env`をそのスレッドで渡すか落とし、
// 受け取ったcallbackは多くても1回包んで呼ぶ。

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use eml_heap::{Control, MAX_WORKERS};
use eml_sched::cells::{CANCELLED, CellRef, Depot};
use eml_sched::error::RunFault;
use eml_sched::exec::{Env, Exec, Halt, Place, Workers};
use eml_sched::job::{End, EntryKind, Item, Root};
use eml_sched::policy::{Point, ShellPoint};
use eml_sched::run::{Cause, Stopped};
use eml_steps::Label;
use eml_steps::idle::Effect as Idle;
use eml_steps::plan::Step;

use crate::support::{
    Hook, Latch, control, finish, many, one, open_root, run, spawn, spawn_on, started, submit,
    take_end, wait_job,
};

/// ほかのworkerは、ループの始めに源を見て眠り、ENDで起きてループを出る。
#[test]
fn peers_start_asleep_and_end_on_end() {
    let asleep = Latch::default();
    let hook = Hook::new(|k, point| {
        if k == 1 && point == Point::Kernel(Label::Idle(Idle::Sleep)) {
            asleep.open();
        }
    });
    let enter = |core: &mut _, _: &mut _, item| {
        if item == Item::Root(Root::Main) {
            let core: &mut eml_sched::core::WorkerCore<Hook> = core;
            assert_eq!(core.index(), 0);
            asleep.wait();
        }
        Ok(())
    };
    let scripts = many(2, hook.clone(), &enter);
    let control = control(2);
    let outcome = run(&scripts, &control);
    assert_eq!(outcome.stop, None);
    assert_eq!(outcome.retired.len(), 2);
    assert_eq!(
        hook.labels(1),
        [
            Label::Loop(Step::Detached),
            Label::Loop(Step::Foreign),
            Label::Loop(Step::Look),
            Label::Loop(Step::Idle),
            Label::Idle(Idle::IncSleepers),
            Label::Idle(Idle::Enlist),
            Label::Idle(Idle::Scan),
            Label::Idle(Idle::Park),
            Label::Idle(Idle::Sleep),
            // ENDとともに起こされ、眠りを抜け、時計の門を通ってループに戻る。誰も眠りの集合から取り出していないので、
            // 起こしを渡さない
            Label::Idle(Idle::Gate),
            Label::Idle(Idle::Delist),
            Label::Idle(Idle::DecSleepers),
            Label::Idle(Idle::Work),
            Label::Loop(Step::Stop),
        ]
    );
    for k in 0..2 {
        assert_eq!(control.worker_bits(k) & Control::END, 0);
    }
}

/// `main`がworker 1を持ち主にしたタスクは、`Place`の知らせでworker 1に届き、そこでタスクのIDの下で動く。
#[test]
fn a_task_placed_on_a_peer_runs_there() {
    let ran_on = Mutex::new(Vec::new());
    let enter = |core: &mut eml_sched::core::WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) => {
                let ctx: &mut eml_heap::Ctx<eml_heap::Checked> = ctx;
                assert_eq!(entry.kind, EntryKind::Start);
                assert_eq!(ctx.heap().worker(), entry.worker);
                ran_on.lock().unwrap().push(core.index());
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => assert_eq!(core.index(), 0),
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, Hook::record(), &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*ran_on.lock().unwrap(), [1]);
    assert_eq!(outcome.counts.placed_tasks, 1);
}

/// runの数は、登録表が数えたタスクの仕事を、runの終わりの片付けの後の値で持つ。`main`が2つのタスクを置けば
/// `tasks`は2で、開いたまま残したchannelは`channels_swept`に数える。
#[test]
fn the_counts_carry_the_registry_task_stats() {
    let enter = |core: &mut eml_sched::core::WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                let ctx: &mut eml_heap::Ctx<eml_heap::Checked> = ctx;
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 0);
                spawn_on(core, ctx, scope, 0);
                // 開いたまま残すchannelは、runの終わりの片付けが放す
                // SAFETY: ファイルの頭の約束による。`ctx`はこの項を動かすworkerのもので、C1を守る
                let depot = unsafe { Depot::open(ctx) };
                core.shared().lock().new_chan(1, depot);
            }
            Item::Entry(entry) => {
                let ctx: &mut eml_heap::Ctx<eml_heap::Checked> = ctx;
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(1, Hook::record(), &enter);
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
    assert_eq!(outcome.counts.tasks.tasks, 2);
    assert_eq!(outcome.counts.tasks.parks, 0);
    assert_eq!(outcome.counts.tasks.channels_swept, 1);
}

/// worker 1のタスクが待つタスクがworker 0で終わると、その起こしはworker 1の受け箱へ回り、worker 1がタスクを再開する。
#[test]
fn a_wake_for_a_task_on_a_peer_is_forwarded() {
    let first = Mutex::new(None::<CellRef>);
    let parked = Latch::default();
    let resumed_on = Mutex::new(Vec::new());
    let enter = |core: &mut eml_sched::core::WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                *first.lock().unwrap() = Some(spawn(core, ctx, scope));
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) if core.index() == 0 => {
                started(core, entry.cell);
                parked.wait();
                finish(core, ctx, entry.cell);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    let a = first.lock().unwrap().unwrap();
                    let run = core
                        .shared()
                        .lock()
                        .park(a.encode(), entry.cell, eml_heap::Word::imm(1))
                        .unwrap();
                    assert!(run.is_none(), "the first task has not finished");
                    parked.open();
                }
                EntryKind::Resume { wake } => {
                    resumed_on.lock().unwrap().push(core.index());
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
    let scripts = many(2, Hook::record(), &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*resumed_on.lock().unwrap(), [1]);
}

/// worker 0が根のスコープを取り消すと、worker 1が持ち主の待つタスクには`Cancel`の知らせが届き、worker 1がその待ちを
/// 外して`CANCELLED`で再開する。
#[test]
fn a_cancel_reaches_its_owner() {
    let first = Mutex::new(None::<CellRef>);
    let root = Mutex::new(None::<CellRef>);
    let (parked, resumed) = (Latch::default(), Latch::default());
    let wakes = Mutex::new(Vec::new());
    let enter = |core: &mut eml_sched::core::WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                *root.lock().unwrap() = Some(scope);
                *first.lock().unwrap() = Some(spawn(core, ctx, scope));
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) if core.index() == 0 => {
                started(core, entry.cell);
                parked.wait();
                let scope = root.lock().unwrap().unwrap();
                // SAFETY: このファイルの頭の約束による。
                let here = unsafe { core.here() };
                core.shared()
                    .lock()
                    .cancel_scope(&here, scope.encode())
                    .unwrap();
                // 待つタスクが取り消しで再開するまで終わらない。終わりの起こしが取り消しを追い越さないためである
                resumed.wait();
                finish(core, ctx, entry.cell);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    let a = first.lock().unwrap().unwrap();
                    let run = core
                        .shared()
                        .lock()
                        .park(a.encode(), entry.cell, eml_heap::Word::imm(1))
                        .unwrap();
                    assert!(run.is_none(), "the first task has not finished");
                    parked.open();
                }
                EntryKind::Resume { wake } => {
                    wakes.lock().unwrap().push((core.index(), wake));
                    core.shared()
                        .lock()
                        .resumed(entry.cell, wake, false)
                        .unwrap();
                    finish(core, ctx, entry.cell);
                    resumed.open();
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, Hook::record(), &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*wakes.lock().unwrap(), [(1, CANCELLED)]);
}

/// 2つのworkerが止まると、最初に記録した止まりが勝つ。worker 1のタスクが止まり、そのworkerが最後の起こしの前で記録を
/// 終えてから、worker 0の`main`も止まる。
#[test]
fn the_first_halt_is_the_one_reported() {
    let left = Latch::default();
    let hook = Hook::new(|k, point| {
        if k == 1 && point == Point::Shell(ShellPoint::Leave) {
            left.open();
        }
    });
    let enter = |core: &mut eml_sched::core::WorkerCore<Hook>, ctx: &mut _, item| match item {
        Item::Root(Root::Main) => {
            let scope = open_root(core);
            spawn_on(core, ctx, scope, 1);
            left.wait();
            Err(Halt::Stopped)
        }
        _ => Err(Halt::Stopped),
    };
    let scripts = many(2, hook, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 1,
            cause: Cause::Halt
        })
    );
    assert_eq!(outcome.retired.len(), 2);
}

/// runは、始めたほかのworkerと、ほかのworkerに置いたタスクを数える。
#[test]
fn the_run_counts_its_workers() {
    let enter = |core: &mut eml_sched::core::WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                // worker 0のタスクは`main`が戻るまで動かないので、3つを置くまで根のスコープは閉じない
                spawn_on(core, ctx, scope, 0);
                spawn_on(core, ctx, scope, 1);
                spawn_on(core, ctx, scope, 2);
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
    let scripts = many(3, Hook::record(), &enter);
    let outcome = run(&scripts, &control(3));
    assert_eq!(outcome.stop, None);
    assert_eq!(outcome.counts.workers, 2);
    assert_eq!(outcome.counts.placed_tasks, 2);
    assert_eq!(outcome.retired.len(), 3);
}

/// どのOSも確保できないスタックの大きさ。どのページの大きさの倍数でもあるので、stdの丸めはあふれない。
pub const UNSATISFIABLE: usize = usize::MAX & !0xFFFF_FFFF;

/// `W`に任せるfactoryで、workerごとのスタックの大きさ、`run`を呼ぶか、`run`の前にすることを変える。
pub struct Wrapped<'a, W> {
    pub inner: W,
    pub stack: fn(Place) -> Option<usize>,
    /// 偽なら、そのworkerのfactoryは`run`を呼ばずに戻る。
    pub runs: fn(Place) -> bool,
    /// factoryが`Ctx`を作った後、`run`を呼ぶ前に呼ぶ。
    pub before: &'a (dyn Fn(Place) + Sync),
    /// factoryが呼ばれた数。
    pub calls: AtomicU32,
    /// runのcallbackが各factoryに返したもの。callbackが戻った順である。
    pub returned: Mutex<Vec<(Place, Result<(), Halt>)>>,
}

impl<'a, W> Wrapped<'a, W> {
    pub fn new(inner: W) -> Wrapped<'a, W> {
        Wrapped {
            inner,
            stack: |_| None,
            runs: |_| true,
            before: &|_| {},
            calls: AtomicU32::new(0),
            returned: Mutex::new(Vec::new()),
        }
    }
}

impl<W: Workers<Retired = Option<R>>, R: Send> Workers for Wrapped<'_, W> {
    type Exec = W::Exec;
    type Retired = W::Retired;

    fn policy(&self, place: Place) -> <W::Exec as Exec>::P {
        self.inner.policy(place)
    }

    fn stack(&self, place: Place) -> Option<usize> {
        (self.stack)(place)
    }

    unsafe fn on_worker(
        &self,
        env: Env<'_, <W::Exec as Exec>::P>,
        run: impl FnOnce(*mut W::Exec) -> Result<(), Halt>,
    ) -> W::Retired {
        self.calls.fetch_add(1, Ordering::Relaxed);
        let place = env.place();
        if !(self.runs)(place) {
            return None;
        }
        // SAFETY: このファイルの頭の約束による。
        unsafe {
            self.inner.on_worker(env, |this| {
                (self.before)(place);
                let returned = run(this);
                self.returned.lock().unwrap().push((place, returned));
                returned
            })
        }
    }
}

/// worker 1のスレッドを始められないrunは、どのfactoryも呼ばずに終わる。
#[test]
#[cfg_attr(
    miri,
    ignore = "Miri does not fail a spawn with an unsatisfiable stack size"
)]
fn a_peer_that_cannot_start_ends_the_run_before_it_begins() {
    let entered = AtomicU32::new(0);
    let enter = |_: &mut eml_sched::core::WorkerCore<Hook>, _: &mut _, _| {
        entered.fetch_add(1, Ordering::Relaxed);
        Ok(())
    };
    let mut scripts = Wrapped::new(many(3, Hook::record(), &enter));
    scripts.stack = |place| (place == Place::Worker(1)).then_some(UNSATISFIABLE);
    let outcome = run(&scripts, &control(3));
    let stop = outcome.stop.expect("the run is stopped");
    assert_eq!(stop.worker, 1);
    match stop.cause {
        Cause::Fault(fault @ RunFault::Spawn(_)) => {
            let shown = fault.to_string();
            assert!(
                shown.starts_with("cannot start a worker thread: "),
                "{shown}"
            )
        }
        cause => panic!("{cause:?}"),
    }
    assert_eq!(outcome.exit, None);
    assert!(outcome.retired.is_empty());
    assert_eq!(scripts.calls.load(Ordering::Relaxed), 0);
    assert_eq!(entered.load(Ordering::Relaxed), 0);
}

/// worker 1のfactoryが`run`を呼ばずに戻ると、それがrunを終わらせる出来事で、worker 0は`main`を動かさずに出る。
#[test]
fn a_peer_factory_that_never_runs_ends_the_run() {
    let mains = AtomicU32::new(0);
    let enter = |_: &mut eml_sched::core::WorkerCore<Hook>, _: &mut _, item| {
        if item == Item::Root(Root::Main) {
            mains.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    };
    let mut scripts = Wrapped::new(many(2, Hook::record(), &enter));
    scripts.runs = |place| place != Place::Worker(1);
    let control = control(2);
    let outcome = run(&scripts, &control);
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 1,
            cause: Cause::Fault(RunFault::Internal("a worker left without running")),
        })
    );
    assert_eq!(mains.load(Ordering::Relaxed), 0);
    assert_eq!(outcome.retired.len(), 2);
    for k in 0..2 {
        assert_eq!(control.worker_bits(k) & Control::END, 0);
    }
}

/// どのworkerの`Ctx`も、最初の項より前にある。各factoryは`Ctx`を作った後に印を立て、`main`はすべての印を見る。
#[test]
fn every_ctx_exists_before_the_first_item() {
    let made = [AtomicBool::new(false), AtomicBool::new(false)];
    let enter = |_: &mut eml_sched::core::WorkerCore<Hook>, _: &mut _, item| {
        if item == Item::Root(Root::Main) {
            assert!(made.iter().all(|flag| flag.load(Ordering::Relaxed)));
        }
        Ok(())
    };
    // worker 1は旗を遅れて立てる。worker 0が動こうとした後で、さらに100回yieldした後である
    let late = Latch::default();
    let before = |place: Place| {
        let Place::Worker(k) = place else {
            unreachable!("a merged run has no main worker")
        };
        if k == 1 {
            late.wait();
            for _ in 0..100 {
                std::thread::yield_now();
            }
        }
        made[k as usize].store(true, Ordering::Relaxed);
        if k == 0 {
            late.open();
        }
    };
    let mut scripts = Wrapped::new(many(2, Hook::record(), &enter));
    scripts.before = &before;
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
}

/// 持ち主がworker 0のタスクは、ほかのworkerがいてもworker 0で動き、置いたタスクに数えない。
#[test]
fn a_task_owned_by_worker_0_still_runs_there() {
    let ran_on = Mutex::new(Vec::new());
    let enter = |core: &mut eml_sched::core::WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                ran_on.lock().unwrap().push(core.index());
                started(core, entry.cell);
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => {}
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, Hook::record(), &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*ran_on.lock().unwrap(), [0]);
    assert_eq!(outcome.counts.placed_tasks, 0);
}

/// worker 0の仕事が載っている間、worker 1のタスクはエントリのたびにyieldするので、タスクのエントリの間でworker 1の準備
/// のできた列は空にならず、そのループはほかのworkerの仕事を見ない。タスクが終わると、worker 1は`Foreign`で仕事を取る。
#[test]
fn a_busy_worker_takes_no_foreign_job() {
    let job = Mutex::new(None::<CellRef>);
    let (inside, published, ran) = (Latch::default(), Latch::default(), Latch::default());
    let busy = AtomicBool::new(false);
    let offered_while_busy = AtomicBool::new(false);
    let ran_on = Mutex::new(Vec::new());
    let hook = Hook::new(|k, point| {
        if (k, point) == (1, Point::Kernel(Label::Loop(Step::Foreign)))
            && busy.load(Ordering::Relaxed)
        {
            offered_while_busy.store(true, Ordering::Relaxed);
        }
    });
    let resumes = AtomicU32::new(0);
    let enter = |core: &mut eml_sched::core::WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) if core.index() == 1 => {
                match entry.kind {
                    EntryKind::Start => {
                        started(core, entry.cell);
                        busy.store(true, Ordering::Relaxed);
                        inside.open();
                        published.wait();
                    }
                    EntryKind::Resume { wake } => {
                        core.shared()
                            .lock()
                            .resumed(entry.cell, wake, false)
                            .unwrap();
                        if resumes.fetch_add(1, Ordering::Relaxed) == 2 {
                            busy.store(false, Ordering::Relaxed);
                            finish(core, ctx, entry.cell);
                            return Ok(());
                        }
                    }
                    EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
                }
                let yielded = core
                    .shared()
                    .lock()
                    .ready(entry.cell, eml_heap::Word::imm(1))
                    .unwrap();
                core.schedule(yielded);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    inside.wait();
                    let cell = submit(core, ctx, entry.cell, eml_heap::Word::UNIT);
                    *job.lock().unwrap() = Some(cell);
                    published.open();
                    // 仕事が動くまでタスクは項の中にいるので、worker 0は自分の一覧からそれを取らない。
                    ran.wait();
                    wait_job(core, entry.cell, cell, eml_heap::Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    core.shared()
                        .lock()
                        .resumed(entry.cell, wake, false)
                        .unwrap();
                    let cell = job.lock().unwrap().unwrap();
                    assert_eq!(take_end(core, ctx, entry.cell, cell), eml_heap::Word::UNIT);
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Job(job) => {
                ran_on
                    .lock()
                    .unwrap()
                    .push((core.index(), resumes.load(Ordering::Relaxed)));
                core.set_end(End::Value(job.g.into_word()));
                ran.open();
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*ran_on.lock().unwrap(), [(1, 3)]);
    assert!(!offered_while_busy.load(Ordering::Relaxed));
    assert_eq!(outcome.counts.claims, 1);
}

/// workerが`MAX_WORKERS`を超えるrunは、スレッドを1つも始めず、どの項も動かさずに断る。
#[test]
fn a_run_of_more_than_max_workers_does_not_start() {
    let calls = AtomicU32::new(0);
    let scripts = one(|_, _, _| {
        calls.fetch_add(1, Ordering::Relaxed);
        Ok(())
    });
    let control = control(MAX_WORKERS + 1);
    let outcome = run(&scripts, &control);
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 0,
            cause: Cause::Fault(RunFault::Internal("a run has from 1 to 1024 workers")),
        })
    );
    assert!(outcome.retired.is_empty());
    assert_eq!(calls.load(Ordering::Relaxed), 0);
}
