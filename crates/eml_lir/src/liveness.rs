//! 変数の生存 (docs/spec/lir.md の「生存解析」)。ブロックを後ろからたどる1回のループで、ブロックごとのエントリの生存集合を
//! 求め、側の表として返す。IR には書かない。辺はすべて番号の大きいブロックへ向かうので、後ろからたどれば、行き先の
//! エントリの集合はいつも求め終わっている。

use std::collections::BTreeSet;

use crate::{Atom, BlockId, LirFn, Rhs, Stmt, StmtKind, Term, TermKind, VarId};

/// ブロックごとのエントリの生存集合。`BlockId` の番号で引き、各集合は昇順に並ぶ。エントリは、ブロックの引数と case の
/// フィールドを束縛した後の位置なので、使う引数とフィールドも集合に入る。RC の対象に限らず、すべての変数を持つ。
pub fn live_in(function: &LirFn) -> Vec<Vec<VarId>> {
    let mut live_in = vec![Vec::new(); function.blocks.len()];
    for (index, block) in function.blocks.iter().enumerate().rev() {
        let mut live = live_after_term(function, &block.term, &live_in);
        block
            .term
            .kind
            .for_each_atom(|atom| insert_var(&mut live, atom));
        for stmt in block.stmts.iter().rev() {
            step_back(stmt, &mut live);
        }
        live_in[index] = live.into_iter().collect();
    }
    live_in
}

/// 終端の後で生きている変数。終端そのものが使う変数は入らない。`return` と `tail` の後には何も残らない。`jump` は
/// (行き先のエントリ − 行き先の引数)、`switch` は各 case の (行き先のエントリ − フィールド) と default のエントリの和である。
pub fn live_after_term(function: &LirFn, term: &Term, live_in: &[Vec<VarId>]) -> BTreeSet<VarId> {
    let mut live = BTreeSet::new();
    let mut add = |target: BlockId, bound: &[VarId]| {
        live.extend(
            live_in[target.0 as usize]
                .iter()
                .copied()
                .filter(|var| !bound.contains(var)),
        );
    };
    match &term.kind {
        TermKind::Return(_) | TermKind::ReturnMany(_) | TermKind::TailCall(_) => {}
        TermKind::Jump { target, args: _ } => add(*target, &function.block(*target).params),
        TermKind::Switch {
            scrutinee: _,
            layout: _,
            cases,
            default,
        } => {
            for case in cases {
                add(case.target, &case.fields);
            }
            if let Some(default) = default {
                add(*default, &[]);
            }
        }
    }
    live
}

/// 文の前で生きている変数に更新する。`dup`、`decref`、`release`も変数を使うものとして数え、Perceusの後のIRにも
/// 使えるようにする。tokenも、`con`の受け取りと`drop_token`を使いとして数える。
pub fn step_back(stmt: &Stmt, live: &mut BTreeSet<VarId>) {
    let stmt = &stmt.kind;
    for var in stmt.defs() {
        live.remove(&var);
    }
    match stmt {
        StmtKind::Dup(var) | StmtKind::Decref(var) | StmtKind::DropToken(var) => {
            live.insert(*var);
        }
        StmtKind::Release {
            value,
            ctor: _,
            fields,
            token: _,
            unboxed: _,
        } => {
            live.insert(*value);
            live.extend(fields.iter().flatten().copied());
        }
        StmtKind::Let { var: _, rhs } => {
            if let Rhs::Con {
                reuse: Some(reuse), ..
            } = rhs
            {
                live.insert(reuse.token);
            }
            stmt.for_each_atom(|atom| insert_var(live, atom));
        }
        StmtKind::LetMany { .. } | StmtKind::Unpack { .. } | StmtKind::UnboxStruct { .. } => {
            stmt.for_each_atom(|atom| insert_var(live, atom))
        }
    }
}

pub fn insert_var(live: &mut BTreeSet<VarId>, atom: Atom) {
    if let Atom::Var(var) = atom {
        live.insert(var);
    }
}
