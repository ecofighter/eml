//! `compute`の仕事。workerが自分の開いた一覧とほかのworkerの一覧から取る仕事と、仕事がそのセルに置く終わり
//! (docs/spec/scheduler.mdの「仕事の一覧」)。

// SAFETY: このファイルの`unsafe`の呼び出しは、項が自分の`Ctx`で行うヒープの操作と、`support`の補助のものである。タスク
// は仕事の閉包を自分の`Ctx`に割り当て、その1つの参照を`submit`に渡す。仕事の項はその参照を仕事のIDの下で1回放し、終わり
// を自分の`Ctx`に割り当てて`WorkerCore::set_end`に渡す。出したタスクは`take_end`で終わりを取り戻し、1回放す。
// joinの仕事の閉包は即値で、仕事はそれを終わりとして返し、`fork::join`がそれを移し戻す。

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use eml_heap::{Checked, Ctx, Word};
use eml_sched::cells::{CellRef, WOKE};
use eml_sched::core::WorkerCore;
use eml_sched::error::{CodeAt, RunFault};
use eml_sched::fork;
use eml_sched::job::{Done, End, EntryKind, Item, Root};
use eml_sched::policy::Point;
use eml_sched::run::{Cause, JOB_TAG, Stopped};
use eml_steps::Label;
use eml_steps::idle::Effect as Idle;
use eml_steps::plan::Step;

use crate::par::HoldScan;
use crate::support::{
    Hook, Latch, control, finish, many, one, open_root, run, spawn, spawn_on, started, submit,
    take_end, take_whole_end, wait_job,
};

/// 仕事を出したタスクと、仕事のセル。
#[derive(Default)]
struct Submitted {
    task: Option<CellRef>,
    job: Option<CellRef>,
}

impl Submitted {
    fn task(&self) -> CellRef {
        self.task.unwrap()
    }

    fn job(&self) -> CellRef {
        self.job.unwrap()
    }
}

/// エントリのたびにyieldする2つのタスクが、準備のできた列を埋め続ける。その1つが出した仕事は、最初の一巡の後、どちらの
/// タスクも再開する前に動く。
#[test]
fn a_job_is_not_starved_by_two_ready_tasks() {
    let submitted = Mutex::new(Submitted::default());
    let resumes = AtomicU32::new(0);
    let at_job = Mutex::new(None::<u32>);
    let waiting = AtomicBool::new(false);
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                submitted.lock().unwrap().task = Some(spawn(core, ctx, scope));
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                let submitter = submitted.lock().unwrap().task() == entry.cell;
                match entry.kind {
                    EntryKind::Start => {
                        started(core, entry.cell);
                        if submitter {
                            let job = submit(core, ctx, entry.cell, Word::UNIT);
                            submitted.lock().unwrap().job = Some(job);
                        }
                    }
                    EntryKind::Resume { wake } => {
                        let wake = core
                            .shared()
                            .lock()
                            .resumed(entry.cell, wake, false)
                            .unwrap();
                        assert_eq!(wake, WOKE);
                        resumes.fetch_add(1, Ordering::Relaxed);
                    }
                    EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
                }
                if at_job.lock().unwrap().is_none() {
                    let yielded = core
                        .shared()
                        .lock()
                        .ready(entry.cell, Word::imm(1))
                        .unwrap();
                    core.schedule(yielded);
                } else if !submitter {
                    finish(core, ctx, entry.cell);
                } else if !waiting.swap(true, Ordering::Relaxed) {
                    let job = submitted.lock().unwrap().job();
                    wait_job(core, entry.cell, job, Word::imm(2));
                } else {
                    let job = submitted.lock().unwrap().job();
                    assert_eq!(take_end(core, ctx, entry.cell, job), Word::UNIT);
                    finish(core, ctx, entry.cell);
                }
            }
            Item::Job(job) => {
                *at_job.lock().unwrap() = Some(resumes.load(Ordering::Relaxed));
                core.set_end(End::Value(job.g.into_word()));
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
    assert_eq!(*at_job.lock().unwrap(), Some(0));
    assert_eq!(outcome.counts.claims, 0);
}

