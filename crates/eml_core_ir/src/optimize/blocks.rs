//! ブロックの並びを整える部品。handler への特殊化 (`handlers`) と融合 (`fuse`) が共有する。どれも構造の規則
//! (docs/spec/lir.md の「構造の規則」) を保ったまま、定数で分ける `switch`、辺の入らないブロック、1本の `jump` だけが
//! 入るブロックを片付ける。本体を写すときの変数の付け替え (`Renamer`) もここに置く。

use crate::{Block, CoreFn, Stmt, StmtKind, Term, TermKind};
use eml_lir::origins::{self, Scope, Shift};
use eml_lir::{At, Atom, BlockId, CasePattern, Mark, ScopeId, VarId, VarInfo, push_var};

/// エントリから届かないブロックを落とし、残ったブロックに元の順のまま番号を振り直す。展開や `switch` の畳み込みで
/// 切り離したブロックは辺が入らなくなるので、残すと構造の規則に反する (docs/spec/lir.md の「構造の規則」)。融合の
/// 書き換えのたびに呼ぶので、印と番号の表はブロックの数の配列にする。
pub(crate) fn prune(function: &mut CoreFn) {
    let count = function.blocks.len();
    let mut reached = vec![false; count];
    reached[BlockId::ENTRY.0 as usize] = true;
    let mut pending = vec![BlockId::ENTRY];
    let mut kept = 1;
    while let Some(block) = pending.pop() {
        for next in function.blocks[block.0 as usize].term.kind.successors() {
            if !reached[next.0 as usize] {
                reached[next.0 as usize] = true;
                kept += 1;
                pending.push(next);
            }
        }
    }
    if kept == count {
        return;
    }
    let mut renumber = vec![BlockId::ENTRY; count];
    let mut next = 0;
    for (index, &reached) in reached.iter().enumerate() {
        if reached {
            renumber[index] = BlockId(next);
            next += 1;
        }
    }
    let mut reached = reached.into_iter();
    function.blocks.retain(|_| reached.next() == Some(true));
    for block in &mut function.blocks {
        block
            .term
            .kind
            .for_each_successor_mut(|target| *target = renumber[target.0 as usize]);
    }
}

/// 置き換えるまでの空のブロック。終端は根のスコープの位置のない出どころを持つ。関数を出る前に上書きする。
fn empty() -> Block {
    Block {
        params: Vec::new(),
        stmts: Vec::new(),
        term: Term::new(At::unplaced(ScopeId::ROOT), TermKind::Return(Atom::Unit)),
    }
}

/// 引数を置き換えて定数になった `switch` の行き先。展開した節や関数の引数が定数 (`True`、引数のないコンストラクタ、
/// 整数) なら、本体の `switch` の値も定数になる。定数で分ける `switch` は verifier が断るので (docs/spec/lir.md の
/// 「verifier」)、合う case か `default` へのジャンプにする。定数はフィールドを持たないので、合う case はフィールドを
/// 束縛しない。`switch` の行き先は引数を持たないので、ジャンプは値を渡さない。ほかの case のブロックには辺が入らなく
/// なり、`prune` が落とす。
pub(crate) fn constant_target(term: &Term) -> Option<BlockId> {
    let TermKind::Switch {
        scrutinee,
        layout: _,
        cases,
        default,
    } = &term.kind
    else {
        return None;
    };
    let pattern = match *scrutinee {
        Atom::Tag(tag) => CasePattern::Tag(tag),
        Atom::Int(value) => CasePattern::Int(value),
        // `float` の値で分ける `switch` はない
        Atom::Var(_) | Atom::Float(_) | Atom::Unit | Atom::Fn(_) | Atom::Mask(_) => return None,
    };
    let matched = cases.iter().find(|case| case.patterns.contains(&pattern));
    debug_assert!(
        matched.is_none_or(|case| case.fields.is_empty()),
        "a constant has no fields"
    );
    Some(
        matched
            .map(|case| case.target)
            .or(*default)
            .expect("a switch on a constant has a matching case or a default"),
    )
}

/// 定数で分ける `switch` を、合う行き先へのジャンプにする (`constant_target`)。1つでも畳んだかを返す。辺の入らなく
/// なったブロックは、呼ぶ側が `prune` で落とす。
pub(crate) fn fold_constant_switches(function: &mut CoreFn) -> bool {
    let mut folded = false;
    for block in &mut function.blocks {
        if let Some(target) = constant_target(&block.term) {
            block.term.kind = TermKind::Jump {
                target,
                args: Vec::new(),
            };
            folded = true;
        }
    }
    folded
}

