//! 変数の生存 (docs/spec/lir.md の「生存解析」)。ブロックを後ろからたどる1回のループで、ブロックごとのエントリの生存集合を
//! 求め、側の表として返す。IR には書かない。辺はすべて番号の大きいブロックへ向かうので、後ろからたどれば、行き先の
//! エントリの集合はいつも求め終わっている。

use crate::liveset::{LiveSets, SetId};
use crate::{Atom, BlockId, LirFn, Rhs, Stmt, StmtKind, Term, TermKind, VarId};

/// 生存を求める変数の集まり。集合はこの中の変数だけを持つ(docs/spec/lir.mdの「生存解析」)。
#[derive(Clone, Copy)]
pub enum Vars<'a> {
    /// 関数のすべての変数
    All,
    Counted(&'a Counted),
}

impl Vars<'_> {
    fn has(self, var: VarId) -> bool {
        match self {
            Vars::All => true,
            Vars::Counted(counted) => counted.contains(var),
        }
    }
}

/// 数える変数。RCの対象で、呼んだ側から借りていない変数である。呼んだ側から借りた変数は、ブロックの貸された引数と、
/// そういう変数から`unpack`、構造体の`unbox`、`switch`のcaseで束縛したフィールドで、Perceusはどれも所有にしない
/// (docs/spec/lir.mdの「Perceus」)。
pub struct Counted(Vec<bool>);

impl Counted {
    pub fn contains(&self, var: VarId) -> bool {
        self.0[var.0 as usize]
    }
}

/// 関数の数える変数。定義はその使いを支配し、辺は番号の大きいブロックへ向かうので(R2、R5)、ブロックを番号の順に
/// 1回たどれば、フィールドを束縛する所で値が借りたものかはもう分かっている。
pub fn counted(function: &LirFn) -> Counted {
    let mut lent = vec![false; function.vars.len()];
    for block in &function.blocks {
        for &param in &block.borrowed {
            lent[param.0 as usize] = true;
        }
        for stmt in &block.stmts {
            if let StmtKind::Unpack { value, .. } | StmtKind::UnboxStruct { value, .. } = stmt.kind
                && lent[value.0 as usize]
            {
                for def in stmt.kind.defs() {
                    lent[def.0 as usize] = true;
                }
            }
        }
        if let TermKind::Switch {
            scrutinee: Atom::Var(value),
            cases,
            ..
        } = &block.term.kind
            && lent[value.0 as usize]
        {
            for field in cases.iter().flat_map(|case| &case.fields) {
                lent[field.0 as usize] = true;
            }
        }
    }
    Counted(
        function
            .vars
            .iter()
            .zip(lent)
            .map(|(var, lent)| var.repr.is_rc() && !lent)
            .collect(),
    )
}

/// ブロックごとのエントリの生存集合。`BlockId`の番号で引く。エントリは、ブロックの引数とcaseのフィールドを
/// 束縛した後の位置なので、使う引数とフィールドも集合に入る。集合は`vars`の変数だけを持つ。集合は`sets`の
/// 持続する集合で、ブロックの集合を写さずに作るので、多くの値が多くのブロックにわたって生きても時間は2乗にならない
/// (docs/spec/lir.mdの「生存解析」)。
pub fn live_in(function: &LirFn, vars: Vars, sets: &mut LiveSets) -> Vec<SetId> {
    walk(function, vars, sets, |_, _| {})
}

/// `live_in`と、各文の後で生きている変数の集合。後の表はブロックの番号で引き、ブロックの中では文の順に並ぶ。
/// 同じ1回の後ろからのたどりで集合を記録するので、前からたどるPerceusは、生存集合を文ごとに作り直さずに読む
/// (docs/spec/lir.mdの「Perceus の時間」)。文ごとに`SetId`を1つ持つだけなので、記録の大きさは文の数に比例する。
pub fn live_after_stmts(
    function: &LirFn,
    vars: Vars,
    sets: &mut LiveSets,
) -> (Vec<SetId>, Vec<Vec<SetId>>) {
    let mut after: Vec<Vec<SetId>> = function
        .blocks
        .iter()
        .map(|block| Vec::with_capacity(block.stmts.len()))
        .collect();
    let live_in = walk(function, vars, sets, |block, live| after[block].push(live));
    for block in &mut after {
        block.reverse();
    }
    (live_in, after)
}

