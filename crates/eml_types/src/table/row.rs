use super::agree::Equal;
use super::level::Member;
use super::unify::Meet;
use super::*;
use eml_hir::ModuleId;

use crate::effects::share;
use crate::walk::any_preorder;

/// 範囲の外へ出るかを調べる印。`var`の地点のエフェクト、rigidな型の定数 (領域の定数と操作ごとの型変数)、
/// 操作ごとのrigidなrow変数である。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Token {
    Effect(EffectId),
    Rigid(RigidVar),
    Row(RowVar),
}

impl Table<'_> {
    /// ラベルと末尾からrowを作る。同じエフェクトのラベルの順を保つ。型引数のないexternのエフェクトは、集合が1つにまとめ
    /// る。
    pub fn row(&self, mut labels: Vec<Label>, tail: Tail) -> Row {
        let effects = self
            .context
            .collect(labels.iter().map(|label| label.effect));
        labels.sort_by_key(|label| self.context.effects[label.effect].key);
        let args = labels.into_iter().flat_map(|label| label.args).collect();
        EffectRow::new(effects, share(args), tail)
    }

    /// 束縛済みのrow変数を展開し、書いた末尾の変数が持つ許しを足したrow。変数ごとに覚えた結果を使うので、ラベルの
    /// 型引数を写すのは、変数の手前と束縛先のどちらにも型引数があるときだけである。空の領域のラベルは除く
    /// (`Table::empty_region`)。結果の末尾は書いた末尾と別の変数でありうるので、型には書かない。
    pub fn resolve_row(&self, row: &Row) -> Row {
        let permits = match row.tail {
            Tail::Var(var) => &self.row_vars[var.0 as usize].permits,
            Tail::Closed | Tail::Error => return self.without_empty(row.clone()),
        };
        let row = self.expand(row);
        self.without_empty(if permits.effects().is_empty() {
            row
        } else {
            let more = self.only(permits, &row);
            self.concat(&more, &row)
        })
    }

    /// 束縛済みのrow変数を展開したrow。許しは書いたものだけで、末尾の変数のものは足さない。
    pub(super) fn expand(&self, row: &Row) -> Row {
        match self.end(row) {
            Some(end) => self.concat(row, &end),
            None => row.clone(),
        }
    }

    /// 束縛済みの row 変数を展開した末尾。
    pub fn resolved_tail(&self, row: &Row) -> Tail {
        let mut tail = row.tail;
        let mut steps = 0;
        while let Tail::Var(var) = tail {
            match self.known_tail(var) {
                Some(next) => tail = next,
                None => break,
            }
            steps += 1;
        }
        if steps >= 2
            && let Tail::Var(var) = row.tail
        {
            self.end_of(var);
        }
        tail
    }

    /// 束縛した変数の、前に読んだ所の末尾。まだ読んでいなければ束縛の末尾である。
    fn known_tail(&self, var: RowVar) -> Option<Tail> {
        let info = &self.row_vars[var.0 as usize];
        let binding = info.binding.as_ref()?;
        Some(
            info.end
                .borrow()
                .as_ref()
                .map_or(binding.tail, |end| end.tail),
        )
    }

    /// `row`の末尾が束縛した変数なら、その先を解決したrow。
    pub(super) fn end(&self, row: &Row) -> Option<Row> {
        match row.tail {
            Tail::Var(var) if self.row_vars[var.0 as usize].binding.is_some() => {
                Some(self.end_of(var))
            }
            _ => None,
        }
    }

    /// 束縛した変数`var`を解決したrow。道のどの変数にも`end`として覚えさせ、次に読むときは、その末尾の先だけを読む
    /// (`Table::resolve`と同じ理由)。
    fn end_of(&self, var: RowVar) -> Row {
        let mut chain = vec![var];
        while let Some(Tail::Var(next)) = self.known_tail(chain[chain.len() - 1])
            && self.row_vars[next.0 as usize].binding.is_some()
        {
            chain.push(next);
        }
        let known = |var: RowVar| {
            let info = &self.row_vars[var.0 as usize];
            let end = info.end.borrow().clone();
            end.or_else(|| info.binding.clone())
                .expect("a chain is made of bound variables")
        };
        let mut end = known(chain.pop().expect("the chain starts at the variable"));
        while let Some(var) = chain.pop() {
            end = self.concat(&known(var), &end);
            *self.row_vars[var.0 as usize].end.borrow_mut() = Some(end.clone());
        }
        end
    }

    /// `outer`の先頭に`label`を足したrow。handlerの本体のrowである。
    pub fn with_label(&self, label: Label, outer: &Row) -> Row {
        self.concat(&self.row(vec![label], Tail::Closed), outer)
    }

    /// `front`のラベルを`back`のラベルの内側に足したrow。
    pub fn concat<T, U: Copy>(
        &self,
        front: &EffectRow<Ty, T>,
        back: &EffectRow<Ty, U>,
    ) -> EffectRow<Ty, U> {
        let effects = self.context.plus(front.effects(), back.effects());
        let args = match (front.args().is_empty(), back.args().is_empty()) {
            (true, _) => back.shared_args(),
            (_, true) => front.shared_args(),
            _ => {
                // 型引数の短い並びのラベルだけをたどり、長い並びは区間ごと写す。同じエフェクトの型引数は、`front`の
                // ものを前に置く (docs/spec/types.mdの「推論」)
                let (short, long, inner) = if front.args().len() <= back.args().len() {
                    (
                        (front.effects(), front.args()),
                        (back.effects(), back.args()),
                        true,
                    )
                } else {
                    (
                        (back.effects(), back.args()),
                        (front.effects(), front.args()),
                        false,
                    )
                };
                let mut args = Vec::with_capacity(effects.args());
                let (mut read, mut taken) = (0, 0);
                for leaf in short.0.parametric() {
                    let (count, start) = long.0.find(leaf.facts.key);
                    let at = if inner {
                        start
                    } else {
                        start + (count * leaf.facts.arity) as usize
                    };
                    let next = taken + (leaf.count * leaf.facts.arity) as usize;
                    args.extend_from_slice(&long.1[read..at]);
                    args.extend_from_slice(&short.1[taken..next]);
                    (read, taken) = (at, next);
                }
                args.extend_from_slice(&long.1[read..]);
                share(args)
            }
        };
        EffectRow::new(effects, args, back.tail)
    }

    /// 2つのrowを等しくする対と両側の余り (docs/spec/types.mdの「推論」)。同じエフェクトのラベルは、それぞれのrowの
    /// 中の順で前から対にする (scoped labels)。集合のラベルは対にせず、相手にないものを余りにする。対と余りを1度に
    /// 求めるのは、束縛を挟んで別々に求めると食い違いうるためである。
    pub(super) fn match_equal(&self, a: &Row, b: &Row) -> (Pairs, Labels, Labels) {
        (
            self.pairs(a, b),
            self.only_handled(a, b),
            self.only_handled(b, a),
        )
    }

    /// `a`のラベルのうち、`b`と対にならないもの。許しは数えない。
    pub(super) fn only_handled(&self, a: &Row, b: &Row) -> Labels {
        self.handled(&self.only(a, b))
    }

    /// `row`から許しを除いたもの。
    pub(super) fn handled<T: Copy>(&self, row: &EffectRow<Ty, T>) -> EffectRow<Ty, T> {
        if row.effects().permits() == 0 {
            return row.clone();
        }
        let row = match row.args() {
            [] => row.clone(),
            _ => self.retain_sets(row, |_, _| false),
        };
        EffectRow::new(
            self.context.handled(row.effects()),
            row.shared_args(),
            row.tail,
        )
    }

    /// `row`の許しだけ。
    pub(super) fn permitted<T>(&self, row: &EffectRow<Ty, T>) -> Labels {
        let effects = self.context.permitted(row.effects());
        let args = match row.args() {
            [] => Vec::new(),
            _ => self
                .set_labels(row)
                .into_iter()
                .flat_map(|l| l.args)
                .collect(),
        };
        EffectRow::new(effects, share(args), ())
    }

    /// 2つのrowの同じエフェクトのラベルを前から対にした組のうち、型引数が違うもの。左は`a`である。
    pub(super) fn pairs(&self, a: &Row, b: &Row) -> Pairs {
        let mut pairs = Vec::new();
        if a.args().is_empty()
            || b.args().is_empty()
            || (a.args() == b.args() && a.effects() == b.effects())
        {
            return pairs;
        }
        let mut start = 0;
        for leaf in a.effects().parametric() {
            let arity = leaf.facts.arity as usize;
            let (other, from) = b.effects().find(leaf.facts.key);
            let left = &a.args()[start..][..leaf.args()];
            let right = &b.args()[from..][..other as usize * arity];
            start += left.len();
            if leaf.facts.is_set() {
                continue;
            }
            for (left, right) in left.chunks(arity).zip(right.chunks(arity)) {
                if left != right {
                    let label = |args: &[Ty]| Label {
                        effect: leaf.effect,
                        args: args.to_vec(),
                    };
                    pairs.push((label(left), label(right)));
                }
            }
        }
        pairs
    }

    /// `a`のラベルのうち、`b`の同じエフェクトのラベルと前から対にして余ったもの。集合のラベルは、同じ領域のラベルが`b`
    /// にないものである。
    pub(super) fn only<T, U>(&self, a: &EffectRow<Ty, T>, b: &EffectRow<Ty, U>) -> Labels {
        let mut effects = self.context.minus(a.effects(), b.effects());
        if a.args().is_empty() {
            return EffectRow::new(effects, share(Vec::new()), ());
        }
        let mut args = Vec::with_capacity(effects.args());
        let mut start = 0;
        for leaf in a.effects().parametric() {
            let own = &a.args()[start..][..leaf.args()];
            start += own.len();
            let (other, from) = b.effects().find(leaf.facts.key);
            if leaf.facts.is_set() {
                let only = self.unmatched(own, &b.args()[from..][..other as usize]);
                if effects.count(leaf.facts.key) != only.len() as u32 {
                    effects = self.context.with_count(&effects, leaf, only.len() as u32);
                }
                args.extend(only);
            } else {
                let paired = other.min(leaf.count) * leaf.facts.arity;
                args.extend(&own[paired as usize..]);
            }
        }
        EffectRow::new(effects, share(args), ())
    }

    /// 集合`own`の要素のうち、`other`にないもの。`Error`はどの要素とも合う。
    fn unmatched(&self, own: &[Ty], other: &[Ty]) -> Vec<Ty> {
        let error = |ty: Ty| matches!(self.shape(ty), TyShape::Error);
        let mut only: Vec<Ty> = Vec::new();
        if other.iter().any(|&ty| error(ty)) {
            return only;
        }
        for &x in own {
            if !error(x) && !other.iter().chain(&only).any(|&y| self.same(x, y)) {
                only.push(x);
            }
        }
        only
    }

    /// 2つの型が、束縛を変えずに等しいか。同じ節なら中を見ない。書いた型の領域は型変数だけだが、`data`かクラスの型引数
    /// を通ると、別の節にある同じ型になりうる (docs/spec/types.mdの「許しのラベルを決める」)。誤りのないプログラムの領域は、
    /// 変数か定数か空の領域で、中にrowを持たない (`check_regions`)。だから、そのプログラムでは下のrowの比較に届かない。
    pub(super) fn same(&self, a: Ty, b: Ty) -> bool {
        let rows = |x: &Row, y: &Row| {
            let (x, y) = (self.row_in_region(x), self.row_in_region(y));
            (x.effects() == y.effects() && x.tail == y.tail).then_some((x, y))
        };
        self.compare(vec![(a, b)], &mut Equal::default(), rows, |x, y| x == y)
    }

    /// 領域の型の中のrowを解決したもの。`resolve_row`は領域を`same`で比べて同じ許しを1つにまとめるので、ここで使うと、
    /// 型の深さだけ再帰する。まとめるのは同じ節の領域だけにする。まとめ残した2つのrowは、等しくないと答える。
    fn row_in_region(&self, row: &Row) -> Row {
        let permits = match row.tail {
            Tail::Var(var) => &self.row_vars[var.0 as usize].permits,
            Tail::Closed | Tail::Error => return self.without_empty(row.clone()),
        };
        let row = self.expand(row);
        let held = self.set_labels(&row);
        let more = self.retain_sets(permits, |effect, region| {
            !(held.iter()).any(|label| {
                label.effect == effect && self.resolve(label.args[0]) == self.resolve(region)
            })
        });
        self.without_empty(self.concat(&more, &row))
    }

    /// 型の組`work`が、束縛を変えずにどれも等しいか。`rows`は2つのrowを解決して比べ、等しければ、型引数を前から比べる
    /// ラベルを返す。`arrows`は矢印の線形性を比べる。`known`の同じ類にある2つの節は、等しいと分かっているので見ない。組で
    /// なく類を覚えるのは、共有の仕方が違う2つの型では、組の数が節の数より速く増えるためである。頭とrowを比べてから結ぶ
    /// が、子はその後で比べる。だから、偽を返した後の`known`を使ってはならない。
    pub(super) fn compare(
        &self,
        mut work: Vec<(Ty, Ty)>,
        known: &mut Equal,
        rows: impl Fn(&Row, &Row) -> Option<(Row, Row)>,
        mut arrows: impl FnMut(ArrowLin, ArrowLin) -> bool,
    ) -> bool {
        while let Some((a, b)) = work.pop() {
            let (a, b) = (self.resolve(a), self.resolve(b));
            if a == b {
                continue;
            }
            let classes = (known.find(a), known.find(b));
            if classes.0 == classes.1 {
                continue;
            }
            let heads = match (self.shape(a), self.shape(b)) {
                (TyShape::Con(x, ..), TyShape::Con(y, ..)) => x == y,
                (TyShape::Tuple(xs), TyShape::Tuple(ys)) => xs.len() == ys.len(),
                (TyShape::Fn { lin: x, .. }, TyShape::Fn { lin: y, .. }) => arrows(*x, *y),
                _ => false,
            };
            if !heads {
                return false;
            }
            let (mut left, mut right) = ((Vec::new(), Vec::new()), (Vec::new(), Vec::new()));
            for (ty, (types, own)) in [(a, &mut left), (b, &mut right)] {
                self.shape(ty).for_each_child(|child| match child {
                    Child::Ty(ty) => types.push(ty),
                    Child::Row(row) => own.push(row),
                });
            }
            for (x, y) in left.1.into_iter().zip(right.1) {
                let Some((x, y)) = rows(x, y) else {
                    return false;
                };
                work.extend(x.args().iter().copied().zip(y.args().iter().copied()));
            }
            known.link(classes.0, classes.1);
            work.extend(left.0.into_iter().zip(right.0));
        }
        true
    }

    /// 書いた`row`から、`module`が宣言したエフェクトの集合のラベルを除いたもの。
    pub fn without_sets_of(&self, row: &Row, module: ModuleId) -> Row {
        if row.args().is_empty() {
            return row.clone();
        }
        self.retain_sets(row, |effect, _| effect.module != module)
    }

    /// 集合のラベル。型引数のないラベルはたどらない。足りないエフェクトの多い本体では、呼び出しごとにここへ来るためであ
    /// る。
    pub fn set_labels<T>(&self, row: &EffectRow<Ty, T>) -> Vec<Label> {
        row.parametric()
            .filter(|&(effect, _)| self.context.effects[effect].is_set())
            .map(|(effect, args)| Label {
                effect,
                args: args.to_vec(),
            })
            .collect()
    }

    /// 束縛されていないrigidでないrow変数のラベルを、ここまでにする。許しは変えない。呼び出しの包含と、REPLの入力で
    /// 決まらずに残ったrowが使う (docs/spec/types.mdの「REPL の入力」)。
    pub fn close_row(&mut self, var: RowVar) {
        let closed = self.bind_row(var, Row::pure());
        debug_assert!(closed.is_ok(), "a free row variable closes");
    }

    /// 解決した2つの末尾と、相手の側にないラベルを合わせる。呼び手は、末尾を解決してからここまでに何も束縛しない
    /// (`unify_rows`)。どちらかの末尾が`Error`なら、違いを`Error`が吸う。
    pub(super) fn unify_tails(
        &mut self,
        a: Tail,
        b: Tail,
        only_a: Labels,
        only_b: Labels,
    ) -> Result<Meet, UnifyError> {
        let absorbed = if a == Tail::Error || b == Tail::Error {
            Meet::Absorbed
        } else {
            Meet::Equal
        };
        self.match_tails(a, b, only_a, only_b)
            .map(|meet| meet.max(absorbed))
    }

    fn match_tails(
        &mut self,
        a: Tail,
        b: Tail,
        only_a: Labels,
        only_b: Labels,
    ) -> Result<Meet, UnifyError> {
        match (a, b) {
            // 末尾`Error`は相手の側にしかないラベルを受け入れ、それについては診断を出さない(docs/spec/types.mdの
            // 「エラーの扱い」)。自分の側の既知のラベルは受け入れない。綴り誤りと無関係なエフェクトの誤りを隠さないため。
            // 推論用のrow変数は、型の`unify(Var, Error)`と同じく、相手にしかないラベルと末尾`Error`に束縛する
            (Tail::Error, Tail::Error) => Ok(Meet::Equal),
            (Tail::Error, Tail::Var(y)) if !self.is_rigid_row(y) => {
                self.bind_row(y, only_a.with_tail(Tail::Error))
            }
            (Tail::Var(x), Tail::Error) if !self.is_rigid_row(x) => {
                self.bind_row(x, only_b.with_tail(Tail::Error))
            }
            // 閉じた末尾とrigidな末尾は、相手の側の既知のラベルを受け入れられない
            (Tail::Error, _) if !only_a.effects().is_empty() => Err(missing(&only_a)),
            (_, Tail::Error) if !only_b.effects().is_empty() => Err(missing(&only_b)),
            (Tail::Error, _) | (_, Tail::Error) => Ok(Meet::Equal),
            (Tail::Closed, Tail::Closed) => {
                if only_a.effects().is_empty() && only_b.effects().is_empty() {
                    Ok(Meet::Equal)
                } else {
                    Err(missing(&self.concat(&only_a, &only_b)))
                }
            }
            (Tail::Var(tail), Tail::Closed) => {
                if !only_a.effects().is_empty() {
                    return Err(missing(&only_a));
                }
                self.bind_row(tail, only_b.with_tail(Tail::Closed))
            }
            (Tail::Closed, Tail::Var(tail)) => {
                if !only_b.effects().is_empty() {
                    return Err(missing(&only_b));
                }
                self.bind_row(tail, only_a.with_tail(Tail::Closed))
            }
            (Tail::Var(x), Tail::Var(y)) if x == y => {
                if only_a.effects().is_empty() && only_b.effects().is_empty() {
                    Ok(Meet::Equal)
                } else {
                    Err(missing(&self.concat(&only_a, &only_b)))
                }
            }
            (Tail::Var(x), Tail::Var(y)) => match (self.is_rigid_row(x), self.is_rigid_row(y)) {
                (false, false) => {
                    let rest = self.fresh_row_var();
                    let first = self.bind_row(x, only_b.with_tail(Tail::Var(rest)))?;
                    let second = self.bind_row(y, only_a.with_tail(Tail::Var(rest)))?;
                    let meet = first.max(second);
                    // 脱出した側は`<| Error>`になったので、相手の残りも誤りの跡にする。開いたまま残すと、同じ組の
                    // 2度目の単一化がそれを束縛し、組を覚えて飛ばせなくなる(`unify.rs`の3.と5.)
                    if meet == Meet::Absorbed {
                        self.bind_row(rest, Row::error())?;
                    }
                    Ok(meet)
                }
                // rigidな側は束縛できないので、推論用の側に残りを入れる
                (false, true) => {
                    if !only_a.effects().is_empty() {
                        return Err(missing(&only_a));
                    }
                    self.bind_row(x, only_b.with_tail(Tail::Var(y)))
                }
                (true, false) => {
                    if !only_b.effects().is_empty() {
                        return Err(missing(&only_b));
                    }
                    self.bind_row(y, only_a.with_tail(Tail::Var(x)))
                }
                (true, true) => Err(UnifyError::Mismatch),
            },
        }
    }

    /// row変数に入る操作は、そのKind `Row<σ>`の上限`σ`を超えてはならない (docs/spec/types.md)。範囲を持つ定数は
    /// `bind_var`と同じく扱う。
    pub(super) fn bind_row(&mut self, var: RowVar, row: Row) -> Result<Meet, UnifyError> {
        if self.is_rigid_row(var) {
            return Err(UnifyError::Mismatch);
        }
        let checked = self.escape_checked(Binding::Row(var, row))?;
        let row = checked.binding.row();
        let sigma = self.row_vars[var.0 as usize].multiplicity;
        if !row.effects().is_empty() {
            self.require_mult(
                Bound::Const(row.effects().multiplicity()),
                Bound::Var(sigma),
            );
        }
        if let Tail::Var(tail) = row.tail {
            let inner = self.row_vars[tail.0 as usize].multiplicity;
            self.require_mult(Bound::Var(inner), Bound::Var(sigma));
        }
        let binding = &mut self.row_vars[var.0 as usize].binding;
        // `bind_var`と同じく、上書きは等式を失い、健全さを壊す
        assert!(binding.is_none(), "a row variable bound twice");
        *binding = Some(row);
        self.wake(var);
        self.binds += 1;
        self.suspect(Member::Row(var), checked.unchecked);
        Ok(checked.meet)
    }

    /// `token`が型`ty`の中に現れるか。エフェクトはラベルとしてrowの中に、rigidな定数は型の節点として現れ、
    /// ラベルの型引数の中までたどる。`var`の地点のエフェクトと領域の定数が範囲の外へ出るかを調べる
    /// (docs/spec/types.mdの「範囲の外へ出る閉包」)。
    pub(crate) fn token_occurs(&self, token: Token, ty: Ty) -> bool {
        let _walk = self.start_walk();
        self.token_occurs_within(token, Child::Ty(ty))
    }

    /// `token_occurs`と同じ判定をラベル1つに対してする。
    pub(crate) fn label_carries(&self, token: Token, label: &Label) -> bool {
        let _walk = self.start_walk();
        token == Token::Effect(label.effect)
            || label
                .args
                .iter()
                .any(|&arg| self.token_occurs_within(token, Child::Ty(arg)))
    }

    /// 2回目に訪れた代表は調べ終えているので下らない。rigidの判定は訪れの印より前に置く。
    /// rowでは、末尾が`token`のrow変数そのものか、ラベルが`token`を持つかを見る。
    fn token_occurs_within(&self, token: Token, root: Child<'_>) -> bool {
        any_preorder(root, |node, work| match node {
            Child::Row(row) => {
                if matches!(
                    (token, self.resolved_tail(row)),
                    (Token::Row(wanted), Tail::Var(tail)) if wanted == tail
                ) {
                    return true;
                }
                let row = self.resolve_row(row);
                if row
                    .effects()
                    .scoped()
                    .any(|leaf| token == Token::Effect(leaf.effect))
                {
                    return true;
                }
                work.extend(row.args().iter().map(|&arg| Child::Ty(arg)));
                false
            }
            Child::Ty(ty) => {
                let ty = self.resolve(ty);
                if let (Token::Rigid(wanted), TyShape::Rigid(found)) =
                    (token, &self.shapes[ty.0 as usize])
                    && wanted == *found
                {
                    return true;
                }
                if self.first_visit(ty) {
                    self.shapes[ty.0 as usize].for_each_child(|child| work.push(child));
                }
                false
            }
        })
    }

    /// 戻り値の側に並ぶ矢印の数。具体化した直後の型は型変数で止まるので、宣言に書いた矢印の数になる。
    pub fn spine_len(&self, ty: Ty) -> usize {
        let mut len = 0;
        let mut ret = ty;
        while let &TyShape::Fn { ret: next, .. } = self.shape(ret) {
            len += 1;
            ret = next;
        }
        len
    }

    /// 戻り値の側に並ぶ矢印のうち手前の`count`本の閉じたrowを、新しいrow変数で開く。純粋な関数を、エフェクトを持つ
    /// 関数型の引数に渡せるようにするためである (docs/spec/types.mdの「推論」)。引数の型の中は開かない。呼び出しは、
    /// 呼ばれる側の宣言に書いた矢印だけを開く。宣言の型変数に入って届く矢印を開かず、呼び出しごとに背骨の長さの手間を
    /// かけないためである。
    pub fn open_spine_prefix(&mut self, ty: Ty, count: usize) -> Ty {
        self.asked += 1;
        let mut arrows = Vec::new();
        let mut ret = ty;
        {
            let _walk = self.start_walk();
            // 閉路のある型では、集めた矢印に戻った所で背骨を終える
            while arrows.len() < count
                && let TyShape::Fn {
                    param,
                    lin,
                    row,
                    ret: next,
                } = self.shape(ret)
                && self.first_visit(self.resolve(ret))
            {
                arrows.push((*param, *lin, row.clone()));
                ret = *next;
            }
        }
        // 内側の矢印から組み直す。新しいrow変数の番号はこの順で決まる
        for (param, lin, row) in arrows.into_iter().rev() {
            let ended = self.expand(&row);
            let row = match ended.tail {
                Tail::Closed => {
                    let opened = ended.with_tail(Tail::Var(self.fresh_row_var()));
                    self.open_read(&row, &opened);
                    opened
                }
                Tail::Var(_) | Tail::Error => row,
            };
            ret = self.function_with(param, lin, row, ret);
        }
        ret
    }

    /// 値を読む式の型で、型自身の一番外の矢印が`Lin`でなければ、元の線形性以上の新しいKind変数に替える(規則W)。
    /// 型構成子の引数と組の要素は見ない。読みを型の幅によらない手間で済ませるためである
    /// (docs/spec/types.mdの「値を読む式の矢印の線形性」)。
    pub fn widen_outer_lin(&mut self, ty: Ty) -> Ty {
        let ty = self.resolve(ty);
        // 形の写しは矢印と分かってから作る。幅の広いタプルを丸ごと写すと、読むたびに幅の手間がかかる
        let TyShape::Fn {
            param,
            lin,
            row,
            ret,
        } = self.shape(ty)
        else {
            return ty;
        };
        if *lin == ArrowLin::Known(Linearity::Lin) {
            return ty;
        }
        let (param, lin, row, ret) = (*param, *lin, row.clone(), *ret);
        let fresh = self.fresh_arrow_lin();
        self.require_lin(arrow_bound(lin), arrow_bound(fresh));
        self.function_with(param, fresh, row, ret)
    }

    /// `found` を `expected` に流し込む (規則 F)。`found` が未決の変数で `expected` が関数型なら、一番外側の矢印だけを
    /// `expected` 以下の新しい Kind 変数にした写しに決める。型の分からない値を `once` の位置へ先に渡し、後から呼んでも
    /// 通すためである。それ以外は単一化と同じ (docs/spec/types.md の「値を読む式の矢印の線形性」)。
    pub fn flow_into(&mut self, found: Ty, expected: Ty) -> Result<(), UnifyError> {
        let (found, expected) = (self.resolve(found), self.resolve(expected));
        // 形は参照で確かめ、写すのは矢印の4つの欄だけにする
        if let (
            TyShape::Var(_),
            TyShape::Fn {
                param,
                lin,
                row,
                ret,
            },
        ) = (self.shape(found), self.shape(expected))
        {
            let (param, lin, row, ret) = (*param, *lin, row.clone(), *ret);
            let fresh = self.fresh_arrow_lin();
            self.require_lin(arrow_bound(fresh), arrow_bound(lin));
            let copy = self.function_with(param, fresh, row, ret);
            return self.unify(found, copy);
        }
        self.unify(found, expected)
    }
}