/// 入る辺が1本の`jump`だけのブロックを、その`jump`のブロックの後ろにつなげる。1つでもつなげたかを返す。
/// ブロックの引数は実引数で置き換える。行き先は`jump`のブロックからしか入れないので、引数を使う所はどれも`jump`の
/// ブロックの終わりに支配され、実引数がそこで見える。置き換えるのは、実引数が、引数と同じReprで、引数の印を
/// 超えず、引数を分解して得るどの変数の印よりも小さくない印の変数か、引数のReprの値になれる定数のときだけである。引数を
/// 渡せた所には、それより小さい印の変数も渡せる。`switch`のcaseと`unpack`が束縛した変数の印は、分解する値を替えても
/// 変わらないので、そこだけは替える変数の印がそれ以上であることを求める (docs/spec/lir.mdの「構造の規則」のR7と
/// 「Kind の印の検査」)。辺は番号の大きいブロックへ向かうので、つなげた後も
/// 元の順のまま番号を振り直せばR2を保つ。
///
/// 展開した関数の`return`が残りのブロックへの`jump`になる所と、畳んだ`switch`の行き先で、ブロックの境目を消す。
/// つなげて定数で分けるようになった`switch`も畳むので、片付けは1回で済む。辺の入らなくなったブロックは、呼ぶ側が
/// `prune`で落とす。
pub(crate) fn merge_jumps(function: &mut CoreFn) -> bool {
    let count = function.blocks.len();
    let mut edges = vec![0usize; count];
    for block in &function.blocks {
        for target in block.term.kind.successors() {
            edges[target.0 as usize] += 1;
        }
    }
    let mut substitution: Vec<Option<Atom>> = vec![None; function.vars.len()];
    let taken = taken_marks(function);
    let mut removed = vec![false; count];
    let mut merged = false;
    for index in 0..count {
        if removed[index] {
            continue;
        }
        while let TermKind::Jump { target, args } = &function.blocks[index].term.kind {
            let target = target.0 as usize;
            if edges[target] != 1 {
                break;
            }
            let args: Vec<Atom> = args
                .iter()
                .map(|&arg| resolve(&substitution, arg))
                .collect();
            let params = &function.blocks[target].params;
            if !params
                .iter()
                .zip(&args)
                .all(|(&param, &arg)| substitutable(function, &taken, arg, param))
            {
                break;
            }
            for (&param, arg) in params.iter().zip(args) {
                substitution[param.0 as usize] = Some(arg);
            }
            let next = std::mem::replace(&mut function.blocks[target], empty());
            removed[target] = true;
            let host = &mut function.blocks[index];
            host.stmts.extend(next.stmts);
            host.term = next.term;
            merged = true;
            // 引数を定数で置き換えた `switch` は、ここで畳む。畳んだ行き先も1本の `jump` だけが入るので、続けてつなげる
            if let TermKind::Switch { scrutinee, .. } = &mut host.term.kind {
                *scrutinee = resolve(&substitution, *scrutinee);
            }
            if let Some(kept) = constant_target(&host.term) {
                // 行き先ごとの辺を数えたので、残す行き先への辺も1本を除いて減らす
                let mut kept_once = false;
                host.term.kind.for_each_successor_mut(|dropped| {
                    if *dropped == kept && !kept_once {
                        kept_once = true;
                    } else {
                        edges[dropped.0 as usize] -= 1;
                    }
                });
                host.term.kind = TermKind::Jump {
                    target: kept,
                    args: Vec::new(),
                };
            }
        }
    }
    if !merged {
        return false;
    }
    let mut renumber = vec![BlockId(0); count];
    let mut next = 0;
    for (index, &gone) in removed.iter().enumerate() {
        if !gone {
            renumber[index] = BlockId(next);
            next += 1;
        }
    }
    let mut index = 0;
    function.blocks.retain(|_| {
        index += 1;
        !removed[index - 1]
    });
    for block in &mut function.blocks {
        block
            .term
            .kind
            .for_each_successor_mut(|target| *target = renumber[target.0 as usize]);
        substitute(block, &substitution);
    }
    true
}

