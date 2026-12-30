//! EPが作る補助の関数の中身 (docs/spec/core-ir.mdの「EP が作る補助の関数」)。どれも`yields`の印を立て、`internal`にしな
//! い。多くの定義から直接呼ばれるためである。`prompt$`はフレーム自身のevidenceを`ev`で受け、その印は`lin`である。
//! `resume$`と`rewind$state`は退いたevidenceを`rev`で受ける。ほかの引数と`ret`は`tobj`で、印は`poly`である。κや状態は
//! `FileIn`を持ちうるためである (docs/spec/core-ir.mdの「EP が足す変数の印」)。中の`apply`はどれも印を立てる。補助の関
//! 数は作るときに最終の形にするので、yieldの確認と遅い道もここで置き、後で分けない。どれも、番号を取るときに足した
//! 生成のソース`root`を根のスコープに持ち、文と終端は位置を持たない (docs/spec/core-ir.mdの「EP が作る補助の関数」)。

use crate::builder::FnBuilder;
use crate::{Call, CoreFn, Rhs, StmtKind, TermKind};
use eml_lir::{
    Atom, BlockId, Case, CasePattern, EP_COMPOSE, EP_ID, EP_MASK, EP_PROMPT, EP_PROMPT_STATE,
    EP_RESUME, EP_RESUME_STATE, EP_REWIND_STATE, FnIdx, Mark, Prim, Repr, SourceId, VarId, VarInfo,
};

use super::{captured_mark, direct, dummy, yield_switch};

/// `x` をそのまま返す。yield を始めるときの κ である。
pub(super) fn id(root: SourceId) -> CoreFn {
    let mut b = FnBuilder::new();
    let x = b.param(VarInfo::new("x", Repr::TObj, Mark::Poly));
    b.terminate(TermKind::Return(Atom::Var(x)));
    b.finish(EP_ID.to_string(), false, true, Repr::TObj, Mark::Poly, root)
}

/// `compose$(κ, c, x)`。κ を先に呼び、その結果で c を呼ぶ。κ が yield したら、取り出した κ' と c で作り直す。
pub(super) fn compose(compose: FnIdx, root: SourceId) -> CoreFn {
    let mut b = FnBuilder::new();
    let k = b.param(VarInfo::new("k", Repr::TObj, Mark::Poly));
    let c = b.param(VarInfo::new("c", Repr::TObj, Mark::Poly));
    let x = b.param(VarInfo::new("x", Repr::TObj, Mark::Poly));
    let r = apply(&mut b, "r", k, vec![Atom::Var(x)]);
    let (slow, fast) = check(&mut b);
    b.reopen(slow);
    // 遅い道の `r` は κ が yield したときのダミーである
    drop(&mut b, r);
    let taken = take(&mut b);
    let rebuilt = closure(&mut b, compose, vec![Atom::Var(taken), Atom::Var(c)]);
    yield_dummy(&mut b, rebuilt);
    b.reopen(fast);
    let t = apply(&mut b, "t", c, vec![Atom::Var(r)]);
    b.terminate(TermKind::Return(Atom::Var(t)));
    b.finish(
        EP_COMPOSE.to_string(),
        false,
        true,
        Repr::TObj,
        Mark::Poly,
        root,
    )
}

