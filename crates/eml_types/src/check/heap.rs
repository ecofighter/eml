//! `run_heap`の適用の検査 (docs/spec/types.mdの「`run_heap`の適用」)。適用ごとに地点の領域の定数`h`を作り、本体の
//! 推論の後で、`h`が引数の範囲の外へ出る道を`var`と同じ検査で調べてE2024にする。

use eml_diagnostics::{Diagnostic, FileId, Label as DiagnosticLabel, TextRange};
use eml_hir::{Body, ExprId, ExprKind, Program, Res};
use rustc_hash::FxHashSet;

use crate::codes;
use crate::store::TypeStore;
use crate::table::{Exporter, Label, RigidVar, Row, Table, Token, Ty, TyShape};

use super::body::{BodyCheck, BodyTyping, CallRows};
use super::scope::{EscapePath, ScopeKey, escape_path};

/// 型検査の間の`run_heap`の適用の地点。`site`は`Body::heap_sites`の番号、`value`は引数の関数の結果の型`a`、
/// `ambient`は適用の場所のrowである。
#[derive(Debug, Clone)]
pub(crate) struct HeapScope {
    pub site: usize,
    pub rigid: RigidVar,
    pub value: Ty,
    pub ambient: Row,
    pub arg: ExprId,
}

impl BodyCheck<'_, '_> {
    /// `id`の式が`run_heap`の適用の頭なら、その地点の番号を返す。
    pub(super) fn heap_site(&self, id: ExprId) -> Option<usize> {
        self.body.heap_sites.iter().position(|site| site.head == id)
    }

    /// 適用の頭でない`run_heap`の出現 (E2025)。値として使えると、2つの領域が1つの`h`を持ち、脱出の検査が走らない。
    pub(super) fn run_heap_unapplied(&mut self, range: TextRange) {
        self.diagnostics.push(
            Diagnostic::error(
                codes::RUN_HEAP_UNAPPLIED,
                "`run_heap` must be applied to its argument",
                DiagnosticLabel::new(self.file(), range, "`run_heap` is used here as a value"),
            )
            .with_note(
                "each application of `run_heap` makes a new region; as a value it could run two regions under one type",
            )
            .with_help(
                "apply it directly, as in `run_heap (fn () -> ...)`, or write `use run_heap` before the rest of the block",
            ),
        );
    }

    /// 地点`site`の適用を開く。具体化した型`(Unit -> <Heap ?h | ?e> ?a) -> <?e> ?a`の`?h`を、地点の新しい
    /// rigidな定数にする。`?h`は新しい変数なので、単一化は失敗しない。
    pub(super) fn open_region(&mut self, site: usize, arg: ExprId, ty: Ty) {
        let TyShape::Fn { param, .. } = *self.table.shape(ty) else {
            unreachable!("`run_heap` is a function")
        };
        let TyShape::Fn { row, ret, .. } = self.table.shape(param).clone() else {
            unreachable!("the argument of `run_heap` is a function")
        };
        debug_assert_eq!(
            row.labels.len(),
            1,
            "the argument row of `run_heap` has the one label `Heap h`"
        );
        let var = row.labels[0].args[0];
        let linearity = self
            .table
            .var_linearity(var)
            .expect("the region of `run_heap` is instantiated as a fresh variable");
        let (rigid_ty, rigid) = self
            .table
            .fresh_region_rigid(&format!("h{}", site + 1), linearity);
        let unified = self.table.unify(var, rigid_ty);
        debug_assert!(
            unified.is_ok(),
            "a fresh variable unifies with the region constant"
        );
        self.typing.heaps.push(HeapScope {
            site,
            rigid,
            value: ret,
            ambient: self.ambient.clone(),
            arg,
        });
    }

    /// `row`の中で`effect`のラベルが、この本体の地点の領域の定数を型引数に持ち、`range`がその地点の引数の外なら、
    /// その地点を返す。そこで`Heap`が足りないのは、領域を使う関数が引数の外へ出たためである。
    pub(super) fn escaped_region(
        &self,
        effect: eml_hir::EffectId,
        row: &Row,
        range: TextRange,
    ) -> Option<usize> {
        let row = self.table.resolve_row(row);
        self.typing.heaps.iter().find_map(|scope| {
            let carries = row.labels.iter().any(|label| {
                label.effect == effect && self.table.label_carries(Token::Rigid(scope.rigid), label)
            });
            let inside = self.body.exprs[scope.arg].range;
            (carries && !inside.contains_range(range)).then_some(scope.site)
        })
    }

