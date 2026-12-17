//! 操作の型変数の範囲の検査 (docs/spec/types.mdの「操作の型変数の範囲」)。節は操作ごとの型変数を、`perform`の
//! たびに選び直す型として扱う。その変数が節の外へ出ると、ある`perform`の値が別の`perform`の型で届く。本体の推論の
//! 後で、その道を`var`と同じ検査で調べてE2026にする。

use eml_diagnostics::{Diagnostic, FileId, Label as DiagnosticLabel, TextRange};
use eml_hir::{Body, ExprId, HandleSite, OperationId, Program};
use rustc_hash::FxHashSet;

use crate::codes;
use crate::store::TypeStore;
use crate::table::{Exporter, Label, Row, Table, Tail, Token, Ty};

use super::body::{BodyCheck, BodyTyping};
use super::scope::{EscapePath, ScopeKey, escape_path, row_ranges, sweep, typed_ranges};

/// 型検査の間のhandle式。`result`はhandle式の型、`state`は状態の型、`effect`は扱うエフェクトのラベル (型引数は
/// handleごとの変数)、`outer`はhandleの場所のrowである。
#[derive(Debug, Clone)]
pub(crate) struct HandleScope {
    pub handle: ExprId,
    pub result: Ty,
    pub state: Option<Ty>,
    pub effect: Label,
    pub outer: Row,
    pub clauses: Vec<ClauseScope>,
}

/// 操作の節。`tokens`は、節のために操作ごとに作ったrigidな型変数とrow変数である。`head`は節の頭 (操作の名前から
/// 最後の引数まで) で、診断が指す。
#[derive(Debug, Clone)]
pub(crate) struct ClauseScope {
    pub op: OperationId,
    pub range: TextRange,
    pub head: TextRange,
    pub tokens: Vec<Token>,
}

/// 操作の型変数が節の外へ出る道。
#[derive(Debug)]
enum ClausePath {
    /// handle式の型。
    Result,
    /// 状態の型。
    State,
    /// 扱うエフェクトの型引数。本体の`perform`がこの型を見る。
    Effect,
    /// handleの場所のrowと、handleで見えている束縛。
    Outer(EscapePath),
}

impl BodyCheck<'_, '_> {
    /// 呼び出し先のrow `row`の末尾が、この本体の節の操作のrow変数で、`range`がその節の外なら、その節を返す。
    pub(super) fn escaped_clause(&self, row: &Row, range: TextRange) -> Option<ScopeKey> {
        let Tail::Var(tail) = self.table.resolve_row(row).tail else {
            return None;
        };
        let token = Token::Row(tail);
        self.typing.handles.iter().find_map(|scope| {
            scope
                .clauses
                .iter()
                .position(|clause| {
                    clause.tokens.contains(&token) && !clause.range.contains_range(range)
                })
                .map(|index| ScopeKey::Clause(scope.handle, index))
        })
    }
}

/// 本体の推論と`var`の分類の後で、各節の操作の型変数が節の外へ出る道を調べ、E2026にする。節ごとに1件だけ報告し、
/// 報告した節を`escaped`に入れる。
#[allow(clippy::too_many_arguments)]
pub(super) fn escapes(
    program: &Program,
    file: FileId,
    body: &Body,
    table: &Table<'_>,
    types: &mut TypeStore,
    typing: &BodyTyping,
    diagnostics: &mut Vec<Diagnostic>,
    escaped: &mut FxHashSet<ScopeKey>,
) {
    for scope in &typing.handles {
        let site = handle_site(body, scope.handle);
        for (index, clause) in scope.clauses.iter().enumerate() {
            let found = clause.tokens.iter().find_map(|&token| {
                clause_path(table, typing, scope, site, token).map(|path| (token, path))
            });
            let Some((token, path)) = found else {
                continue;
            };
            // 型変数をエフェクトの型引数にするのがふつうの直し方である。エフェクトの型引数の道ではすでにそうなって
            // いて、row変数はエフェクトの型引数にできないので、どちらにもhelpを付けない
            let help = matches!(token, Token::Rigid(_)) && !matches!(path, ClausePath::Effect);
            let mut diagnostic = escape(
                program, file, body, table, types, typing, scope, clause, token, path,
            );
            if help {
                let (_, name) = token_name(table, token);
                diagnostic = diagnostic.with_help(format!(
                    "if every `perform` of `{}` uses one type, make `{name}` a parameter of the effect `{}`",
                    program[clause.op].name,
                    program.names.effect(scope.effect.effect),
                ));
            }
            diagnostics.push(diagnostic);
            escaped.insert(ScopeKey::Clause(scope.handle, index));
        }
    }
}