/// `prompt$(ev, ret, x)`。`ev`の外側の`evv`を`ev_take_evv`で取り出して`evv`に戻し、`yield_status(ev)`で4つに分ける (
/// docs/spec/core-ir.mdの「handle と `prompt$`」)。どの道も`ev_last_state`で状態を取り出す。道0と2は`ev`をdropし、道1と
/// 3は`ev_retire`で退かせて、継続は退いたevidenceを捕獲する。値から届くevidenceを退いたものだけにするためである (
/// docs/spec/object-model.mdの「evidence の3つの物体」)。状態1、2、3の道では`x`はダミーで使われないので、道の先頭でdrop
/// する。`x`は`poly`なので、Perceusの`decref`には任せない。ダミーのdropは何もしない。中断の道では`ret`も使われないので
/// dropする。捕まえたハンドルを閉じる本当の後始末はこれだけである (docs/spec/core-ir.mdの「EP の明示の `drop`」)。
///
/// 状態つきのhandlerの形は、道3で状態を持ち越す`rewind`を受ける。状態のないhandlerの形は`rewind`を受けず、状態を
/// `()`にする。退いたevidenceと`ret`とκだけで元に戻せるので、道3の継続も`resume`のクロージャになる。
pub(super) fn prompt(resume: FnIdx, rewind: Option<FnIdx>, root: SourceId) -> CoreFn {
    let state =
        |b: &mut FnBuilder, ev: VarId| rewind.map_or(Atom::Unit, |_| Atom::Var(last_state(b, ev)));
    let mut b = FnBuilder::new();
    let ev = b.param(VarInfo::new("ev", Repr::Ev, Mark::Lin));
    let ret = b.param(VarInfo::new("ret", Repr::TObj, Mark::Poly));
    let x = b.param(VarInfo::new("x", Repr::TObj, Mark::Poly));
    let w = prim(&mut b, "w", Prim::EvTakeEvv, vec![Atom::Var(ev)]);
    prim(&mut b, "u", Prim::EvvSet, vec![Atom::Var(w)]);
    let status = prim(&mut b, "s", Prim::YieldStatus, vec![Atom::Var(ev)]);
    let targets: Vec<_> = (0..4).map(|_| b.new_block()).collect();
    b.terminate(TermKind::Switch {
        scrutinee: Atom::Var(status),
        layout: None,
        cases: (0..3)
            .map(|status| Case {
                patterns: vec![CasePattern::Int(status)],
                fields: Vec::new(),
                target: targets[status as usize],
            })
            .collect(),
        default: Some(targets[3]),
    });

    // yield していない
    b.reopen(targets[0]);
    let st = state(&mut b, ev);
    drop(&mut b, ev);
    let r = apply(&mut b, "r", ret, vec![Atom::Var(x), st]);
    b.terminate(TermKind::Return(Atom::Var(r)));

    // `ev` 宛ての yield。節の本体に、再開すると `resume$` で handler をつなぎ直す継続を渡す
    b.reopen(targets[1]);
    drop(&mut b, x);
    let k = take(&mut b);
    let clause = prim(&mut b, "c", Prim::YieldFinish, Vec::new());
    let st = state(&mut b, ev);
    let retired = retire(&mut b, ev);
    let resumption = closure(
        &mut b,
        resume,
        vec![Atom::Var(retired), Atom::Var(ret), Atom::Var(k)],
    );
    let r = apply(&mut b, "r", clause, vec![Atom::Var(resumption), st]);
    b.terminate(TermKind::Return(Atom::Var(r)));

    // `ev` 宛ての中断。巻き戻しで着地したので、κ はない
    // (docs/spec/core-ir.md の「handle と `prompt$`」)
    b.reopen(targets[2]);
    drop(&mut b, ret);
    drop(&mut b, x);
    let clause = prim(&mut b, "c", Prim::YieldFinish, Vec::new());
    let st = state(&mut b, ev);
    drop(&mut b, ev);
    let r = apply(&mut b, "r", clause, vec![st]);
    b.terminate(TermKind::Return(Atom::Var(r)));

    // ほかの宛先。再開されたら`rewind$state`が今の状態で、状態がなければ`resume$`がhandlerをつなぎ直す
    b.reopen(targets[3]);
    drop(&mut b, x);
    let st = state(&mut b, ev);
    let k = take(&mut b);
    let retired = retire(&mut b, ev);
    let (retired, ret, k) = (Atom::Var(retired), Atom::Var(ret), Atom::Var(k));
    let rebuilt = match rewind {
        Some(rewind) => closure(&mut b, rewind, vec![retired, ret, st, k]),
        None => closure(&mut b, resume, vec![retired, ret, k]),
    };
    yield_dummy(&mut b, rebuilt);
    b.finish(
        rewind.map_or(EP_PROMPT, |_| EP_PROMPT_STATE).to_string(),
        false,
        true,
        Repr::TObj,
        Mark::Poly,
        root,
    )
}

