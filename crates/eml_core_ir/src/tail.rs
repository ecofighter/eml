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

/// 使われない純粋な`let`を消す。translateは決定木が開いた`con`を残し、optimizeの展開は、呼ぶ側が捨てる値を作る文を
/// 残す。どちらの段も、最後にこれで消す。残すと、EPが関数を分けたときに、使われない`let`だけが読む変数を継続が
/// 捕まえる (docs/spec/core-ir.mdの「変換の規則」)。純粋の規則は`pure`で、消しても評価の順と実行時エラーは変わらない。
/// 定義は使う位置を支配し、辺は番号の大きいブロックへ向かうので、ブロックを後ろから、文を後ろから見れば、`let`を
/// 見る時点でその変数の使いはすべて見終わっている。消すたびに使いの数を減らせば、1回で、消した`let`だけが使って
/// いた束縛も消える (LIRの縮約の`remove_dead_lets`と同じ形)。
pub(crate) fn drop_dead_pure_lets(function: &mut CoreFn, c_functions: &[CFunction]) -> bool {
    let mut uses = vec![0usize; function.vars.len()];
    for block in &function.blocks {
        let mut count = |atom: Atom| {
            if let Atom::Var(var) = atom {
                uses[var.0 as usize] += 1;
            }
        };
        block
            .stmts
            .iter()
            .for_each(|stmt| stmt.kind.for_each_atom(&mut count));
        block.term.kind.for_each_atom(&mut count);
    }
    let mut dropped = false;
    for block in function.blocks.iter_mut().rev() {
        let mut keep = vec![true; block.stmts.len()];
        for (position, stmt) in block.stmts.iter().enumerate().rev() {
            if let StmtKind::Let { var, rhs } = &stmt.kind
                && uses[var.0 as usize] == 0
                && (pure(rhs, c_functions) || drops_constant(rhs))
            {
                keep[position] = false;
                rhs.for_each_atom(|atom| {
                    if let Atom::Var(used) = atom {
                        uses[used.0 as usize] -= 1;
                    }
                });
            }
        }
        if keep.contains(&false) {
            dropped = true;
            let mut keep = keep.into_iter();
            block.stmts.retain(|_| keep.next() == Some(true));
        }
    }
    dropped
}

/// 定数の`drop`。定数はヒープの参照を持たないので、捨てても何も起きない。translateが葉で捨てる`Unr`でない値は、
/// 既知のコンストラクタを解くと、フィールドのない定数 (`None`の`#0`) に置き換わる。
fn drops_constant(rhs: &Rhs) -> bool {
    matches!(rhs, Rhs::Drop(atom) if !matches!(atom, Atom::Var(_)))
}