fn handle_site(body: &Body, handle: ExprId) -> &HandleSite {
    body.handles
        .iter()
        .find(|site| site.handle == handle)
        .expect("HIR records every handle with the bindings visible at it")
}

/// `token`が節の外へ出る道を、handle式の型、状態の型、扱うエフェクトの型引数、場所のrow、外の`var`、外の局所変数の
/// 順に調べる。
fn clause_path(
    table: &Table<'_>,
    typing: &BodyTyping,
    scope: &HandleScope,
    site: &HandleSite,
    token: Token,
) -> Option<ClausePath> {
    if table.token_occurs(token, scope.result) {
        return Some(ClausePath::Result);
    }
    if scope
        .state
        .is_some_and(|state| table.token_occurs(token, state))
    {
        return Some(ClausePath::State);
    }
    if table.label_carries(token, &scope.effect) {
        return Some(ClausePath::Effect);
    }
    escape_path(
        table,
        typing,
        token,
        None,
        Some(&scope.outer),
        &site.outer_vars,
        &site.outer_locals,
    )
    .map(ClausePath::Outer)
}

fn token_name<'t>(table: &'t Table<'_>, token: Token) -> (&'static str, &'t str) {
    match token {
        Token::Rigid(rigid) => ("type variable", table.rigid_name(rigid)),
        Token::Row(var) => ("row variable", table.row_name(var)),
        Token::Effect(_) => unreachable!("a clause binds type and row variables only"),
    }
}

#[allow(clippy::too_many_arguments)]
fn escape(
    program: &Program,
    file: FileId,
    body: &Body,
    table: &Table<'_>,
    types: &mut TypeStore,
    typing: &BodyTyping,
    scope: &HandleScope,
    clause: &ClauseScope,
    token: Token,
    path: ClausePath,
) -> Diagnostic {
    let op = &program[clause.op].name;
    let (what, name) = token_name(table, token);
    let error = |label: DiagnosticLabel| {
        Diagnostic::error(
            codes::OPERATION_VAR_ESCAPES,
            format!("the {what} `{name}` of the operation `{op}` can escape its clause"),
            label,
        )
        .with_note(format!(
            "each `perform` of `{op}` chooses its own `{name}`, so a value whose type mentions `{name}` must stay in the clause that receives it"
        ))
    };
    let at_head = |text: String| error(DiagnosticLabel::new(file, clause.head, text));
    let show = |types: &mut TypeStore, ty: Ty| {
        let id = Exporter::diagnostic(table, types).export(ty);
        types.display(id, &program.names).to_string()
    };
    let show_label = |types: &mut TypeStore, label: &Label| {
        let shown = Exporter::diagnostic(table, types).label(label);
        shown.display(types, &program.names).to_string()
    };
    let (range, binding, ty) = match path {
        ClausePath::Result => {
            let shown = show(types, scope.result);
            return at_head(format!(
                "the value of the `handle` has type `{shown}`, which mentions `{name}`"
            ));
        }
        ClausePath::State => {
            let state = scope.state.expect("the path is the state");
            let shown = show(types, state);
            return at_head(format!(
                "the state of the `handle` has type `{shown}`, which mentions `{name}`"
            ));
        }
        ClausePath::Effect => {
            let shown = show_label(types, &scope.effect);
            return at_head(format!(
                "the handled effect becomes `{shown}`, which mentions `{name}`"
            ));
        }
        ClausePath::Outer(EscapePath::Row(carrier)) => {
            let shown = show_label(types, &carrier);
            return at_head(format!(
                "the effect `{shown}` outside the `handle` can carry a value that mentions `{name}`"
            ));
        }
        ClausePath::Outer(EscapePath::Tail) => {
            return at_head(format!(
                "the effect row outside the `handle` ends in `{name}`"
            ));
        }
        ClausePath::Outer(EscapePath::Value) => {
            unreachable!("the value of a handle is its own path")
        }
        ClausePath::Outer(EscapePath::Var(var)) => (
            body.vars[var].range,
            body.vars[var].name.clone(),
            typing.vars[var].ty,
        ),
        ClausePath::Outer(EscapePath::Local(local)) => (
            body.locals[local].range,
            body.locals[local].name.clone(),
            typing.locals[local],
        ),
    };
    let shown = show(types, ty);
    error(DiagnosticLabel::new(
        file,
        range,
        format!(
            "`{binding}` is bound outside the `handle`, and its type `{shown}` mentions `{name}`"
        ),
    ))
    .with_secondary(DiagnosticLabel::new(
        file,
        clause.head,
        format!("`{name}` belongs to this clause of `{op}`"),
    ))
}

