//! 生成したコードが呼ぶエフェクトのエントリ (docs/spec/native.mdの「エフェクト」)。`Ctx`の基本操作1つずつの薄い包みで、
//! 記号は`eml_rt_`に`Prim::name()`を続けたものである。workerの構造体に触れるのは、印を付け終えた根の数を下げる
//! `root_set`だけで、失敗はすべて致命的である。
#![allow(unsafe_code)]

use eml_heap::{HeapError, Word};

use crate::image::{MaskRow, Slice};
use crate::worker;

/// エフェクトの番号。65535は番号ではない (`Ctx::ev_new`の前提で、`+ 1`が0の印に回り込むため)。
fn effect_number(effect: i64) -> Result<u16, HeapError> {
    u16::try_from(effect)
        .ok()
        .filter(|effect| *effect != u16::MAX)
        .ok_or(HeapError::BadEvidence)
}

fn operation_index(op: i64) -> Result<usize, HeapError> {
    usize::try_from(op).map_err(|_| HeapError::BadEvidence)
}

fn root_index(index: i64) -> Result<u32, HeapError> {
    u32::try_from(index).map_err(|_| HeapError::RootMisuse)
}

crate::entries::table! {
    pub(crate) export const EFFECTS = "eml_rt_";

    /// 今の`evv`を`dup`して返す。
    ///
    /// # Safety
    /// `Ctx::evv_get`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn evv_get(ctx) -> evv {
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.evv_get() }
    }

    /// `evv`を`l`に替え、元の`evv`を手放す。`l`の参照は`Ctx`に移る。
    ///
    /// # Safety
    /// `Ctx::evv_set`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn evv_set(ctx, l: evv) {
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.evv_set(l) }
    }

    /// リスト`l`の先頭にevidence `e`の節点を足した`evv`を返す。`l`は消費し、`e`は借りる。節点の参照は`Ctx`が足す。
    ///
    /// # Safety
    /// `Ctx::evv_enter`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn evv_enter(ctx, l: evv, e: ev) -> evv {
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.evv_enter(l, e) }
    }

    /// リスト`w`から`mask`の指す項目に当たるevidenceを飛ばした`evv`を返す。
    ///
    /// # Safety
    /// `Ctx::evv_mask`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。加えて、`mask`は
    /// `DATUM_MASK`の行の`items`を指す。その行も`items`の指す項目も、そのslotを読むコードか、読んだ語を使うコードが
    /// 動きうる間、動かず変わらない (docs/spec/native.mdの「データ」)。
    pub(crate) shim[Service] fn evv_mask(ctx, mask: mask, w: evv) -> evv {
        // SAFETY: 呼ぶ側の約束。`mask`は、呼ぶコードがslotから読んだか、クロージャや継続から受けた語である。どちらでも、
        // 呼ぶコードは語を使うコードなので、行も項目も呼び出しの間生きている
        let items = unsafe { (*mask.cast::<Slice<MaskRow>>()).as_slice() };
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.evv_mask(items, w) }
    }

    /// エフェクト`effect`の新しいevidenceを作る。`state`と`outer`の参照はevidenceに移る。
    ///
    /// # Safety
    /// `Ctx::ev_new`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。`effect`が65535以上の番号なら
    /// 参照を手放さずに致命的な誤りで終わる。
    pub(crate) shim[Service] fn ev_new(ctx, effect: i64, n_ops: i64, state: tobj, outer: evv) -> ev {
        let effect = effect_number(effect)?;
        let n_ops = operation_index(n_ops)?;
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.ev_new(effect, n_ops, state, outer) }
    }

    /// evidence `ev`の表の欄`op`に節の本体`c`を入れる。`c`は消費し、`ev`は借りる。
    ///
    /// # Safety
    /// `Ctx::ev_set_clause`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn ev_set_clause(ctx, ev: ev, op: i64, c: tobj) {
        let op = operation_index(op)?;
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.ev_set_clause(ev, op, c) }
    }

    /// `ev`と同じ表を指し、状態を`state`に、外側の`evv`を今の`evv`にした新しいevidenceを返す。`ev`は借りる。
    ///
    /// # Safety
    /// `Ctx::ev_renew`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn ev_renew(ctx, ev: rev, state: tobj) -> ev {
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.ev_renew(ev, state) }
    }

    /// 状態と外側のリストが`()`のevidence`ev`を退かせ、退いたevidenceを返す。`ev`は消費する。状態か外側のリストがまだ残
    /// るevidenceは、どちらのモードでも致命的な誤りで終わる。
    ///
    /// # Safety
    /// `Ctx::ev_retire`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn ev_retire(ctx, ev: ev) -> rev {
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.ev_retire(ev) }
    }

    /// 今の`evv`をたどり、エフェクト`effect`の最初のevidenceを`dup`して返す。
    ///
    /// # Safety
    /// `Ctx::ev_lookup`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。`effect`が65535以上の
    /// 番号なら致命的な誤りで終わる。
    pub(crate) shim[Service] fn ev_lookup(ctx, effect: i64) -> obj {
        let effect = effect_number(effect)?;
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.ev_lookup(effect) }
    }

    /// evidence `ev`の表の欄`op`を`dup`して返す。`ev`は借りる。
    ///
    /// # Safety
    /// `Ctx::ev_clause`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn ev_clause(ctx, ev: obj, op: i64) -> tobj {
        let op = operation_index(op)?;
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.ev_clause(ev, op) }
    }

    /// evidence `ev`の外側の`evv`を`dup`して返す。`ev`は借りる。
    ///
    /// # Safety
    /// `Ctx::ev_evv`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn ev_evv(ctx, ev: cev) -> evv {
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.ev_evv(ev) }
    }

    /// evidence `ev`の外側の`evv`を返し、欄を`()`にする。外側の参照は呼ぶ側に移る。
    ///
    /// # Safety
    /// `Ctx::ev_take_evv`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn ev_take_evv(ctx, ev: ev) -> evv {
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.ev_take_evv(ev) }
    }

    /// evidence `ev`の状態を返し、欄を`()`にする。状態の参照は呼ぶ側に移る。`ev`は借りる。
    ///
    /// # Safety
    /// `Ctx::ev_take_state`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn ev_take_state(ctx, ev: cev) -> tobj {
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.ev_take_state(ev) }
    }

    /// `Ctx::ev_take_state`の持ち主の行。フレーム自身のevidence`ev`の状態を返し、その欄を`()`にする。`ev`は借りる。
    ///
    /// # Safety
    /// `Ctx::ev_take_state`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn ev_last_state(ctx, ev: ev) -> tobj {
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.ev_take_state(ev) }
    }

    /// evidence `ev`の状態を`s`にし、元の状態を手放す。`s`は消費し、`ev`は借りる。
    ///
    /// # Safety
    /// `Ctx::ev_set_state`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn ev_set_state(ctx, ev: cev, s: tobj) {
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.ev_set_state(ev, s) }
    }

    /// yieldを始める。`ev`は宛先のevidence、`clause`は節の本体、`k`は最初のκで、どれも消費する。
    ///
    /// # Safety
    /// `Ctx::yield_to`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn yield_to(ctx, ev: cev, clause: tobj, k: tobj) {
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.yield_to(ev, clause, k) }
    }

    /// 中断を始める。`ev`は宛先のevidence、`clause`は節の本体で、どちらも消費する。κの欄は`()`にする。
    ///
    /// # Safety
    /// `Ctx::yield_abort`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn yield_abort(ctx, ev: cev, clause: tobj) {
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.yield_abort(ev, clause) }
    }

    /// κを取り出し、欄を`()`にする。ヒープに触れないので、前提はない。
    ///
    /// # Safety
    /// `ctx`はこのworkerの生きている`Ctx`である。
    pub(crate) shim[Service] fn yield_cont_take(ctx) -> tobj {
        ctx.yield_cont_take()
    }

    /// κの欄に`k`を置く。`k`の参照は`Ctx`に移る。
    ///
    /// # Safety
    /// `Ctx::yield_cont_set`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn yield_cont_set(ctx, k: tobj) {
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.yield_cont_set(k) }
    }

    /// yieldを終える。節の本体を返し、宛先の参照を手放し、yieldの状態をなしに戻す。
    ///
    /// # Safety
    /// `Ctx::yield_finish`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。
    pub(crate) shim[Service] fn yield_finish(ctx) -> tobj {
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.yield_finish() }
    }

    /// ダミーの値を返す。ヒープに触れず、不死の物体を読むだけである。
    ///
    /// # Safety
    /// `ctx`はこのworkerの生きている`Ctx`である。
    pub(crate) shim[Service] fn dummy(ctx) -> obj {
        Ok::<Word, HeapError>(ctx.heap().dummy())
    }

    /// 根`index`の語を`dup`して返す。
    ///
    /// # Safety
    /// `Ctx::root_get`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。空の根や表の外の根は
    /// 致命的な誤りで終わる。
    pub(crate) shim[Service] fn root_get(ctx, index: i64) -> tobj {
        let index = root_index(index)?;
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.root_get(index) }
    }

    /// 根`index`に`w`を置く。`w`の参照は根に移る。
    ///
    /// # Safety
    /// `Ctx::root_set`の前提を守っている (docs/spec/object-model.mdの「基本操作の契約」)。`ctx.runtime`は`worker::of`の
    /// 前提を満たす。置いてある根への書き込みは致命的な誤りで終わる。
    pub(crate) shim[Service] fn root_set(ctx, index: i64, w: tobj) {
        let index = root_index(index)?;
        // SAFETY: 呼ぶ側の約束
        unsafe { ctx.root_set(index, w) }?;
        // 印を付け終えた根より前の空の根に置いたなら、次のforkがそこから印を付ける
        // (docs/spec/object-model.mdの「セッションの根」)
        // SAFETY: 呼ぶ側の約束
        let worker = unsafe { worker::of(ctx) };
        worker.marked = worker.marked.min(index as usize);
        Ok::<(), HeapError>(())
    }
}
