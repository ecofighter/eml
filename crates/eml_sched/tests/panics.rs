//! runの中のpanicは値として戻り、`Retired`もすべて戻る (docs/spec/scheduler.mdの「runの手順」)。

// SAFETY: このファイルの`unsafe`の呼び出しは、`Watching::on_worker`が`Scripts::on_worker`に任せる呼び出しと、項の
// `cells`の呼び出しと`WorkerCore::here`、項が自分の`Ctx`に行うヒープの操作である。`Watching`は`sequence::run`が渡した
// `Env`をそのスレッドで渡し、受け取ったcallbackは1回だけ包む。項は`Here`を`cells`の関数にだけ渡し、置く語は即値だけ
// である。`a_peer_keeps_reading_a_shared_object_of_the_panicked_worker`のタスクは、自分のヒープに確保した物体を
// worker 0のIDへ`share`してから渡し、worker 0はそれを読んでちょうど1回放す。これらのテストの閉包はヒープの操作の
// 前か後にpanicするので、戻ってくる`Ctx`は落としてよい (docs/spec/scheduler.mdの「runの手順」)。

use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};

use eml_heap::{Checked, Ctx, Word};
use eml_io::Clock;
use eml_sched::config::RunConfig;
use eml_sched::core::WorkerCore;
use eml_sched::error::RunFault;
use eml_sched::exec::{Env, Exec, Halt, Place, Workers};
use eml_sched::fork;
use eml_sched::job::{End, Item, Root};
use eml_sched::policy::{InOrder, Point, Policy, ShellPoint};
use eml_sched::run::{Cause, Stopped};

use crate::support::{
    After, Behaviour, Fake, Hook, Latch, control, finish, job, many, one, open_root, run,
    run_config, spawn, spawn_on, started, submit_job,
};

fn panicked() -> Option<Stopped> {
    panicked_on(0)
}

fn panicked_on(worker: u32) -> Option<Stopped> {
    Some(Stopped {
        worker,
        cause: Cause::Fault(RunFault::Internal("a worker thread panicked")),
    })
}

/// `W`に任せ、runのcallbackが返したものを記録するfactory。
struct Watching<W> {
    inner: W,
    seen: Mutex<Vec<Result<(), Halt>>>,
}

impl<W: Workers> Workers for Watching<W> {
    type Exec = W::Exec;
    type Retired = W::Retired;

    fn policy(&self, place: Place) -> <W::Exec as Exec>::P {
        self.inner.policy(place)
    }

    unsafe fn on_worker(
        &self,
        env: Env<'_, <W::Exec as Exec>::P>,
        run: impl FnOnce(*mut W::Exec) -> Result<(), Halt>,
    ) -> W::Retired {
        // SAFETY: このファイルの頭の約束による。
        unsafe {
            self.inner.on_worker(env, |this| {
                let result = run(this);
                self.seen.lock().unwrap().push(result);
                result
            })
        }
    }
}

#[test]
fn a_panic_in_an_item_is_reported_as_a_value() {
    let scripts = Watching {
        inner: one(|_, _, _| panic!("an item panics")),
        seen: Mutex::new(Vec::new()),
    };
    let control = control(1);
    let outcome = run(&scripts, &control);
    assert_eq!(outcome.stop, panicked());
    assert_eq!(*scripts.seen.lock().unwrap(), [Err(Halt::Panicked)]);
    assert_eq!(outcome.retired.len(), 1);
    assert_eq!(outcome.retired[0].place, Place::Worker(0));
    assert_eq!(control.worker_bits(0) & eml_heap::Control::END, 0);
}

#[test]
fn a_panicked_halt_from_enter_is_passed_to_the_factory() {
    let scripts = Watching {
        inner: one(|_, _, _| Err(Halt::Panicked)),
        seen: Mutex::new(Vec::new()),
    };
    let outcome = run(&scripts, &control(1));
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 0,
            cause: Cause::Halt,
        })
    );
    assert_eq!(*scripts.seen.lock().unwrap(), [Err(Halt::Panicked)]);
    assert_eq!(outcome.retired.len(), 1);
}

/// タスクの項が`Halt::Panicked`を返すと、ループは`Ctx`に触れない。戻ってきた`Ctx`はタスクのIDの下にある。
#[test]
fn a_panicked_halt_inside_a_task_leaves_the_ctx_under_the_tasks_id() {
    let task = Mutex::new(None::<u32>);
    let scripts = one(|core, ctx, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(entry) => {
                *task.lock().unwrap() = Some(entry.worker);
                return Err(Halt::Panicked);
            }
            Item::Root(Root::Result) => unreachable!("the task never finishes"),
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    });
    let outcome = run(&scripts, &control(1));
    assert_eq!(
        outcome.stop,
        Some(Stopped {
            worker: 0,
            cause: Cause::Halt,
        })
    );
    let ctx = outcome.retired.into_iter().next().unwrap().retired.unwrap();
    assert_eq!(Some(ctx.heap().worker()), *task.lock().unwrap());
}

