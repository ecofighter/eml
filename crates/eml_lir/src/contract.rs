//! box の挿入と Perceus の間の縮約のパス (docs/spec/lir.md の「縮約」)。使われない純粋な `let` を消し、その後で
//! すべてのブロックに末尾呼び出しの規則を当てる。末尾呼び出しを作るのはこのパスだけである。RC の命令がまだないので、
//! 所有権を扱わずに書き換えられる。

use crate::boxing::tail_position_call;
use crate::{
    Atom, Block, Call, EffectInfo, LirFn, Mark, OpRet, Program, Repr, Rhs, Stmt, StmtKind, Structs,
    Term, TermKind, VarId, operation,
};
use eml_extern::CFunction;

pub fn contract(program: &mut Program) {
    let callee_rets: Vec<Vec<(Repr, Mark)>> = program
        .functions
        .iter()
        .map(|function| function.rets.clone())
        .collect();
    for function in &mut program.functions {
        remove_dead_lets(function, &program.c_functions);
        let rets = function.rets.clone();
        for block in &mut function.blocks {
            tail_call(
                block,
                &rets,
                &callee_rets,
                &program.effects,
                &program.structs,
            );
        }
        // 1回のパスで不動点に達することを確かめる (docs/spec/lir.md の「縮約」)。確かめるパスも IR を書き換えうるので、
        // その副作用を `debug_assert!` の式に隠さない
        if cfg!(debug_assertions) {
            let removed = remove_dead_lets(function, &program.c_functions);
            assert!(
                !removed,
                "one backward pass removes every dead binding in `{}`",
                function.name
            );
        }
    }
}

/// `let x = <呼び出し>` の後の終端が `return x` なら、その2つを末尾呼び出しにする。複数の値を返す呼び出しは、
/// `let (x.0, .., x.n) = <呼び出し>` の後の `return (x.0, .., x.n)` (同じ並び、同じ順) を同じく末尾呼び出しにする
/// (docs/spec/lir.md の「縮約」)。末尾呼び出しの結果はそのまま呼び出し元の結果になるので、結果の並びが関数の結果と
/// 同じ長さで、値ごとに Repr が互換であることを条件にする。印の受け渡しは推移的でないので、x を通してつながっていた
/// 結果の印 (関数値の適用なら `poly`) を関数の戻り値の印へ、値ごとに直接つないでも渡せるかも確かめる。`never` の操作の
/// 節の呼び出しは戻らないので、どの結果にも渡せるとする (docs/spec/lir.md の「末尾の位置の呼び出し」と「Kind の印」)。
fn tail_call(
    block: &mut Block,
    rets: &[(Repr, Mark)],
    callee_rets: &[Vec<(Repr, Mark)>],
    effects: &[EffectInfo],
    structs: &Structs,
) {
    let returned: &[Atom] = match &block.term.kind {
        TermKind::Return(atom) => std::slice::from_ref(atom),
        TermKind::ReturnMany(atoms) => atoms,
        _ => return,
    };
    let (vars, call): (&[VarId], &Call) = match block.stmts.last().map(|stmt| &stmt.kind) {
        Some(StmtKind::Let {
            var,
            rhs: Rhs::Call(call),
        }) => (std::slice::from_ref(var), call),
        Some(StmtKind::LetMany { vars, call }) => (vars, call),
        _ => return,
    };
    if vars.len() != returned.len()
        || vars
            .iter()
            .zip(returned)
            .any(|(&var, &atom)| atom != Atom::Var(var))
    {
        return;
    }
    let single;
    let results: Option<&[(Repr, Mark)]> = match call {
        // join に親のフレームが要る (docs/spec/lir.md の「末尾の位置の呼び出し」)
        Call::Par { .. } => return,
        Call::Direct(target, _) => Some(&callee_rets[target.0 as usize]),
        Call::Apply { .. } => Some(&[(Repr::TObj, Mark::Poly)]),
        Call::Clause {
            effect,
            op,
            args: _,
        } => {
            let operation = operation(effects, *effect, *op);
            match operation.ret {
                OpRet::Repr(repr) => {
                    single = [(repr, operation.ret_mark)];
                    Some(&single)
                }
                OpRet::Never => None,
            }
        }
    };
    let passes = results.is_none_or(|results| {
        results.len() == rets.len()
            && results
                .iter()
                .zip(rets)
                .all(|(&(result, mark), &(ret, ret_mark))| {
                    structs.compatible(result, ret) && Mark::passes_to(mark, ret_mark)
                })
    });
    if !passes {
        return;
    }
    let Some(stmt) = block.stmts.pop() else {
        unreachable!("the last statement was checked above")
    };
    let call = match stmt.kind {
        StmtKind::Let {
            var: _,
            rhs: Rhs::Call(call),
        }
        | StmtKind::LetMany { vars: _, call } => call,
        _ => unreachable!("the last statement was checked above"),
    };
    // 文から作る終端なので、呼び出しの文の出どころを受ける (docs/spec/lir.mdの「出どころ」)
    block.term = Term::new(stmt.at, TermKind::TailCall(call));
}