/// worker 0のタスクが仕事を出すとき、worker 1は項の中にいるので、出すことは誰も起こさず、worker 0はタスクの項の後で自分
/// の一覧から仕事を取って自分で動かす。
#[test]
fn a_detached_job_runs_on_its_own_worker_when_nobody_takes_it() {
    let submitted = Mutex::new(Submitted::default());
    let (inside, ran) = (Latch::default(), Latch::default());
    let ran_on = Mutex::new(Vec::new());
    let enter = |core: &mut eml_sched::core::WorkerCore<Hook>, ctx: &mut _, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                submitted.lock().unwrap().task = Some(spawn(core, ctx, scope));
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(entry) if core.index() == 1 => {
                started(core, entry.cell);
                inside.open();
                ran.wait();
                finish(core, ctx, entry.cell);
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    inside.wait();
                    let job = submit(core, ctx, entry.cell, Word::UNIT);
                    submitted.lock().unwrap().job = Some(job);
                    wait_job(core, entry.cell, job, Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    core.shared()
                        .lock()
                        .resumed(entry.cell, wake, false)
                        .unwrap();
                    let job = submitted.lock().unwrap().job();
                    assert_eq!(take_end(core, ctx, entry.cell, job), Word::UNIT);
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Job(job) => {
                ran_on.lock().unwrap().push(core.index());
                core.set_end(End::Value(job.g.into_word()));
                ran.open();
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, Hook::record(), &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*ran_on.lock().unwrap(), [0]);
    assert_eq!(outcome.counts.claims, 0);
}

/// worker 0のタスクが出した仕事が眠ったworker 1を起こし、worker 1はそれを取って仕事のIDの下で動かす。その終わりは仕事の
/// セルに移る。worker 0で起きたタスクは、自分のIDの下で終わりを取り戻して放す。タスクが割り当てた閉包は印を付けて渡り、
/// 仕事がworker 1でそれを放す。
#[test]
fn a_taken_cell_job_finishes_its_cell() {
    let submitted = Mutex::new(Submitted::default());
    let (asleep, inside) = (Latch::default(), Latch::default());
    let seen = Mutex::new(Vec::new());
    let hook = Hook::new(|k, point| {
        if (k, point) == (1, Point::Kernel(Label::Idle(Idle::Sleep))) {
            asleep.open();
        }
    });
    let enter = |core: &mut eml_sched::core::WorkerCore<Hook>, ctx: &mut eml_heap::Ctx<_>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                submitted.lock().unwrap().task = Some(spawn(core, ctx, scope));
                asleep.wait();
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    // SAFETY: オブジェクトはこの項が作ったもので、その1つの参照は仕事に渡る。
                    let g = unsafe { ctx.heap_mut() }.alloc_data(0, 0, 1, false);
                    let job = submit(core, ctx, entry.cell, g);
                    submitted.lock().unwrap().job = Some(job);
                    // worker 1が仕事を動かすまでタスクは項の中にいるので、worker 0は自分の一覧からそれを取らない。
                    inside.wait();
                    wait_job(core, entry.cell, job, Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    let wake = core
                        .shared()
                        .lock()
                        .resumed(entry.cell, wake, false)
                        .unwrap();
                    let job = submitted.lock().unwrap().job();
                    let end = take_end(core, ctx, entry.cell, job);
                    // SAFETY: 終わりはこのタスクのIDの下に戻り、この項がその1つの参照を持つ。
                    unsafe { ctx.heap_mut().decref(end) }.unwrap();
                    seen.lock().unwrap().push(("resumed", core.index(), wake));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Job(job) => {
                assert_eq!(ctx.heap().worker(), job.id);
                assert_eq!(core.signs().current(core.index()), JOB_TAG);
                // SAFETY: 仕事はその閉包の1つの参照を持ち、`fork_cell`がそれに仕事のIDへの印を付けた。
                unsafe { ctx.heap_mut().decref(job.g.into_word()) }.unwrap();
                // SAFETY: オブジェクトはこの項が仕事のIDの下で作ったもので、その1つの参照は仕事のセルに渡る。
                let end = unsafe { ctx.heap_mut() }.alloc_data(0, 0, 1, false);
                core.set_end(End::Value(end));
                seen.lock().unwrap().push(("job", core.index(), 0));
                inside.open();
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [("job", 1, 0), ("resumed", 0, WOKE)]);
    assert_eq!(outcome.counts.claims, 1);
}

/// 仕事がpanicで終わると、仕事のセルはメッセージの語と位置をそのまま持つ。worker 0で起きたタスクは、自分のIDの下でそれを
/// 取り戻して放す。
#[test]
fn a_job_cell_keeps_a_panic_end() {
    let submitted = Mutex::new(Submitted::default());
    let (asleep, inside) = (Latch::default(), Latch::default());
    let seen = Mutex::new(Vec::new());
    let at = CodeAt {
        function: 0x1000,
        site: Some(3),
    };
    let hook = Hook::new(|k, point| {
        if (k, point) == (1, Point::Kernel(Label::Idle(Idle::Sleep))) {
            asleep.open();
        }
    });
    let enter = |core: &mut eml_sched::core::WorkerCore<Hook>, ctx: &mut eml_heap::Ctx<_>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                submitted.lock().unwrap().task = Some(spawn(core, ctx, scope));
                asleep.wait();
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    // SAFETY: オブジェクトはこの項が作ったもので、その1つの参照は仕事に渡る。
                    let g = unsafe { ctx.heap_mut() }.alloc_data(0, 0, 1, false);
                    let job = submit(core, ctx, entry.cell, g);
                    submitted.lock().unwrap().job = Some(job);
                    inside.wait();
                    wait_job(core, entry.cell, job, Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    let wake = core
                        .shared()
                        .lock()
                        .resumed(entry.cell, wake, false)
                        .unwrap();
                    let job = submitted.lock().unwrap().job();
                    match take_whole_end(core, ctx, entry.cell, job) {
                        End::Panic { message, at, .. } => {
                            // SAFETY: メッセージの語はこのタスクのIDの下に戻り、この項がその1つの参照を持つ。
                            unsafe { ctx.heap_mut().decref(message) }.unwrap();
                            seen.lock().unwrap().push(("panic", at, wake));
                        }
                        End::Value(_) => panic!("the job ends with a value"),
                    }
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Job(job) => {
                assert_eq!(ctx.heap().worker(), job.id);
                // SAFETY: 仕事はその閉包の1つの参照を持ち、`fork_cell`がそれに仕事のIDへの印を付けた。
                unsafe { ctx.heap_mut().decref(job.g.into_word()) }.unwrap();
                // SAFETY: オブジェクトはこの項が仕事のIDの下で作ったもので、その1つの参照は仕事のセルに渡る。
                let message = unsafe { ctx.heap_mut() }.alloc_data(0, 0, 1, false);
                core.set_end(End::Panic {
                    message,
                    at: Some(at),
                    trace: None,
                });
                inside.open();
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [("panic", Some(at), WOKE)]);
}

/// 終わりを2回置く仕事の項は、どのビルドでも2回目の`set_end`でpanicするので、終わりが上書きされることはなく、runはpanic
/// を報告する。
#[test]
fn a_second_end_is_refused() {
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                submit(core, ctx, entry.cell, Word::UNIT);
                finish(core, ctx, entry.cell);
            }
            Item::Job(job) => {
                core.set_end(End::Value(job.g.into_word()));
                core.set_end(End::Value(Word::UNIT));
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 0,
            cause: Cause::Fault(RunFault::Internal("a worker thread panicked")),
        })
    );
}

/// 仕事の項が、そのworkerの一巡の`Detached`の後に2つ目の仕事を出し、ほかに準備のできた項もmailの項もない。workerには自
/// 分の一覧を見る借りがあるので、空きになる前に2つ目の仕事を取る。その借りのないworkerは、自分の仕事が載ったまま空きに
/// なる (`plan::Facts.own`)。タスクは最初に出した後で終わり、どちらの終わりも取らない。終わりはrunが掃除する即値であ
/// る。
#[test]
fn a_job_published_after_the_detached_step_runs_before_idle() {
    let task = Mutex::new(None::<CellRef>);
    let jobs = AtomicU32::new(0);
    let window = AtomicBool::new(false);
    let between = Mutex::new(Vec::new());
    let hook = Hook::new(|_, point| {
        if window.load(Ordering::SeqCst) {
            // ここで空きになるworkerは自分の仕事を取らず、その判定は限りなくやり直すので、代わりにpanicでrunを終える。
            assert_ne!(point, Point::Kernel(Label::Loop(Step::Idle)));
            between.lock().unwrap().push(point);
        }
    });
    let enter = |core: &mut eml_sched::core::WorkerCore<Hook>, ctx: &mut eml_heap::Ctx<_>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                *task.lock().unwrap() = Some(spawn(core, ctx, scope));
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                submit(core, ctx, entry.cell, Word::UNIT);
                finish(core, ctx, entry.cell);
            }
            Item::Job(job) => {
                if jobs.fetch_add(1, Ordering::SeqCst) == 0 {
                    let submitter = task.lock().unwrap().unwrap();
                    submit(core, ctx, submitter, Word::UNIT);
                    window.store(true, Ordering::SeqCst);
                } else {
                    window.store(false, Ordering::SeqCst);
                }
                core.set_end(End::Value(job.g.into_word()));
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(1, hook, &enter);
    let outcome = run(&scripts, &control(1));
    assert_eq!(outcome.stop, None);
    assert_eq!(jobs.load(Ordering::SeqCst), 2);
    assert!(
        between
            .lock()
            .unwrap()
            .contains(&Point::Kernel(Label::Loop(Step::Detached)))
    );
}

/// 出したタスクはworker 1が仕事を動かす前にそれを待つので、worker 1で置かれた仕事の終わりは、知らせを通してworker 0のタ
/// スクを起こす (docs/spec/scheduler.mdの「仕事の一覧」)。
#[test]
fn a_job_end_wakes_its_submitter_on_another_worker() {
    let submitted = Mutex::new(Submitted::default());
    let (asleep, parked, taken) = (Latch::default(), Latch::default(), Latch::default());
    let seen = Mutex::new(Vec::new());
    let hook = Hook::new(|k, point| {
        if (k, point) == (1, Point::Kernel(Label::Idle(Idle::Sleep))) {
            asleep.open();
        }
    });
    let enter = |core: &mut eml_sched::core::WorkerCore<Hook>, ctx: &mut eml_heap::Ctx<_>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                submitted.lock().unwrap().task = Some(spawn(core, ctx, scope));
                asleep.wait();
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    let job = submit(core, ctx, entry.cell, Word::UNIT);
                    submitted.lock().unwrap().job = Some(job);
                    wait_job(core, entry.cell, job, Word::imm(1));
                    parked.open();
                    // worker 1が仕事を取るまでタスクは項の中にいるので、worker 0は自分の一覧からそれを取らない。
                    taken.wait();
                }
                EntryKind::Resume { wake } => {
                    let wake = core
                        .shared()
                        .lock()
                        .resumed(entry.cell, wake, false)
                        .unwrap();
                    let job = submitted.lock().unwrap().job();
                    assert_eq!(take_end(core, ctx, entry.cell, job), Word::UNIT);
                    seen.lock().unwrap().push(("resumed", core.index(), wake));
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Job(job) => {
                taken.open();
                // 仕事の終わりを置く前にタスクが待つので、終わりを置くことがタスクの起こしを回す。
                parked.wait();
                seen.lock().unwrap().push(("job", core.index(), 0));
                core.set_end(End::Value(job.g.into_word()));
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*seen.lock().unwrap(), [("job", 1, 0), ("resumed", 0, WOKE)]);
}

/// 終わりを置かずに戻る仕事の項と、仕事でないのに終わりを置く項は、runの内部の誤りである。
#[test]
fn an_end_that_does_not_match_its_item_is_an_internal_error() {
    let missing = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                started(core, entry.cell);
                submit(core, ctx, entry.cell, Word::UNIT);
                finish(core, ctx, entry.cell);
            }
            Item::Job(_) | Item::Root(Root::Result) => {}
        }
        Ok(())
    });
    let stray = one(|core, _, item| {
        if let Item::Root(Root::Main) = item {
            core.set_end(End::Value(Word::UNIT));
        }
        Ok(())
    });
    for (scripts, message) in [
        (&missing, "a job item returns without its end"),
        (&stray, "an item that is not a job leaves an end"),
    ] {
        let outcome = run(scripts, &control(1));
        assert_eq!(
            outcome.stop,
            Some(Stopped {
                worker: 0,
                cause: Cause::Fault(RunFault::Internal(message)),
            })
        );
    }
}