/// worker 1のタスクの項がpanicすると、worker 1がその止まりを記録してループを出て、runが終わる。
#[test]
fn a_panic_on_a_peer_ends_the_run() {
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
            }
            Item::Entry(_) => panic!("a task on worker 1 panics"),
            Item::Root(Root::Result) => unreachable!("the task never finishes"),
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, Hook::record(), &enter);
    let control = control(2);
    let outcome = run(&scripts, &control);
    assert_eq!(outcome.stop, panicked_on(1));
    assert_eq!(outcome.retired.len(), 2);
    for k in 0..2 {
        assert_eq!(control.worker_bits(k) & eml_heap::Control::END, 0);
    }
}

/// worker 1のタスクが自分のヒープに作って共有にした物体を、worker 0が持つ。worker 1の次の項がpanicした後、runが終わる
/// 前に、worker 0はその物体を読んで放す。panicしたworkerのヒープは、その間も生きている。
#[test]
fn a_peer_keeps_reading_a_shared_object_of_the_panicked_worker() {
    let (send, received) = channel::<Word>();
    let (send, received) = (Mutex::new(send), Mutex::new(received));
    let (left, placed) = (Latch::default(), Latch::default());
    let hook = Hook::new(|k, point| {
        if (k, point) == (1, Point::Shell(ShellPoint::Leave)) {
            left.open();
        }
    });
    let read = Mutex::new(None);
    let tasks = AtomicU32::new(0);
    let enter = |core: &mut WorkerCore<Hook>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn_on(core, ctx, scope, 1);
                let object = received.lock().unwrap().recv().unwrap();
                spawn_on(core, ctx, scope, 1);
                placed.open();
                left.wait();
                // SAFETY: このファイルの頭の約束による。物体は共有で、worker 0がその参照を1つ持つ。
                unsafe {
                    *read.lock().unwrap() = Some(ctx.heap().field(object, 0).unwrap());
                    ctx.heap_mut().decref(object).unwrap();
                }
            }
            Item::Entry(entry) => {
                if tasks.fetch_add(1, Ordering::Relaxed) == 1 {
                    panic!("the second task on worker 1 panics");
                }
                started(core, entry.cell);
                // SAFETY: このファイルの頭の約束による。物体はこの項が作り、その唯一の参照を共有にしてworker 0に渡す。
                let object = unsafe {
                    let heap = ctx.heap_mut();
                    let object = heap.alloc_data(0, 1, 0, false);
                    heap.set_field(object, 0, Word::imm(7)).unwrap();
                    heap.share(object, 0).unwrap();
                    object
                };
                send.lock().unwrap().send(object).unwrap();
                // 根のスコープは、2つ目のタスクを置くまで閉じない
                placed.wait();
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) => unreachable!("the second task never finishes"),
            Item::Job(_) => unreachable!("no job is listed"),
        }
        Ok(())
    };
    let scripts = many(2, hook, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, panicked_on(1));
    assert_eq!(*read.lock().unwrap(), Some(Word::imm(7)));
    assert_eq!(outcome.retired.len(), 2);
}

/// 方針のフックはエンジンのコードで、そのpanicは項のpanicと同じくrunを終わらせ、ENDを残さない。workerが2つの3つのrun
/// である。worker 1のどの地点でもpanicするフック、worker 0のどの地点でもpanicするので`main`が動かないフック、成功した
/// `main`の後でworker 0の`Leave`の地点でだけpanicするフックで、最後のrunでも、眠っているworker 1は、runを終わらせる出
/// 来事が立てたENDで起こされる。`pick`でpanicする方針と`budget`でpanicする方針も、同じくrunを終わらせる。
#[test]
fn a_panicking_policy_hook_ends_the_run() {
    for (worker, only_leave) in [(1, false), (0, false), (0, true)] {
        let mains = AtomicU32::new(0);
        let hook = Hook::new(move |k, point| {
            if k == worker && (!only_leave || point == Point::Shell(ShellPoint::Leave)) {
                panic!("a policy hook panics");
            }
        });
        let enter = |_: &mut WorkerCore<Hook>, _: &mut Ctx<Checked>, item| {
            if item == Item::Root(Root::Main) {
                mains.fetch_add(1, Ordering::Relaxed);
            }
            Ok(())
        };
        let scripts = many(2, hook, &enter);
        let control = control(2);
        let outcome = run(&scripts, &control);
        let case = (worker, only_leave);
        assert_eq!(outcome.stop, panicked_on(worker), "{case:?}");
        assert_eq!(outcome.retired.len(), 2, "{case:?}");
        let ran = if (worker, only_leave) == (0, false) {
            0
        } else {
            1
        };
        if worker == 0 {
            assert_eq!(mains.load(Ordering::Relaxed), ran, "{case:?}");
        }
        for k in 0..3 {
            assert_eq!(
                control.worker_bits(k) & eml_heap::Control::END,
                0,
                "{case:?}"
            );
        }
    }
    a_panicking_policy_ends_the_run(PanickingPick, "pick");
    a_panicking_policy_ends_the_run(PanickingBudget, "budget");
}

