//! `var`の検査 (docs/spec/types.mdの「`var`の変数」)。`var`の範囲は地点ごとの合成のエフェクト`L`を扱うhandleと
//! 同じく検査し、変数を使う所は`L`の`perform`と同じくrowに`L`を求める。`L`は範囲を持つ定数で、範囲の外へ出る
//! 閉包は束縛の走査がE2019にする (`scope.rs`)。推論の後で変数を型で分ける。

use eml_diagnostics::FileId;
use eml_extern::ExternType;

use eml_hir::{Body, ExprId, ExprKind, IndexBase, VarId};

use crate::kind::{Bound, KindOrigin, KindReason, Provenance, Span};
use crate::store::TypeStore;
use crate::table::{ExportMemo, Exporter, Label, Row, Table, Token, Ty, TyShape};
use crate::ty::Linearity;
use crate::written::lower_type;
use crate::{IndexTarget, VarClass};

use super::body::{BodyCheck, BodyTyping, CallRows, Expectation};
use super::report::Origin;
use super::scope::{Scope, ScopeKind};

impl BodyCheck<'_, '_> {
    /// `var x = e`と、その範囲。範囲には初期値の検査より前に入る。変数の型は範囲のものだからである。初期値は範囲の
    /// 外のrowで検査し、範囲は今のrowの前に`L`を足したrowで検査する。値は範囲の値で、範囲の外の深さの変数を
    /// 通して返す (docs/spec/types.mdの「範囲の外へ出る閉包」)。
    pub(super) fn var_scope(
        &mut self,
        id: ExprId,
        var: VarId,
        init: ExprId,
        scope: ExprId,
        expectation: Expectation,
    ) -> Ty {
        let body = self.body;
        let data = &body.vars[var];
        let node = &body.exprs[id];
        let ExprKind::Var { last, .. } = node.kind else {
            unreachable!("a var scope is a var node")
        };
        let exit = last.map_or(node.range, |last| body.exprs[last].range);
        let index = self.typing.scopes.len();
        self.typing.scopes.push(Scope {
            kind: ScopeKind::Var { var, node: id },
            tokens: vec![Token::Effect(data.effect)],
            head: data.range,
            inside: node.range,
            value: None,
        });
        let value = self.with_scope(|this| {
            this.table.scope_effect(data.effect);
            let ty = match data.ty {
                Some(annotation) => {
                    let annotated = lower_type(this.table, &body.types, this.rigids, annotation);
                    let range = body.types[annotation].range;
                    this.check_expr(init, annotated, Origin::Annotation(range));
                    annotated
                }
                None => this.infer_expr(init),
            };
            this.typing.vars.insert(var, ty);
            let outer = this.ambient_row().clone();
            let inner = Row {
                labels: std::iter::once(Label {
                    effect: data.effect,
                    args: Vec::new(),
                })
                .chain(outer.labels.iter().cloned())
                .collect(),
                tail: outer.tail,
            };
            // 持ち越しのパスは範囲を handle と同じく読む
            this.typing.calls.insert(
                id,
                CallRows::Handle {
                    body: inner.clone(),
                    outer,
                },
            );
            let source = this.ambient_source.clone();
            let inner = this.add_ambient(inner);
            let value = this.with_ambient(inner, source, |this| match expectation {
                Expectation::Has(expected, origin) => {
                    this.check_expr(scope, expected, origin);
                    expected
                }
                Expectation::None => this.infer_expr(scope),
            });
            Some((value, exit))
        });
        self.typing.scopes[index].value = value;
        value.expect("a var scope has a value")
    }

    /// 変数の名前の参照。
    pub(super) fn var_get(&mut self, id: ExprId, var: VarId) -> Ty {
        self.use_var(id, var, false);
        let ty = self.var_type(var);
        self.table.widen_outer_lin(ty)
    }

    /// `x <- e`。
    pub(super) fn assign(&mut self, id: ExprId, var: VarId, value: ExprId) -> Ty {
        let ty = self.var_type(var);
        let origin = self.var_origin(var);
        self.check_expr(value, ty, origin);
        self.use_var(id, var, false);
        self.table.unit
    }

    /// `x[i] <- e`。変数の型を `MutArray E` と単一化する。
    pub(super) fn index_assign(
        &mut self,
        id: ExprId,
        var: VarId,
        index: ExprId,
        value: ExprId,
    ) -> Ty {
        let element = self.array_var_element(id, var, true);
        self.check_index(index);
        self.check_expr(value, element, Origin::Inferred);
        self.element_unrestricted(id, element);
        self.use_var(id, var, true);
        self.table.unit
    }

    /// `e[i]`。変数の型がその時点で `Array E` なら変数を読んでから `Array` を読み、そうでなければ変数の型を
    /// `MutArray E` と単一化して配列の変数の要素を読む。変数でない式は `Array E` である。
    pub(super) fn index(&mut self, id: ExprId, base: IndexBase, index: ExprId) -> Ty {
        let (element, target) = match base {
            IndexBase::Var(var) => match self.array_element(self.var_type(var)) {
                Some(element) => (element, IndexTarget::Array),
                None => (
                    self.array_var_element(id, var, false),
                    IndexTarget::ArrayVar,
                ),
            },
            IndexBase::Expr(base) => {
                let found = self.infer_expr(base);
                let element = self.table.fresh_var();
                let array = self.array_type(ExternType::Array, element);
                let range = self.body.exprs[base].range;
                self.expect(range, array, found, &Origin::IndexBase);
                (element, IndexTarget::Array)
            }
        };
        self.check_index(index);
        self.element_unrestricted(id, element);
        match base {
            IndexBase::Var(var) => self.use_var(id, var, true),
            IndexBase::Expr(_) => {
                let row = Row::closed(vec![Label {
                    effect: self.program.panic(),
                    args: Vec::new(),
                }]);
                self.include_use(id, row, "this index");
            }
        }
        self.typing.indexes.insert(id, target);
        element
    }