pub(super) fn arrow_bound(lin: ArrowLin) -> Bound<Linearity> {
    match lin {
        ArrowLin::Known(known) => Bound::Const(known),
        ArrowLin::Var(var) => Bound::Var(var),
    }
}

pub(super) fn missing(labels: &Labels) -> UnifyError {
    UnifyError::MissingEffects(labels.effects().clone())
}

/// 型引数を合わせるラベルの対。
pub(super) type Pairs = Vec<(Label, Label)>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::test_context;

    /// `same`は、別の節にある型を引数、row、末尾まで比べ、束縛のない変数は自分とだけ等しい。違う領域を等しいとみなす
    /// と、足りないラベルを見落とす。
    #[test]
    fn same_compares_types_of_different_nodes_to_the_leaves() {
        let context = test_context();
        let mut table = Table::new(&context);
        let (int, string) = (table.int, table.string);
        let list = |table: &mut Table, ty| {
            let list = table.lang.list;
            table.alloc(TyShape::Con(list, vec![ty], Vec::new()))
        };
        let function = |table: &mut Table, arg, tail| {
            let effects = context.collect([context.cell()]);
            table.function(int, EffectRow::new(effects, share(vec![arg]), tail), int)
        };
        let (first, second) = (list(&mut table, int), list(&mut table, int));
        let strings = list(&mut table, string);
        assert!(table.same(first, second));
        assert!(!table.same(first, strings));
        let nested = [first, second, strings].map(|ty| list(&mut table, ty));
        assert!(table.same(nested[0], nested[1]));
        assert!(!table.same(nested[0], nested[2]));
        let rows = [first, second, strings].map(|ty| function(&mut table, ty, Tail::Closed));
        assert!(table.same(rows[0], rows[1]));
        assert!(!table.same(rows[0], rows[2]));
        let tail = Tail::Var(table.fresh_row_var());
        let open = function(&mut table, first, tail);
        assert!(!table.same(rows[0], open));
        let (x, y) = (table.fresh_var(), table.fresh_var());
        assert!(table.same(x, x));
        assert!(!table.same(x, y));
        assert_eq!(table.unify(x, strings), Ok(()));
        assert!(table.same(x, strings));
    }

    // 正しい単一化は束縛のない変数だけを渡すので、公開の関数からは確かめられない
    #[test]
    #[should_panic(expected = "a row variable bound twice")]
    fn binding_a_row_variable_twice_panics() {
        let context = test_context();
        let mut table = Table::new(&context);
        let var = table.fresh_row_var();
        assert!(table.bind_row(var, Row::pure()).is_ok());
        let _ = table.bind_row(var, Row::pure());
    }
}
