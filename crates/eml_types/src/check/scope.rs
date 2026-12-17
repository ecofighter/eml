//! 範囲の外へ出るものの検査の核 (docs/spec/types.mdの「範囲の外へ出る閉包」)。`var`の地点のエフェクトと領域の
//! rigidな定数は、どちらも`Token`で、値の型、範囲を囲むrow、範囲の外で束縛したものの型の3つの道でだけ範囲の外へ
//! 出る。この検査はその3つの道を、`Token`の種類によらず同じ順に調べる。

use eml_diagnostics::Diagnostic;
use eml_hir::{LocalId, VarId};
use rustc_hash::FxHashSet;

use crate::table::{Label, Row, Table, Token, Ty};

use super::body::BodyTyping;

/// 範囲ごとの鍵。取っておいた診断が、どの範囲の報告を待つかを表す。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ScopeKey {
    Var(VarId),
    /// `run_heap`の適用の地点。`Body::heap_sites`の番号である。
    Heap(usize),
}

/// `Token`が範囲の外へ出る道。
#[derive(Debug)]
pub(super) enum EscapePath {
    /// 範囲の値の型。
    Value,
    /// 範囲を囲むrowのラベル。
    Row(Label),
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
            .find(|label| table.label_carries(token, label))
            .expect("the token occurs in a label of the row");
        return Some(EscapePath::Row(carrier));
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