fn resolve(substitution: &[Option<Atom>], atom: Atom) -> Atom {
    match atom {
        Atom::Var(var) => substitution[var.0 as usize].unwrap_or(atom),
        atom => atom,
    }
}

/// 変数ごとの、その変数を分解する`switch`のcaseと`unpack`が束縛した変数の印の結び。分解しない変数は`unr`である。
/// 変数を印の小さい変数で置き換えてよいかを決める (docs/spec/lir.mdの「Kind の印の検査」の分解する所の検査)。
pub(crate) fn taken_marks(function: &CoreFn) -> Vec<Mark> {
    let mut taken = vec![Mark::Unr; function.vars.len()];
    for block in &function.blocks {
        for stmt in &block.stmts {
            if let StmtKind::Unpack { value, fields, .. } = &stmt.kind {
                for &field in fields.vars() {
                    taken[value.0 as usize] = taken[value.0 as usize].join(function.mark(field));
                }
            }
        }
        if let TermKind::Switch {
            scrutinee: Atom::Var(value),
            cases,
            ..
        } = &block.term.kind
        {
            for case in cases {
                for &field in &case.fields {
                    taken[value.0 as usize] = taken[value.0 as usize].join(function.mark(field));
                }
            }
        }
    }
    taken
}

/// 印`arg`の変数で、印`param`の変数を置き換えてよいか。`taken`は、置き換えられる変数の`taken_marks`である。ブロックの
/// 片付け、関数の展開、handlerの節の展開が、どれもこの条件で決める。
pub(crate) fn replaces(arg: Mark, param: Mark, taken: Mark) -> bool {
    param.at_least(arg) && arg.at_least(taken)
}

fn substitutable(function: &CoreFn, taken: &[Mark], arg: Atom, param: VarId) -> bool {
    match arg {
        Atom::Var(var) => {
            function.repr(var) == function.repr(param)
                && replaces(
                    function.mark(var),
                    function.mark(param),
                    taken[param.0 as usize],
                )
        }
        constant => constant.fits(&function.vars, function.repr(param)),
    }
}

/// ブロックの中の値の使いを置き換える。`unpack` の値は `obj` で、`obj` に収まる定数はないので
/// (`Atom::fits`)、置き換え先は変数である。
fn substitute(block: &mut Block, substitution: &[Option<Atom>]) {
    let atom = |atom: &mut Atom| *atom = resolve(substitution, *atom);
    for stmt in &mut block.stmts {
        match &mut stmt.kind {
            StmtKind::Let { var: _, rhs } => rhs.for_each_atom_mut(atom),
            StmtKind::Unpack { value, .. } => match resolve(substitution, Atom::Var(*value)) {
                Atom::Var(var) => *value = var,
                constant => panic!("an unpacked value is replaced by the constant {constant:?}"),
            },
        }
    }
    block.term.kind.for_each_atom_mut(atom);
}

/// 関数の本体を別の関数へ写すときの変数と出どころの付け替え。展開(`fuse`)と節の本体の写し(`handlers`)が使う。写した先の
/// 変数は`vars`に足し、`map`は写す元の変数ごとの写した先の値である。写す元のスコープの表は写した先の表に継ぎ、写した
/// 文と終端の出どころは`shift`の分だけずらす(docs/spec/lir.mdの「出どころ」)。
pub(crate) struct Renamer<'a> {
    pub(crate) vars: &'a mut Vec<VarInfo>,
    source: &'a [VarInfo],
    map: Vec<Option<Atom>>,
    shift: Shift,
}

impl<'a> Renamer<'a> {
    /// `source`の関数の本体を、変数の表が`vars`でスコープの表が`scopes`の関数の文`at`に写す。`source`のスコープの
    /// 表をここで`scopes`に継ぐ。`source`の表は、書き換え終えて詰めた表か、根だけの表である。消した文だけが指していた
    /// スコープが残っていると、本体を2か所に展開して1つを使われない`let`として消す鎖で、継ぐ表が段ごとに2倍になる
    /// (docs/spec/core-ir.mdの「融合が止まること」)。
    pub(crate) fn new(
        vars: &'a mut Vec<VarInfo>,
        scopes: &mut Vec<Scope>,
        at: At,
        source: &'a CoreFn,
    ) -> Self {
        Renamer {
            vars,
            source: &source.vars,
            map: vec![None; source.vars.len()],
            shift: origins::graft(scopes, &source.scopes, at),
        }
    }

