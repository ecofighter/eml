//! 持ち越し規則 (docs/spec/effects.md の「継続の多重度と持ち越し規則」)。呼び出しをまたいで持っている値の Kind と、
//! 呼び出しの row の多重度を組にした持ち越しの制約を出す。使用回数のパス (`usage`) は評価の順を区別しないので、
//! 評価の順に沿った生存の計算を別に持つ。呼び出しの評価の順は `eml_hir::call_steps` に従う。Core IR の変換も同じ手順を
//! 読む (docs/spec/expressions.md の「関数適用」)。

use std::collections::BTreeSet;

use eml_diagnostics::FileId;
use eml_hir::{
    Body, EvalStep, ExprId, ExprKind, IndexBase, LocalId, OpMultiplicity, OperationId, PatId,
    Program, Res, Segment, Stmt,
};
use rustc_hash::FxHashMap;

use crate::VarClass;
use crate::check::{BodyTyping, CallRows};
use crate::kind::{
    Across, Bound, CallKind, CarriedValue, Crossing, KindOrigin, KindReason, Provenance, Span,
};
use crate::table::{Table, Ty};
use crate::ty::Multiplicity;

/// 呼び出しをまたいで持ちうる値。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Held {
    Local(LocalId),
    /// 評価済みで消費前の部分式の値。
    Temporary(ExprId),
}

type Live = BTreeSet<Held>;

pub(crate) fn constrain(
    program: &Program,
    file: FileId,
    body: &Body,
    typing: &BodyTyping,
    table: &mut Table<'_>,
    reliable: bool,
    implicit_drops: &FxHashMap<ExprId, Vec<LocalId>>,
) {
    let mut carrying = Carrying {
        program,
        file,
        body,
        typing,
        table,
        reliable,
        implicit_drops,
    };
    carrying.function(body.root);
}

struct Carrying<'a, 'c> {
    program: &'a Program,
    file: FileId,
    body: &'a Body,
    typing: &'a BodyTyping,
    table: &'a mut Table<'c>,
    reliable: bool,
    /// 戻らない呼び出しの前で暗黙に手放す変数 (`BodyTypes::implicit_drops`)。
    implicit_drops: &'a FxHashMap<ExprId, Vec<LocalId>>,
}

/// 1つの呼び出しのうち、(後ろから) すでに歩いた矢印と、矢印の手順が足した値。同じ多重度の境界と同じ報告の`multi`の
/// 操作で2つの矢印をまたぐ値は、出どころまで等しい持ち越しの制約を2つ得るので、歩みで最初のものだけを出す。
#[derive(Default)]
struct Arrows {
    /// 矢印の手順が生きている値の集合に足した値を、足した順に並べる。呼び出しの後にすでに生きている値は入らない。
    added: Vec<Held>,
    position: FxHashMap<Held, usize>,
    /// 歩いた矢印の (多重度の境界, `multi`) ごとに、その組を持つ最後の矢印での`added.len()`。そこから後に足した値は、
    /// その矢印をまたいでいない。
    seen: FxHashMap<(Bound<Multiplicity>, Option<OperationId>), usize>,
}

impl Carrying<'_, '_> {
    /// 持ち上げる関数の本体 (関数、ラムダ、handle の本体、節)。本体の後に持つ値はないので、空の集合から始める。
    fn function(&mut self, root: ExprId) {
        let mut live = Live::new();
        self.expr(root, &mut live);
    }

    /// 評価済みの部分式の値。局所変数そのものなら、その局所変数として持つ。E3006 が無名の途中の値でなく変数を名指しし、
    /// 束縛の位置を示すためである。
    fn evaluated(&self, expr: ExprId) -> Held {
        match self.body.exprs[expr].kind {
            ExprKind::Path(Res::Local(local)) => Held::Local(local),
            _ => Held::Temporary(expr),
        }
    }

