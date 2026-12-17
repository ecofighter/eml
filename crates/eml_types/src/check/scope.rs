//! 範囲の外へ出るものの検査の核 (docs/spec/types.mdの「範囲の外へ出る閉包」)。`var`の地点のエフェクト、領域の
//! rigidな定数、節の操作ごとの型変数は、どれも`Token`である。どれも、値の型、範囲を囲むrow、範囲の外で束縛した
//! ものの型の3つの道で範囲の外へ出る。この検査はその3つの道を、`Token`の種類によらず同じ順に調べる。節の変数には
//! ほかに状態の型とエフェクトの型引数の道があり、`operation.rs`が先に調べる (docs/spec/types.mdの
//! 「操作の型変数の範囲」)。

use eml_diagnostics::{Diagnostic, TextRange};
use eml_hir::{Body, ExprId, LocalId, VarId};
use rustc_hash::FxHashSet;

use crate::table::{Label, Row, Table, Token, Ty};

use super::body::{BodyTyping, CallRows};

/// 範囲ごとの鍵。取っておいた診断が、どの範囲の報告を待つかを表す。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ScopeKey {
    Var(VarId),
    /// `run_heap`の適用の地点。`Body::heap_sites`の番号である。
    Heap(usize),
    /// handle式と、その節の番号。
    Clause(ExprId, usize),
}

/// `Token`が範囲の外へ出る道。
#[derive(Debug)]
pub(super) enum EscapePath {
    /// 範囲の値の型。
    Value,
    /// 範囲を囲むrowのラベル。
    Row(Label),
    /// 範囲を囲むrowの末尾。`Token::Row`だけがこの道を通る。
    Tail,
    /// 範囲の外で束縛した`var`。
    Var(VarId),
    /// 範囲の外で束縛した局所変数。
    Local(LocalId),
}

/// 取っておいたE2002。範囲の外で範囲のラベルが足りなかった呼び出しの診断で、同じ本体がそれらの範囲のどれかに
/// 脱出の診断を出さなかったときにだけ出す (docs/spec/types.mdの「範囲の外へ出る閉包」)。
pub(crate) struct Withheld {
    pub scopes: Vec<ScopeKey>,
    pub diagnostic: Diagnostic,
}

/// `token`が範囲の外へ出る道を、値、row、外の`var`、外の局所変数の順に調べて、最初に見つかった道を返す。
/// 外の`var`と局所変数は後ろから見て最初の1つを返す。診断は道ごとに束縛を1つだけ名指すからである。`value`と`row`は、その道を持たない範囲では`None`にする。
pub(super) fn escape_path(
    table: &Table<'_>,
    typing: &BodyTyping,
    token: Token,
    value: Option<Ty>,
    row: Option<&Row>,
    outer_vars: &[VarId],
    outer_locals: &[LocalId],
) -> Option<EscapePath> {
    if value.is_some_and(|ty| table.token_occurs(token, ty)) {
        return Some(EscapePath::Value);
    }
    if let Some(row) = row
        && table.token_occurs_in_row(token, row)
    {
        let carrier = table
            .resolve_row(row)
            .labels
            .into_iter()
            .find(|label| table.label_carries(token, label));
        return Some(carrier.map_or(EscapePath::Tail, EscapePath::Row));
    }
    let outer_var = outer_vars.iter().rev().find(|&&outer| {
        typing
            .vars
            .get(outer)
            .is_some_and(|scope| table.token_occurs(token, scope.ty))
    });
    if let Some(&var) = outer_var {
        return Some(EscapePath::Var(var));
    }
    outer_locals
        .iter()
        .rev()
        .find(|&&local| {
            typing
                .locals
                .get(local)
                .is_some_and(|&ty| table.token_occurs(token, ty))
        })
        .map(|&local| EscapePath::Local(local))
}

/// 取っておいたE2002を出す。足りなかった範囲のどれかが脱出の診断を受けなかったときに出す。
pub(super) fn release_withheld(
    typing: &mut BodyTyping,
    escaped: &FxHashSet<ScopeKey>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for withheld in std::mem::take(&mut typing.withheld) {
        if releases(&withheld.scopes, escaped) {
            diagnostics.push(withheld.diagnostic);
        }
    }
}

fn releases(withheld: &[ScopeKey], escaped: &FxHashSet<ScopeKey>) -> bool {
    withheld.iter().any(|scope| !escaped.contains(scope))
}

/// 本体の型付けが持つ型を、それを持つ式か束縛の範囲と並べる。`skip`の式は除く。範囲の外に印がないことを
/// debugビルドで確かめるときに使う。
pub(super) fn typed_ranges<'t>(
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
                .map(|(var, scope)| (body.vars[var].range, scope.ty)),
        )
}

/// 本体の型付けが持つrowを、それを持つ式の範囲と並べる。呼び出し、handle、呼び出しの矢印、ラムダのrowである。
pub(super) fn row_ranges<'t>(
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
    calls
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
        )
}

/// 範囲`inside`の外にある型かrowで、`token`を持つ最初のものの範囲を返す。
pub(super) fn sweep<'r>(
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
    use la_arena::{Idx, RawIdx};
    use rustc_hash::FxHashSet;

    use super::{ScopeKey, releases};

    fn var(index: u32) -> ScopeKey {
        ScopeKey::Var(Idx::from_raw(RawIdx::from_u32(index)))
    }

    #[test]
    fn a_withheld_e2002_is_released_unless_every_scope_got_its_escape() {
        let escaped: FxHashSet<ScopeKey> = [var(0)].into_iter().collect();
        assert!(!releases(&[var(0)], &escaped));
        assert!(releases(&[var(1)], &escaped));
        assert!(releases(&[var(0), var(1)], &escaped));
        assert!(releases(&[var(0)], &FxHashSet::default()));
    }
}
