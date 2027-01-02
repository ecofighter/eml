//! 本体の読みが使った関数のrowと型を、解き終えた型の上でもう一度確かめる (docs/spec/types.mdの「呼び出しの包含を解
//! く」)。領域の許しが1つでも失われれば、領域が閉じた後の参照を許しうるので、解いた手順を信じない。一覧は本体の読みが持
//! ち、表は読むだけなので、解く手順は項目を足すことも、除くことも、書き換えることもできない。

use super::*;

/// 本体の読みが使った1つの所。
pub(crate) enum Use {
    /// 呼び出し先の矢印のrowと、今のrow。
    Call(Row, Row),
    /// 型`.0`の値を、型`.1`の所で使った。一番外の矢印の線形性は、違ってよい (`flow_into`)。
    Fit(Ty, Ty),
    /// 背骨の閉じたrowを開いて読んだ値の、元の型と開いた型。
    Open(Ty, Ty),
}

/// 等しいと分かった型の類と、まだ比べていない矢印の線形性の組。1つの本体で共有する。比べて偽になったら、もう使わない。
/// 決まった線形性どうしの食い違いには、型をたどる所でなく、`arrows`を比べる`arrows_agree`で見つかるものがある。
#[derive(Default)]
struct Agreement {
    known: Equal,
    arrows: Vec<(ArrowLin, ArrowLin)>,
}

/// 等しい型の節の類 (union-find)。代表でない節から、同じ類の節へ向かう。解く手順を疑う確認なので、`Classes`は使わない。
#[derive(Default)]
pub(super) struct Equal(FxHashMap<Ty, Ty>);

impl Equal {
    /// 類の代表。通った道を縮める。
    pub(super) fn find(&mut self, mut ty: Ty) -> Ty {
        while let Some(&up) = self.0.get(&ty) {
            if let Some(&top) = self.0.get(&up) {
                self.0.insert(ty, top);
            }
            ty = up;
        }
        ty
    }

    /// 違う2つの代表の類を結ぶ。
    pub(super) fn link(&mut self, a: Ty, b: Ty) {
        self.0.insert(a, b);
    }
}

