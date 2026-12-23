//! 範囲を持つ定数の深さ (docs/spec/types.mdの「範囲の外へ出る閉包」)。`var`の地点のエフェクト、領域の定数、節の操作の
//! 型変数とrow変数は、どれもその範囲の中の深さを持つ。推論の変数を束縛するとき、束縛する型かrowをoccursの検査と
//! 一緒にたどる。変数より深い束縛のない変数は変数の深さまで下げ、変数より深い定数は脱出として記録する。束縛は
//! `bind_var`と`bind_row`の2つだけなので、範囲の外から見える型はどれも、この走査を通って範囲の中の定数を受け取る。

use crate::kind::Span;
use crate::walk::{PostOrder, Step, any_preorder};

use super::unify::Meet;
use super::*;

/// 束縛する変数と、束縛しようとした型かrow。
#[derive(Debug, Clone)]
pub(crate) enum Binding {
    Ty(TyVar, Ty),
    Row(RowVar, Row),
}

impl Binding {
    pub(super) fn ty(self) -> Ty {
        let Binding::Ty(_, ty) = self else {
            unreachable!("the binding was made for a type variable")
        };
        ty
    }

    pub(super) fn row(self) -> Row {
        let Binding::Row(_, row) = self else {
            unreachable!("the binding was made for a row variable")
        };
        row
    }
}

/// 束縛の走査が見つけた脱出。`span`は、そのとき表に置いてあった由来の位置で、ないこともある。
#[derive(Debug, Clone)]
pub(crate) struct Escape {
    pub token: Token,
    pub span: Option<Span>,
    pub binding: Binding,
}

/// 束縛の走査の状態。`binder`がoccursの検査で探す変数、`level`がその変数の深さである。
struct LevelWalk<'t, 'c> {
    table: &'t Table<'c>,
    binder: &'t Binding,
    level: u32,
    escaped: Vec<Token>,
}

impl LevelWalk<'_, '_> {
    fn escape(&mut self, token: Token) {
        if !self.escaped.contains(&token) {
            self.escaped.push(token);
        }
    }

    /// `ty`の中に束縛する変数があれば真を返す。`occurs_in`と同じく、2回目に訪れた代表はたどり終えている。
    fn ty(&mut self, ty: Ty) -> bool {
        let table = self.table;
        let ty = table.resolve(ty);
        match &table.shapes[ty.0 as usize] {
            TyShape::Var(var) => {
                if matches!(self.binder, Binding::Ty(binder, _) if *binder == *var) {
                    return true;
                }
                let level = &table.ty_vars[var.0 as usize].level;
                level.set(level.get().min(self.level));
                return false;
            }
            TyShape::Rigid(rigid) => {
                if table.rigids[rigid.0 as usize].level > self.level {
                    self.escape(Token::Rigid(*rigid));
                }
                return false;
            }
            _ => {}
        }
        if !table.first_visit(ty) {
            return false;
        }
        table.shapes[ty.0 as usize].any_child(|child| match child {
            Child::Ty(child) => self.ty(child),
            Child::Row(row) => self.row(row),
        })
    }

    /// 束縛済みの末尾をたどり、ラベルを並んだ順に見る。`resolved_labels`と違って、externのエフェクトの2つ目以降も見る。
    /// externのエフェクトは型引数も範囲も持たないので、答えは変わらない。重複を落とす確認を、束縛のたびに払わずに済む。
    fn row(&mut self, row: &Row) -> bool {
        let table = self.table;
        let mut row = row;
        loop {
            for label in &row.labels {
                if table
                    .effect_levels
                    .get(&label.effect)
                    .is_some_and(|&level| level > self.level)
                {
                    self.escape(Token::Effect(label.effect));
                }
                if label.args.iter().any(|&arg| self.ty(arg)) {
                    return true;
                }
            }
            let Tail::Var(tail) = row.tail else {
                return false;
            };
            let info = &table.row_vars[tail.0 as usize];
            if let Some(bound) = &info.binding {
                row = bound;
                continue;
            }
            if matches!(self.binder, Binding::Row(binder, _) if *binder == tail) {
                return true;
            }
            if info.rigid.is_some() {
                if info.level.get() > self.level {
                    self.escape(Token::Row(tail));
                }
            } else {
                info.level.set(info.level.get().min(self.level));
            }
            return false;
        }
    }
}