    /// 入るとき、`live`は`id`を評価している間と後に持っている値である。戻るときには、`id`の評価の前に持っている値に
    /// 書き換わっている。その場で書き換え、制御が分かれる所でだけ写すので、N個の引数を持つ呼び出しでもN回は写さない
    /// (docs/implementation/architecture.md の「`eml_types` の内部」)。
    fn expr(&mut self, id: ExprId, live: &mut Live) {
        // 参照を写しておき、表を読みながら `&mut self` のメソッドを呼べるようにする
        let body = self.body;
        let typing = self.typing;
        match &body.exprs[id].kind {
            ExprKind::Missing | ExprKind::Literal(_) => {}
            ExprKind::Path(Res::Local(local)) => {
                live.insert(Held::Local(*local));
            }
            ExprKind::Path(_) => {}
            ExprKind::Call { callee, args, .. } => {
                let rows = match typing.calls.get(id) {
                    Some(CallRows::Call {
                        arrows, performs, ..
                    }) => Some((arrows, *performs)),
                    _ => None,
                };
                // translate は、暗黙に手放す変数の `drop` を引数を評価した後、呼び出しの前に置く。その変数は束縛から
                // `drop` まで生きているので、呼び出しそのものはまたがないが、呼ばれる式と引数の評価はまたぐ
                // (docs/spec/core-ir.md の「戻らない呼び出しの前の `drop`」)
                let mut dropped = self.implicit_drops.get(&id);
                let mut crossed = Arrows::default();
                // 評価の順は `eml_hir::call_steps` だけが持つ。後で使う値は後ろの手順から決まるので、その順を逆にたどる。
                // 引数はすべて評価してから矢印を順に適用するので、矢印 i の呼び出しの間は、後で使う値と、評価済みで
                // 後の矢印に渡す引数を持つ (docs/spec/effects.md の「継続の多重度と持ち越し規則」)
                for step in eml_hir::call_steps(body, id).into_iter().rev() {
                    match step {
                        EvalStep::Arrow(index) => {
                            if let Some((arrows, performs)) = rows
                                && let Some(row) = arrows.get(index)
                            {
                                let across = match performs {
                                    Some((at, op)) if at == index => Across::Operation(op),
                                    _ => Across::Row(row),
                                };
                                let crossing = self.crossing(across);
                                self.carry_arrow(id, live, &crossing, &mut crossed);
                            }
                            if index == 0 {
                                live.insert(self.evaluated(*callee));
                            }
                            let arg = self.evaluated(args[index]);
                            if live.insert(arg) {
                                crossed.position.insert(arg, crossed.added.len());
                                crossed.added.push(arg);
                            }
                        }
                        EvalStep::Eval(expr) => {
                            // 重複を除けるのは、最初の矢印から後は矢印の手順だけが生きている値の集合を変えたことに依る
                            // (`eml_hir::call_steps`)
                            crossed = Arrows::default();
                            if let Some(locals) = dropped.take() {
                                live.extend(locals.iter().map(|&local| Held::Local(local)));
                            }
                            live.remove(&self.evaluated(expr));
                            self.expr(expr, live);
                        }
                    }
                }
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let mut then_live = live.clone();
                self.expr(*then_branch, &mut then_live);
                match else_branch {
                    Some(else_branch) => {
                        self.expr(*else_branch, live);
                        live.extend(then_live);
                    }
                    None => *live = then_live,
                }
                self.expr(*condition, live);
            }
            ExprKind::Block { stmts, tail, .. } => {
                if let Some(tail) = tail {
                    self.expr(*tail, live);
                }
                for stmt in stmts.iter().rev() {
                    match stmt {
                        Stmt::Let { pat, init, .. } => {
                            self.unbind(*pat, live);
                            self.expr(*init, live);
                        }
                        Stmt::Functions(functions) => {
                            for function in functions.iter().rev() {
                                self.unbind(function.pat, live);
                                self.expr(function.lambda, live);
                            }
                        }
                        Stmt::Expr(expr) => self.expr(*expr, live),
                    }
                }
            }
            ExprKind::Annot { expr, .. } => self.expr(*expr, live),
            // ローカル関数の組の中の参照は、定義の前から持つ値ではない (docs/spec/linearity.md の「基本の規則」)
            ExprKind::Lambda(closure) => {
                self.function(closure.body);
                let group = body
                    .defining
                    .get(id)
                    .and_then(|&own| body.group_member(own))
                    .map(|member| member.group);
                live.extend(
                    body.closure_captures(closure)
                        .into_iter()
                        .filter(|&local| {
                            group.is_none()
                                || body.group_member(local).map(|member| member.group) != group
                        })
                        .map(Held::Local),
                );
            }
            // handle の本体と節は、捕まえた変数を先頭の引数に持つ関数に持ち上げる (docs/spec/core-ir.md)。捕まえた変数は
            // handle の位置でクロージャに移る
            ExprKind::Handle {
                body: handled,
                init,
                clauses,
                ret,
                effect: _,
            } => {
                // handle の後で使う値は、本体の実行のうち外へ抜けるエフェクト (外側の row) をまたぐ。`return` の節の
                // クロージャは handle の実行 (`prompt$` のフレーム) が持ち、扱うエフェクトの `multi` の区間にも入るので、
                // 本体の row 全体をまたぐ (docs/spec/effects.md の「handler の意味」)
                if let Some(CallRows::Handle {
                    body: body_row,
                    outer,
                }) = typing.calls.get(id)
                {
                    let outer = self.crossing(Across::Row(outer));
                    self.carry(id, live, &outer, &CallKind::Handle);
                    // 状態は本体の実行中、evidence にある。扱うエフェクトの操作が起きると状態は節に渡り、捕まえた
                    // 区間に入らないので、外側の row だけをまたぐ (docs/spec/effects.md の「パラメータ付き handler」)
                    if let Some(init) = init
                        && let Some(&ty) = typing.exprs.get(*init)
                    {
                        let value = CarriedValue::HandlerState {
                            init: body.exprs[*init].range,
                        };
                        self.carry_value(
                            id,
                            ty,
                            value,
                            &outer.mults,
                            outer.multi,
                            &CallKind::Handle,
                        );
                    }
                    let across = self.crossing(Across::Row(body_row));
                    for local in body.closure_captures(&ret.closure) {
                        let Some(&ty) = typing.locals.get(local) else {
                            continue;
                        };
                        let data = &body.locals[local];
                        let value = CarriedValue::ReturnCapture {
                            name: data.name.clone(),
                            binding: data.range,
                            clause: ret.range,
                        };
                        self.carry_value(
                            id,
                            ty,
                            value,
                            &across.mults,
                            across.multi,
                            &CallKind::Handle,
                        );
                    }
                }
                self.function(handled.body);
                live.extend(body.closure_captures(handled).into_iter().map(Held::Local));
                for clause in clauses {
                    self.function(clause.closure.body);
                    live.extend(
                        body.closure_captures(&clause.closure)
                            .into_iter()
                            .map(Held::Local),
                    );
                }
                self.function(ret.closure.body);
                live.extend(
                    body.closure_captures(&ret.closure)
                        .into_iter()
                        .map(Held::Local),
                );
                // 初期値は handle (クロージャの生成と呼び出し) より先に評価する。初期値の中の呼び出しは、handle の後で
                // 使う値と、handle で捕まえる値をまたぐ (docs/spec/expressions.md の「パラメータ付き handler」)
                if let Some(init) = init {
                    self.expr(*init, live);
                }
            }
            ExprKind::Match {
                scrutinee, arms, ..
            } => {
                // 腕を後ろからたどり、`rest`に後の腕の入口で生きている値を集める。ガードが偽なら照合は後の腕へ進むので、
                // ガードの呼び出しは、その腕の本体が使う値に加えて、後の腕が使う値と照合している値をまたぐ。ガードは
                // その場でたどる (docs/spec/effects.mdの「継続の多重度と持ち越し規則」)
                let after = live.clone();
                let held = self.evaluated(*scrutinee);
                let mut rest = Live::new();
                for arm in arms.iter().rev() {
                    let mut arm_live = after.clone();
                    self.expr(arm.body, &mut arm_live);
                    if let Some(guard) = arm.guard {
                        arm_live.extend(rest.iter().copied());
                        arm_live.insert(held);
                        self.expr(guard, &mut arm_live);
                    }
                    self.unbind(arm.pat, &mut arm_live);
                    rest.extend(arm_live);
                }
                live.extend(rest);
                // 照合している値はscrutineeの評価で生まれる
                live.remove(&held);
                self.expr(*scrutinee, live);
            }
            ExprKind::Tuple(elements) => self.parts(elements, live),
            ExprKind::Record { fields, .. } => {
                let values: Vec<ExprId> = fields.iter().map(|&(_, value)| value).collect();
                self.parts(&values, live)
            }
            ExprKind::Update { base, fields } => {
                let parts: Vec<ExprId> = std::iter::once(*base)
                    .chain(fields.iter().map(|&(_, value)| value))
                    .collect();
                self.parts(&parts, live)
            }
            ExprKind::Field { base, .. } => self.expr(*base, live),
            ExprKind::List(elements) => self.list(elements, live),
            ExprKind::Interpolation(segments) => self.interpolation(segments, live),
            ExprKind::Drop(value) => self.expr(*value, live),
            // 変数の範囲は handle の本体になる。範囲の後で使う値は外側の row をまたぐ。配列の変数は、`Lin` の状態を
            // 持つ handle と同じく、状態の配列も外側の row をまたぐ (docs/spec/linearity.md の「配列の変数」)。
            // 範囲の中の値は、handle の本体と同じく範囲の中だけで数える
            ExprKind::Var {
                var,
                init,
                body: scope,
                ..
            } => {
                if let Some(CallRows::Handle { outer, .. }) = typing.calls.get(id) {
                    let outer = self.crossing(Across::Row(outer));
                    self.carry(id, live, &outer, &CallKind::Var);
                    if typing.var_classes.get(*var) == Some(&VarClass::Array)
                        && let Some(state) = typing.vars.get(*var)
                    {
                        let data = &body.vars[*var];
                        let value = CarriedValue::VarState {
                            name: data.name.clone(),
                            decl: data.range,
                        };
                        self.carry_value(
                            id,
                            *state,
                            value,
                            &outer.mults,
                            outer.multi,
                            &CallKind::Var,
                        );
                    }
                }
                let mut scope_live = Live::new();
                self.expr(*scope, &mut scope_live);
                live.extend(scope_live);
                self.expr(*init, live);
            }
            ExprKind::VarGet(_) => {}
            ExprKind::Assign { value, .. } => self.expr(*value, live),
            ExprKind::IndexAssign { index, value, .. } => self.parts(&[*index, *value], live),
            ExprKind::Index { base, index } => match base {
                IndexBase::Var(_) => self.expr(*index, live),
                IndexBase::Expr(base) => self.parts(&[*base, *index], live),
            },
        }
    }

