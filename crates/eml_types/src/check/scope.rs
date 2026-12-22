//! 範囲を持つ定数 (docs/spec/types.mdの「範囲の外へ出る閉包」)。`var`の地点のエフェクト`L`、`run_heap`の適用の領域の
//! 定数`h`、handlerの節の操作の型変数とrow変数は、どれもその範囲の中の深さを持つ`Token`である。範囲の外へ出たかは
//! 束縛の走査が決め (`table/level.rs`)、ここは範囲の出入り、範囲の記録、脱出の診断、debugビルドの確かめを持つ。

use eml_diagnostics::{Diagnostic, FileId, Label as DiagnosticLabel, TextRange};
use eml_hir::{Body, ExprId, ExprKind, IndexBase, NamesView, OperationId, Program, Res, VarId};

use crate::codes;
use crate::kind::KindReason;
use crate::store::TypeStore;
use crate::table::{Binding, Escape, Exporter, Label, RigidVar, Row, Table, Token, Ty};

use super::body::{BodyCheck, BodyTyping, CallRows};

/// 型検査の間の範囲。`head`は範囲の頭で、診断の2つ目のラベルが指す。`inside`は範囲の中で、debugビルドの確かめが
/// その外に`tokens`がないことを確かめる。`value`は範囲の値の型で、外の深さの変数である。
#[derive(Debug, Clone)]
pub(crate) struct Scope {
    pub kind: ScopeKind,
    pub tokens: Vec<Token>,
    pub head: TextRange,
    pub inside: TextRange,
    pub value: Option<Ty>,
}

#[derive(Debug, Clone)]
pub(crate) enum ScopeKind {
    /// `var`の範囲。`node`は`ExprKind::Var`の式である。
    Var { var: VarId, node: ExprId },
    /// `run_heap`の適用の引数。`head`は頭の式、`rigid`は領域の定数である。
    Heap {
        head: ExprId,
        arg: ExprId,
        rigid: RigidVar,
    },
    /// handlerの節。`effect`は扱うエフェクトのラベルで、型引数はhandleごとの変数である。
    Clause { op: OperationId, effect: Label },
}

impl BodyCheck<'_, '_> {
    /// 1つ深い範囲で`check`を走らせる。表の深さを変えるのはここだけである。`check`が範囲の値とその由来の位置を返せば、
    /// 外の深さで作った新しい変数に値を束縛して返す。範囲の中で作った型が範囲の外へ出る道は、外の変数の束縛と範囲の
    /// 値だけで、どちらも束縛の走査を通る (docs/spec/types.mdの「範囲の外へ出る閉包」)。
    pub(super) fn with_scope(
        &mut self,
        check: impl FnOnce(&mut Self) -> Option<(Ty, TextRange)>,
    ) -> Option<Ty> {
        let outer = self.table.level;
        self.table.level = outer + 1;
        let value = check(self);
        self.table.level = outer;
        let (value, range) = value?;
        let out = self.table.fresh_var();
        let unified = self.with_kind_origin(range, KindReason::Unified, |this| {
            this.table.unify(out, value)
        });
        debug_assert!(
            unified.is_ok(),
            "a fresh variable takes the value of its scope"
        );
        Some(out)
    }

    /// 本体の検査を終え、包含とクラスの制約を解き始める。解く間に作る変数は、束縛されるまで深さを持たない。どの深さの
    /// 型にも束縛でき、外の深さの変数の束縛に入ると、その走査が深さを下げるからである。脱出を決めるのは束縛される
    /// 変数の深さなので、解く間の今の深さは脱出の判定に使わない (docs/spec/types.mdの「範囲の外へ出る閉包」)。
    pub(super) fn start_solving(&mut self) {
        assert_eq!(self.table.level, 0, "every scope is left before solving");
        self.table.level = u32::MAX;
    }
}

