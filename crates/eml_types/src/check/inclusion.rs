//! 呼び出しのrowの包含のうち、本体の検査の後で決まること (docs/spec/types.mdの「呼び出しの包含を解く」)。包含は
//! 積みながら解くので (`table/flow.rs`)、ここは、rowを終えること、領域のラベル、後から分かった誤り、`mask`を受け持つ。

use std::collections::BTreeMap;

use eml_diagnostics::{Diagnostic, Label};
use eml_hir::{ExprId, ExprKind};

use crate::codes;
use crate::table::{LateFailure, Refusal, Row, Ty, TyShape, UnifyError, Use};

use super::body::{AmbientId, BodyCheck};
use super::report::AmbientSource;

/// 本体の後でもう一度見る呼び出し。
pub(super) struct Call {
    pub(super) callee: Row,
    pub(super) ambient: AmbientId,
    pub(super) source: AmbientSource,
    /// 呼び出しの式と矢印の番号。`mask` の表と同じキーである。
    pub(super) key: (ExprId, usize),
    pub(super) name: String,
}

impl BodyCheck<'_, '_> {
    /// rowの末尾を決め、領域のラベルを流し、誤りと`mask`を記録する。`query`はREPLの`:type`で問い合わせた式の型で、
    /// そこから届く末尾は閉じない。
    pub(super) fn solve_inclusions(&mut self, query: &[Ty]) {
        self.table.run_deferred();
        let keep = self.table.keep_open(query);
        self.table.end_rows();
        let refusals = self.table.solve_regions(query);
        let refusals = self.report_undecided(refusals);
        self.table.close_rows(&self.ambients, &keep);
        self.table.close_regions();
        let late = self.table.late_failures();
        self.report_late(late, refusals);
        self.report_missing_effects();
        let calls = std::mem::take(&mut self.calls);
        for call in &calls {
            let ambient = self.ambients[call.ambient.0 as usize].clone();
            let masks = &mut self.typing.mask_table;
            if let Some(mask) = self.table.call_mask(&call.callee, &ambient, masks) {
                self.typing.masks.insert(call.key, mask);
            }
        }
    }

    /// 型`found`の値を`expected`の型の所で使う。
    pub(super) fn fit(&mut self, found: Ty, expected: Ty) -> Result<(), UnifyError> {
        self.uses.push(Use::Fit(found, expected));
        self.table.flow_into(found, expected)
    }

    /// 型`a`の値を、等しい型`b`の所で使う。
    pub(super) fn equate(&mut self, a: Ty, b: Ty) -> Result<(), UnifyError> {
        self.uses.push(Use::Fit(a, b));
        self.table.unify(a, b)
    }

    /// 値を読んで、背骨の閉じたrowを手前の`count`本だけ開く。
    pub(super) fn read_open(&mut self, ty: Ty, count: usize) -> Ty {
        let opened = self.table.open_spine_prefix(ty, count);
        self.uses.push(Use::Open(ty, opened));
        opened
    }

    /// 本体の読みが使った所をすべて、解き終えた型の上でもう一度確かめる (docs/spec/types.mdの「呼び出しの包含を解
    /// く」)。
    pub(super) fn check_uses(&mut self) -> bool {
        debug_assert!(
            self.holds_errors() || self.calls_are_listed(),
            "the reading lists the row of every argument and every use of a variable"
        );
        self.table.uses_hold(&self.uses, self.function_id.module)
    }

    /// 読んだ本体に誤りがあるか。宣言の誤りが届いた本体も含む。
    fn holds_errors(&self) -> bool {
        self.body.has_errors
            || eml_diagnostics::has_errors(self.diagnostics)
            || (self.typing.exprs.values())
                .any(|&ty| matches!(self.table.shape(ty), TyShape::Error))
    }

    /// 型を付けた呼び出しの引数と、変数と添字を使う式に、1つずつ項目があるか。扉は結果を見ずに積むので、数だけで漏れが
    /// 分かる。`(f a) b`を1つの呼び出しにまとめた後の、型の付かない節は数えない。
    fn calls_are_listed(&self) -> bool {
        let calls = (self.typing.exprs.iter()).map(|(id, _)| match &self.body.exprs[id].kind {
            ExprKind::Call { args, .. } => args.len(),
            ExprKind::VarGet(_)
            | ExprKind::Assign { .. }
            | ExprKind::IndexAssign { .. }
            | ExprKind::Index { .. } => 1,
            _ => 0,
        });
        let listed = (self.uses.iter()).filter(|item| matches!(item, Use::Call(..)));
        listed.count() == calls.sum::<usize>()
    }

    /// 後から分かった誤りを、呼び出しごとにまとめて報告する。
    fn report_late(&mut self, late: Vec<LateFailure>, refusals: Vec<Refusal>) {
        let mut errors: BTreeMap<u32, UnifyError> = BTreeMap::new();
        for LateFailure { call, error } in late {
            self.add_late(&mut errors, call, error);
        }
        for refusal in refusals {
            match refusal.call {
                Some(call) => {
                    let missing = refusal.missing.iter().map(|label| label.effect);
                    let error = UnifyError::MissingEffects(self.table.context.collect(missing));
                    self.add_late(&mut errors, call, error);
                }
                None => self.report_row_pair(&refusal),
            }
        }
        for (call, error) in errors {
            let &Call {
                ref callee,
                ambient,
                ref source,
                key,
                ref name,
            } = &self.calls[call as usize];
            let (callee, key, name) = (callee.clone(), key, name.clone());
            let (ambient, source) = (ambient, source.clone());
            if !self.failed_calls.insert(key.0) {
                continue;
            }
            let range = self.body.exprs[key.0].range;
            self.with_ambient(ambient, source, |this| {
                this.report_call_row(error, &callee, range, &name);
            });
        }
    }

    /// 呼び出しの最初の誤りを残す。足りないエフェクトは1つにまとめる。
    fn add_late(&self, errors: &mut BTreeMap<u32, UnifyError>, call: u32, error: UnifyError) {
        match (errors.get_mut(&call), error) {
            (None, error) => {
                errors.insert(call, error);
            }
            (Some(UnifyError::MissingEffects(all)), UnifyError::MissingEffects(more)) => {
                *all = self.table.context.plus(all, &more);
            }
            (Some(_), _) => {}
        }
    }

    /// 本体を読み終えてから、2つの関数型のrowが合わないと分かったときのE2001。
    fn report_row_pair(&mut self, pair: &Refusal) {
        let labels = self.table.absent_set_labels(&pair.from, &pair.to);
        // 領域を誤りの跡にした後は、もう足りないものがない
        let Some(first) = labels.first() else {
            return;
        };
        let shown = self.show_label(first);
        let span = pair.origin.origin().map(|origin| origin.span);
        let range = span.map_or(self.body.exprs[self.body.root].range, |span| span.range);
        let diagnostic = Diagnostic::error(
            codes::TYPE_MISMATCH,
            "mismatched types",
            Label::new(
                self.file(),
                range,
                format!(
                    "two function types must be equal here, but only one of them performs `{shown}`"
                ),
            ),
        );
        let diagnostic = self.region_labels(diagnostic, &[], &labels.iter().collect::<Vec<_>>());
        self.diagnostics.push(diagnostic);
    }
}