    /// 型とラベルに領域の定数が現れたら、それぞれの地点の頭を指す注記を診断に足す。`h1`がどの`run_heap`の定数かを
    /// 示し、同じ名前のシグネチャの型変数と見分けるためである。2つ以上なら、入れ子の領域の外の`Ref`を中で直接使った
    /// 誤りなので、そのnoteも足す。
    pub(super) fn region_labels(
        &self,
        mut diagnostic: Diagnostic,
        tys: &[Ty],
        labels: &[&Label],
    ) -> Diagnostic {
        let shown: Vec<&HeapScope> = self
            .typing
            .heaps
            .iter()
            .filter(|scope| {
                let token = Token::Rigid(scope.rigid);
                tys.iter().any(|&ty| self.table.token_occurs(token, ty))
                    || labels
                        .iter()
                        .any(|label| self.table.label_carries(token, label))
            })
            .collect();
        let nested = shown.len() >= 2;
        for scope in shown {
            let head = self.body.heap_sites[scope.site].head;
            diagnostic = diagnostic.with_secondary(DiagnosticLabel::new(
                self.file(),
                self.body.exprs[head].range,
                format!(
                    "`{}` is the region of this `run_heap`",
                    self.table.rigid_name(scope.rigid)
                ),
            ));
        }
        if nested {
            diagnostic = diagnostic
                .with_note("a `Ref` of one `run_heap` cannot be used directly inside another");
        }
        diagnostic
    }
}

/// 本体の推論と`var`の分類の後で、各地点の`h`が引数の外へ出る道を調べ、E2024にする。地点ごとに1件だけ報告し、
/// 報告した地点を`escaped`に入れる。引数が`Missing`の地点は調べない。引数の型が`Error`で、決まらないためである
/// (docs/spec/types.mdの「`run_heap`の適用」)。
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
    for scope in &typing.heaps {
        if matches!(body.exprs[scope.arg].kind, ExprKind::Missing) {
            continue;
        }
        let site = &body.heap_sites[scope.site];
        let token = Token::Rigid(scope.rigid);
        let Some(path) = escape_path(
            table,
            typing,
            token,
            Some(scope.value),
            Some(&scope.ambient),
            &site.outer_vars,
            &site.outer_locals,
        ) else {
            continue;
        };
        diagnostics.push(escape(
            program, file, body, table, types, typing, scope, path,
        ));
        escaped.insert(ScopeKey::Heap(scope.site));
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
    scope: &HeapScope,
    path: EscapePath,
) -> Diagnostic {
    let h = table.rigid_name(scope.rigid);
    let head = body.exprs[body.heap_sites[scope.site].head].range;
    let error = |label: DiagnosticLabel| {
        Diagnostic::error(
            codes::REGION_ESCAPES,
            format!("a value of the region `{h}` can escape its `run_heap`"),
            label,
        )
        .with_note(format!(
            "each call of `run_heap` makes a new region; a `Ref` or a function that uses `Heap {h}` must not outlive it"
        ))
    };
    let mut show = |ty: Ty| {
        let id = Exporter::diagnostic(table, types).export(ty);
        types.display(id, &program.names).to_string()
    };
    let (range, name, ty) = match path {
        EscapePath::Value => {
            let shown = show(scope.value);
            return error(DiagnosticLabel::new(
                file,
                head,
                format!("the value of `run_heap` has type `{shown}`, which mentions `{h}`"),
            ));
        }
        EscapePath::Row(carrier) => {
            let shown = Exporter::diagnostic(table, types).label(&carrier);
            let shown = shown.display(types, &program.names).to_string();
            return error(DiagnosticLabel::new(
                file,
                head,
                format!(
                    "the effect `{shown}` outside `run_heap` can carry a value that mentions `{h}`"
                ),
            ));
        }
        EscapePath::Var(var) => (
            body.vars[var].range,
            body.vars[var].name.clone(),
            typing.vars[var].ty,
        ),
        EscapePath::Local(local) => (
            body.locals[local].range,
            body.locals[local].name.clone(),
            typing.locals[local],
        ),
    };
    let shown = show(ty);
    let mut diagnostic = error(DiagnosticLabel::new(
        file,
        range,
        format!("`{name}` is bound outside `run_heap`, and its type `{shown}` mentions `{h}`"),
    ))
    .with_secondary(DiagnosticLabel::new(
        file,
        head,
        format!("the region `{h}` of this `run_heap`"),
    ));
    if let (EscapePath::Local(local), ExprKind::Path(Res::Local(arg))) =
        (&path, &body.exprs[scope.arg].kind)
        && local == arg
    {
        diagnostic = diagnostic.with_help(
            "write the function as a lambda in the argument, or as a top-level function with a signature",
        );
    }
    diagnostic
}