/// 記録した脱出を、範囲ごとに1件の診断にする。範囲の最初の記録を使う。後の記録は、同じ脱出を別の束縛で見たものである。
pub(super) fn report(
    program: &Program,
    file: FileId,
    body: &Body,
    table: &mut Table<'_>,
    types: &mut TypeStore,
    typing: &BodyTyping,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let escapes = table.take_escapes();
    let mut reported = vec![false; typing.scopes.len()];
    for escape in escapes {
        let index = typing
            .scopes
            .iter()
            .position(|scope| scope.tokens.contains(&escape.token))
            .expect("every scoped constant belongs to a scope of its body");
        if std::mem::replace(&mut reported[index], true) {
            continue;
        }
        let scope = &typing.scopes[index];
        let render = Render {
            program,
            names: program.names.view(program.module_of(file)),
            file,
            body,
            table,
            typing,
            scope,
            escape: &escape,
        };
        diagnostics.push(render.diagnostic(types));
    }
}

/// 1件の脱出の診断を作る。
struct Render<'r, 't> {
    program: &'r Program,
    /// 本体のモジュールから見た表示名。診断の主のラベルは本体にある。
    names: NamesView<'r>,
    file: FileId,
    body: &'r Body,
    table: &'r Table<'t>,
    typing: &'r BodyTyping,
    scope: &'r Scope,
    escape: &'r Escape,
}

impl Render<'_, '_> {
    fn diagnostic(&self, types: &mut TypeStore) -> Diagnostic {
        let (text, bound) = self.primary_text(types);
        // 由来の位置がなければ、範囲の頭を指す
        let (file, range) = self
            .escape
            .span
            .map_or((self.file, self.scope.head), |span| (span.file, span.range));
        let mut diagnostic = self.error(DiagnosticLabel::new(file, range, text));
        if let Some((name, at)) = bound {
            diagnostic = diagnostic.with_secondary(DiagnosticLabel::new(
                self.file,
                at,
                format!("`{name}` is bound outside {}", self.outside()),
            ));
        }
        if (file, range) != (self.file, self.scope.head) {
            diagnostic = diagnostic.with_secondary(DiagnosticLabel::new(
                self.file,
                self.scope.head,
                self.head_text(),
            ));
        }
        match self.help() {
            Some(help) => diagnostic.with_help(help),
            None => diagnostic,
        }
    }

    /// 番号、見出し、noteは範囲の種類で決まる。
    fn error(&self, label: DiagnosticLabel) -> Diagnostic {
        let program = self.program;
        match &self.scope.kind {
            ScopeKind::Var { var, .. } => {
                let name = &self.body.vars[*var].name;
                Diagnostic::error(
                    codes::VAR_ESCAPES,
                    format!("a function that uses the variable `{name}` can escape its scope"),
                    label,
                )
                .with_note(
                    "each run of a `var` statement makes a new variable, so a function that uses one must not outlive its scope",
                )
            }
            ScopeKind::Heap { rigid, .. } => {
                let h = self.table.rigid_name(*rigid);
                Diagnostic::error(
                    codes::REGION_ESCAPES,
                    format!("a value of the region `{h}` can escape its `run_heap`"),
                    label,
                )
                .with_note(format!(
                    "each call of `run_heap` makes a new region; a `Ref` or a function that uses `Heap {h}` must not outlive it"
                ))
            }
            ScopeKind::Clause { op, .. } => {
                let op = &program[*op].name;
                let (what, name) = self.token_name();
                Diagnostic::error(
                    codes::OPERATION_VAR_ESCAPES,
                    format!("the {what} `{name}` of the operation `{op}` can escape its clause"),
                    label,
                )
                .with_note(format!(
                    "each `perform` of `{op}` chooses its own `{name}`, so a value whose type mentions `{name}` must stay in the clause that receives it"
                ))
            }
        }
    }

    /// 節の変数の種類と名前。
    fn token_name(&self) -> (&'static str, &str) {
        let what = match self.escape.token {
            Token::Rigid(_) => "type variable",
            Token::Row(_) => "row variable",
            Token::Effect(_) => unreachable!("a clause binds type and row variables only"),
        };
        (what, self.token_text())
    }

