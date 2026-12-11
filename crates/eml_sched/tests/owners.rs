//! runの所有者の表。子の論理的なIDと、それが数えるもの (docs/spec/object-model.mdの「論理的なworker ID」、
//! docs/spec/scheduler.mdの「`par`のforkとjoin」)。

// SAFETY: このファイルの`unsafe`の呼び出しは、`fork::fork`と`fork::join`、項が自分の`Ctx`で行うヒープの操作で、`par.rs`
// の頭が述べる約束の下にある。`support`の`submit`に渡す閉包は即値である。

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use eml_heap::layout::data_first;
use eml_heap::{Checked, Ctx, HeapError, Word};
use eml_sched::config::Seat;
use eml_sched::core::WorkerCore;
use eml_sched::exec::Place;
use eml_sched::fork;
use eml_sched::job::{End, Item, Root};
use eml_sched::policy::InOrder;

use crate::support::{
    Latch, control, finish, many, open_root, run, separate, spawn, started, submit,
};

/// 取られた子の値で、そのオブジェクトを子のIDが持つ。`lin`のオブジェクトを持つ組である。
fn owned_value(ctx: &mut Ctx<Checked>) -> Word {
    // SAFETY: このファイルの頭の約束による。
    let heap = unsafe { ctx.heap_mut() };
    let pair = heap.alloc_data(0, 1, 0, false);
    let lin = heap.alloc_data(0, 0, 1, true);
    // SAFETY: このファイルの頭の約束による。組は今作った局所の物体で、語の参照は組に移る。
    unsafe { heap.set_field(pair, data_first(1, false), lin) }.unwrap();
    pair
}

/// 検査モード、workerは2つ。取られた子が返す値は印を付けずに移るので、組と`lin`のオブジェクトの両方をjoinまで子のIDの
/// 下で数える。joinはそれを親のIDに移し、何も数えていない子のIDを退かせる
/// (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
#[test]
fn a_retired_id_leaves_no_count() {
    let taken = Latch::default();
    let counts = Mutex::new(None);
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let parent = ctx.heap().worker();
                // SAFETY: このファイルの頭の約束による。閉包は即値である。
                let (id, serial) = unsafe { fork::fork(core, ctx, Word::UNIT, 0) }.unwrap();
                taken.wait();
                assert!(fork::take_own(core, serial).unwrap().is_none());
                let right = fork::wait_join(core, serial).unwrap().into_end().word();
                let before = (ctx.heap().owned_by(id), ctx.heap().owned_by(parent));
                // SAFETY: このファイルの頭の約束による。
                let value = unsafe { fork::join(ctx, right, id) }.unwrap();
                let after = (ctx.heap().owned_by(id), ctx.heap().owned_by(parent));
                // SAFETY: このファイルの頭の約束による。値は親のIDの下に戻り、この項がその1つの参照を持つ。
                unsafe { ctx.heap_mut().decref(value) }.unwrap();
                *counts.lock().unwrap() = Some((before, after));
            }
            Item::Job(job) => {
                let end = owned_value(ctx);
                core.set_end(End::Value(end));
                assert_eq!(job.g.into_word(), Word::UNIT);
                taken.open();
            }
            Item::Entry(_) | Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let scripts = many(2, InOrder, &enter);
    let outcome = run(&scripts, &control(2));
    assert_eq!(outcome.stop, None);
    let ((child, parent), (child_after, parent_after)) = counts.lock().unwrap().unwrap();
    assert!(child > 0, "the lin object stays the child's until the join");
    assert_eq!(child_after, 0);
    assert_eq!((child, parent_after - parent), (2, 2));
}

/// 子の終わりがjoinに届いたときの数。子のIDが数えるもの、joinで親のIDに移ったもの、退いた子のIDに残ったもの、runの
/// どのヒープでも`share`が共有にした物体の数の和である。
type EndCounts = (u64, u64, u64, u64);

/// 検査モード。`owned_value`を終わりにする右の子を1回forkしてjoinする。`taken`ならworkerは2つで、ほかのworkerが子を
/// 取る。そうでなければworkerは1つで、親が子をその場で`c`の下で動かす。
fn end_counts(taken: bool) -> EndCounts {
    let inside = Latch::default();
    let counts = Mutex::new(None);
    let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
        match item {
            Item::Root(Root::Main) => {
                let parent = ctx.heap().worker();
                // SAFETY: このファイルの頭の約束による。閉包は即値である。
                let (id, serial) = unsafe { fork::fork(core, ctx, Word::UNIT, 0) }.unwrap();
                if taken {
                    inside.wait();
                }
                let right = match fork::take_own(core, serial).unwrap() {
                    Some(job) => {
                        assert!(!taken, "the other worker takes the child");
                        assert_eq!(job.g.into_word(), Word::UNIT);
                        // SAFETY: このファイルの頭の約束による。
                        let _unit = unsafe { ctx.switch_task(Word::UNIT, id) };
                        let right = owned_value(ctx);
                        // SAFETY: このファイルの頭の約束による。
                        let _unit = unsafe { ctx.switch_task(Word::UNIT, parent) };
                        right
                    }
                    None => fork::wait_join(core, serial).unwrap().into_end().word(),
                };
                let before = (ctx.heap().owned_by(id), ctx.heap().owned_by(parent));
                // SAFETY: このファイルの頭の約束による。
                let value = unsafe { fork::join(ctx, right, id) }.unwrap();
                let after = (ctx.heap().owned_by(id), ctx.heap().owned_by(parent));
                // SAFETY: このファイルの頭の約束による。値は親のIDの下に戻り、この項がその1つの参照を持つ。
                unsafe { ctx.heap_mut().decref(value) }.unwrap();
                *counts.lock().unwrap() = Some((before.0, after.1 - before.1, after.0));
            }
            Item::Job(job) => {
                let end = owned_value(ctx);
                core.set_end(End::Value(end));
                assert_eq!(job.g.into_word(), Word::UNIT);
                inside.open();
            }
            Item::Entry(_) | Item::Root(Root::Result) => {}
        }
        Ok(())
    };
    let workers = if taken { 2 } else { 1 };
    let outcome = run(&many(workers, InOrder, &enter), &control(workers));
    assert_eq!(outcome.stop, None);
    let shared = outcome
        .retired
        .iter()
        .map(|retiree| {
            let ctx = retiree
                .retired
                .as_ref()
                .expect("every worker retires its ctx");
            ctx.heap().stats().shared
        })
        .sum();
    let (child, moved, left) = counts.lock().unwrap().unwrap();
    (child, moved, left, shared)
}

