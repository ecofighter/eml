//! runの所有者の表。子の論理的なIDと、それが数えるもの (docs/spec/object-model.mdの「論理的なworker ID」、
//! docs/spec/runtime.mdの「`par`のforkとjoin」)。

// SAFETY: このファイルの`unsafe`の呼び出しは、`fork::fork`と`fork::join`、項が自分の`Ctx`で行うヒープの操作で、`par.rs`
// の頭が述べる約束の下にある。

use std::sync::Mutex;

use eml_rt::layout::data_first;
use eml_rt::{Checked, Ctx, Word};
use eml_sched::core::WorkerCore;
use eml_sched::fork;
use eml_sched::job::{Item, Root};
use eml_sched::policy::InOrder;

use crate::support::{Latch, control, many, run};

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
