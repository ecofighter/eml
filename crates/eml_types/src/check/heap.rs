//! `run_heap`の適用の検査 (docs/spec/types.mdの「`run_heap`の適用」)。適用ごとに、引数の範囲の深さを持つ地点の領域の
//! 定数`h`を作る。`h`が範囲の外へ出たかは、`var`と同じく束縛の走査が決める (`scope.rs`)。

use eml_diagnostics::{Diagnostic, Label as DiagnosticLabel, TextRange};
use eml_hir::ExprId;

use crate::codes;
use crate::table::{Label, Token, Ty, TyShape};

use super::body::BodyCheck;
use super::scope::{Scope, ScopeKind};

/// `run_heap`の適用の地点。`callee`は具体化した`run_heap`の型、`arg`は領域の範囲の中で検査する引数である。
#[derive(Debug, Clone, Copy)]
pub(super) struct Region {
    pub site: usize,
    pub callee: Ty,
    pub arg: ExprId,
}

impl BodyCheck<'_, '_> {
    /// `id`の式が`run_heap`の適用の頭なら、その地点の番号を返す。地点は頭の式の順に並び、同じ頭を2度持たないので、
    /// 二分探索の位置が地点の番号である。
    pub(super) fn heap_site(&self, id: ExprId) -> Option<usize> {
        self.body.heap_sites.binary_search(&id).ok()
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

    /// 地点の引数を領域の範囲の中で検査する。範囲は引数の検査だけを包む。呼び出しのほかの部分の型は外の深さで作る
    /// ので、範囲の外へは束縛を通してしか出ない (docs/spec/types.mdの「`run_heap`の適用」)。
    pub(super) fn region_argument(&mut self, region: Region, check: impl FnOnce(&mut Self)) {
        self.with_scope(|this| {
            this.open_region(region);
            check(this);
            None
        });
    }

    /// 具体化した`run_heap`の型`(Unit -> <Heap ?h | ?e> ?a) -> <?e> ?a`の`?h`と`?a`。
    pub(super) fn region_parts(&self, callee: Ty) -> (Ty, Ty) {
        let TyShape::Fn { param, .. } = *self.table.shape(callee) else {
            unreachable!("`run_heap` is a function")
        };
        let TyShape::Fn { row, ret, .. } = self.table.shape(param) else {
            unreachable!("the argument of `run_heap` is a function")
        };
        debug_assert_eq!(
            row.effects().len(),
            1,
            "the argument row of `run_heap` has the one label `Heap h`"
        );
        (row.args()[0], *ret)
    }

    /// 具体化した型の`?h`を、範囲の深さの新しいrigidな定数にする。`?h`は`path`が範囲の深さで作った新しい変数で、
    /// 単一化は失敗しない。
    fn open_region(&mut self, region: Region) {
        let (var, ret) = self.region_parts(region.callee);
        let linearity = self
            .table
            .var_linearity(var)
            .expect("the region of `run_heap` is instantiated as a fresh variable");
        let (rigid_ty, rigid) = self
            .table
            .fresh_region_rigid(&format!("h{}", region.site + 1), linearity);
        // `?h`を範囲の前に束縛するか下げた道があれば、単一化が脱出を記録して地点が定数を失うので、どのビルドでも止める
        assert!(
            self.table.awaits_region(var),
            "no bind reached the region variable before its scope"
        );
        // 失敗すれば、releaseビルドでも定数のない地点を受け入れてE2024が走らないので、必ず止める
        self.equate(var, rigid_ty)
            .expect("a fresh variable unifies with the region constant");
        let head = self.body.heap_sites[region.site];
        self.typing.scopes.push(Scope {
            kind: ScopeKind::Heap {
                head,
                arg: region.arg,
                rigid,
            },
            tokens: vec![Token::Rigid(rigid)],
            head: self.body.exprs[head].range,
            inside: self.body.exprs[region.arg].range,
            value: Some(ret),
        });
    }

    /// 本体で開いた領域か。
    pub(super) fn is_opened(&self, region: Ty) -> bool {
        self.typing.scopes.iter().any(|scope| {
            matches!(scope.kind, ScopeKind::Heap { rigid, .. }
                if self.table.token_occurs(Token::Rigid(rigid), region))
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
        let shown: Vec<_> = self
            .typing
            .scopes
            .iter()
            .filter_map(|scope| match scope.kind {
                ScopeKind::Heap { head, rigid, .. } => Some((head, rigid)),
                ScopeKind::Var { .. } | ScopeKind::Clause { .. } => None,
            })
            .filter(|&(_, rigid)| {
                let token = Token::Rigid(rigid);
                tys.iter().any(|&ty| self.table.token_occurs(token, ty))
                    || labels
                        .iter()
                        .any(|label| self.table.label_carries(token, label))
            })
            .collect();
        let nested = shown.len() >= 2;
        for (head, rigid) in shown {
            diagnostic = diagnostic.with_secondary(DiagnosticLabel::new(
                self.file(),
                self.body.exprs[head].range,
                format!(
                    "`{}` is the region of this `run_heap`",
                    self.table.rigid_name(rigid)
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
