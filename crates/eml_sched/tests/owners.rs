//! runの所有者の表。子の論理的なIDと、それが数えるもの (docs/spec/object-model.mdの「論理的なworker ID」、
//! docs/spec/runtime.mdの「`par`のforkとjoin」)。

// SAFETY: このファイルの`unsafe`の呼び出しは、`fork::fork`と`fork::join`、項が自分の`Ctx`で行うヒープの操作で、`par.rs`
// の頭が述べる約束の下にある。`support`の`submit`に渡す閉包は即値である。

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use eml_rt::layout::data_first;
use eml_rt::{Checked, Ctx, HeapError, Word};
use eml_sched::config::Seat;
use eml_sched::core::WorkerCore;
use eml_sched::exec::Place;
use eml_sched::fork;
use eml_sched::job::{Item, Root};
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

/// 検査モード、workerは2つ。取られた子が返す値は、joinまで子のIDの下で数えるオブジェクトを持つ。joinはそれを親のIDに移
/// し、何も数えていない子のIDを退かせる。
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
                let right = fork::wait_join(core, serial).unwrap().into_word();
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
                core.set_end(end);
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
    assert_eq!((child, parent_after - parent), (1, 2));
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
                    core.set_end(end);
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
