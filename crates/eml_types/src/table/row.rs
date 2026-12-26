use rustc_hash::FxHashSet;

use super::level::Member;
use super::unify::Meet;
use super::*;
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
    /// 束縛済みの row 変数を展開し、ラベルを1つの並びにまとめる。
    pub fn resolve_row(&self, row: &Row) -> Row {
        Row {
            labels: self.resolved_labels(row).cloned().collect(),
            tail: self.resolved_tail(row),
        }
    }

    /// `resolve_row` のラベルを、並びを作らずに順にたどる。ラベルを読むだけの処理が使う。
    ///
    /// `IO` の失敗は実行の時点で最も近い `try_io` に届くので、row の中に `IO` が何回あっても、どちらの `IO` に届いても
    /// 同じである (docs/spec/effects.md の「健全性」)。extern のエフェクトはエフェクトごとに2つ目以降を落とし、単一化、
    /// 包含、表示のすべてで1つとして扱う。extern のエフェクトは型引数を持たないので、落としても型引数は食い違わない
    /// (docs/spec/types.md の「推論」)
    pub fn resolved_labels<'r>(&'r self, row: &'r Row) -> impl Iterator<Item = &'r Label> + 'r {
        let mut seen: Vec<EffectId> = Vec::new();
        std::iter::successors(Some(row), |row| match row.tail {
            Tail::Var(var) => self.row_vars[self.skip_links(var).0 as usize]
                .binding
                .as_ref(),
            Tail::Closed | Tail::Error => None,
        })
        .flat_map(|row| row.labels.iter())
        .filter(move |label| {
            if !self.context.is_extern_effect(label.effect) {
                return true;
            }
            if seen.contains(&label.effect) {
                return false;
            }
            seen.push(label.effect);
            true
        })
    }

    /// 束縛済みの row 変数を展開した末尾。
    pub fn resolved_tail(&self, row: &Row) -> Tail {
        let mut tail = row.tail;
        while let Tail::Var(var) = tail {
            let var = self.skip_links(var);
            match &self.row_vars[var.0 as usize].binding {
                Some(bound) => tail = bound.tail,
                None => return Tail::Var(var),
            }
        }
        tail
    }

    /// `var`から、ラベルがなく末尾が変数の束縛をたどった先の変数。そうした束縛は次の変数への輪にすぎず、読む側は
    /// 飛ばしてよい。2歩以上たどったら、道のどの変数にも終わりを覚えさせる(`Table::resolve`と同じ理由)。
    fn skip_links(&self, var: RowVar) -> RowVar {
        let mut end = var;
        let mut steps = 0;
        while let Some(next) = self.row_link(end) {
            end = next;
            steps += 1;
        }
        if steps >= 2 {
            let mut node = var;
            while let Some(next) = self.row_link(node) {
                self.row_vars[node.0 as usize].skip.set(Some(end));
                node = next;
            }
        }
        end
    }

    /// row変数`var`の次の1歩。縮めた輪があればその終わりで、なければ輪である束縛の末尾の変数である。
    fn row_link(&self, var: RowVar) -> Option<RowVar> {
        let info = &self.row_vars[var.0 as usize];
        if let Some(end) = info.skip.get() {
            return Some(end);
        }
        match &info.binding {
            Some(Row {
                labels,
                tail: Tail::Var(next),
            }) if labels.is_empty() => Some(*next),
            _ => None,
        }
    }

    /// 束縛されていない rigid でない row 変数を、閉じた空の row `<>` に束縛する。REPL の入力で、決まらずに残った
    /// row を決める (docs/spec/types.md の「REPL の入力」)。
    pub fn close_row(&mut self, var: RowVar) -> Result<(), UnifyError> {
        let open = Row {
            labels: Vec::new(),
            tail: Tail::Var(var),
        };
        self.unify_row(&open, &Row::pure())
    }

    /// 呼び出し先の row `callee` の末尾が束縛のない rigid でない変数で、`keep` に入っていなければ `<>` に閉じる。
    /// `keep` は REPL の `:type` で閉じずに残す row 変数である。末尾だけを読むので、ラベルの型引数は歩かない
    /// (docs/spec/types.md の「呼び出しの包含を解く」)。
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
    pub fn add_labels(&mut self, row: &Row, labels: Vec<Label>) -> Result<bool, UnifyError> {
        let Tail::Var(var) = self.resolved_tail(row) else {
            return Ok(false);
        };
        if labels.is_empty() || self.is_rigid_row(var) {
            return Ok(false);
        }
        let rest = Row {
            labels,
            tail: Tail::Var(self.fresh_row_var()),
        };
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
        let bound = self.bind_row(
            var,
            Row {
                labels: Vec::new(),
                tail: Tail::Var(rigid),
            },
        );
        debug_assert!(bound.is_ok(), "a free row variable takes a rigid tail");
        true
    }

    /// 解決した2つの末尾と、相手の側にないラベルを合わせる。呼び手は、末尾を解決してからここまでに何も束縛しない
    /// (`unify_rows`)。どちらかの末尾が`Error`なら、違いを`Error`が吸う。
    pub(super) fn unify_tails(
        &mut self,
        a: Tail,
        b: Tail,
        only_a: Vec<Label>,
        only_b: Vec<Label>,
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
        only_a: Vec<Label>,
        only_b: Vec<Label>,
    ) -> Result<Meet, UnifyError> {
        match (a, b) {
            // 末尾`Error`は相手の側にしかないラベルを受け入れ、それについては診断を出さない(docs/spec/types.mdの
            // 「エラーの扱い」)。自分の側の既知のラベルは受け入れない。綴り誤りと無関係なエフェクトの誤りを隠さないため。
            // 推論用のrow変数は、型の`unify(Var, Error)`と同じく、相手にしかないラベルと末尾`Error`に束縛する
            (Tail::Error, Tail::Error) => Ok(Meet::Equal),
            (Tail::Error, Tail::Var(y)) if !self.is_rigid_row(y) => self.bind_row(
                y,
                Row {
                    labels: only_a,
                    tail: Tail::Error,
                },
            ),
            (Tail::Var(x), Tail::Error) if !self.is_rigid_row(x) => self.bind_row(
                x,
                Row {
                    labels: only_b,
                    tail: Tail::Error,
                },
            ),
            // 閉じた末尾とrigidな末尾は、相手の側の既知のラベルを受け入れられない
            (Tail::Error, _) if !only_a.is_empty() => Err(missing(&only_a)),
            (_, Tail::Error) if !only_b.is_empty() => Err(missing(&only_b)),
            (Tail::Error, _) | (_, Tail::Error) => Ok(Meet::Equal),
            (Tail::Closed, Tail::Closed) => {
                let mut rest = only_a;
                rest.extend(only_b);
                if rest.is_empty() {
                    Ok(Meet::Equal)
                } else {
                    Err(missing(&rest))
                }
            }
            (Tail::Var(tail), Tail::Closed) => {
                if !only_a.is_empty() {
                    return Err(missing(&only_a));
                }
                self.bind_row(tail, Row::closed(only_b))
            }
            (Tail::Closed, Tail::Var(tail)) => {
                if !only_b.is_empty() {
                    return Err(missing(&only_b));
                }
                self.bind_row(tail, Row::closed(only_a))
            }
            (Tail::Var(x), Tail::Var(y)) if x == y => {
                let mut rest = only_a;
                rest.extend(only_b);
                if rest.is_empty() {
                    Ok(Meet::Equal)
                } else {
                    Err(missing(&rest))
                }
            }
            (Tail::Var(x), Tail::Var(y)) => match (self.is_rigid_row(x), self.is_rigid_row(y)) {
                (false, false) => {
                    let rest = self.fresh_row_var();
                    let first = self.bind_row(
                        x,
                        Row {
                            labels: only_b,
                            tail: Tail::Var(rest),
                        },
                    )?;
                    let second = self.bind_row(
                        y,
                        Row {
                            labels: only_a,
                            tail: Tail::Var(rest),
                        },
                    )?;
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
                    if !only_a.is_empty() {
                        return Err(missing(&only_a));
                    }
                    self.bind_row(
                        x,
                        Row {
                            labels: only_b,
                            tail: Tail::Var(y),
                        },
                    )
                }
                (true, false) => {
                    if !only_b.is_empty() {
                        return Err(missing(&only_b));
                    }
                    self.bind_row(
                        y,
                        Row {
                            labels: only_a,
                            tail: Tail::Var(x),
                        },
                    )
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
        for label in &row.labels {
            self.require_mult(
                Bound::Const(self.effect_multiplicity(label.effect)),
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
                for label in self.resolved_labels(row) {
                    if token == Token::Effect(label.effect) {
                        return true;
                    }
                    work.extend(label.args.iter().map(|&arg| Child::Ty(arg)));
                }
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
    /// 入って届く矢印を開かず、呼び出しごとに背骨の長さの手間をかけないためである (docs/spec/types.md の「推論」)。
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
                Tail::Closed => Row {
                    labels: row.labels,
                    tail: Tail::Var(self.fresh_row_var()),
                },
                Tail::Var(_) | Tail::Error => row,
            };
            ret = self.function_with(param, lin, row, ret);
        }
        ret
    }

    /// 値を読む式の型で、型自身の一番外の矢印が`Lin`でなければ、元の線形性以上の新しいKind変数に替える (規則W)。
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

pub(super) fn missing(labels: &[Label]) -> UnifyError {
    UnifyError::MissingEffects(labels.iter().map(|label| label.effect).collect())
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