/// タスクはjoinの仕事をforkし、その後でセルの仕事を出す。joinの仕事はworkerのdeckに、セルの仕事は一覧にある。欄を
/// 訪れるworkerはセルの仕事を先に取り、joinの仕事はその後に見つかって動く。セルの仕事は、古いforkの後ろに隠れない。
#[test]
fn a_cell_job_behind_a_join_job_is_found() {
    let asleep = AtomicBool::new(false);
    let (slept, listed, joined) = (Latch::default(), Latch::default(), Latch::default());
    let submitted = Mutex::new(Submitted::default());
    let ran = Mutex::new(Vec::new());
    let enter = |core: &mut WorkerCore<HoldScan>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                submitted.lock().unwrap().task = Some(spawn(core, ctx, scope));
            }
            Item::Entry(entry) => match entry.kind {
                EntryKind::Start => {
                    started(core, entry.cell);
                    slept.wait();
                    // SAFETY: このファイルの頭の約束による。
                    let (id, serial) = unsafe { fork::fork(core, ctx, Word::UNIT, 0) }.unwrap();
                    let job = submit(core, ctx, entry.cell, Word::UNIT);
                    submitted.lock().unwrap().job = Some(job);
                    listed.open();
                    joined.wait();
                    assert!(fork::take_own(core, serial).unwrap().is_none());
                    let right = fork::wait_join(core, serial).unwrap().into_end().word();
                    // SAFETY: このファイルの頭の約束による。
                    assert_eq!(unsafe { fork::join(ctx, right, id) }.unwrap(), Word::UNIT);
                    wait_job(core, entry.cell, job, Word::imm(1));
                }
                EntryKind::Resume { wake } => {
                    core.shared()
                        .lock()
                        .resumed(entry.cell, wake, false)
                        .unwrap();
                    let job = submitted.lock().unwrap().job();
                    assert_eq!(take_end(core, ctx, entry.cell, job), Word::UNIT);
                    finish(core, ctx, entry.cell);
                }
                EntryKind::ResumeIo { .. } => unreachable!("no task waits for an operation"),
            },
            Item::Job(job) => {
                let kind = match job.done {
                    Done::Join { .. } => "join",
                    Done::Cell(_) => "cell",
                };
                ran.lock().unwrap().push(kind);
                core.set_end(End::Value(job.g.into_word()));
                if kind == "join" {
                    joined.open();
                }
            }
            Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let hook = HoldScan {
        asleep: &asleep,
        slept: &slept,
        then: &listed,
    };
    let scripts = many(2, hook, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    assert_eq!(*ran.lock().unwrap(), ["cell", "join"]);
}
