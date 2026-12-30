//! EP が使う、末尾の位置の呼び出しの判定と純粋な右辺の判定の Core IR の写し。LIR の box の挿入と縮約も同じ判定の
//! 写しを持ち、どちらも docs/spec/lir.md の「末尾の位置の呼び出し」にある末尾の位置の呼び出しの1つの定義を実装する。
//! LIR の純粋な右辺は `box` と `unbox` を含むが、EP の出力にはその2つがないので、EP の出力の上では2つの写しが同じ
//! 答えを返す。

use crate::{Block, Call, CoreFn, Rhs, StmtKind, TermKind};
use eml_extern::CFunction;
use eml_lir::{Atom, VarId};

/// 末尾の位置の呼び出しと、その文の位置。ブロックの終端が `return x` で、同じブロックに `let x = <呼び出し>` が
/// あり、その後の文がすべて純粋な `let` であるときの、その呼び出しである。後ろの純粋な `let` は `return` が使わない
/// ので縮約が消し、そこで末尾呼び出しになる (docs/spec/lir.md の「末尾の位置の呼び出し」)。形で決めるので、`never` の操作の
/// 節の呼び出しも含む。EP は、この呼び出しを yield の地点にしない
/// (docs/spec/core-ir.md の「yield の地点」)。`par` は join に親のフレームが要るので含まない。
pub(crate) fn tail_position_call<'a>(
    block: &'a Block,
    c_functions: &[CFunction],
) -> Option<(usize, &'a Call)> {
    let TermKind::Return(Atom::Var(returned)) = block.term.kind else {
        return None;
    };
    for (index, stmt) in block.stmts.iter().enumerate().rev() {
        let StmtKind::Let { var, rhs } = &stmt.kind else {
            return None;
        };
        if *var == returned {
            return match rhs {
                Rhs::Call { call, mask: _ } if !matches!(call, Call::Par { .. }) => {
                    Some((index, call))
                }
                _ => None,
            };
        }
        if !pure(rhs, c_functions) {
            return None;
        }
    }
    None
}

/// 節の本体の`block`が末尾の位置で継続`k`を再開していれば、その文の位置、再開の値、次の状態。再開は、`k`の引数の数
/// (状態のないhandlerでは値だけ、状態つきでは値と状態) ちょうどを渡す、`mask`のない`apply`である。状態のない
/// handlerの次の状態は`()`である。`k`はふつうの関数の値なので、特別な命令はない (docs/spec/core-ir.mdの「変換の規則」)。
pub(crate) fn tail_resumption(
    block: &Block,
    k: VarId,
    stateful: bool,
    c_functions: &[CFunction],
) -> Option<(usize, Atom, Atom)> {
    let (at, call) = tail_position_call(block, c_functions)?;
    let StmtKind::Let {
        var: _,
        rhs: Rhs::Call {
            call: _,
            mask: None,
        },
    } = &block.stmts[at].kind
    else {
        return None;
    };
    match call {
        Call::Apply {
            callee: Atom::Var(callee),
            args,
            ..
        } if *callee == k => match (&args[..], stateful) {
            (&[arg], false) => Some((at, arg, Atom::Unit)),
            (&[arg, state], true) => Some((at, arg, state)),
            _ => None,
        },
        _ => None,
    }
}

/// 節の関数が、どの`return`でも`k`を末尾で再開し (`tail_resumption`)、`k`をほかで使わないか。`k`は後ろから2番目の
/// 引数である。
pub(crate) fn resumes_at_every_return(
    clause: &CoreFn,
    stateful: bool,
    c_functions: &[CFunction],
) -> bool {
    let params = clause.params();
    let k = params[params.len() - 2];
    let mut returns = 0;
    let mut uses = 0;
    let mut count = |atom: Atom| uses += usize::from(atom == Atom::Var(k));
    for block in &clause.blocks {
        if let TermKind::Return(_) = block.term.kind {
            if tail_resumption(block, k, stateful, c_functions).is_none() {
                return false;
            }
            returns += 1;
        }
        block
            .stmts
            .iter()
            .for_each(|stmt| stmt.kind.for_each_atom(&mut count));
        block.term.kind.for_each_atom(&mut count);
    }
    uses == returns
}

/// 消してもよい右辺。値を作るだけで、エフェクトも実行時エラーも起こさない。extern は表の行が消せるもの
/// (`FunctionRow::removable`) だけである。
/// `con` と `closure` が所有権を受け取る値は、消すと Perceus がその値の生存の終わりに `decref` を入れるので、解放が
/// 早まるだけである。
pub(crate) fn pure(rhs: &Rhs, c_functions: &[CFunction]) -> bool {
    match rhs {
        Rhs::ConstString(_) | Rhs::Con { ctor: _, args: _ } | Rhs::MakeClosure(_, _) => true,
        Rhs::Extern { ext, args: _ } => ext.row(c_functions).removable(),
        Rhs::Prim(prim, _) => prim.pure(),
        Rhs::Call { call: _, mask: _ } | Rhs::Drop(_) | Rhs::Evidence { .. } => false,
    }
}