/// 検査モード。ほかのworkerが取った子の終わりは印を付けずに親へ移るので、joinに届いたときの数は、親がその場で動かした
/// 子の終わりと同じである。子のIDは組と`lin`のオブジェクトの両方をjoinまで数え、joinがそれを親のIDに移し、どのヒープも
/// 物体を共有にしない (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
#[test]
fn a_taken_end_reaches_the_join_as_an_end_run_in_place() {
    let in_place = end_counts(false);
    assert_eq!(in_place, (2, 2, 0, 0));
    assert_eq!(end_counts(true), in_place);
}

/// 検査モード、workerは2つ、2つの席。runのどのヒープもrunの1つの所有者の表で数え、呼ぶスレッドの片付けは、ほかの
/// workerのヒープの物体を別のスレッドからの解放として空ける。worker 0のタスクは`compute`の仕事を出し、その終わりを取らず
/// に終わる。worker 1は仕事を取り、worker 1のヒープに割り当てた終わりを仕事のセルに残し、runは成功する。テストがすべての
/// `Retired`のヒープで、呼ぶスレッドのヒープを最後にして、別のスレッドからの解放を取り込むまでは、`Owners::check`はヒープ
/// を断る。その後は通り、仕事のIDは何も数えない。
#[test]
fn every_heap_of_a_run_counts_in_one_table() {
    for seat in [Seat::Merged, Seat::Separate] {
        let inside = Latch::default();
        let job = AtomicU32::new(0);
        let enter = |core: &mut WorkerCore<InOrder>, ctx: &mut Ctx<Checked>, item| {
            match item {
                Item::Root(Root::Main) => {
                    let scope = open_root(core);
                    spawn(core, ctx, scope);
                }
                Item::Entry(entry) => {
                    assert_eq!(core.index(), 0);
                    started(core, entry.cell);
                    submit(core, ctx, entry.cell, Word::UNIT);
                    inside.wait();
                    finish(core, ctx, entry.cell);
                }
                Item::Job(taken) => {
                    assert_eq!(core.index(), 1);
                    job.store(taken.id, Ordering::Relaxed);
                    // SAFETY: このファイルの頭の約束による。オブジェクトはこの項が仕事のIDの下で作ったもので、その1つの
                    // 参照は仕事のセルに渡る。
                    let end = unsafe { ctx.heap_mut() }.alloc_data(0, 0, 1, false);
                    core.set_end(End::Value(end));
                    inside.open();
                }
                Item::Root(Root::Result) => {}
            }
            Ok(())
        };
        let control = control(2);
        let outcome = match seat {
            Seat::Merged => run(&many(2, InOrder, &enter), &control),
            Seat::Separate => separate(&many(3, InOrder, &enter), &control, None),
        };
        assert_eq!(outcome.stop, None, "{seat:?}");
        let calling = match seat {
            Seat::Merged => Place::Worker(0),
            Seat::Separate => Place::Main,
        };
        let (mut last, mut others): (Vec<_>, Vec<_>) = outcome
            .retired
            .into_iter()
            .map(|retiree| {
                (
                    retiree.place,
                    retiree.retired.expect("every worker retires its ctx"),
                )
            })
            .partition(|(place, _)| *place == calling);
        let table = last[0].1.heap().owners();
        {
            let heaps: Vec<_> = others
                .iter()
                .chain(&last)
                .map(|(_, ctx)| ctx.heap())
                .collect();
            assert_eq!(
                table.check(&heaps),
                Err(HeapError::NotQuiescent),
                "{seat:?}"
            );
        }
        for (_, ctx) in others.iter_mut().chain(&mut last) {
            ctx.reclaim();
        }
        let heaps: Vec<_> = others
            .iter()
            .chain(&last)
            .map(|(_, ctx)| ctx.heap())
            .collect();
        assert_eq!(table.check(&heaps), Ok(()), "{seat:?}");
        let job = job.load(Ordering::Relaxed);
        assert_ne!(job, 0);
        assert_eq!(
            heaps[0].owned_by(job),
            0,
            "{seat:?}: the sweep retires the job's ID"
        );
    }
}