    /// 範囲の外を言う句。
    fn outside(&self) -> &'static str {
        match self.scope.kind {
            ScopeKind::Var { .. } => "the scope",
            ScopeKind::Heap { .. } => "`run_heap`",
            ScopeKind::Clause { .. } => "the clause",
        }
    }

    /// 範囲の値を言う句。
    fn value(&self) -> &'static str {
        match self.scope.kind {
            ScopeKind::Var { .. } => "the value of the scope",
            ScopeKind::Heap { .. } => "the value of `run_heap`",
            ScopeKind::Clause { .. } => "the value of the `handle`",
        }
    }

    /// 定数を持つことを言う句。`var`の`L`は型に書けないので、型を示さずに言う。
    fn mentions(&self) -> String {
        match &self.scope.kind {
            ScopeKind::Var { var, .. } => format!(
                "can hold a function that uses `{}`",
                self.body.vars[*var].name
            ),
            _ => format!("mentions `{}`", self.token_text()),
        }
    }

    fn show(&self, types: &mut TypeStore, ty: Ty) -> String {
        let id = Exporter::diagnostic(self.table, types).export(ty);
        types.display(id, &self.names).to_string()
    }

    fn show_label(&self, types: &mut TypeStore, label: &Label) -> String {
        let shown = Exporter::diagnostic(self.table, types).label(label);
        shown.display(types, &self.names).to_string()
    }

    /// 主なラベルの文と、名指した範囲の外の束縛の名前と位置。束縛した変数が範囲の値か範囲の外の束縛の型にあれば、
    /// それを名指す。
    fn primary_text(&self, types: &mut TypeStore) -> (String, Option<(String, TextRange)>) {
        let outside = self.outside();
        let mentions = self.mentions();
        let binding = &self.escape.binding;
        // 名指す型と、その型全体が束縛で決まるか
        let named = |ty: Ty| {
            self.table
                .reaches(ty, binding)
                .then(|| self.table.is_bound_by(ty, binding))
        };
        let (named, whole, bound) = if let Some(whole) = self.scope.value.and_then(named) {
            (Some(self.value().to_string()), whole, None)
        } else if let Some((name, range, whole)) = self.outer_binding(named) {
            (
                Some(format!("the type of `{name}`")),
                whole,
                Some((name, range)),
            )
        } else {
            (None, true, None)
        };
        let subject = match (binding, named) {
            (Binding::Ty(..), Some(named)) => named,
            (Binding::Ty(..), None) => format!("a type from outside {outside}"),
            (Binding::Row(..), Some(named)) => format!("an effect row in {named}"),
            (Binding::Row(..), None) => format!("an effect row from outside {outside}"),
        };
        // `var`の`L`は型に書けないので、型を示さずに言う
        if let ScopeKind::Var { .. } = self.scope.kind {
            return (format!("here {subject} {mentions}"), bound);
        }
        let text = match binding {
            Binding::Ty(..) if !whole => {
                format!("here {subject} comes to mention `{}`", self.token_text())
            }
            Binding::Ty(_, ty) => {
                let shown = self.show(types, *ty);
                if shown == self.token_text() {
                    format!("here {subject} becomes `{shown}`")
                } else {
                    format!("here {subject} becomes `{shown}`, which {mentions}")
                }
            }
            Binding::Row(_, row) => {
                let token = self.escape.token;
                let row = self.table.resolve_row(row);
                match row
                    .labels
                    .iter()
                    .find(|label| self.table.label_carries(token, label))
                {
                    Some(label) => {
                        let shown = self.show_label(types, label);
                        format!("here {subject} gets the effect `{shown}`, which {mentions}")
                    }
                    None => format!("here {subject} ends in `{}`", self.token_text()),
                }
            }
        };
        (text, bound)
    }

    /// 定数の名前。領域の定数と節の変数だけが型やrowに書ける。
    fn token_text(&self) -> &str {
        match self.escape.token {
            Token::Rigid(rigid) => self.table.rigid_name(rigid),
            Token::Row(var) => self.table.row_name(var),
            Token::Effect(_) => unreachable!("an effect token is not shown"),
        }
    }

    /// 束縛した変数を型に持つ、範囲の外で結んだ局所変数か`var`の名前と位置と、`named`の答え。名指すのは範囲の中で
    /// 参照する束縛だけである。範囲の外で結んで範囲の中から見える束縛は、字句の入れ子により範囲の全体で見えるので、
    /// 範囲の頭でも見える。参照のない束縛は、範囲から見えるかが分からないので名指さない。
    fn outer_binding(
        &self,
        named: impl Fn(Ty) -> Option<bool>,
    ) -> Option<(String, TextRange, bool)> {
        let inside = self.scope.inside;
        let mut locals = Vec::new();
        let mut vars = Vec::new();
        for (_, expr) in self.body.exprs.iter() {
            if !inside.contains_range(expr.range) {
                continue;
            }
            match expr.kind {
                ExprKind::Path(Res::Local(local)) => locals.push(local),
                ExprKind::VarGet(var)
                | ExprKind::Assign { var, .. }
                | ExprKind::IndexAssign { var, .. }
                | ExprKind::Index {
                    base: IndexBase::Var(var),
                    ..
                } => vars.push(var),
                _ => {}
            }
        }
        let outside = |range: TextRange| !inside.contains_range(range);
        let locals = self
            .typing
            .locals
            .iter()
            .filter(|(local, _)| locals.contains(local))
            .map(|(local, &ty)| {
                let local = &self.body.locals[local];
                (&local.name, local.range, ty)
            });
        let vars = self
            .typing
            .vars
            .iter()
            .filter(|(var, _)| vars.contains(var))
            .map(|(var, &ty)| {
                let var = &self.body.vars[var];
                (&var.name, var.range, ty)
            });
        // 代入で値が入る`var`を、それを写した局所変数より先に名指す。どちらも後に束縛したもの (内側のもの) から探す
        vars.rev()
            .chain(locals.rev())
            .filter(|&(_, range, _)| outside(range))
            .find_map(|(name, range, ty)| named(ty).map(|whole| (name.clone(), range, whole)))
    }

    fn head_text(&self) -> String {
        match &self.scope.kind {
            ScopeKind::Var { var, .. } => {
                format!("the scope of `{}` starts here", self.body.vars[*var].name)
            }
            ScopeKind::Heap { rigid, .. } => format!(
                "the region `{}` of this `run_heap`",
                self.table.rigid_name(*rigid)
            ),
            ScopeKind::Clause { op, .. } => format!(
                "`{}` belongs to this clause of `{}`",
                self.token_text(),
                self.program[*op].name
            ),
        }
    }

    /// `run_heap`の引数が局所変数なら、ローカル関数を引数にした誤りである。節の型変数なら、エフェクトの型引数に
    /// するのがふつうの直し方である。脱出がエフェクトの型引数を通るときはすでにそうなっているので、付けない。
    fn help(&self) -> Option<String> {
        match &self.scope.kind {
            ScopeKind::Var { .. } => None,
            ScopeKind::Heap { arg, .. } => {
                matches!(self.body.exprs[*arg].kind, ExprKind::Path(Res::Local(_))).then(|| {
                    "write the function as a lambda in the argument, or as a top-level function with a signature".to_string()
                })
            }
            ScopeKind::Clause { op, effect } => {
                let Token::Rigid(_) = self.escape.token else {
                    return None;
                };
                let binding = &self.escape.binding;
                let through_effect = effect
                    .args
                    .iter()
                    .any(|&arg| self.table.reaches(arg, binding));
                (!through_effect).then(|| {
                    format!(
                        "if every `perform` of `{}` uses one type, make `{}` a parameter of the effect `{}`",
                        self.program[*op].name,
                        self.token_text(),
                        self.names.effect(effect.effect),
                    )
                })
            }
        }
    }
}