/// 使われない純粋な `let` を消し、1つでも消したかを返す。定義は使う位置を支配し、辺は番号の大きい
/// ブロックへ向かうので、ブロックを後ろから、文を後ろから見れば、`let` を見る時点でその変数の使用はすべて見終わって
/// いる。関数全体の使用の数を消すたびに減らせば、1回のパスで、消した `let` だけが使っていた束縛も消える。
fn remove_dead_lets(function: &mut LirFn, c_functions: &[CFunction]) -> bool {
    let mut uses = vec![0usize; function.vars.len()];
    let mut count = |atom: Atom| {
        if let Atom::Var(var) = atom {
            uses[var.0 as usize] += 1;
        }
    };
    for block in &function.blocks {
        for stmt in &block.stmts {
            stmt.kind.for_each_atom(&mut count);
        }
        block.term.kind.for_each_atom(&mut count);
    }
    let mut removed = false;
    let vars = &function.vars;
    for block in function.blocks.iter_mut().rev() {
        let mut keep = vec![true; block.stmts.len()];
        let tail =
            tail_position_call(block, c_functions).map(|(at, _)| (at, bound(&block.stmts[at])));
        for (position, stmt) in block.stmts.iter_mut().enumerate().rev() {
            match &mut stmt.kind {
                StmtKind::Let { var, rhs }
                    if uses[var.0 as usize] == 0 && pure(rhs, c_functions) =>
                {
                    keep[position] = false;
                    rhs.for_each_atom(|atom| {
                        if let Atom::Var(used) = atom {
                            uses[used.0 as usize] -= 1;
                        }
                    });
                }
                // 構造体の `unbox` は箱を読むだけの純粋な `let` である。使われない葉は `_` にして読まない。葉がどれも
                // 使われない `unbox` は、箱が `unr` か、箱が末尾の位置の呼び出しの結果で、その呼び出しの後ろにあれば
                // 消す。後者は開くパスの覗き穴が残すもので、消すと末尾の位置の呼び出しの形が保たれる
                // (docs/spec/lir.md の「縮約」)。ほかの `unr` でない箱の `unbox` は残す。Perceus はこの文で箱を知り、
                // 箱を手放す所を `decref` (V1 が拒む) でなく `drop` にする。末尾の位置の呼び出しの結果の箱は、呼び出しの
                // 結果として返すので、手放す所がない
                StmtKind::UnboxStruct { value, fields, .. } => {
                    for field in fields.iter_mut() {
                        if field.is_some_and(|var| uses[var.0 as usize] == 0) {
                            *field = None;
                            removed = true;
                        }
                    }
                    if fields.iter().all(Option::is_none)
                        && (vars[value.0 as usize].mark == Mark::Unr
                            || tail.as_ref().is_some_and(|(at, results)| {
                                position > *at && results.contains(value)
                            }))
                    {
                        keep[position] = false;
                        uses[value.0 as usize] -= 1;
                    }
                }
                _ => {}
            }
        }
        if keep.contains(&false) {
            let mut keep = keep.into_iter();
            block.stmts.retain(|_| keep.next() == Some(true));
            removed = true;
        }
    }
    removed
}

/// 呼び出しの文が束縛する変数。
fn bound(stmt: &Stmt) -> Vec<VarId> {
    match &stmt.kind {
        StmtKind::Let { var, .. } => vec![*var],
        StmtKind::LetMany { vars, .. } => vars.clone(),
        _ => Vec::new(),
    }
}

/// 消してもよい右辺。値を作るだけで、エフェクトも実行時エラーも起こさない。extern は表の行が消せるもの
/// (`FunctionRow::removable`) だけである。
/// `con` と `closure` が所有権を受け取る値が `unr` なら、消すと Perceus がその値の生存の終わりに `decref` を入れるので、
/// 解放が早まるだけである。translate が開いた `unr` でない変数の `con` は、消さなければならない。その `lin` の引数は
/// 葉も読むので、残すと Perceus が `lin` の `con` を `decref` し、V1 が拒む。縮約は使われない純粋な `let` をすべて消し、
/// いつも Perceus より前に走るので、Perceus の入力にこの `con` は残らない (docs/spec/lir.md の「縮約」)。`box` を消すと
/// 確保が1つ減るだけで、`unbox` は値を読むだけなので、どちらも評価の順を変えない。token を受ける `con` は、消すと
/// token を手放す命令がなくなるので消さない。
pub(crate) fn pure(rhs: &Rhs, c_functions: &[CFunction]) -> bool {
    match rhs {
        Rhs::Con {
            ctor: _,
            args: _,
            reuse,
        } => reuse.is_none(),
        Rhs::ConstString(_) | Rhs::MakeClosure(_, _) | Rhs::Box(_) | Rhs::Unbox(_) => true,
        Rhs::Extern { ext, args: _ } => ext.row(c_functions).removable(),
        Rhs::Prim(prim, _) => prim.pure(),
        Rhs::Call(_) | Rhs::Drop(_) | Rhs::Evidence { .. } => false,
    }
}