    /// 左から順に評価する部分。ある部分を評価している間は、それより前に評価した部分の値を持っている。
    fn parts(&mut self, parts: &[ExprId], live: &mut Live) {
        live.extend(parts.iter().map(|&part| Held::Temporary(part)));
        for &part in parts.iter().rev() {
            live.remove(&Held::Temporary(part));
            self.expr(part, live);
        }
    }

    /// リストの要素も左から評価するが、評価済みの要素は最初の要素1つで代表させる。要素の型はどれも同じなので、
    /// 持ち越しの制約も同じになる。`parts`のように1つずつ持つと、前の要素のすべてが後の要素の呼び出しをまたぐので、
    /// `multi`のrowの中の呼び出しのリストは要素の数の2乗の時間がかかる
    /// (docs/implementation/architecture.md の「`eml_types` の内部」)。
    fn list(&mut self, elements: &[ExprId], live: &mut Live) {
        let Some((&first, rest)) = elements.split_first() else {
            return;
        };
        if !rest.is_empty() {
            live.insert(Held::Temporary(first));
        }
        for &element in rest.iter().rev() {
            self.expr(element, live);
        }
        live.remove(&Held::Temporary(first));
        self.expr(first, live);
    }

    /// 補間の穴も左から評価するが、組み立て中の文字列は持っている値に足さない。`String` は `Unr` なので、持っていても
    /// 制約が増えないため (docs/implementation/architecture.md の「`eml_types` の内部」)。
    fn interpolation(&mut self, segments: &[Segment], live: &mut Live) {
        for hole in segments.iter().rev().filter_map(Segment::hole) {
            self.expr(hole, live);
        }
    }