/// `resume$state(h, ret, κ, v, s)`。状態`s`の新しいevidenceを今の`evv`の先頭に足してからκを再開し、その結果を
/// `prompt$`に渡す(docs/spec/core-ir.mdの「再開と状態」)。状態のないhandlerの`resume$(h, ret, κ, v)`は`s`を受けず、`()`にする。
pub(super) fn resume(prompt: FnIdx, stateful: bool, root: SourceId) -> CoreFn {
    let mut b = FnBuilder::new();
    let retired = b.param(VarInfo::new("h", Repr::Rev, Mark::Unr));
    let ret = b.param(VarInfo::new("ret", Repr::TObj, Mark::Poly));
    let k = b.param(VarInfo::new("k", Repr::TObj, Mark::Poly));
    let v = b.param(VarInfo::new("v", Repr::TObj, Mark::Poly));
    let s = if stateful {
        Atom::Var(b.param(VarInfo::new("s", Repr::TObj, Mark::Poly)))
    } else {
        Atom::Unit
    };
    let renewed = prim(&mut b, "e", Prim::EvRenew, vec![Atom::Var(retired), s]);
    let w = prim(&mut b, "w", Prim::EvvGet, Vec::new());
    let pushed = prim(
        &mut b,
        "w",
        Prim::EvvEnter,
        vec![Atom::Var(w), Atom::Var(renewed)],
    );
    prim(&mut b, "u", Prim::EvvSet, vec![Atom::Var(pushed)]);
    let x = apply_marked(&mut b, "x", k, vec![Atom::Var(v)], Some(renewed));
    let r = bind(
        &mut b,
        "r",
        Repr::TObj,
        Mark::Poly,
        direct(
            prompt,
            vec![Atom::Var(renewed), Atom::Var(ret), Atom::Var(x)],
        ),
    );
    b.terminate(TermKind::Return(Atom::Var(r)));
    b.finish(
        if stateful { EP_RESUME_STATE } else { EP_RESUME }.to_string(),
        false,
        true,
        Repr::TObj,
        Mark::Poly,
        root,
    )
}

/// `rewind$state(h, ret, s, κ, v)`。外側のフレームのyieldでhandlerの外へ出たときに`prompt$state`が取り出した状態`s`で、
/// `resume$state`を呼ぶ。
pub(super) fn rewind(resume: FnIdx, root: SourceId) -> CoreFn {
    let mut b = FnBuilder::new();
    let retired = b.param(VarInfo::new("h", Repr::Rev, Mark::Unr));
    let ret = b.param(VarInfo::new("ret", Repr::TObj, Mark::Poly));
    let s = b.param(VarInfo::new("s", Repr::TObj, Mark::Poly));
    let k = b.param(VarInfo::new("k", Repr::TObj, Mark::Poly));
    let v = b.param(VarInfo::new("v", Repr::TObj, Mark::Poly));
    let r = bind(
        &mut b,
        "r",
        Repr::TObj,
        Mark::Poly,
        direct(
            resume,
            [retired, ret, k, v, s].into_iter().map(Atom::Var).collect(),
        ),
    );
    b.terminate(TermKind::Return(Atom::Var(r)));
    b.finish(
        EP_REWIND_STATE.to_string(),
        false,
        true,
        Repr::TObj,
        Mark::Poly,
        root,
    )
}