/// debugビルドで、E2026の検査の後に、どの節の操作の型変数も節の外の式、束縛、rowに現れないことを確かめる。本体に
/// 誤りの診断がないときだけ呼ぶ。`run_heap`の`check_contained`と同じ理由である (docs/spec/types.mdの
/// 「操作の型変数の範囲」)。
pub(super) fn check_contained(body: &Body, table: &Table<'_>, typing: &BodyTyping) {
    for scope in &typing.handles {
        for clause in &scope.clauses {
            for &token in &clause.tokens {
                assert_contained(
                    table,
                    token,
                    clause.range,
                    typed_ranges(body, typing, None),
                    row_ranges(body, typing),
                );
            }
        }
    }
}

/// `sweep`が節の外に`token`を見つけたらpanicする。見つかれば、E2026の道が見落とした脱出である。
fn assert_contained<'r>(
    table: &Table<'_>,
    token: Token,
    inside: TextRange,
    types: impl IntoIterator<Item = (TextRange, Ty)>,
    rows: impl IntoIterator<Item = (TextRange, &'r Row)>,
) {
    if let Some(range) = sweep(table, token, inside, types, rows) {
        let (what, name) = token_name(table, token);
        panic!("the operation {what} `{name}` escaped past E2026 at {range:?}");
    }
}

#[cfg(test)]
mod tests {
    use eml_diagnostics::TextRange;

    use super::assert_contained;
    use crate::check::scope::sweep;
    use crate::context::test_context;
    use crate::table::{Label, Row, Table, Tail, Token};

    fn range(start: u32, end: u32) -> TextRange {
        TextRange::new(start.into(), end.into())
    }

    /// 型の上では、E2026を受けずに操作の型変数が節の外へ出るプログラムは作れない。そのため、`sweep`の判定を手で
    /// 作った型付けで確かめる。
    #[test]
    fn sweep_finds_an_operation_type_variable_outside_the_clause_only() {
        let context = test_context();
        let mut table = Table::new(&context);
        let linearity = table.fresh_lin_var();
        let (a, rigid) = table.fresh_operation_rigid("a", linearity, true);
        let token = Token::Rigid(rigid);
        let pair = table.tuple(vec![a, table.int]);
        let clause = range(10, 20);
        let rows: [(TextRange, &Row); 0] = [];
        assert_eq!(
            sweep(&table, token, clause, [(range(30, 31), pair)], rows),
            Some(range(30, 31))
        );
        assert_eq!(
            sweep(&table, token, clause, [(range(12, 13), pair)], rows),
            None
        );
        assert_eq!(
            sweep(&table, token, clause, [(range(30, 31), table.int)], rows),
            None
        );
    }

    /// row変数は、rowの末尾としても、関数の型のrowの末尾としても見つかる。
    #[test]
    fn sweep_finds_an_operation_row_variable_as_a_tail() {
        let context = test_context();
        let mut table = Table::new(&context);
        let e = table.fresh_rigid_row("e");
        let token = Token::Row(e);
        let open = Row {
            labels: Vec::<Label>::new(),
            tail: Tail::Var(e),
        };
        let lin = table.fresh_arrow_lin();
        let (unit, int) = (table.unit, table.int);
        let function = table.function_with(unit, lin, open.clone(), int);
        let clause = range(10, 20);
        let rows: [(TextRange, &Row); 0] = [];
        assert_eq!(
            sweep(&table, token, clause, [(range(30, 31), function)], rows),
            Some(range(30, 31))
        );
        assert_eq!(
            sweep(&table, token, clause, [], [(range(40, 41), &open)]),
            Some(range(40, 41))
        );
        assert_eq!(
            sweep(&table, token, clause, [], [(range(12, 13), &open)]),
            None
        );
        let other = table.fresh_rigid_row("f");
        let closed = Row::closed(Vec::new());
        assert_eq!(
            sweep(
                &table,
                Token::Row(other),
                clause,
                [],
                [(range(40, 41), &open), (range(50, 51), &closed)]
            ),
            None
        );
    }

    #[test]
    #[should_panic(expected = "escaped past E2026")]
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