    /// 写す元の出どころを、写した先の表の番号にする。
    pub(crate) fn at(&self, at: At) -> At {
        self.shift.apply(at)
    }

    /// 写す元の変数 `var` を、定義を写さずに値 `atom` に置き換える。引数を実引数にするのに使う。
    pub(crate) fn substitute(&mut self, var: VarId, atom: Atom) {
        self.map[var.0 as usize] = Some(atom);
    }

    fn define(&mut self, var: VarId) -> VarId {
        let copy = push_var(self.vars, self.source[var.0 as usize].clone());
        self.map[var.0 as usize] = Some(Atom::Var(copy));
        copy
    }

    /// 定義は使いを支配し、ブロックは番号の順に写すので、使いを写すときには定義が写してある。
    pub(crate) fn atom(&self, atom: Atom) -> Atom {
        match atom {
            Atom::Var(var) => {
                self.map[var.0 as usize].expect("a definition is copied before its uses")
            }
            atom => atom,
        }
    }

    /// `unpack` の値は `obj` で、`obj` に収まる定数はないので (`Atom::fits`)、`fits` を通った実引数は変数である。
    fn var(&self, var: VarId) -> VarId {
        match self.atom(Atom::Var(var)) {
            Atom::Var(var) => var,
            atom => panic!("a variable is replaced by the constant {atom:?}"),
        }
    }

    /// `index` 番目のブロックの引数を写す。エントリのブロックの引数は実引数に置き換えるので、写さない。
    pub(crate) fn params(&mut self, index: usize, block: &Block) -> Vec<VarId> {
        if index == 0 {
            return Vec::new();
        }
        block
            .params
            .iter()
            .map(|&param| self.define(param))
            .collect()
    }

    pub(crate) fn stmt(&mut self, stmt: &Stmt) -> Stmt {
        let kind = match &stmt.kind {
            StmtKind::Let { var, rhs } => {
                let mut rhs = rhs.clone();
                rhs.for_each_atom_mut(|atom| *atom = self.atom(*atom));
                StmtKind::Let {
                    var: self.define(*var),
                    rhs,
                }
            }
            StmtKind::Unpack {
                value,
                ctor,
                fields,
            } => {
                let mut fields = fields.clone();
                for field in fields.vars_mut() {
                    *field = self.define(*field);
                }
                StmtKind::Unpack {
                    value: self.var(*value),
                    ctor: *ctor,
                    fields,
                }
            }
        };
        Stmt::new(self.at(stmt.at), kind)
    }

    /// 終端を写す。辺が入らなくなる case のブロックも写すので、そのフィールドも定義する。
    pub(crate) fn term(&mut self, term: &Term, block_of: impl Fn(BlockId) -> BlockId) -> Term {
        let mut term = term.clone();
        term.at = self.at(term.at);
        term.kind.for_each_atom_mut(|atom| *atom = self.atom(*atom));
        term.kind
            .for_each_successor_mut(|target| *target = block_of(*target));
        if let TermKind::Switch { cases, .. } = &mut term.kind {
            for case in cases {
                case.fields = case
                    .fields
                    .iter()
                    .map(|&field| self.define(field))
                    .collect();
            }
        }
        term
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 畳んだ`switch`が残す`jump`は、`switch`の出どころを持つ。融合はすぐにその`jump`の行き先をつなげて`jump`を
    /// 消すので、パスの出力では見えない(docs/spec/core-ir.mdの「融合」)。
    #[test]
    fn a_folded_switch_leaves_a_jump_with_its_origin() {
        let text = "\
layout core.Prelude.Bool { False, True }
entry f
fn f() -> int {
  scope s0: function \"f\" @\"main.em\":1:1..4:9
  switch #1 core.Prelude.Bool { #0 -> b1, #1 -> b2 } @\"main.em\":2:3
b1:
  return 0 @\"main.em\":3:5
b2:
  return 1 @\"main.em\":4:5
}
";
        let mut program = crate::text::read(text).unwrap_or_else(|error| panic!("{error}"));
        assert!(fold_constant_switches(&mut program.functions[0]));
        insta::assert_snapshot!(crate::text::write(&program), @r#"
        entry f
        fn f() -> int {
          scope s0: function "f" @"main.em":1:1..4:9
          jump b2() @"main.em":2:3
        b1:
          return 0 @"main.em":3:5
        b2:
          return 1 @"main.em":4:5
        }
        "#);
    }
}