/// debugビルドで、どの範囲の定数も範囲の外の式、束縛、rowに現れないことを確かめる。本体に誤りの診断がないときだけ
/// 呼ぶ。誤りのある本体は、確かめが判断できない`Error`の型を持つためである。深さの置き方を、束縛の走査と別の道で
/// 確かめる (docs/spec/types.mdの「範囲の外へ出る閉包」)。
pub(super) fn check_contained(body: &Body, table: &Table<'_>, typing: &BodyTyping) {
    for scope in &typing.scopes {
        // `run_heap`の頭の式は、具体化した型に地点の定数を持つ
        let skip = match scope.kind {
            ScopeKind::Heap { head, arg, .. } => {
                if matches!(body.exprs[arg].kind, ExprKind::Missing) {
                    continue;
                }
                Some(head)
            }
            ScopeKind::Var { .. } | ScopeKind::Clause { .. } => None,
        };
        for &token in &scope.tokens {
            assert_contained(
                table,
                token,
                scope.inside,
                typed_ranges(body, typing, skip),
                row_ranges(body, typing),
            );
            // `var`のノードは範囲と同じ所にあるので、ノードの型と外のrowは掃き出しの外で確かめる
            if let ScopeKind::Var { node, .. } = scope.kind {
                let outer = match typing.calls.get(node) {
                    Some(CallRows::Handle { outer, .. }) => Some(outer),
                    _ => None,
                };
                let held = typing
                    .exprs
                    .get(node)
                    .is_some_and(|&ty| table.token_occurs(token, ty))
                    || outer.is_some_and(|row| table.token_occurs_in_row(token, row));
                assert!(
                    !held,
                    "a var scope's own type or outer row holds its effect"
                );
            }
        }
    }
}

