//! 実行の駆動がモードごとに変えること。runの終わりの検査と`RunStats`の数である (docs/spec/native.mdの「実行の始めと終わり」)。
//! `Checked`を名指すのは、このcrateでこのmoduleだけである。`Fast`は、ほかに公開の包みを出す`entries.rs`の`export_row!`と、
//! 識別子の文を書く`abi.rs`が名指す (docs/spec/native.mdの「記述子の表」)。
use std::collections::BTreeMap;

pub use eml_heap::{Checked, Fast};
use eml_heap::{Ctx, HeapError, Mode};
use eml_sched::config::RunStats;
use eml_sched::error::{RunFault, RuntimeError};

use crate::census::census;
use crate::image::Census;
use crate::worker::{
    COUNT_BOXES, COUNT_REUSES, COUNT_UNBOXES, COUNT_UNWOUND_FRAMES, NATIVE_CODE, Worker,
};

/// ネイティブのコードが走れるモード。
pub trait Engine: Mode + Sized {
    /// 成功したrunの後の検査。runのすべてのworkerのヒープの上で1回行う。どのヒープも、ほかのスレッドからの解放を取り込み
    /// 終えている。
    fn end(ctxs: &mut [&mut Ctx<Self>], census: Census) -> Result<(), RuntimeError>;
    /// セッションのrunがきれいに終わった後、続けて使うヒープの検査。根が物体を生かしているので、漏れは数えない
    /// (docs/spec/native.mdの「セッション」)。ヒープは、ほかのスレッドからの解放を取り込み終えている。
    fn kept(ctx: &mut Ctx<Self>) -> Result<(), RuntimeError>;
    /// 回復した直後のヒープの検査。検査モードは新しいヒープの不変条件を確かめ、速いモードは何もしない
    /// (docs/spec/native.mdの「セッション」)。
    fn recovered(ctx: &mut Ctx<Self>) -> Result<(), HeapError>;
    /// runの数。速いモードは何も数えない。
    fn stats(ctx: &Ctx<Self>, worker: &Worker) -> RunStats;
}

impl Engine for Fast {
    fn end(ctxs: &mut [&mut Ctx<Fast>], option: Census) -> Result<(), RuntimeError> {
        if option == Census::Check {
            let mut left = BTreeMap::<String, u64>::new();
            for ctx in ctxs.iter_mut() {
                for (kind, n) in census(ctx) {
                    *left.entry(kind).or_default() += n;
                }
            }
            if !left.is_empty() {
                return Err(RuntimeError::Leak(left.into_iter().collect()));
            }
        }
        Ok(())
    }

    fn kept(_ctx: &mut Ctx<Fast>) -> Result<(), RuntimeError> {
        Ok(())
    }

    fn recovered(_ctx: &mut Ctx<Fast>) -> Result<(), HeapError> {
        Ok(())
    }

    fn stats(_ctx: &Ctx<Fast>, _worker: &Worker) -> RunStats {
        RunStats::default()
    }
}

impl Engine for Checked {
    // インラインにして、検査モードを使うcrateにだけこのコードが現れるようにする
    #[inline]
    fn end(ctxs: &mut [&mut Ctx<Checked>], _census: Census) -> Result<(), RuntimeError> {
        for ctx in ctxs.iter_mut() {
            ctx.check_invariants().map_err(fault)?;
        }
        let heaps: Vec<_> = ctxs.iter().map(|ctx| ctx.heap()).collect();
        if let Some(first) = heaps.first() {
            first.owners().check(&heaps).map_err(fault)?;
        }
        let mut leaks = BTreeMap::<String, u64>::new();
        for ctx in ctxs.iter_mut() {
            for (name, n) in ctx.leaks() {
                *leaks.entry(name.to_string()).or_default() += n;
            }
        }
        if leaks.is_empty() {
            Ok(())
        } else {
            Err(RuntimeError::Leak(leaks.into_iter().collect()))
        }
    }

    #[inline]
    fn kept(ctx: &mut Ctx<Checked>) -> Result<(), RuntimeError> {
        ctx.check_invariants().map_err(fault)?;
        let heap = ctx.heap();
        heap.owners().check(&[heap]).map_err(fault)
    }

    #[inline]
    fn recovered(ctx: &mut Ctx<Checked>) -> Result<(), HeapError> {
        ctx.check_invariants()
    }

    #[inline]
    fn stats(ctx: &Ctx<Checked>, worker: &Worker) -> RunStats {
        let c = ctx.stats();
        let h = ctx.heap().stats();
        RunStats {
            evidence_steps: c.evidence_steps,
            yields: c.yields,
            yield_frames: c.yield_frames,
            unwound_frames: worker.counts[COUNT_UNWOUND_FRAMES as usize],
            string_bytes_copied: c.string_bytes_copied,
            rc_increments: h.rc_increments,
            rc_decrements: h.rc_decrements,
            boxes: worker.counts[COUNT_BOXES as usize],
            unboxes: worker.counts[COUNT_UNBOXES as usize],
            allocations: h.allocations,
            reuses: worker.counts[COUNT_REUSES as usize],
            peak_objects: h.peak_live,
            shared_objects: h.shared,
            promotions: worker.promotions,
            ..RunStats::default()
        }
    }
}

/// 検査モードのヒープの誤りを、場所の分からない誤りにする。
fn fault(error: eml_heap::HeapError) -> RuntimeError {
    RuntimeError::Fault {
        fault: RunFault::from(error),
        function: NATIVE_CODE.to_string(),
        at: None,
        trace: None,
    }
}