/// `pick`でpanicする方針。
#[derive(Clone)]
struct PanickingPick;

impl Policy for PanickingPick {
    fn pick(&mut self, _len: usize) -> usize {
        panic!("a policy's pick panics");
    }
}

/// `budget`でpanicする方針。
#[derive(Clone)]
struct PanickingBudget;

impl Policy for PanickingBudget {
    fn budget(&mut self) -> Option<NonZeroU32> {
        panic!("a policy's budget panics");
    }
}

/// workerが2つのrunを`policy`の下で動かす。`main`がタスクを置くと、`policy`の`pick`か`budget`がworker 0でpanicする。
/// runがworker 0のpanicで終わり、すべての`Retired`を返し、ENDを残さないことを確かめる。タスクは動かない。
fn a_panicking_policy_ends_the_run<P: Policy + Clone + Sync>(policy: P, case: &str) {
    let ran = AtomicBool::new(false);
    let enter = |core: &mut WorkerCore<P>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let scope = open_root(core);
                spawn(core, ctx, scope);
            }
            Item::Entry(_) => ran.store(true, Ordering::Relaxed),
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    };
    let scripts = many(2, policy, &enter);
    let control = control(2);
    let outcome = run(&scripts, &control);
    assert_eq!(outcome.stop, panicked_on(0), "{case}");
    assert_eq!(outcome.retired.len(), 2, "{case}");
    assert!(!ran.load(Ordering::Relaxed), "{case}");
    for k in 0..3 {
        assert_eq!(control.worker_bits(k) & eml_heap::Control::END, 0, "{case}");
    }
}

/// 静止でpanicしたdriverも、次の段階でそのworkerのスレッドで落ちる。runはpanicを報告し、`Retired`は`driver_kept`を
/// 立てて戻る (docs/spec/scheduler.mdの「panic」)。
#[test]
fn a_driver_that_panics_at_quiesce_still_returns_its_retired() {
    let (driver, seen) = Fake::make(Behaviour {
        quiesce_panics: true,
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
                submit_job(core, ctx, entry.cell, job(1, &ran));
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    });
    let dropped_before = AtomicBool::new(false);
    let after = |_: Place| {
        dropped_before.store(seen.dropped.load(Ordering::SeqCst), Ordering::SeqCst);
    };
    let wrapped = After {
        inner: scripts,
        after: &after,
    };
    let config = RunConfig::new(Clock::virtual_time()).with_control(control(1));
    let outcome = run_config(&wrapped, &config, Some(driver));
    assert_eq!(outcome.stop, panicked());
    assert_eq!(outcome.retired.len(), 1);
    assert!(outcome.retired[0].driver_kept);
    assert!(dropped_before.load(Ordering::SeqCst));
}

/// 静止でpanicし、落とすときにもpanicするdriverでも、runは戻る。静止と落とすことはそれぞれ自分のcatchの下で動くので、
/// 落とすことのpanicも捕まえ、driverが核に残ってfactoryのフレームで落ちることはない (docs/spec/scheduler.mdの「runの
/// 終わり」)。
#[test]
fn a_driver_that_panics_at_quiesce_and_in_its_drop_does_not_unwind_the_factory() {
    let (driver, seen) = Fake::make(Behaviour {
        quiesce_panics: true,
        drop_panics: true,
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
                submit_job(core, ctx, entry.cell, job(1, &ran));
                finish(core, ctx, entry.cell);
            }
            Item::Root(Root::Result) | Item::Job(_) => {}
        }
        Ok(())
    });
    let config = RunConfig::new(Clock::virtual_time()).with_control(control(1));
    let outcome = run_config(&scripts, &config, Some(driver));
    assert_eq!(outcome.stop, panicked());
    assert_eq!(outcome.retired.len(), 1);
    assert!(outcome.retired[0].driver_kept);
    assert!(seen.dropped.load(Ordering::SeqCst));
}

/// forkをjoinせずにpanicしたworkerは、kitを手に持ったままである。ループはpanicを自分の止まりに記録し、`leave`は欄を
/// 終えてworkerを抜ける。その後の最後の取り出しはカーネルが断るが、その内部の誤りは先の止まりを置き換えないので、
/// runはpanicで終わる。ほかのworkerが子を取っていても取っていなくても、同じである。
#[test]
fn a_worker_that_panics_with_forks_pending_ends_the_run() {
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                // SAFETY: 閉包は即値で、子は項が戻る前にpanicで途切れる。
                unsafe { fork::fork(core, ctx, Word::UNIT, 0) }.unwrap();
                // SAFETY: 同じ。
                unsafe { fork::fork(core, ctx, Word::UNIT, 1) }.unwrap();
                panic!("an item panics with forks pending");
            }
            Item::Job(job) => core.set_end(End::Value(job.g.into_word())),
            Item::Entry(_) | Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = Watching {
        inner: many(2, InOrder, &enter),
        seen: Mutex::new(Vec::new()),
    };
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, panicked());
    assert!(scripts.seen.lock().unwrap().contains(&Err(Halt::Panicked)));
    assert_eq!(outcome.retired.len(), 2);
}