/// `sweep`が範囲の外に`token`を見つけたらpanicする。見つかれば、束縛の走査が見落とした脱出である。
fn assert_contained<'r>(
    table: &Table<'_>,
    token: Token,
    inside: TextRange,
    types: impl IntoIterator<Item = (TextRange, Ty)>,
    rows: impl IntoIterator<Item = (TextRange, &'r Row)>,
) {
    if let Some(range) = sweep(table, token, inside, types, rows) {
        panic!("the scoped constant {token:?} escaped past its check at {range:?}");
    }
}

/// 本体の型付けが持つ型を、それを持つ式か束縛の範囲と並べる。`skip`の式は除く。
fn typed_ranges<'t>(
    body: &'t Body,
    typing: &'t BodyTyping,
    skip: Option<ExprId>,
) -> impl Iterator<Item = (TextRange, Ty)> + 't {
    typing
        .exprs
        .iter()
        .filter(move |&(expr, _)| Some(expr) != skip)
        .map(|(expr, &ty)| (body.exprs[expr].range, ty))
        .chain(
            typing
                .locals
                .iter()
                .map(|(local, &ty)| (body.locals[local].range, ty)),
        )
        .chain(
            typing
                .pats
                .iter()
                .map(|(pat, &ty)| (body.pats[pat].range, ty)),
        )
        .chain(
            typing
                .vars
                .iter()
                .map(|(var, &ty)| (body.vars[var].range, ty)),
        )
}

