//! `std.Arena`の行のエントリ (docs/spec/stdlib.mdの「`std.Arena`」)。領域とchunkの形はここで決め、`get`、`set`、
//! `swap`のエントリは番地を確かめてからslotに触る (docs/spec/object-model.mdの「領域とchunk」)。
#![allow(unsafe_code)]

use eml_heap::layout::{
    EXTENDED_FIRST, data_first, data_raw_first, scan_extended, slot_byte_offset,
};
use eml_heap::{Heap, HeapError, Kind, Meta, Mode, Word};
use eml_sched::error::RunFault;

/// chunkのtag。chunkを作るのは`ref`だけで、拡張のscanと組で見分ける。見分けるのは診断のためで、安全の
/// 役目はない (docs/spec/object-model.mdの「領域とchunk」)。
pub(crate) const CHUNK_TAG: u16 = u16::MAX;

/// 最初のchunkのslotの数。次のchunkは`2 * cap + 1`で、`MAX_CAP`で止まる。
const FIRST_CAP: usize = 15;
const MAX_CAP: usize = 4095;

/// 領域のいちばん新しいchunkの欄 (走査する語) と、そのchunkで使ったslotの数の欄 (生の語)。
const NEWEST: usize = data_first(1, false);
const USED: usize = data_raw_first(1, false);

const NOT_ALIGNED: &str = "a cell address is not aligned to a slot";
const NOT_LIVE: &str = "a cell address is not on a live block of this worker";
const NOT_A_SLOT: &str = "a cell address is not a slot of a region chunk";
const NOT_A_REGION: &str = "a region address is not on a live region of this worker";

/// `meta`がchunkのものか。
fn is_chunk(meta: Meta) -> bool {
    meta.kind() == Kind::Data
        && scan_extended(meta.scan())
        && meta.tag() == CHUNK_TAG
        && !meta.lin()
}

/// 番地`a`のslotの、chunkの語と物理の添字。確かめる順はdocs/spec/object-model.mdの「領域とchunk」に従う。どれかが
/// 外れたら、ブロックの記憶に触る前に内部の誤りを返す。ヒープは変えない。
///
/// # Safety
/// `heap`は今のworkerの`Ctx`のヒープで、runの間に呼ぶ。
unsafe fn slot<M: Mode>(heap: &Heap<M>, a: i64) -> Result<(Word, usize), RunFault> {
    let a = a as u64 as usize;
    if !a.is_multiple_of(8) {
        return Err(RunFault::Internal(NOT_ALIGNED));
    }
    // SAFETY: `a`のページがこのヒープの`Control`に登録されていれば、ページの形が`a`に割り当てるブロックは、この
    // `Control`のヒープが切り出したもので、その切り出しはこの呼び出しよりhappens-beforeの辺で先に順序づく。型検査が
    // 守る前提 (docs/spec/lir.mdの「実行の前提」) により、`a`は生きている領域のchunkのslotの番地で、そのchunkは
    // `ref`が切り出し、番地は切り出した語の受け渡しと同じ辺で届くからである。呼び出しの間、この`Control`の
    // ヒープはどれも落ちず、凍結もされない。runのヒープはrunのスレッドをすべて待ってから落とし
    // (docs/spec/scheduler.mdの「runの手順」)、凍結は最初のエントリの前か読み込みのときにだけ起きる
    // (docs/spec/native.mdの「値と定数」、docs/spec/native.mdの「セッション」)
    let (w, p) = unsafe { heap.block_at(a) }.map_err(|e| {
        RunFault::Internal(match e {
            HeapError::NotASlot => NOT_A_SLOT,
            _ => NOT_LIVE,
        })
    })?;
    // SAFETY: `block_at`の語は`word_in`を満たす。生きていること、種類、持ち主、添字は検査モードの操作が確かめる
    unsafe {
        let meta = heap.meta(w).map_err(|_| RunFault::Internal(NOT_LIVE))?;
        if !is_chunk(meta) {
            return Err(RunFault::Internal(NOT_A_SLOT));
        }
        if heap.is_unique(w) != Ok(true) {
            return Err(RunFault::Internal(NOT_LIVE));
        }
        let n = heap
            .scanned_len(w)
            .map_err(|_| RunFault::Internal(NOT_LIVE))?;
        // `EXTENDED_FIRST`はつなぎの語で、slotはその後の`n - 1`語である
        if !(EXTENDED_FIRST < p && p < EXTENDED_FIRST + n) {
            return Err(RunFault::Internal(NOT_A_SLOT));
        }
    }
    Ok((w, p))
}