/// `mask$(m, κ, v)`。再開されたときに`evv`から`m`の項目を飛ばしてからκを呼び、戻ったら`evv`を戻す。κがyieldしたら、
/// `this`でもう一度包む(docs/spec/core-ir.mdの「`mask`の包み」)。
pub(super) fn mask(this: FnIdx, root: SourceId) -> CoreFn {
    let mut b = FnBuilder::new();
    let m = b.param(VarInfo::new("m", Repr::Mask, Mark::Unr));
    let k = b.param(VarInfo::new("k", Repr::TObj, Mark::Poly));
    let v = b.param(VarInfo::new("v", Repr::TObj, Mark::Poly));
    let w = prim(&mut b, "w", Prim::EvvGet, Vec::new());
    let masked = prim(&mut b, "w", Prim::EvvMask, vec![Atom::Var(m), Atom::Var(w)]);
    prim(&mut b, "u", Prim::EvvSet, vec![Atom::Var(masked)]);
    let r = apply(&mut b, "r", k, vec![Atom::Var(v)]);
    let (slow, fast) = check(&mut b);
    b.reopen(slow);
    // 遅い道の `r` は κ が yield したときのダミーである
    drop(&mut b, r);
    let taken = take(&mut b);
    let rebuilt = closure(&mut b, this, vec![Atom::Var(m), Atom::Var(taken)]);
    yield_dummy(&mut b, rebuilt);
    b.reopen(fast);
    prim(&mut b, "u", Prim::EvvSet, vec![Atom::Var(w)]);
    b.terminate(TermKind::Return(Atom::Var(r)));
    b.finish(
        EP_MASK.to_string(),
        false,
        true,
        Repr::TObj,
        Mark::Poly,
        root,
    )
}

fn bind(b: &mut FnBuilder, name: &str, repr: Repr, mark: Mark, rhs: Rhs) -> VarId {
    b.bind(VarInfo::new(name, repr, mark), rhs)
}

/// 結果のReprと印は基本操作の表の行のものである。表はEPが自分の変数に付けるReprと印と同じに作ってある。
fn prim(b: &mut FnBuilder, name: &str, prim: Prim, args: Vec<Atom>) -> VarId {
    let row = prim.row();
    bind(b, name, row.ret, row.ret_mark, Rhs::Prim(prim, args))
}

/// κ を包むクロージャ。
fn closure(b: &mut FnBuilder, target: FnIdx, captures: Vec<Atom>) -> VarId {
    let mark = captured_mark(|var| b.mark(var), &captures);
    bind(b, "k", Repr::TObj, mark, Rhs::MakeClosure(target, captures))
}

fn drop(b: &mut FnBuilder, var: VarId) {
    bind(b, "u", Repr::Unit, Mark::Unr, Rhs::Drop(Atom::Var(var)));
}

/// 補助の関数の `apply` は、一様な位置の κ、節の本体、`return` の節を呼ぶ。結果は何でもありうるので `poly` である。
fn apply(b: &mut FnBuilder, name: &str, callee: VarId, args: Vec<Atom>) -> VarId {
    apply_marked(b, name, callee, args, None)
}

/// 続く `prompt$` の evidence を `prompt` に持つ `apply`。中断が巻き戻しで着地する先を示す。
fn apply_marked(
    b: &mut FnBuilder,
    name: &str,
    callee: VarId,
    args: Vec<Atom>,
    prompt: Option<VarId>,
) -> VarId {
    let rhs = Rhs::call(Call::Apply {
        callee: Atom::Var(callee),
        args,
        yields: true,
        prompt,
    });
    bind(b, name, Repr::TObj, Mark::Poly, rhs)
}

fn take(b: &mut FnBuilder) -> VarId {
    prim(b, "k", Prim::YieldContTake, Vec::new())
}

fn last_state(b: &mut FnBuilder, ev: VarId) -> VarId {
    prim(b, "st", Prim::EvLastState, vec![Atom::Var(ev)])
}

fn retire(b: &mut FnBuilder, ev: VarId) -> VarId {
    prim(b, "h", Prim::EvRetire, vec![Atom::Var(ev)])
}

/// 直前の呼び出しが yield したかで分ける。遅い道と速い道のブロックを、この順に作って返す。
fn check(b: &mut FnBuilder) -> (BlockId, BlockId) {
    let yielding = prim(b, "y", Prim::Yielding, Vec::new());
    let slow = b.new_block();
    let fast = b.new_block();
    b.terminate(yield_switch(yielding, fast, slow));
    (slow, fast)
}

/// 作り直した κ を戻し、ダミーを返して今のブロックを閉じる。
fn yield_dummy(b: &mut FnBuilder, k: VarId) {
    prim(b, "u", Prim::YieldContSet, vec![Atom::Var(k)]);
    let value = dummy(Repr::TObj, |info, rhs| {
        let var = b.var(info);
        b.emit(StmtKind::Let { var, rhs });
        var
    });
    b.terminate(TermKind::Return(value));
}