    fn unbind(&self, pat: PatId, live: &mut Live) {
        for local in self.body.pat_bindings(pat) {
            live.remove(&Held::Local(local));
        }
    }

    /// `across` の多重度の成分と、報告が指す `multi` の操作。持っている値によらないので、値ごとでなく、またぐ式
    /// ごとに1回だけ求める。どの成分も `Never` か `Once` に決まっていれば、制約は破れないので成分を空にする。
    /// 等しい成分は最初の順で1つだけ残す。2つの`multi`のエフェクトのラベルはどちらも`Multi`を与え、2つ目は同じ制約を
    /// 繰り返すだけだからである。
    fn crossing(&self, across: Across<'_>) -> Crossing {
        let mut mults = match across {
            Across::Row(row) => self.table.row_multiplicities(row),
            Across::Operation(op) => vec![Bound::Const(self.table.operation_multiplicity(op))],
        };
        if mults
            .iter()
            .all(|mult| matches!(mult, Bound::Const(Multiplicity::Never | Multiplicity::Once)))
        {
            return Crossing {
                mults: Vec::new(),
                multi: None,
            };
        }
        let mut kept = 0;
        for index in 0..mults.len() {
            if !mults[..kept].contains(&mults[index]) {
                mults[kept] = mults[index];
                kept += 1;
            }
        }
        mults.truncate(kept);
        let multi = if self.reliable {
            self.multi_operation(across)
        } else {
            None
        };
        Crossing { mults, multi }
    }

