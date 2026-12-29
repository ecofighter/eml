use rustc_hash::FxHashSet;

use super::level::Member;
use super::unify::Meet;
use super::*;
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
    /// ラベルと末尾からrowを作る。同じエフェクトのラベルの順を保つ。externのエフェクトは型引数を持たず、集合が1つに
    /// まとめる。
    pub fn row(&self, mut labels: Vec<Label>, tail: Tail) -> Row {
        let effects = self
            .context
            .collect(labels.iter().map(|label| label.effect));
        labels.sort_by_key(|label| self.context.effects[label.effect].key);
        let args = labels.into_iter().flat_map(|label| label.args).collect();
        EffectRow::new(effects, share(args), tail)
    }

    /// 束縛済みのrow変数を展開したrow。変数ごとに覚えた結果を使うので、ラベルの型引数を写すのは、変数の手前と
    /// 束縛先のどちらにも型引数があるときだけである。
    pub fn resolve_row(&self, row: &Row) -> Row {
        match row.tail {
            Tail::Var(var) if self.row_vars[var.0 as usize].binding.is_some() => {
                self.concat(row, &self.end_of(var))
            }
            _ => row.clone(),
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

    /// `a`のラベルのうち、`b`の同じエフェクトのラベルと前から対にして余ったもの (scoped labels)。
    pub fn missing_from(&self, a: &Row, b: &Row) -> Labels {
        let effects = self.context.minus(a.effects(), b.effects());
        let mut args = Vec::with_capacity(effects.args());
        if !effects.is_empty() && !a.args().is_empty() {
            let mut start = 0;
            for leaf in a.effects().parametric() {
                let arity = leaf.facts.arity;
                let paired = b.effects().count(leaf.facts.key).min(leaf.count);
                let end = start + (leaf.count * arity) as usize;
                args.extend(&a.args()[start + (paired * arity) as usize..end]);
                start = end;
            }
        }
        EffectRow::new(effects, share(args), ())
    }

    /// 2つのrowの同じエフェクトのラベルを前から対にした組のうち、型引数が違うもの。左は`a`である。
    pub(super) fn pairs(&self, a: &Row, b: &Row) -> Vec<(Label, Label)> {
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
            for index in 0..leaf.count.min(other) as usize {
                let left = &a.args()[start + index * arity..][..arity];
                let right = &b.args()[from + index * arity..][..arity];
                if left != right {
                    let label = |args: &[Ty]| Label {
                        effect: leaf.effect,
                        args: args.to_vec(),
                    };
                    pairs.push((label(left), label(right)));
                }
            }
            start += leaf.count as usize * arity;
        }
        pairs
    }

    /// 束縛されていない rigid でない row 変数を、閉じた空の row `<>` に束縛する。REPL の入力で、決まらずに残った
    /// row を決める (docs/spec/types.md の「REPL の入力」)。
    pub fn close_row(&mut self, var: RowVar) -> Result<(), UnifyError> {
        self.unify_row(&Row::end(Tail::Var(var)), &Row::pure())
    }

    /// 呼び出し先のrow `callee`の末尾が束縛のないrigidでない変数で、`keep`に入っていなければ`<>`に閉じる。
    /// `keep`はREPLの`:type`で閉じずに残すrow変数である。末尾だけを読むので、ラベルの型引数は歩かない
    /// (docs/spec/types.mdの「呼び出しの包含を解く」)。
    pub fn close_free_tail(&mut self, callee: &Row, keep: &FxHashSet<RowVar>) {
        let Tail::Var(var) = self.resolved_tail(callee) else {
            return;
        };
        if self.is_rigid_row(var) || keep.contains(&var) {
            return;
        }
        let closed = self.close_row(var);
        debug_assert!(closed.is_ok(), "a free row variable closes");
    }

    /// `row`の末尾が束縛のないrigidでない変数なら、末尾を`labels`と新しい末尾に束縛して`Ok(true)`を返す。閉じた
    /// 末尾、rigidな末尾、`Error`には足せず`Ok(false)`を返し、後の包含の確認が報告する。束ねがラベルの型引数に
    /// 末尾を見つけたら、末尾を閉路のパスが切った閉路と同じく`Error`にして`Err`を返し、呼び出し側が報告する。
    /// 束縛のないまま残すと、包含を解く手順がその末尾を`<>`に閉じ、足りないエフェクトの誤りになるためである。束ねの
    /// 探索が予算を使い切れば束縛は先送りになり、閉路のパスが同じ呼び出しで報告する
    /// (docs/spec/types.mdの「呼び出しの包含を解く」)。
    pub fn add_labels(&mut self, row: &Row, labels: Labels) -> Result<bool, UnifyError> {
        let Tail::Var(var) = self.resolved_tail(row) else {
            return Ok(false);
        };
        if labels.effects().is_empty() || self.is_rigid_row(var) {
            return Ok(false);
        }
        let rest = labels.with_tail(Tail::Var(self.fresh_row_var()));
        if let Err(error) = self.bind_row(var, rest) {
            let cut = self.bind_row(var, Row::error());
            debug_assert!(cut.is_ok(), "a free row variable takes an error tail");
            return Err(error);
        }
        Ok(true)
    }

    /// `ambient` の末尾が束縛のない rigid でない変数なら、その変数を rigid な変数 `rigid` だけを末尾に持つ row に束縛
    /// して `true` を返す。ほかの末尾なら表を変えずに `false` を返す。包含の rigid な末尾の固定点が、ラベルを足し
    /// 終えた今の row を呼び出し先の rigid な変数で閉じるのに使う (docs/spec/types.md の「推論」)。
    pub fn extend_to_rigid(&mut self, ambient: &Row, rigid: RowVar) -> bool {
        let Tail::Var(var) = self.resolved_tail(ambient) else {
            return false;
        };
        if self.is_rigid_row(var) {
            return false;
        }
        let bound = self.bind_row(var, Row::end(Tail::Var(rigid)));
        debug_assert!(bound.is_ok(), "a free row variable takes a rigid tail");
        true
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

    /// 戻り値の側に並ぶ矢印の閉じた row を、新しい row 変数で開く。純粋な関数を、エフェクトを持つ関数型の引数に
    /// 渡せるようにするため (docs/spec/types.md の「推論」)。引数の型の中は開かない。
    pub fn open_spine(&mut self, ty: Ty) -> Ty {
        self.open_spine_prefix(ty, usize::MAX)
    }

    /// `open_spine`を手前の`count`本の矢印に限る。呼び出しは、呼ばれる側の宣言に書いた矢印だけを開く。宣言の型変数に
    /// 入って届く矢印を開かず、呼び出しごとに背骨の長さの手間をかけないためである(docs/spec/types.mdの「推論」)。
    pub fn open_spine_prefix(&mut self, ty: Ty, count: usize) -> Ty {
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
            let row = self.resolve_row(&row);
            let row = match row.tail {
                Tail::Closed => row.with_tail(Tail::Var(self.fresh_row_var())),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::test_context;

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