impl Table<'_> {
    /// 使った所がどれも成り立つと確かめられたか。決まっていない変数は同じ変数とだけ等しく、誤りの跡は何とも等しくない。
    /// 呼び出し先のrowと今のrowは、末尾と領域が決まっていなければならない。`module`が宣言したエフェクトの領域のラベル
    /// は、そのモジュールの本体が取り除ける。
    pub fn uses_hold(&mut self, uses: &[Use], module: eml_hir::ModuleId) -> bool {
        let mut agreement = Agreement::default();
        let holds = uses.iter().all(|item| match item {
            Use::Call(callee, ambient) => {
                let callee = self.without_sets_of(callee, module);
                self.is_solved(&callee)
                    && self.is_solved(ambient)
                    && self.within(&callee, ambient, &mut agreement)
            }
            &Use::Fit(found, expected) => self.fits(found, expected, &mut agreement),
            &Use::Open(closed, opened) => self.opens(closed, opened, &mut agreement),
        });
        self.arrows = agreement.arrows;
        holds
    }

    fn is_solved(&self, row: &Row) -> bool {
        let end = self.resolved_tail(row);
        !matches!(end, Tail::Var(end) if !self.is_rigid_row(end))
            && (row.args().is_empty() && row.tail == Tail::Closed
                || !self.has_open(&self.set_labels(&self.resolve_row(row))))
    }

    fn opens(&self, mut closed: Ty, mut opened: Ty, agreement: &mut Agreement) -> bool {
        while closed != opened {
            let (a, b) = (self.shape(closed), self.shape(opened));
            let (
                TyShape::Fn {
                    param: p,
                    row: r,
                    ret: x,
                    ..
                },
                TyShape::Fn {
                    param: q,
                    row: s,
                    ret: y,
                    ..
                },
            ) = (a, b)
            else {
                return self.resolve(closed) == self.resolve(opened);
            };
            if p != q || !self.within(r, s, agreement) {
                return false;
            }
            (closed, opened) = (*x, *y);
        }
        true
    }

    /// 一番外の矢印の線形性は違ってよいので、外の2つの型を`known`で結んではならない。中の型だけを`equal`に渡す。
    fn fits(&self, a: Ty, b: Ty, agreement: &mut Agreement) -> bool {
        let (a, b) = (self.resolve(a), self.resolve(b));
        if a == b {
            return true;
        }
        match (self.shape(a), self.shape(b)) {
            (
                TyShape::Fn {
                    param: p,
                    row: r,
                    ret: x,
                    ..
                },
                TyShape::Fn {
                    param: q,
                    row: s,
                    ret: y,
                    ..
                },
            ) => {
                let mut pairs = vec![(*p, *q), (*x, *y)];
                (r == s
                    || self
                        .equal_rows(self.resolve_row(r), self.resolve_row(s))
                        .is_some_and(|(r, s)| {
                            pairs.extend(r.args().iter().copied().zip(s.args().iter().copied()));
                            true
                        }))
                    && self.equal(pairs, agreement)
            }
            _ => self.equal(vec![(a, b)], agreement),
        }
    }

    /// 呼び出し先のrow`a`の末尾、領域のラベル、ほかのラベルが、どれも今のrow`b`にあるか。
    fn within(&self, a: &Row, b: &Row, agreement: &mut Agreement) -> bool {
        // 閉じた小さいrowを持つ呼び出しがほとんどなので、書いたものだけで済むなら展開しない
        if a.tail == Tail::Closed
            && a.args().is_empty()
            && self.context.covers(b.effects(), a.effects())
        {
            return true;
        }
        let (a, b) = (self.resolve_row(a), self.resolve_row(b));
        if (a.tail != Tail::Closed && a.tail != b.tail)
            || b.tail == Tail::Error
            || !self.regions_within(&a, &b)
        {
            return false;
        }
        let plain = |row: &Row| self.retain_sets(row, |_, _| false);
        let (a, b) = (plain(&a), plain(&b));
        let mut pairs = Vec::new();
        let mut start = 0;
        for leaf in a.effects().parametric() {
            let own = &a.args()[start..][..leaf.args()];
            let (_, from) = b.effects().find(leaf.facts.key);
            pairs.extend(own.iter().copied().zip(b.args()[from..].iter().copied()));
            start += own.len();
        }
        self.context.covers(b.effects(), a.effects()) && self.equal(pairs, agreement)
    }

    fn regions_within(&self, a: &Row, b: &Row) -> bool {
        if a.args().is_empty() {
            return true;
        }
        let allowed = self.set_labels(b);
        (self.set_labels(a).iter()).all(|label| {
            (allowed.iter())
                .any(|own| own.effect == label.effect && self.same(own.args[0], label.args[0]))
        })
    }

    /// 解決した2つのrowの末尾、許し、ラベルが等しければ、型引数を前から比べるラベル。
    fn equal_rows(&self, a: Row, b: Row) -> Option<(Row, Row)> {
        if a.tail != b.tail
            || a.tail == Tail::Error
            || !self.regions_within(&a, &b)
            || !self.regions_within(&b, &a)
        {
            return None;
        }
        let plain = |row: &Row| self.retain_sets(row, |_, _| false);
        let (a, b) = (plain(&a), plain(&b));
        (a.effects() == b.effects()).then_some((a, b))
    }

    fn equal(&self, pairs: Vec<(Ty, Ty)>, agreement: &mut Agreement) -> bool {
        let Agreement { known, arrows } = agreement;
        self.compare(
            pairs,
            known,
            |a, b| self.equal_rows(self.resolve_row(a), self.resolve_row(b)),
            |a, b| {
                let decided = matches!((a, b), (ArrowLin::Known(_), ArrowLin::Known(_)));
                if a != b && !decided {
                    arrows.push((a, b));
                }
                a == b || !decided
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::test_context;

    /// 組み立て方に番号を付け、同じ番号の型を、子の節を選び直して何度も作る。2つの節の型が等しいのは、番号が等しいとき
    /// ちょうどである。1つの記憶で続けて比べ、答えがいつもそうなることを確かめる。
    #[test]
    fn equal_types_are_the_ones_built_alike() {
        let context = test_context();
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut pick = |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 33) as usize % n
        };
        let (mut equal, mut different) = (0, 0);
        for _ in 0..50 {
            let mut table = Table::new(&context);
            let mut recipes = vec![[0; 3]; 3];
            let mut built = vec![vec![table.int], vec![table.string], vec![table.fresh_var()]];
            for _ in 0..40 {
                let recipe = [pick(4), pick(built.len()), pick(built.len())];
                let id = match pick(3) {
                    0 => recipes
                        .iter()
                        .skip(3)
                        .position(|own| *own == recipe)
                        .map(|at| at + 3),
                    _ if recipes.len() > 3 => Some(3 + pick(recipes.len() - 3)),
                    _ => None,
                };
                let id = id.unwrap_or_else(|| {
                    recipes.push(recipe);
                    built.push(Vec::new());
                    recipes.len() - 1
                });
                let [head, x, y] = recipes[id];
                let [x, y] = [x, y].map(|of| built[of][pick(built[of].len())]);
                let ty = match head {
                    0 => table.tuple(vec![x, y]),
                    head => {
                        let lin = [Linearity::Lin, Linearity::Unr][head / 2 % 2];
                        let effect = [context.cell(), context.ask()][head / 3];
                        let args = vec![x];
                        let row = table.row(vec![Label { effect, args }], Tail::Closed);
                        table.function_with(y, ArrowLin::Known(lin), row, x)
                    }
                };
                built[id].push(ty);
            }
            let mut agreement = Agreement::default();
            for _ in 0..60 {
                let a = pick(built.len());
                let b = if pick(8) == 0 { pick(built.len()) } else { a };
                let [x, y] = [a, b].map(|of| built[of][pick(built[of].len())]);
                assert_eq!(table.equal(vec![(x, y)], &mut agreement), a == b);
                if a == b {
                    equal += usize::from(x != y);
                } else {
                    different += 1;
                    agreement = Agreement::default();
                }
            }
        }
        assert!(equal > 500 && different > 100, "{equal} {different}");
    }
}