/// 本体の型付けが持つrowを、それを持つ式の範囲と並べる。呼び出し、handle、呼び出しの矢印、ラムダのrowである。
fn row_ranges<'t>(
    body: &'t Body,
    typing: &'t BodyTyping,
) -> impl Iterator<Item = (TextRange, &'t Row)> + 't {
    let calls = typing.calls.iter().flat_map(|(expr, rows)| {
        let range = body.exprs[expr].range;
        let rows: Vec<&Row> = match rows {
            CallRows::Call { arrows, .. } => arrows.iter().collect(),
            CallRows::Handle { body, outer } => vec![body, outer],
        };
        rows.into_iter().map(move |row| (range, row))
    });
    // `sweep`は先に見つけた範囲を返すので、呼び出しの矢印は鍵の順に並べて、診断の場所をハッシュの順に任せない
    #[expect(clippy::disallowed_methods, reason = "直後に鍵で整列する")]
    let mut arrows: Vec<_> = typing.arrows.iter().collect();
    arrows.sort_unstable_by_key(|&(&key, _)| key);
    calls
        .chain(
            arrows
                .into_iter()
                .map(|(&(expr, _), row)| (body.exprs[expr].range, row)),
        )
        .chain(
            typing
                .lambdas
                .iter()
                .map(|(expr, row)| (body.exprs[expr].range, row)),
        )
}

/// 範囲`inside`の外にある型かrowで、`token`を持つ最初のものの範囲を返す。
fn sweep<'r>(
    table: &Table<'_>,
    token: Token,
    inside: TextRange,
    types: impl IntoIterator<Item = (TextRange, Ty)>,
    rows: impl IntoIterator<Item = (TextRange, &'r Row)>,
) -> Option<TextRange> {
    let outside = |range: &TextRange| !inside.contains_range(*range);
    types
        .into_iter()
        .filter(|(range, _)| outside(range))
        .find(|&(_, ty)| table.token_occurs(token, ty))
        .map(|(range, _)| range)
        .or_else(|| {
            rows.into_iter()
                .filter(|(range, _)| outside(range))
                .find(|&(_, row)| table.token_occurs_in_row(token, row))
                .map(|(range, _)| range)
        })
}

#[cfg(test)]
mod tests {
    use eml_diagnostics::TextRange;

    use super::{assert_contained, sweep};
    use crate::context::test_context;
    use crate::table::{Label, Row, Table, Tail, Token};

    fn range(start: u32, end: u32) -> TextRange {
        TextRange::new(start.into(), end.into())
    }

    /// 型の上では、診断を受けずに範囲の定数が外へ出るプログラムは作れない。そのため、掃き出しの判定を手で作った
    /// 型付けで確かめる。領域の定数は型の中に、節のrow変数はrowの末尾と関数の型のrowの末尾に見つかり、範囲の中と
    /// 定数を持たない型では見つからない。
    #[test]
    fn sweep_finds_a_scoped_constant_outside_its_scope_only() {
        let context = test_context();
        let mut table = Table::new(&context);
        let linearity = table.fresh_lin_var();
        let (h, rigid) = table.fresh_region_rigid("h1", linearity);
        let pair = table.tuple(vec![h, table.int]);
        let inside = range(10, 20);
        let none: [(TextRange, &Row); 0] = [];
        let region = Token::Rigid(rigid);
        assert_eq!(
            sweep(&table, region, inside, [(range(30, 31), pair)], none),
            Some(range(30, 31))
        );
        assert_eq!(
            sweep(&table, region, inside, [(range(12, 13), pair)], none),
            None
        );
        assert_eq!(
            sweep(&table, region, inside, [(range(30, 31), table.int)], none),
            None
        );
        let e = table.fresh_rigid_row("e");
        let open = Row {
            labels: Vec::<Label>::new(),
            tail: Tail::Var(e),
        };
        let lin = table.fresh_arrow_lin();
        let (unit, int) = (table.unit, table.int);
        let function = table.function_with(unit, lin, open.clone(), int);
        let row = Token::Row(e);
        assert_eq!(
            sweep(&table, row, inside, [(range(30, 31), function)], none),
            Some(range(30, 31))
        );
        assert_eq!(
            sweep(&table, row, inside, [], [(range(40, 41), &open)]),
            Some(range(40, 41))
        );
        assert_eq!(
            sweep(&table, row, inside, [], [(range(12, 13), &open)]),
            None
        );
    }

    #[test]
    #[should_panic(expected = "escaped past its check")]
    fn assert_contained_fires() {
        let context = test_context();
        let mut table = Table::new(&context);
        let linearity = table.fresh_lin_var();
        let (a, rigid) = table.fresh_operation_rigid("a", linearity, false);
        let rows: [(TextRange, &Row); 0] = [];
        assert_contained(
            &table,
            Token::Rigid(rigid),
            range(10, 20),
            [(range(30, 31), a)],
            rows,
        );
    }
}