/// debugビルドで、E2024の検査の後に、どの地点の`h`も引数の外の式、束縛、rowに現れないことを確かめる。本体に誤りの
/// 診断がないときだけ呼ぶ。誤りのある本体は、確かめが判断できない`Error`の型を持つためである。誤りがなければ、
/// どの地点もE2024を受けていない (docs/spec/types.mdの「`run_heap`の適用」)。
pub(super) fn check_contained(body: &Body, table: &Table<'_>, typing: &BodyTyping) {
    for scope in &typing.heaps {
        let arg = &body.exprs[scope.arg];
        if matches!(arg.kind, ExprKind::Missing) {
            continue;
        }
        let head = body.heap_sites[scope.site].head;
        let types = typing
            .exprs
            .iter()
            .filter(|&(expr, _)| expr != head)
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
                    .map(|(var, var_scope)| (body.vars[var].range, var_scope.ty)),
            );
        let calls = typing.calls.iter().flat_map(|(expr, rows)| {
            let range = body.exprs[expr].range;
            let rows: Vec<&Row> = match rows {
                CallRows::Call { arrows, .. } => arrows.iter().collect(),
                CallRows::Handle { body, outer } => vec![body, outer],
            };
            rows.into_iter().map(move |row| (range, row))
        });
        let rows = calls
            .chain(
                typing
                    .arrows
                    .iter()
                    .map(|(&(expr, _), row)| (body.exprs[expr].range, row)),
            )
            .chain(
                typing
                    .lambdas
                    .iter()
                    .map(|(expr, row)| (body.exprs[expr].range, row)),
            );
        assert_contained(table, scope.rigid, arg.range, types, rows);
    }
}

/// `sweep`が引数の外に`h`を見つけたらpanicする。見つかれば、E2024の3つの道が見落とした脱出である。
pub(super) fn assert_contained<'r>(
    table: &Table<'_>,
    h: RigidVar,
    inside: TextRange,
    types: impl IntoIterator<Item = (TextRange, Ty)>,
    rows: impl IntoIterator<Item = (TextRange, &'r Row)>,
) {
    if let Some(range) = sweep(table, h, inside, types, rows) {
        panic!(
            "the region `{}` escaped past E2024 at {range:?}",
            table.rigid_name(h)
        );
    }
}

/// 範囲`inside`の外にある型かrowで、`h`を持つ最初のものの範囲を返す。
pub(super) fn sweep<'r>(
    table: &Table<'_>,
    h: RigidVar,
    inside: TextRange,
    types: impl IntoIterator<Item = (TextRange, Ty)>,
    rows: impl IntoIterator<Item = (TextRange, &'r Row)>,
) -> Option<TextRange> {
    let token = Token::Rigid(h);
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
    use crate::table::{Row, Table};

    fn range(start: u32, end: u32) -> TextRange {
        TextRange::new(start.into(), end.into())
    }

    /// 型の上では、E2024を受けずに`h`が引数の外へ出るプログラムは作れない。そのため、`sweep`の判定を手で作った
    /// 型付けで確かめる。
    #[test]
    fn sweep_finds_a_region_outside_the_argument_only() {
        let context = test_context();
        let mut table = Table::new(&context);
        let linearity = table.fresh_lin_var();
        let (h, rigid) = table.fresh_region_rigid("h1", linearity);
        let pair = table.tuple(vec![h, table.int]);
        let inside = range(10, 20);
        let rows: [(TextRange, &Row); 0] = [];
        assert_eq!(
            sweep(&table, rigid, inside, [(range(30, 31), pair)], rows),
            Some(range(30, 31))
        );
        assert_eq!(
            sweep(&table, rigid, inside, [(range(12, 13), pair)], rows),
            None
        );
        assert_eq!(
            sweep(&table, rigid, inside, [(range(30, 31), table.int)], rows),
            None
        );
    }

    #[test]
    #[should_panic(expected = "escaped past E2024")]
    fn assert_contained_fires() {
        let context = test_context();
        let mut table = Table::new(&context);
        let linearity = table.fresh_lin_var();
        let (h, rigid) = table.fresh_region_rigid("h1", linearity);
        let pair = table.tuple(vec![h, table.int]);
        let rows: [(TextRange, &Row); 0] = [];
        assert_contained(&table, rigid, range(10, 20), [(range(30, 31), pair)], rows);
    }
}