    /// 式 `at` をまたいで `held` を持つ。値ごとに、型の Kind と `crossing` の多重度の組で持ち越しの制約を出す。
    fn carry(&mut self, at: ExprId, held: &Live, crossing: &Crossing, call: &CallKind) {
        if crossing.mults.is_empty() {
            return;
        }
        for &value in held {
            if let Some((ty, carried)) = self.held(value) {
                self.carry_value(at, ty, carried, &crossing.mults, crossing.multi, call);
            }
        }
    }

    /// 呼び出しの矢印の1つ。`carry`が出すものから、この呼び出しで先に歩いた矢印が同じ値、多重度の境界、`multi`で
    /// すでに出した制約を除いて出す。除いた制約は先のものと等しく、報告する違反も残る持ち越し (最も早い出どころ、
    /// 同じならば先のもの) も、後の等しい制約には依らない。
    fn carry_arrow(&mut self, at: ExprId, live: &Live, crossing: &Crossing, crossed: &mut Arrows) {
        if crossing.mults.is_empty() {
            return;
        }
        let starts: Vec<Option<usize>> = crossing
            .mults
            .iter()
            .map(|&mult| crossed.seen.get(&(mult, crossing.multi)).copied())
            .collect();
        let mut new_mults = Vec::with_capacity(crossing.mults.len());
        let mut emit = |this: &mut Self, value: Held, position: Option<usize>| {
            new_mults.clear();
            for (&mult, start) in crossing.mults.iter().zip(&starts) {
                let new = match start {
                    None => true,
                    Some(start) => position.is_some_and(|p| p >= *start),
                };
                if new && !matches!(mult, Bound::Const(Multiplicity::Never | Multiplicity::Once)) {
                    new_mults.push(mult);
                }
            }
            if !new_mults.is_empty()
                && let Some((ty, carried)) = this.held(value)
            {
                this.carry_value(at, ty, carried, &new_mults, crossing.multi, &CallKind::Call);
            }
        };
        if starts.iter().any(Option::is_none) {
            for &value in live {
                emit(self, value, crossed.position.get(&value).copied());
            }
        } else if let Some(&from) = starts.iter().flatten().min() {
            let mut values: Vec<(Held, usize)> = (from..crossed.added.len())
                .map(|p| (crossed.added[p], p))
                .collect();
            values.sort_unstable();
            for (value, p) in values {
                emit(self, value, Some(p));
            }
        }
        for &mult in &crossing.mults {
            crossed
                .seen
                .insert((mult, crossing.multi), crossed.added.len());
        }
    }

    fn carry_value(
        &mut self,
        at: ExprId,
        ty: Ty,
        value: CarriedValue,
        mults: &[Bound<Multiplicity>],
        multi: Option<OperationId>,
        call: &CallKind,
    ) {
        if mults.is_empty() {
            return;
        }
        let origin = if self.reliable {
            Provenance::at(KindOrigin {
                span: Span {
                    file: self.file,
                    range: self.body.exprs[at].range,
                },
                reason: KindReason::CarriedAcross {
                    value,
                    multi,
                    call: call.clone(),
                },
            })
        } else {
            Provenance::Suppressed
        };
        let previous = self.table.set_kind_origin(origin);
        self.table.carry(ty, mults);
        self.table.set_kind_origin(previous);
    }

    /// 報告が指す `multi` の操作。row を解き、`multi` の操作を持つ最初のラベルのエフェクトから、宣言の順で最初の `multi`
    /// の操作を選ぶ。row を束縛するのはこの本体の検査だけで、このパスはその後に動くので、報告のときに解いても同じ結果に
    /// なる。
    fn multi_operation(&self, across: Across<'_>) -> Option<OperationId> {
        let program = self.program;
        match across {
            Across::Operation(op) => Some(op),
            Across::Row(row) => self.table.resolved_labels(row).find_map(|label| {
                program[label.effect]
                    .operations
                    .iter()
                    .copied()
                    .find(|&op| matches!(program[op].multiplicity, OpMultiplicity::Multi))
            }),
        }
    }