/// ブロックを後ろからたどり、エントリの生存集合を返す。各文をさかのぼる前に、ブロックの番号とその文の後の集合を
/// `after`に渡す。
fn walk(
    function: &LirFn,
    vars: Vars,
    sets: &mut LiveSets,
    mut after: impl FnMut(usize, SetId),
) -> Vec<SetId> {
    let mut live_in = vec![SetId::EMPTY; function.blocks.len()];
    for (index, block) in function.blocks.iter().enumerate().rev() {
        let mut live = live_after_term(function, &block.term, &live_in, sets);
        block
            .term
            .kind
            .for_each_atom(|atom| insert_var(&mut live, atom, vars, sets));
        for stmt in block.stmts.iter().rev() {
            after(index, live);
            step_back(stmt, &mut live, vars, sets);
        }
        live_in[index] = live;
    }
    live_in
}

/// 終端の後で生きている変数。行き先のエントリの集合から作るので、その集合と同じ変数の集まりの上にある。終端そのものが
/// 使う変数は入らない。`return`と`tail`の後には何も残らない。`jump`は
/// (行き先のエントリ − 行き先の引数)、`switch`は各caseの(行き先のエントリ − フィールド)とdefaultのエントリの和である。
pub fn live_after_term(
    function: &LirFn,
    term: &Term,
    live_in: &[SetId],
    sets: &mut LiveSets,
) -> SetId {
    let mut live = SetId::EMPTY;
    let mut add = |target: BlockId, bound: &[VarId]| {
        let bound = sets.from_vars(bound.iter().copied());
        let entry = sets.difference(live_in[target.0 as usize], bound);
        live = sets.union(live, entry);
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
/// 使えるようにする。tokenも、`con`の受け取りと`drop_token`を使いとして数える。`vars`にない変数は入れない。
pub fn step_back(stmt: &Stmt, live: &mut SetId, vars: Vars, sets: &mut LiveSets) {
    let stmt = &stmt.kind;
    for var in stmt.defs() {
        *live = sets.remove(*live, var);
    }
    let mut insert = |var: VarId| {
        if vars.has(var) {
            *live = sets.insert(*live, var);
        }
    };
    match stmt {
        StmtKind::Dup(var) | StmtKind::Decref(var) | StmtKind::DropToken(var) => insert(*var),
        StmtKind::Release {
            value,
            ctor: _,
            fields,
            token: _,
            unboxed: _,
        } => {
            insert(*value);
            for &field in fields.iter().flatten() {
                insert(field);
            }
        }
        StmtKind::Let { var: _, rhs } => {
            if let Rhs::Con {
                reuse: Some(reuse), ..
            } = rhs
            {
                insert(reuse.token);
            }
            stmt.for_each_atom(|atom| {
                if let Atom::Var(var) = atom {
                    insert(var);
                }
            });
        }
        StmtKind::LetMany { .. } | StmtKind::Unpack { .. } | StmtKind::UnboxStruct { .. } => stmt
            .for_each_atom(|atom| {
                if let Atom::Var(var) = atom {
                    insert(var);
                }
            }),
    }
}

/// `atom`が`vars`の変数なら入れる。
pub fn insert_var(live: &mut SetId, atom: Atom, vars: Vars, sets: &mut LiveSets) {
    if let Atom::Var(var) = atom
        && vars.has(var)
    {
        *live = sets.insert(*live, var);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fmt::Write;

    use super::*;

    /// n個の`if`の連なり。k番目の`if`は`switch`の2つの行き先から合流のブロックへ`jump`し、合流の引数`t.k`は最後の
    /// 呼び出しまで生きる。合流のブロックkのエントリでは、n個のうちk個の値が生きている
    fn branches(n: usize) -> LirFn {
        let mut text = String::from("layout core.Prelude.Bool { False, True }\nentry f\n");
        let params: Vec<String> = (0..n).map(|i| format!("a.{i}: int")).collect();
        writeln!(
            text,
            "fn g({}) -> int {{\n  return a.0\n}}",
            params.join(", ")
        )
        .unwrap();
        text.push_str("fn f(c.0: enum) -> int {\n");
        for k in 1..=n {
            let (then, other, join) = (3 * k - 2, 3 * k - 1, 3 * k);
            writeln!(
                text,
                "  switch c.0 core.Prelude.Bool {{ #0 -> b{then}, #1 -> b{other} }}\nb{then}:\n  jump b{join}({k})\nb{other}:\n  jump b{join}({k})\nb{join}(t.{k}: int):"
            )
            .unwrap();
        }
        let args: Vec<String> = (1..=n).map(|k| format!("t.{k}")).collect();
        writeln!(
            text,
            "  let r.{}: int = call g({})\n  return r.{}\n}}",
            n + 1,
            args.join(", "),
            n + 1
        )
        .unwrap();
        let mut program = crate::text::read(&text).unwrap_or_else(|error| panic!("{error}"));
        program.functions.remove(1)
    }

    /// 写しの集合で同じ規則を求める参照。どの文も`let`で、使う変数は`for_each_atom`の変数である
    fn reference(function: &LirFn) -> Vec<BTreeSet<VarId>> {
        let mut live_in: Vec<BTreeSet<VarId>> = vec![BTreeSet::new(); function.blocks.len()];
        for (index, block) in function.blocks.iter().enumerate().rev() {
            let mut live = BTreeSet::new();
            let mut add = |target: BlockId, bound: &[VarId]| {
                live.extend(
                    live_in[target.0 as usize]
                        .iter()
                        .filter(|var| !bound.contains(var)),
                );
            };
            match &block.term.kind {
                TermKind::Jump { target, .. } => add(*target, &function.block(*target).params),
                TermKind::Switch { cases, default, .. } => {
                    for case in cases {
                        add(case.target, &case.fields);
                    }
                    if let Some(default) = default {
                        add(*default, &[]);
                    }
                }
                _ => {}
            }
            block.term.kind.for_each_atom(|atom| {
                if let Atom::Var(var) = atom {
                    live.insert(var);
                }
            });
            for stmt in block.stmts.iter().rev() {
                assert!(matches!(stmt.kind, StmtKind::Let { .. }));
                for var in stmt.kind.defs() {
                    live.remove(&var);
                }
                stmt.kind.for_each_atom(|atom| {
                    if let Atom::Var(var) = atom {
                        live.insert(var);
                    }
                });
            }
            live_in[index] = live;
        }
        live_in
    }

    #[test]
    fn live_in_agrees_with_copied_sets() {
        let function = branches(64);
        let mut sets = LiveSets::default();
        let live_in = live_in(&function, Vars::All, &mut sets);
        let expected = reference(&function);
        assert_eq!(live_in.len(), expected.len());
        for (set, expected) in live_in.iter().zip(&expected) {
            assert_eq!(
                sets.iter(*set).collect::<Vec<_>>(),
                expected.iter().copied().collect::<Vec<_>>()
            );
        }
        // 合流のブロック64のエントリでは、`c.0`は死に、64個の値が生きている
        assert_eq!(sets.iter(live_in[3 * 64]).count(), 64);
    }

    /// 文ごとの集合は、その文の後で生きている変数である。エントリの集合は`live_in`と同じものになる
    #[test]
    fn live_after_stmts_records_the_set_after_each_statement() {
        let text = "entry f\nfn g(x.0: int, y.1: int) -> int {\n  return x.0\n}\nfn f(a.0: int, b.1: int) -> int {\n  let c.2: int = call g(a.0, b.1)\n  let d.3: int = call g(c.2, a.0)\n  return d.3\n}\n";
        let program = crate::text::read(text).unwrap_or_else(|error| panic!("{error}"));
        let function = &program.functions[1];
        let mut sets = LiveSets::default();
        let (entry, after) = live_after_stmts(function, Vars::All, &mut sets);
        assert_eq!(entry, live_in(function, Vars::All, &mut sets));
        let shown = |set: SetId| sets.iter(set).map(|var| var.0).collect::<Vec<_>>();
        assert_eq!(shown(entry[0]), [0, 1]);
        assert_eq!(after.len(), 1);
        assert_eq!(
            after[0].iter().map(|&set| shown(set)).collect::<Vec<_>>(),
            [vec![0, 2], vec![3]]
        );
    }

    /// 値ごとに作る節点の数は木の深さで抑えられる。ブロックの集合を写せば、アリーナはn²に比例して大きくなる
    #[test]
    fn the_arena_grows_linearly_with_many_values_live_across_many_joins() {
        let n = 4096;
        let function = branches(n);
        let mut sets = LiveSets::default();
        let live_in = live_in(&function, Vars::All, &mut sets);
        assert_eq!(sets.iter(live_in[3 * n]).count(), n);
        assert!(
            sets.nodes() < 64 * n,
            "{} nodes for {n} values",
            sets.nodes()
        );
    }
}
