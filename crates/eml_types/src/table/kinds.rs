use rustc_hash::{FxHashMap, FxHashSet};

use super::row::arrow_bound;
use super::*;
use crate::walk::{PostOrder, Step};

impl Table<'_> {
    /// 型のKindの上限。タプルとデータ型のKindは要素とフィールドのjoinなので(docs/spec/types.md)、子の上限を最初に
    /// 見た順に重複なく集め、`Unr`を落とす。なければ`Unr`、1つならそれ、2つ以上なら新しい変数`κ`を作って各上限を
    /// `κ`以下にする。データ型では、Kindに効く位置の型引数だけを見る。複合の節点の上限は`kind_memo`に覚えるので、
    /// 部分を共有する型も、何度読む型も、節点ごとに1回だけ求める(docs/implementation/architecture.mdの「`eml_types`の内部」)。
    /// 未束縛の型変数を含みうる型は、`solve_kinds`の後にだけ渡す。推論の間は`kind_at_most_when_solved`で問う。
    pub fn kind_bound(&mut self, ty: Ty) -> Bound<Linearity> {
        let root = self.resolve(ty);
        if let Some(bound) = self.leaf_bound(root) {
            return bound;
        }
        self.kind_memo.resize(self.shapes.len(), None);
        let mut parts = Vec::new();
        let mut seen = FxHashSet::default();
        let mut walk = PostOrder::new(root);
        while let Some(step) = walk.next() {
            match step {
                Step::Enter(node) => {
                    if self.kind_memo[node.0 as usize].is_some() {
                        continue;
                    }
                    // Kindを問うのは閉路を切った後なので、開いたままの節点には着かないはずである。閉路が残って
                    // いても、`Unr`を読んで歩きを終える
                    self.kind_memo[node.0 as usize] = Some(Bound::Const(Linearity::Unr));
                    walk.expand(
                        node,
                        self.kind_children(node)
                            .filter(|&child| self.leaf_bound(child).is_none()),
                    );
                }
                Step::Leave(node) => {
                    parts.clear();
                    seen.clear();
                    for child in self.kind_children(node) {
                        let bound = self.leaf_bound(child).unwrap_or_else(|| {
                            self.kind_memo[child.0 as usize]
                                .expect("a child leaves before its parent")
                        });
                        if bound != Bound::Const(Linearity::Unr) && seen.insert(bound) {
                            parts.push(bound);
                        }
                    }
                    let bound = match parts[..] {
                        [] => Bound::Const(Linearity::Unr),
                        [only] => only,
                        _ => {
                            let joint = Bound::Var(self.linearity.fresh());
                            for &part in &parts {
                                self.linearity.require(part, joint, Provenance::Join);
                            }
                            joint
                        }
                    };
                    self.kind_memo[node.0 as usize] = Some(bound);
                }
            }
        }
        self.kind_memo[root.0 as usize].expect("the root leaves last")
    }

    /// 子を見ずに決まる上限。代表`ty`がタプルか`lin`でないデータ型なら`None`である。
    fn leaf_bound(&self, ty: Ty) -> Option<Bound<Linearity>> {
        match &self.shapes[ty.0 as usize] {
            TyShape::Con(id, _, _) => self.context.data_kinds[*id]
                .lin
                .then_some(Bound::Const(Linearity::Lin)),
            TyShape::Tuple(_) => None,
            TyShape::Fn { lin, .. } => Some(arrow_bound(*lin)),
            TyShape::Var(var) => {
                debug_assert!(self.solved, "a Kind asked before the types are solved");
                Some(Bound::Var(self.ty_vars[var.0 as usize].linearity))
            }
            TyShape::Rigid(rigid) => Some(Bound::Var(self.rigid_linearity(*rigid))),
            TyShape::Error => Some(Bound::Const(Linearity::Unr)),
        }
    }

    /// 複合の節点`ty`のKindに効く子の代表。rowの型引数はKindに効かない(docs/spec/types.mdの「row の型引数」)。
    fn kind_children(&self, ty: Ty) -> impl DoubleEndedIterator<Item = Ty> + '_ {
        let (children, effective): (&[Ty], Option<&[bool]>) = match &self.shapes[ty.0 as usize] {
            TyShape::Con(id, args, _) => (args, Some(&self.context.data_kinds[*id].params)),
            TyShape::Tuple(elements) => (elements, None),
            TyShape::Fn { .. } | TyShape::Var(_) | TyShape::Rigid(_) | TyShape::Error => {
                (&[], None)
            }
        };
        children
            .iter()
            .enumerate()
            .filter(move |(index, _)| {
                effective.is_none_or(|params| params.get(*index) == Some(&true))
            })
            .map(|(_, &child)| self.resolve(child))
    }

    /// 表を変えずに、`ty`のKindが定数の`Unr`だと分かるか。Kindに効く子を後順の作業の列でたどり、子を見ずに決まる
    /// 上限がどれも定数の`Unr`なら真である。型変数、rigidな変数、Kindが変数の矢印に着けば偽になる。答えは代表の節点
    /// ごとに呼び手の`memo`に覚えるので、部分を共有する型を何度聞いても、節点ごとに1回しかたどらない。`kind_bound`と
    /// 違って表には新しい変数も覚え書きも作らないので、呼んでも推論の表の変数の番号は変わらない。閉路の上では、開いた
    /// ままの節点を偽と読む。偽は記録を多く作るだけなので、答えを誤っても`Unr`の値を手放し忘れることはない。
    pub fn known_unr(&self, ty: Ty, memo: &mut FxHashMap<Ty, bool>) -> bool {
        let root = self.resolve(ty);
        let mut walk = PostOrder::new(root);
        while let Some(step) = walk.next() {
            match step {
                Step::Enter(node) => {
                    if memo.contains_key(&node) {
                        continue;
                    }
                    match self.leaf_bound(node) {
                        Some(bound) => {
                            memo.insert(node, bound == Bound::Const(Linearity::Unr));
                        }
                        None => {
                            memo.insert(node, false);
                            walk.expand(node, self.kind_children(node));
                        }
                    }
                }
                Step::Leave(node) => {
                    let unr = self.kind_children(node).all(|child| memo[&child]);
                    memo.insert(node, unr);
                }
            }
        }
        memo[&root]
    }

    /// `ty` の Kind が `upper` 以下であること。
    pub fn kind_at_most(&mut self, ty: Ty, upper: Bound<Linearity>) {
        let bound = self.kind_bound(ty);
        self.require_lin(bound, upper);
    }

    /// 解けた後の`ty`のKindが`upper`以下であること。推論の間は型、上限、今の由来を記録するだけで、`solve_kinds`が
    /// 制約にする。未束縛の型変数のKind変数を推論の間に読むと、束ねた型の上限でなく、その変数に足した下限まで
    /// 上限に入り、後で`Unr`の型に決まる値を線形とみなす(docs/spec/types.mdの「推論」)。
    pub fn kind_at_most_when_solved(&mut self, ty: Ty, upper: Bound<Linearity>) {
        if self.solved {
            // 問いは捨てない。捨てると制約を1つ失い、線形な値を何度も使うプログラムを受理しうる
            self.kind_at_most(ty, upper);
        } else {
            self.asks.push((ty, upper, self.kind_origin.clone()));
        }
    }

    /// 本体の型が解けたとして、記録した問いを問うた順に制約にする。閉路のパスと決まらない変数の既定の型の後で、
    /// 使用回数と持ち越しのパスの前に呼ぶ(`check::finish_body`)。
    pub fn solve_kinds(&mut self) {
        self.solved = true;
        for (ty, upper, origin) in std::mem::take(&mut self.asks) {
            let bound = self.kind_bound(ty);
            self.linearity.require(bound, upper, origin);
        }
    }

    /// 持ち越しの制約。値の型の Kind の上限と、`mults` の成分の組ごとに出す。破れない組 (値の側が `Unr`、row の側が
    /// `Never` か `Once`) は出さない (docs/spec/types.md の「推論」)。
    pub fn carry(&mut self, value: Ty, mults: &[Bound<Multiplicity>]) {
        let lin = self.kind_bound(value);
        if lin == Bound::Const(Linearity::Unr) {
            return;
        }
        for &mult in mults {
            if matches!(mult, Bound::Const(Multiplicity::Never | Multiplicity::Once)) {
                continue;
            }
            self.carries.push(Carry {
                lin,
                mult,
                origin: self.kind_origin.clone(),
            });
        }
    }

    /// row の多重度の成分。ラベルごとのエフェクトの多重度と、末尾の row 変数の σ である。
    pub fn row_multiplicities(&self, row: &Row) -> Vec<Bound<Multiplicity>> {
        let mut mults: Vec<Bound<Multiplicity>> = self
            .resolved_labels(row)
            .map(|label| Bound::Const(self.effect_multiplicity(label.effect)))
            .collect();
        if let Tail::Var(var) = self.resolved_tail(row) {
            mults.push(Bound::Var(self.row_multiplicity_var(var)));
        }
        mults
    }

    /// 引数を `arity` 個まで受ける関数の、部分適用のクロージャの線形性。矢印 `i` (0 始まり) のクロージャは、先頭の
    /// `i` 個の引数と `captured` を捕まえるので、その Kind 以上になる (docs/spec/types.md の「関数型」)。捕まえるものの
    /// 上限は1つのjoinに持ち、矢印ごとに広げるので、制約は矢印ごとに高々3つである。返すのは、joinが作った変数を
    /// 作った順に並べたものである。
    pub fn closure_kinds(&mut self, ty: Ty, arity: usize, captured: &[Ty]) -> Vec<KindVar> {
        let mut joins = Vec::new();
        let mut held = None;
        for &value in captured {
            let bound = self.kind_bound(value);
            held = self.join(held, bound, &mut joins);
        }
        let mut current = ty;
        for _ in 0..arity {
            let &TyShape::Fn {
                param, lin, ret, ..
            } = self.shape(current)
            else {
                break;
            };
            if let Some(held) = held {
                self.require_lin(held, arrow_bound(lin));
            }
            let bound = self.kind_bound(param);
            held = self.join(held, bound, &mut joins);
            current = ret;
        }
        joins
    }

    /// 2つの上限のjoin。`Unr`は落とし、等しい上限はそのまま保つ。ほかは新しい変数を作って`joins`に足し、両方を
    /// その変数以下にする。この制約は上に新しい変数を持つので、それだけでは破れない(`Provenance::Join`)。
    fn join(
        &mut self,
        held: Option<Bound<Linearity>>,
        bound: Bound<Linearity>,
        joins: &mut Vec<KindVar>,
    ) -> Option<Bound<Linearity>> {
        match held {
            _ if bound == Bound::Const(Linearity::Unr) => held,
            None => Some(bound),
            Some(held) if held == bound => Some(held),
            Some(held) => {
                let joint = self.linearity.fresh();
                joins.push(joint);
                self.linearity
                    .require(held, Bound::Var(joint), Provenance::Join);
                self.linearity
                    .require(bound, Bound::Var(joint), Provenance::Join);
                Some(Bound::Var(joint))
            }
        }
    }

    /// `ty` に現れる線形性の Kind 変数 (rigid 変数の `μ` と矢印の `m`) を、`keep` を除いて `Unr` 以下にする。操作の
    /// 引数の型に使う。操作は本体を持たないので、節がその引数をどう使うかを操作の型に推論できない。そこで `Unr` に固定し、
    /// 節では引数を何回使ってもよいことにする。エフェクトの型引数 (`keep`) は handle ごとに具体的な型で節を検査するので
    /// 固定しない (docs/spec/effects.md の「handler の意味」)。
    pub fn unrestricted(&mut self, ty: Ty, keep: &[KindVar]) {
        let (lin, _) = self.kind_vars(ty);
        for var in lin.into_iter().filter(|var| !keep.contains(var)) {
            self.require_lin(Bound::Var(var), Bound::Const(Linearity::Unr));
        }
    }

    /// `unr` の Kind 変数を `Unr` 以下に、`lin` の Kind 変数を `Lin` 以上にする。操作の型を節で具体化したときに使う
    /// (`Shape::instantiate_with_effect_args`)。
    pub fn fix_linearity(&mut self, unr: &[KindVar], lin: &[KindVar]) {
        for &var in unr {
            self.require_lin(Bound::Var(var), Bound::Const(Linearity::Unr));
        }
        for &var in lin {
            self.require_lin(Bound::Const(Linearity::Lin), Bound::Var(var));
        }
    }

    /// 多重度の Kind 変数を `Multi` 以上にする。操作ごとの row 変数を節で具体化したときに使う。
    pub fn multiplicity_at_least_multi(&mut self, vars: &[KindVar]) {
        for &var in vars {
            self.require_mult(Bound::Const(Multiplicity::Multi), Bound::Var(var));
        }
    }

    /// `roots` の型に現れる、束縛されていない型変数の代表と、束縛されていない rigid でない row 変数を、現れた順に
    /// 重複なく返す。REPL の入力が、決まらずに残った変数を集めるのに使う
    /// (docs/spec/types.md の「REPL の入力」)。
    pub fn unsolved(&self, roots: impl IntoIterator<Item = Ty>) -> (Vec<Ty>, Vec<RowVar>) {
        let mut vars = Vec::new();
        let mut rows = Vec::new();
        let mut seen_rows = FxHashSet::default();
        let mut work: Vec<Ty> = roots.into_iter().collect();
        let _walk = self.start_walk();
        while let Some(ty) = work.pop() {
            let ty = self.resolve(ty);
            if !self.first_visit(ty) {
                continue;
            }
            let shape = &self.shapes[ty.0 as usize];
            if let TyShape::Var(_) = shape {
                vars.push(ty);
            }
            shape.for_each_child(|child| match child {
                Child::Ty(child) => work.push(child),
                Child::Row(row) => {
                    let row = self.resolve_row(row);
                    if let Tail::Var(tail) = row.tail
                        && !self.is_rigid_row(tail)
                        && seen_rows.insert(tail)
                    {
                        rows.push(tail);
                    }
                    for label in row.labels {
                        work.extend(label.args);
                    }
                }
            });
        }
        (vars, rows)
    }

    /// 型に現れる Kind 変数。線形性 (rigid 変数の `μ` と矢印の `m`) と多重度 (rigid な row 変数の `σ`) に分けて、
    /// 現れた順に重複なく返す。`unrestricted` が `Unr` に固定する変数を集めるのに使う。
    /// `Shape` の番号がこの順に従うことを確かめるテストも使う。
    pub fn kind_vars(&self, ty: Ty) -> (Vec<KindVar>, Vec<KindVar>) {
        let mut lin = Vec::new();
        let mut mult = Vec::new();
        let mut work = vec![ty];
        let _walk = self.start_walk();
        while let Some(ty) = work.pop() {
            // 前から深さ優先でたどるので、2回目に訪れた代表の Kind 変数は1回目にすべて並べてある
            let ty = self.resolve(ty);
            if !self.first_visit(ty) {
                continue;
            }
            let shape = &self.shapes[ty.0 as usize];
            match shape {
                TyShape::Rigid(rigid) => push_unique(&mut lin, self.rigid_linearity(*rigid)),
                TyShape::Fn {
                    param: _,
                    lin: m,
                    row,
                    ret: _,
                } => {
                    if let ArrowLin::Var(v) = m {
                        push_unique(&mut lin, *v);
                    }
                    if let Tail::Var(tail) = self.resolve_row(row).tail
                        && self.is_rigid_row(tail)
                    {
                        push_unique(&mut mult, self.row_multiplicity_var(tail));
                    }
                }
                // `Shape` の番号と同じ順にするため、row の型引数の `σ` は型の型引数より前に並べる (`Closer::close`)
                TyShape::Con(_, _, rows) => {
                    for row in rows {
                        if let Tail::Var(tail) = self.resolve_row(row).tail
                            && self.is_rigid_row(tail)
                        {
                            push_unique(&mut mult, self.row_multiplicity_var(tail));
                        }
                    }
                }
                TyShape::Tuple(_) | TyShape::Var(_) | TyShape::Error => {}
            }
            // 子を前から作業の列に積み、積んだ範囲を裏返す。最初の子から取り出すので、Kind 変数は現れた順に並ぶ
            let first_child = work.len();
            shape.for_each_child(|child| match child {
                Child::Ty(child) => work.push(child),
                Child::Row(row) => {
                    for label in self.resolve_row(row).labels {
                        work.extend(label.args);
                    }
                }
            });
            work[first_child..].reverse();
        }
        (lin, mult)
    }
}

fn push_unique(vars: &mut Vec<KindVar>, var: KindVar) {
    if !vars.contains(&var) {
        vars.push(var);
    }
}