    fn held(&self, value: Held) -> Option<(Ty, CarriedValue)> {
        match value {
            Held::Local(local) => {
                let ty = *self.typing.locals.get(local)?;
                // 隠れた `$k` は書き手が名前を知らないので、節を指す (docs/spec/effects.md の「継続の多重度と持ち越し規則」)
                if let Some(clause) = self.body.fn_clause(local) {
                    let value = CarriedValue::FnClauseContinuation {
                        clause: clause.range,
                    };
                    return Some((ty, value));
                }
                let data = &self.body.locals[local];
                Some((
                    ty,
                    CarriedValue::Local {
                        name: data.name.clone(),
                        binding: data.range,
                    },
                ))
            }
            Held::Temporary(expr) => {
                let ty = *self.typing.exprs.get(expr)?;
                Some((ty, CarriedValue::Temporary(self.body.exprs[expr].range)))
            }
        }
    }
}

#[cfg(test)]
mod golden;

#[cfg(test)]
mod tests {
    use eml_hir::OperationId;

    use crate::kind::{Bound, Carry, KindReason, Provenance};
    use crate::ty::Multiplicity;

    /// 持ち越しのパスが`name`の本体に足す持ち越しの制約。
    fn carries(text: &str, name: &str) -> Vec<Carry> {
        let (program, files) = crate::test_program_with_files(text);
        let context = crate::context::Context::new(&program);
        let signatures = crate::check::signatures(&program, &context);
        let mut types = crate::TypeStore::new(&program, context.data_kinds.clone());
        let id = program
            .functions()
            .find(|(_, function)| function.name == name)
            .map(|(id, _)| id)
            .unwrap();
        let (mut body, diagnostics) =
            crate::check::check_body(&program, &files, &context, &signatures, id, &mut types)
                .unwrap();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        body.take_problem().carries
    }

    /// `run`は、与えた関数を1つの呼び出しで適用する。`step`は`choose`を、`other`は`pick`を行い、どちらも`multi`
    /// である。`both`は両方を行うので、そのrowは`Multi`を2つ与える。
    fn chain(arrows: &[&str]) -> String {
        let mut text = String::from(
            "effect Choose where\n  multi choose : Unit -> Bool\n\n\
             effect Pick where\n  multi pick : Unit -> Bool\n\n\
             step : a -> <Choose> a\nstep x = if choose () then x else x\n\n\
             other : a -> <Pick> a\nother x = if pick () then x else x\n\n\
             both : a -> <Choose, Pick> a\nboth x = if choose () && pick () then x else x\n\n\
             run : Unit -> <Choose, Pick> Int\nrun () = ",
        );
        for arrow in arrows {
            text.push_str(arrow);
            text.push(' ');
        }
        text.push_str("5\n");
        text
    }

    type Key = (u32, Bound<Multiplicity>, Option<OperationId>);

    /// 制約ごとの値、境界、`multi`と、それらがすべて違うか。
    fn keys(carries: &[Carry]) -> (Vec<Key>, bool) {
        let keys: Vec<Key> = carries
            .iter()
            .map(|carry| {
                let Provenance::At(origin) = &carry.origin else {
                    panic!("a reliable body gives every carry an origin");
                };
                let KindReason::CarriedAcross { value, multi, .. } = &origin.reason else {
                    panic!("the carry pass gives `CarriedAcross`");
                };
                (u32::from(value.key().start()), carry.mult, *multi)
            })
            .collect();
        let distinct: rustc_hash::FxHashSet<Key> = keys.iter().copied().collect();
        let all_distinct = distinct.len() == keys.len();
        (keys, all_distinct)
    }

    #[test]
    fn a_value_held_across_many_arrows_of_one_row_is_carried_once() {
        let (keys, distinct) = keys(&carries(&chain(&["step"; 64]), "run"));
        assert!(distinct);
        assert_eq!(keys.len(), 62);
    }

    #[test]
    fn a_value_held_across_arrows_of_two_multi_operations_is_carried_once_per_operation() {
        let arrows: Vec<&str> = (0..64)
            .map(|i| if i % 2 == 0 { "step" } else { "other" })
            .collect();
        let (keys, distinct) = keys(&carries(&chain(&arrows), "run"));
        assert!(distinct);
        assert_eq!(keys.len(), 62 + 61);
    }

    #[test]
    fn a_row_with_two_multi_effects_carries_a_value_once() {
        let (keys, distinct) = keys(&carries(&chain(&["both"; 64]), "run"));
        assert!(distinct);
        assert_eq!(keys.len(), 62);
    }
}