    fn var_type(&self, var: VarId) -> Ty {
        self.typing.vars.get(var).map_or(self.table.error, |&ty| ty)
    }

    fn var_origin(&self, var: VarId) -> Origin {
        let data = &self.body.vars[var];
        Origin::VarType {
            name: data.name.clone(),
            decl: data.range,
        }
    }

    fn array_type(&mut self, ty: ExternType, element: Ty) -> Ty {
        let def = self.table.extern_type(ty);
        self.table
            .alloc(TyShape::Con(def, vec![element], Vec::new()))
    }

    /// 型が `Array E` の形に決まっていれば、`E` を返す。
    fn array_element(&self, ty: Ty) -> Option<Ty> {
        let array = self.table.extern_type(ExternType::Array);
        match self.table.shape(ty) {
            TyShape::Con(def, args, _) if *def == array => Some(args[0]),
            _ => None,
        }
    }

    /// 変数の型を `MutArray E` と単一化し、`E` を返す。
    fn array_var_element(&mut self, id: ExprId, var: VarId, write: bool) -> Ty {
        let element = self.table.fresh_var();
        let array = self.array_type(ExternType::MutArray, element);
        let ty = self.var_type(var);
        let data = &self.body.vars[var];
        let origin = Origin::IndexedVar {
            name: data.name.clone(),
            decl: data.range,
            write,
        };
        let range = self.body.exprs[id].range;
        self.expect(range, array, ty, &origin);
        element
    }

    fn check_index(&mut self, index: ExprId) {
        let int = self.table.int;
        self.check_expr(index, int, Origin::Index);
    }

    /// 添字で読み書きする要素は `Unr` である。extern の行が要素の型変数を `Unr` に固定するのと同じである。
    /// `MutArray.empty` の要素の型変数は結果にだけ現れて固定されないので、この制約が `Lin` の要素を断る
    /// (docs/spec/types.md の「`var` の変数」)。
    fn element_unrestricted(&mut self, id: ExprId, element: Ty) {
        let range = self.body.exprs[id].range;
        self.with_kind_origin(range, KindReason::Unified, |this| {
            this.table
                .kind_at_most_when_solved(element, Bound::Const(Linearity::Unr))
        });
    }

    /// 変数を使う所は `L` の `perform` と同じく row に `L` を求める。添字は `Panic` も求める。
    fn use_var(&mut self, id: ExprId, var: VarId, index: bool) {
        let data = &self.body.vars[var];
        let mut labels = vec![Label {
            effect: data.effect,
            args: Vec::new(),
        }];
        if index {
            labels.push(Label {
                effect: self.program.panic(),
                args: Vec::new(),
            });
        }
        let name = format!("`{}`", data.name);
        self.include_use(id, Row::closed(labels), &name);
    }

    fn include_use(&mut self, id: ExprId, row: Row, name: &str) {
        let range = self.body.exprs[id].range;
        let report = !self.failed_calls.contains(&id);
        if !self.include_call_row(row, (id, 0), range, name, report) {
            self.failed_calls.insert(id);
        }
    }
}

/// 本体の推論と包含とクラスの制約を解いた後、Kind の問題を解く前に、各変数を型で分ける。`Unr` の変数には `T ≤ Unr`
/// を足す (docs/spec/types.md の「`var` の変数」)。
pub(super) fn classify(
    file: FileId,
    body: &Body,
    table: &mut Table<'_>,
    types: &mut TypeStore,
    typing: &mut BodyTyping,
) {
    let mut_array = table.extern_type(ExternType::MutArray);
    // 多くの`var`が1つの大きな型を共有しても、各節点を1回だけ書き出す
    let mut exports = ExportMemo::default();
    for (var, data) in body.vars.iter() {
        let Some(ty) = typing.vars.get(var).copied() else {
            continue;
        };
        let class = match table.shape(ty) {
            TyShape::Con(def, _, _) if *def == mut_array => VarClass::Array,
            _ => VarClass::Unr,
        };
        typing.var_classes.insert(var, class);
        if class == VarClass::Unr {
            let mut exporter =
                Exporter::diagnostic_with(table, types, std::mem::take(&mut exports));
            let shown = exporter.export(ty);
            exports = exporter.into_memo();
            let reason = KindReason::VarValue {
                var,
                name: data.name.clone(),
                ty: shown,
            };
            let span = Span {
                file,
                range: data.range,
            };
            let previous = table.set_kind_origin(Provenance::at(KindOrigin { span, reason }));
            table.kind_at_most(ty, Bound::Const(Linearity::Unr));
            table.set_kind_origin(previous);
        }
    }
}