impl Table<'_> {
    /// `binding`の束縛を確かめ、実際に束縛する型かrowと、定数を消したかを返す。束縛する変数が中に現れれば`Occurs`を返す。変数より
    /// 深い定数があれば、脱出を記録し、その定数を誤りの跡に置き換えて返す。定数のほかの部分は残すので、推論は続き、
    /// 脱出の後の診断は誤りの跡からは出ない(docs/spec/types.mdの「範囲の外へ出る閉包」)。
    pub(super) fn escape_checked(
        &mut self,
        binding: Binding,
    ) -> Result<(Binding, Meet), UnifyError> {
        let escaped = self.check_binding(&binding)?;
        if escaped.is_empty() {
            return Ok((binding, Meet::Equal));
        }
        let scrubbed = match &binding {
            Binding::Ty(var, ty) => Binding::Ty(*var, self.scrub(*ty, &escaped)),
            Binding::Row(var, row) => Binding::Row(*var, self.scrub_row(row, &escaped)),
        };
        self.record_escapes(escaped, binding);
        Ok((scrubbed, Meet::Scrubbed))
    }

    /// `ty`の中の`tokens`を誤りの跡に置き換える。型の定数は`Error`にする。rowでは、定数を持つラベル (`var`の
    /// エフェクトか、型引数に定数を持つもの) を取り除き、そのrowの末尾を`Tail::Error`にする。末尾が定数のrowも
    /// 同じである。取り除いたラベルの先で起きることは分からないので、範囲の外の呼び出しはそれを足りないエフェクト
    /// として報告しない。残したラベルは報告する。定数を持たない部分は同じ`Ty`のまま使う。
    pub(super) fn scrub(&mut self, ty: Ty, tokens: &[Token]) -> Ty {
        // 覚え書きは代表ごとに置き換えた型を持つ。`None`は下に定数がなく、そのまま使う型である。下る前に`None`を
        // 置くので、閉路のある型でも終わる
        let mut done: FxHashMap<Ty, Option<Ty>> = FxHashMap::default();
        let mut walk = PostOrder::new(self.resolve(ty));
        let mut children = Vec::new();
        while let Some(step) = walk.next() {
            match step {
                Step::Enter(ty) => {
                    if done.contains_key(&ty) {
                        continue;
                    }
                    done.insert(ty, None);
                    // ラベルが定数を持つかは型引数の結果で分かるので、型引数も子にする
                    self.shapes[ty.0 as usize].for_each_child(|child| match child {
                        Child::Ty(child) => children.push(self.resolve(child)),
                        Child::Row(row) => children.extend(
                            self.resolved_labels(row)
                                .flat_map(|label| &label.args)
                                .map(|&arg| self.resolve(arg)),
                        ),
                    });
                    walk.expand(ty, children.drain(..));
                }
                Step::Leave(ty) => {
                    if let Some(shape) = self.scrubbed_shape(ty, tokens, &done) {
                        let scrubbed = match shape {
                            TyShape::Rigid(_) => self.error,
                            shape => self.alloc(shape),
                        };
                        done.insert(ty, Some(scrubbed));
                    }
                }
            }
        }
        let ty = self.resolve(ty);
        done[&ty].unwrap_or(ty)
    }

    /// 代表`ty`が定数を持つなら、子を`done`の結果に替えた形を返す。定数そのものはその形を返し、呼び出し元が
    /// `Error`にする。
    fn scrubbed_shape(
        &self,
        ty: Ty,
        tokens: &[Token],
        done: &FxHashMap<Ty, Option<Ty>>,
    ) -> Option<TyShape> {
        let scrubbed = |ty: Ty| done.get(&self.resolve(ty)).copied().flatten();
        let replaced = |ty: Ty| scrubbed(ty).unwrap_or_else(|| self.resolve(ty));
        let carries = |label: &Label| {
            tokens.contains(&Token::Effect(label.effect))
                || label.args.iter().any(|&arg| scrubbed(arg).is_some())
        };
        let shape = &self.shapes[ty.0 as usize];
        let mut carried =
            matches!(shape, TyShape::Rigid(rigid) if tokens.contains(&Token::Rigid(*rigid)));
        shape.for_each_child(|child| {
            carried |= match child {
                Child::Ty(child) => scrubbed(child).is_some(),
                Child::Row(row) => {
                    matches!(
                        self.resolved_tail(row),
                        Tail::Var(var) if tokens.contains(&Token::Row(var))
                    ) || self.resolved_labels(row).any(carries)
                }
            }
        });
        if !carried {
            return None;
        }
        let row = |row: &Row| self.scrubbed_row(row, tokens, carries);
        Some(match shape {
            TyShape::Con(def, args, rows) => TyShape::Con(
                *def,
                args.iter().map(|&arg| replaced(arg)).collect(),
                rows.iter().map(row).collect(),
            ),
            TyShape::Tuple(elements) => {
                TyShape::Tuple(elements.iter().map(|&element| replaced(element)).collect())
            }
            TyShape::Fn {
                param,
                lin,
                row: effects,
                ret,
            } => TyShape::Fn {
                param: replaced(*param),
                lin: *lin,
                row: row(effects),
                ret: replaced(*ret),
            },
            TyShape::Rigid(rigid) => TyShape::Rigid(*rigid),
            TyShape::Var(_) | TyShape::Error => {
                unreachable!("a resolved variable or an error holds no scoped constant")
            }
        })
    }

    fn scrub_row(&self, row: &Row, tokens: &[Token]) -> Row {
        self.scrubbed_row(row, tokens, |label| {
            tokens.iter().any(|&token| self.label_carries(token, label))
        })
    }

    /// `carries`のラベルを取り除いたrow。残したラベルの型引数は替えない。
    fn scrubbed_row(&self, row: &Row, tokens: &[Token], carries: impl Fn(&Label) -> bool) -> Row {
        let row = self.resolve_row(row);
        let (dropped, labels): (Vec<Label>, Vec<Label>) =
            row.labels.into_iter().partition(|label| carries(label));
        let tail = match row.tail {
            Tail::Var(var) if tokens.contains(&Token::Row(var)) => Tail::Error,
            _ if !dropped.is_empty() => Tail::Error,
            tail => tail,
        };
        Row { labels, tail }
    }

    /// `binding`の束縛を確かめる。束縛する変数が型かrowの中に現れれば`Occurs`を返す。そうでなければ、変数より深い
    /// 変数を下げ、変数より深い定数を返す。
    fn check_binding(&self, binding: &Binding) -> Result<Vec<Token>, UnifyError> {
        let level = match *binding {
            Binding::Ty(var, _) => self.ty_vars[var.0 as usize].level.get(),
            Binding::Row(var, _) => self.row_vars[var.0 as usize].level.get(),
        };
        let mut walk = LevelWalk {
            table: self,
            binder: binding,
            level,
            escaped: Vec::new(),
        };
        let _marks = self.start_walk();
        let occurs = match binding {
            Binding::Ty(_, ty) => walk.ty(*ty),
            Binding::Row(_, row) => walk.row(row),
        };
        if occurs {
            return Err(UnifyError::Occurs);
        }
        Ok(walk.escaped)
    }

    /// 脱出を記録する。位置は今の由来から取る。単一化を呼ぶ側の位置を、呼ぶ所ごとに渡さずに済む。
    fn record_escapes(&mut self, tokens: Vec<Token>, binding: Binding) {
        let span = self.kind_origin.origin().map(|origin| origin.span);
        self.escapes.extend(tokens.into_iter().map(|token| Escape {
            token,
            span,
            binding: binding.clone(),
        }));
    }

    /// `var`の地点のエフェクトを、今の深さの範囲の定数にする。
    pub fn scope_effect(&mut self, effect: EffectId) {
        self.effect_levels.insert(effect, self.level);
    }

    /// 束縛のない型変数を今の深さまで上げる。深さが上がるのはこれだけである。`run_heap`の具体化の`?h`は外の深さで
    /// 作るが、型の中にだけ現れて束縛されていないので、範囲の中の領域の定数と単一化できるよう上げてよい
    /// (docs/spec/types.mdの「`run_heap`の適用」)。
    pub fn raise_to_scope(&mut self, ty: Ty) {
        let TyShape::Var(var) = self.shapes[ty.0 as usize] else {
            panic!("only a fresh variable is raised into a scope")
        };
        let info = &self.ty_vars[var.0 as usize];
        assert!(info.binding.is_none(), "a raised variable is unbound");
        info.level.set(self.level);
    }

    /// 記録した脱出を取り出す。
    pub fn take_escapes(&mut self) -> Vec<Escape> {
        std::mem::take(&mut self.escapes)
    }

    /// 記録した脱出の数。脱出を作らないはずの処理の前後で比べる。
    pub fn escape_count(&self) -> usize {
        self.escapes.len()
    }

    /// `ty`が、型変数の束縛をたどるだけで`binding`の変数に着くか。着けば、その型全体が束縛で決まる。
    pub fn is_bound_by(&self, ty: Ty, binding: &Binding) -> bool {
        let Binding::Ty(binder, _) = binding else {
            return false;
        };
        let mut ty = ty;
        while let TyShape::Var(var) = self.shapes[ty.0 as usize] {
            if var == *binder {
                return true;
            }
            match self.ty_vars[var.0 as usize].binding {
                Some(bound) => ty = bound,
                None => return false,
            }
        }
        false
    }

    /// 束縛をたどりながら`ty`の中を探し、`binding`の変数に出会うか。脱出の診断が、脱出した束縛の変数を型に持つ範囲の
    /// 値や範囲の外の束縛を名指すために使う。変数は誤りの跡に置き換えた型に束縛されているので、型の中身でなく変数
    /// そのものを探す。
    pub fn reaches(&self, ty: Ty, binding: &Binding) -> bool {
        let _marks = self.start_walk();
        // 代表を取らずに束縛の辺をたどる。探すのは変数そのものである
        any_preorder(Child::Ty(ty), |node, work| match node {
            Child::Ty(ty) => {
                if !self.first_visit(ty) {
                    return false;
                }
                let shape = &self.shapes[ty.0 as usize];
                let TyShape::Var(var) = shape else {
                    shape.for_each_child(|child| work.push(child));
                    return false;
                };
                if matches!(binding, Binding::Ty(binder, _) if binder == var) {
                    return true;
                }
                work.extend(self.ty_vars[var.0 as usize].binding.map(Child::Ty));
                false
            }
            Child::Row(row) => {
                for label in &row.labels {
                    work.extend(label.args.iter().map(|&arg| Child::Ty(arg)));
                }
                let Tail::Var(var) = row.tail else {
                    return false;
                };
                if matches!(binding, Binding::Row(binder, _) if *binder == var) {
                    return true;
                }
                work.extend(
                    self.row_vars[var.0 as usize]
                        .binding
                        .as_ref()
                        .map(Child::Row),
                );
                false
            }
        })
    }
}