/// 名札`r`の領域。名札は領域の物体の語そのものである。検査モードでは、`r`がこのworkerの生きている、走査する語が1つの
/// `lin`の物体であることを確かめる。
/// 速いモードは確かめない。`r`が生きている領域であることは、型検査が守る前提である (docs/spec/lir.mdの「実行の前提」)。
///
/// # Safety
/// `slot`と同じ。速いモードでは、`r`は`arenaOpen`が返した、まだ手放していない領域の語である。
unsafe fn arena<M: Mode>(heap: &Heap<M>, r: Word) -> Result<Word, RunFault> {
    if !M::CHECKED {
        return Ok(r);
    }
    let refused = RunFault::Internal(NOT_A_REGION);
    let a = r.bits();
    if !a.is_multiple_of(8) {
        return Err(refused);
    }
    // SAFETY: `slot`と同じ
    let (w, p) = unsafe { heap.block_at(a.wrapping_add(slot_byte_offset(NEWEST))) }
        .map_err(|_| RunFault::Internal(NOT_A_REGION))?;
    // SAFETY: `block_at`の語は`word_in`を満たす。生きていることと持ち主は検査モードの操作が確かめる
    unsafe {
        let meta = heap.meta(w).map_err(|_| RunFault::Internal(NOT_A_REGION))?;
        let region = p == NEWEST && meta.kind() == Kind::Data && meta.lin();
        let region = region && heap.scanned_len(w) == Ok(1);
        if !region || heap.is_unique(w) != Ok(true) {
            return Err(refused);
        }
    }
    Ok(w)
}

rows! {
    pub(crate) export const REGION_ENTRIES;
    type Error = RunFault;

    /// 空の領域。chunkの欄は`()`で、使ったslotの数は0である。
    [plain] fn HeapArenaNew(ctx, _u: unit) -> obj {
        let heap = ctx.heap_mut();
        let rg = heap.alloc_data(0, 1, 1, true);
        heap.set_raw(rg, USED, 0)?;
        Ok(rg)
    }

    /// 領域`rg`に`x`を持つslotを作り、その番地を返す。今のchunkが満ちていれば、新しいchunkを作って古いchunkをつなぐ。
    /// 領域の欄を先に`()`に空けるので、古いchunkの参照は領域から新しいchunkのつなぎへ移り、数は変わらない
    /// (docs/spec/object-model.mdの「領域とchunk」)。
    [plain] fn HeapNew(ctx, r: region, x: tobj) -> int {
        let rg = arena(ctx.heap(), r)?;
        let heap = ctx.heap_mut();
        let c = heap.field(rg, NEWEST)?;
        let used = heap.raw(rg, USED)? as usize;
        let cap = if c.is_ptr() { heap.scanned_len(c)? - 1 } else { 0 };
        let (chunk, used) = if c.is_ptr() && used < cap {
            (c, used)
        } else {
            let next = if c.is_ptr() { (2 * cap + 1).min(MAX_CAP) } else { FIRST_CAP };
            let n = heap.alloc_data_ext(CHUNK_TAG, next + 1, 0, false, true);
            if c.is_ptr() {
                heap.set_field(rg, NEWEST, Word::UNIT)?;
                heap.set_field(n, EXTENDED_FIRST, c)?;
            }
            heap.set_field(rg, NEWEST, n)?;
            (n, 0)
        };
        let j = used + 1;
        heap.set_field(chunk, EXTENDED_FIRST + j, x)?;
        heap.set_raw(rg, USED, j as u64)?;
        Ok((chunk.bits() + slot_byte_offset(EXTENDED_FIRST + j)) as i64)
    }

    /// 領域を手放す。すべてのchunkと、格納した値を解放する。
    [plain] fn HeapArenaClose(ctx, rg: obj) -> unit {
        ctx.heap_mut().decref(rg)?;
        Ok(())
    }

    /// 領域をそのまま返す。
    [plain] fn HeapArenaAfter(_, rg: obj) -> obj { Ok(rg) }

    /// 領域の名札。領域の物体の語をそのまま返す。語はポインタのまま入口を通るので、`ref`は整数からポインタを
    /// 作らない (docs/spec/native.mdの「エントリのABI」)。
    [plain] fn HeapArenaOpen(ctx, rg: obj) -> region {
        let _ = ctx.heap().meta(rg)?;
        Ok(rg)
    }

    /// slotの値を複製して返す。slotは自分の参照を持ったままである。
    [plain] fn HeapGet(ctx, a: int) -> tobj {
        let (w, p) = slot(ctx.heap(), a)?;
        let heap = ctx.heap_mut();
        let v = heap.field(w, p)?;
        heap.dup(v)?;
        Ok(v)
    }

    /// slotに`x`を入れ、古い値を手放す。
    [plain] fn HeapSet(ctx, a: int, x: tobj) -> unit {
        let (w, p) = slot(ctx.heap(), a)?;
        let heap = ctx.heap_mut();
        let old = heap.field(w, p)?;
        heap.set_field(w, p, x)?;
        heap.decref(old)?;
        Ok(())
    }

    /// slotに`x`を入れ、古い値を返す。参照の数は変えない。
    [plain] fn HeapSwap(ctx, a: int, x: tobj) -> tobj {
        let (w, p) = slot(ctx.heap(), a)?;
        let heap = ctx.heap_mut();
        let old = heap.field(w, p)?;
        heap.set_field(w, p, x)?;
        Ok(old)
    }

    [plain] fn HeapRefEq(_, a: int, b: int) -> enum { Ok(eml_heap::externs::int_eq(a, b)) }
}

#[cfg(test)]
mod tests;
