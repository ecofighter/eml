//! 持ち越し規則 (docs/spec/effects.md の「継続の多重度と持ち越し規則」)。呼び出しをまたいで持っている値の Kind と、
//! 呼び出しの row の多重度を組にした持ち越しの制約を出す。使用回数のパス (`usage`) は評価の順を区別しないので、
//! 評価の順に沿った生存の計算を別に持つ。呼び出しの評価の順は `eml_hir::call_steps` に従う。Core IR の変換も同じ手順を
//! 読む (docs/spec/expressions.md の「関数適用」)。
//!
//! 値がまたぐ出来事(呼び出しの矢印、`handle`、`var`)は、その場では制約にしない。多重度の境界ごとの記録に積み、値を
//! 手放すとき(後ろ向きの歩きでは、値が生まれる束縛か評価に着いたとき)に、その値が持っている間に積んだ出来事のうち
//! 範囲が最も前のものだけを制約にする(docs/implementation/architecture.mdの「`eml_types`の内部」)。

use std::collections::BTreeSet;
use std::collections::hash_map::Entry;

use eml_diagnostics::{FileId, TextSize};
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

/// 歩きの時刻。出来事ごとに1つ進む。値の時刻は持ち始めた時の時刻で、それより大きい時刻の出来事をまたぐ。
type Stamp = u32;

/// 1つの`multi`の操作の、出来事の時刻と境界の位置の列。
type Marks = (Option<OperationId>, Vec<(Stamp, usize)>);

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
        frames: Vec::new(),
        now: 0,
        carries: Vec::new(),
    };
    carrying.function(body.root);
    carrying.flush();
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
    /// 歩いている持ち上げる関数と`var`の範囲。中の範囲が後に来る。
    frames: Vec<Frame>,
    now: Stamp,
    /// 決めた持ち越し。最後に出す順に並べて表に入れる。
    carries: Vec<Decided>,
}

/// 1つの持ち上げる関数か`var`の範囲の歩きの状態。範囲の中の出来事は、範囲の外で持つ値がまたがないので、範囲ごとに
/// 別の記録を持つ。
#[derive(Default)]
struct Frame {
    /// 持っている値と、その値を持ち始めた時刻。
    live: FxHashMap<Held, Stamp>,
    /// 範囲の中のすべての出来事の記録。
    logs: Logs,
    /// 開いている枝ごとの、その枝で持ち始めた値。
    branches: Vec<Vec<Held>>,
}

/// 多重度の境界ごとの出来事の記録。
#[derive(Default)]
struct Logs {
    /// 多重度の境界を番号にする表と、番号ごとの境界。
    keys: FxHashMap<Bound<Multiplicity>, usize>,
    bounds: Vec<Bound<Multiplicity>>,
    /// 境界ごとの記録。
    logs: Vec<Vec<Logged>>,
    /// 境界ごとの最後の出来事の時刻と、それを時刻の順に並べたもの。値を手放すときは、その値より後に出来事のあった境界
    /// だけを見る。
    latest: Vec<Stamp>,
    recent: BTreeSet<(Stamp, usize)>,
}

/// 1つの境界の記録の項目。1つのまたぐ式の出来事をまとめる。記録は下から上へ時刻が増え、範囲が減らない。範囲が厳しく
/// 大きい項目は、後に積む項目が降ろす。その項目をまたぐ値は、後の項目もまたぎ、そちらのほうが範囲が前だからである。
struct Logged {
    at: ExprId,
    range: (TextSize, TextSize),
    call: CallKind,
    /// 最後の出来事の時刻。
    last: Stamp,
    /// `multi`の操作ごとの、出来事の時刻と、その出来事の成分の中での境界の位置。1つの呼び出しの矢印は、同じ項目に時刻を
    /// 足す。同じ呼び出しの同じ境界と`multi`の矢印を2つまたぐ値は、出どころまで等しい制約を2つ得るので、歩きで最初の
    /// ものだけを出す。
    marks: Vec<Marks>,
}

/// 決めた持ち越しの制約。`(stamp, rank, place)`が出す順で、出来事ごとにその場で出したときと同じ順である。
struct Decided {
    stamp: Stamp,
    rank: Rank,
    /// 出来事の成分の中での境界の位置。
    place: usize,
    at: ExprId,
    value: Value,
    mult: Bound<Multiplicity>,
    multi: Option<OperationId>,
    call: CallKind,
}

/// 同じ出来事の中での順。持っている値が先で、`handle`と`var`がその場で持ち越す値が後に来る。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Held(Held),
    State,
    Capture(usize),
}

enum Value {
    Held(Held),
    Other(Ty, CarriedValue),
}

impl Logs {
    fn key(&mut self, mult: Bound<Multiplicity>) -> usize {
        let next = self.logs.len();
        let key = *self.keys.entry(mult).or_insert(next);
        if key == next {
            self.bounds.push(mult);
            self.logs.push(Vec::new());
            self.latest.push(0);
        }
        key
    }

    /// 境界`mult`の記録に、またぐ式`at`の出来事を積む。
    fn push(&mut self, event: &Event<'_>, mult: Bound<Multiplicity>, place: usize) {
        let key = self.key(mult);
        let log = &mut self.logs[key];
        match log.last_mut() {
            // 同じ呼び出しの前の矢印の項目。範囲は同じなので降ろすものはない
            Some(top) if top.at == event.at => {
                top.last = event.stamp;
                match top
                    .marks
                    .iter_mut()
                    .find(|(multi, _)| *multi == event.multi)
                {
                    Some((_, marks)) => marks.push((event.stamp, place)),
                    None => top.marks.push((event.multi, vec![(event.stamp, place)])),
                }
            }
            _ => {
                // 範囲が同じ項目も降ろす。それをまたいで持つ値は新しい項目もまたぎ、どちらの制約も両辺が等しい
                while log.last().is_some_and(|logged| logged.range >= event.range) {
                    log.pop();
                }
                log.push(Logged {
                    at: event.at,
                    range: event.range,
                    call: event.call.clone(),
                    last: event.stamp,
                    marks: vec![(event.multi, vec![(event.stamp, place)])],
                });
            }
        }
        self.recent.remove(&(self.latest[key], key));
        self.latest[key] = event.stamp;
        self.recent.insert((event.stamp, key));
    }

    /// 時刻`since`から持っていた値`value`の持ち越しの制約を決める。境界ごとに、範囲が最も前の出来事を取る。報告するの
    /// はそれで、範囲が後の出来事の制約は、どの違反もどの残す制約も変えないからである
    /// (docs/implementation/architecture.mdの「`eml_types`の内部」)。
    fn decide(&self, since: Stamp, value: Held, carries: &mut Vec<Decided>) {
        for &(_, key) in self.recent.range((since + 1, 0)..) {
            let log = &self.logs[key];
            // 最後の出来事は`since`より後なので、`first`は記録の中にある
            let logged = &log[log.partition_point(|logged| logged.last <= since)];
            for (multi, marks) in &logged.marks {
                let at = marks.partition_point(|&(stamp, _)| stamp <= since);
                if let Some(&(stamp, place)) = marks.get(at) {
                    carries.push(Decided {
                        stamp,
                        rank: Rank::Held(value),
                        place,
                        at: logged.at,
                        value: Value::Held(value),
                        mult: self.bounds[key],
                        multi: *multi,
                        call: logged.call.clone(),
                    });
                }
            }
        }
    }
}

/// 記録に積む1つの出来事。
struct Event<'e> {
    at: ExprId,
    range: (TextSize, TextSize),
    stamp: Stamp,
    multi: Option<OperationId>,
    call: &'e CallKind,
}

impl Carrying<'_, '_> {
    fn frame(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("the walk is inside a frame")
    }

    /// 持ち上げる関数の本体(関数、ラムダ、handleの本体、節)。本体の後に持つ値はないので、空の範囲から始める。本体の
    /// 初めでまだ持っている値(引数と捕まえた変数)は、そこで手放す。
    fn function(&mut self, root: ExprId) {
        self.frames.push(Frame::default());
        self.expr(root);
        self.close_frame();
    }

    /// 範囲を閉じ、まだ持っている値を手放す。手放した値を返す。
    fn close_frame(&mut self) -> Vec<Held> {
        #[expect(clippy::disallowed_methods, reason = "直後に整列する")]
        let mut held: Vec<Held> = self.frame().live.keys().copied().collect();
        held.sort_unstable();
        for &value in &held {
            self.release(value);
        }
        self.frames.pop();
        held
    }

    /// 評価済みの部分式の値。局所変数そのものなら、その局所変数として持つ。E3006 が無名の途中の値でなく変数を名指しし、
    /// 束縛の位置を示すためである。
    fn evaluated(&self, expr: ExprId) -> Held {
        match self.body.exprs[expr].kind {
            ExprKind::Path(Res::Local(local)) => Held::Local(local),
            _ => Held::Temporary(expr),
        }
    }

    /// 値を持ち始める。もう持っていれば、持ち始めた時刻は変えない。
    fn hold(&mut self, value: Held) {
        let now = self.now;
        let frame = self.frame();
        if let Entry::Vacant(slot) = frame.live.entry(value) {
            slot.insert(now);
            if let Some(branch) = frame.branches.last_mut() {
                branch.push(value);
            }
        }
    }

    /// 式`expr`の評価の前は、その値を持っていない。局所変数はその参照を歩くとまた持つので、持ったままにする。
    fn evaluate(&mut self, expr: ExprId) {
        if let held @ Held::Temporary(_) = self.evaluated(expr) {
            self.release(held);
        }
    }

    /// 値を手放し、持っている間にまたいだ出来事から持ち越しの制約を決める。
    fn release(&mut self, value: Held) -> bool {
        let frame = self.frames.last_mut().expect("the walk is inside a frame");
        let Some(since) = frame.live.remove(&value) else {
            return false;
        };
        frame.logs.decide(since, value, &mut self.carries);
        true
    }

    /// 1つだけが動く枝を順に歩き、枝ごとに、その枝の終わりに手放した値を返す。手放すのは、枝の中で持ち始めた値が、ほかの
    /// 枝の出来事をまたがないからである。呼び手は、枝の前の出来事に着く所で持ち直す。最後の枝の値は手放さず、持ったまま
    /// 残す。`else if`の鎖のように最後の枝が入れ子になっても、値を段ごとに持ち直さないためである。
    fn branches(&mut self, branches: impl ExactSizeIterator<Item = ExprId>) -> Vec<Vec<Held>> {
        let count = branches.len();
        let mut started = Vec::with_capacity(count);
        for (index, branch) in branches.enumerate() {
            if index + 1 == count {
                self.expr(branch);
                started.push(Vec::new());
                continue;
            }
            self.frame().branches.push(Vec::new());
            self.expr(branch);
            let mut values = self.frame().branches.pop().expect("the branch is open");
            values.retain(|&value| self.release(value));
            started.push(values);
        }
        started
    }

    /// 入るとき、持っている値は`id`を評価している間と後に持っている値である。戻るときには、`id`の評価の前に持っている
    /// 値に書き換わっている。枝の中でも1つの集合をその場で書き換え、写さない(docs/implementation/architecture.mdの
    /// 「`eml_types`の内部」)。
    fn expr(&mut self, id: ExprId) {
        // 参照を写しておき、表を読みながら `&mut self` のメソッドを呼べるようにする
        let body = self.body;
        let typing = self.typing;
        match &body.exprs[id].kind {
            ExprKind::Missing | ExprKind::Literal(_) => {}
            ExprKind::Path(Res::Local(local)) => self.hold(Held::Local(*local)),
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
                                let stamp = self.tick();
                                self.cross(id, stamp, &crossing, CallKind::Call);
                            }
                            if index == 0 {
                                self.hold(self.evaluated(*callee));
                            }
                            self.hold(self.evaluated(args[index]));
                        }
                        EvalStep::Eval(expr) => {
                            if let Some(locals) = dropped.take() {
                                for &local in locals {
                                    self.hold(Held::Local(local));
                                }
                            }
                            self.evaluate(expr);
                            self.expr(expr);
                        }
                    }
                }
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                match else_branch {
                    Some(else_branch) => {
                        let started = self.branches([*then_branch, *else_branch].into_iter());
                        for value in started.into_iter().flatten() {
                            self.hold(value);
                        }
                    }
                    None => self.expr(*then_branch),
                }
                self.expr(*condition);
            }
            ExprKind::Block { stmts, tail, .. } => {
                if let Some(tail) = tail {
                    self.expr(*tail);
                }
                for stmt in stmts.iter().rev() {
                    match stmt {
                        Stmt::Let { pat, init, .. } => {
                            self.unbind(*pat);
                            self.expr(*init);
                        }
                        Stmt::Functions(functions) => {
                            for function in functions.iter().rev() {
                                self.unbind(function.pat);
                                self.expr(function.lambda);
                            }
                        }
                        Stmt::Expr(expr) => self.expr(*expr),
                    }
                }
            }
            ExprKind::Annot { expr, .. } => self.expr(*expr),
            // ローカル関数の組の中の参照は、定義の前から持つ値ではない (docs/spec/linearity.md の「基本の規則」)
            ExprKind::Lambda(closure) => {
                self.function(closure.body);
                let group = body
                    .defining
                    .get(id)
                    .and_then(|&own| body.group_member(own))
                    .map(|member| member.group);
                for local in body.closure_captures(closure) {
                    if group.is_none()
                        || body.group_member(local).map(|member| member.group) != group
                    {
                        self.hold(Held::Local(local));
                    }
                }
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
                    let stamp = self.tick();
                    self.cross(id, stamp, &outer, CallKind::Handle);
                    // 状態は本体の実行中、evidence にある。扱うエフェクトの操作が起きると状態は節に渡り、捕まえた
                    // 区間に入らないので、外側の row だけをまたぐ (docs/spec/effects.md の「パラメータ付き handler」)
                    if let Some(init) = init
                        && let Some(&ty) = typing.exprs.get(*init)
                    {
                        let value = CarriedValue::HandlerState {
                            init: body.exprs[*init].range,
                        };
                        self.carry_now(stamp, Rank::State, id, ty, value, &outer, CallKind::Handle);
                    }
                    let across = self.crossing(Across::Row(body_row));
                    for (index, local) in
                        body.closure_captures(&ret.closure).into_iter().enumerate()
                    {
                        let Some(&ty) = typing.locals.get(local) else {
                            continue;
                        };
                        let data = &body.locals[local];
                        let value = CarriedValue::ReturnCapture {
                            name: data.name.clone(),
                            binding: data.range,
                            clause: ret.range,
                        };
                        self.carry_now(
                            stamp,
                            Rank::Capture(index),
                            id,
                            ty,
                            value,
                            &across,
                            CallKind::Handle,
                        );
                    }
                }
                self.function(handled.body);
                for local in body.closure_captures(handled) {
                    self.hold(Held::Local(local));
                }
                for clause in clauses {
                    self.function(clause.closure.body);
                    for local in body.closure_captures(&clause.closure) {
                        self.hold(Held::Local(local));
                    }
                }
                self.function(ret.closure.body);
                for local in body.closure_captures(&ret.closure) {
                    self.hold(Held::Local(local));
                }
                // 初期値は handle (クロージャの生成と呼び出し) より先に評価する。初期値の中の呼び出しは、handle の後で
                // 使う値と、handle で捕まえる値をまたぐ (docs/spec/expressions.md の「パラメータ付き handler」)
                if let Some(init) = init {
                    self.expr(*init);
                }
            }
            ExprKind::Match {
                scrutinee, arms, ..
            } => {
                // ガードが偽なら照合は後の腕へ進むので、ガードの呼び出しは、その腕の本体が使う値、後の腕の本体とガードが
                // 使う値、照合している値をまたぐ。本体の呼び出しは、ほかの腕のどの値もまたがない。そこで、本体をすべて
                // 枝として先に歩き、その後でガードを後ろから歩く。値を持つ間が1つにつながるので、記録は1つで足りる
                // (docs/spec/effects.mdの「継続の多重度と持ち越し規則」)
                let started = self.branches(arms.iter().map(|arm| arm.body));
                for (arm, started) in arms.iter().zip(started).rev() {
                    for value in started {
                        self.hold(value);
                    }
                    if let Some(guard) = arm.guard {
                        self.hold(self.evaluated(*scrutinee));
                        self.expr(guard);
                    }
                    self.unbind(arm.pat);
                }
                // 照合している値はscrutineeの評価で生まれる
                self.evaluate(*scrutinee);
                self.expr(*scrutinee);
            }
            ExprKind::Tuple(elements) => self.parts(elements),
            ExprKind::Record { fields, .. } => {
                let values: Vec<ExprId> = fields.iter().map(|&(_, value)| value).collect();
                self.parts(&values)
            }
            ExprKind::Update { base, fields } => {
                let parts: Vec<ExprId> = std::iter::once(*base)
                    .chain(fields.iter().map(|&(_, value)| value))
                    .collect();
                self.parts(&parts)
            }
            ExprKind::Field { base, .. } => self.expr(*base),
            ExprKind::List(elements) => self.list(elements),
            ExprKind::Interpolation(segments) => self.interpolation(segments),
            ExprKind::Drop(value) => self.expr(*value),
            // 変数の範囲はhandleの本体になる。範囲の後で使う値は外側のrowをまたぐ。配列の変数は、`Lin`の状態を
            // 持つhandleと同じく、状態の配列も外側のrowをまたぐ(docs/spec/linearity.mdの「配列の変数」)。
            // 範囲の中の値は、handleの本体と同じく範囲の中だけで数えるので、範囲は自分の記録を持つ
            ExprKind::Var {
                var,
                init,
                body: scope,
                ..
            } => {
                if let Some(CallRows::Handle { outer, .. }) = typing.calls.get(id) {
                    let outer = self.crossing(Across::Row(outer));
                    let stamp = self.tick();
                    self.cross(id, stamp, &outer, CallKind::Var);
                    if typing.var_classes.get(*var) == Some(&VarClass::Array)
                        && let Some(state) = typing.vars.get(*var)
                    {
                        let data = &body.vars[*var];
                        let value = CarriedValue::VarState {
                            name: data.name.clone(),
                            decl: data.range,
                        };
                        self.carry_now(
                            stamp,
                            Rank::State,
                            id,
                            *state,
                            value,
                            &outer,
                            CallKind::Var,
                        );
                    }
                }
                self.frames.push(Frame::default());
                self.expr(*scope);
                for value in self.close_frame() {
                    self.hold(value);
                }
                self.expr(*init);
            }
            ExprKind::VarGet(_) => {}
            ExprKind::Assign { value, .. } => self.expr(*value),
            ExprKind::IndexAssign { index, value, .. } => self.parts(&[*index, *value]),
            ExprKind::Index { base, index } => match base {
                IndexBase::Var(_) => self.expr(*index),
                IndexBase::Expr(base) => self.parts(&[*base, *index]),
            },
        }
    }

    /// 左から順に評価する部分。ある部分を評価している間は、それより前に評価した部分の値を持っている。
    fn parts(&mut self, parts: &[ExprId]) {
        for &part in parts {
            self.hold(Held::Temporary(part));
        }
        for &part in parts.iter().rev() {
            self.release(Held::Temporary(part));
            self.expr(part);
        }
    }

    /// リストの要素も左から評価するが、評価済みの要素は最初の要素1つで代表させる。要素の型はどれも同じなので、
    /// 持ち越しの制約も同じになる。持ち越しの誤りは、代表の最初の要素の位置で報告する
    /// (docs/implementation/architecture.mdの「`eml_types`の内部」)。
    fn list(&mut self, elements: &[ExprId]) {
        let Some((&first, rest)) = elements.split_first() else {
            return;
        };
        if !rest.is_empty() {
            self.hold(Held::Temporary(first));
        }
        for &element in rest.iter().rev() {
            self.expr(element);
        }
        self.release(Held::Temporary(first));
        self.expr(first);
    }

    /// 補間の穴も左から評価するが、組み立て中の文字列は持っている値に足さない。`String` は `Unr` なので、持っていても
    /// 制約が増えないため (docs/implementation/architecture.md の「`eml_types` の内部」)。
    fn interpolation(&mut self, segments: &[Segment]) {
        for hole in segments.iter().rev().filter_map(Segment::hole) {
            self.expr(hole);
        }
    }

    fn unbind(&mut self, pat: PatId) {
        for local in self.body.pat_bindings(pat) {
            self.release(Held::Local(local));
        }
    }

    /// 出来事の時刻を1つ進める。
    fn tick(&mut self) -> Stamp {
        self.now += 1;
        self.now
    }

    /// またぐ式`at`の出来事を、`crossing`の境界ごとの記録に積む。今持っている値は、手放すときにこれを読む。
    fn cross(&mut self, at: ExprId, stamp: Stamp, crossing: &Crossing, call: CallKind) {
        let range = self.body.exprs[at].range;
        let range = (range.start(), range.end());
        let event = Event {
            at,
            range,
            stamp,
            multi: crossing.multi,
            call: &call,
        };
        let frame = self.frame();
        for (place, &mult) in crossing.mults.iter().enumerate() {
            if matches!(mult, Bound::Const(Multiplicity::Never | Multiplicity::Once)) {
                continue;
            }
            frame.logs.push(&event, mult, place);
        }
    }

    /// `handle`と`var`がその場で持ち越す値。またぐのはその式だけなので、記録を通さずに決める。
    #[allow(clippy::too_many_arguments)]
    fn carry_now(
        &mut self,
        stamp: Stamp,
        rank: Rank,
        at: ExprId,
        ty: Ty,
        value: CarriedValue,
        crossing: &Crossing,
        call: CallKind,
    ) {
        for (place, &mult) in crossing.mults.iter().enumerate() {
            if matches!(mult, Bound::Const(Multiplicity::Never | Multiplicity::Once)) {
                continue;
            }
            self.carries.push(Decided {
                stamp,
                rank,
                place,
                at,
                value: Value::Other(ty, value.clone()),
                mult,
                multi: crossing.multi,
                call: call.clone(),
            });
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

    /// 決めた持ち越しの制約を、出来事ごとにその場で出したときの順で表に入れる。残す制約は、範囲が同じなら先に出したものを
    /// 選ぶので、順が残す制約を決める。
    fn flush(&mut self) {
        let mut carries = std::mem::take(&mut self.carries);
        carries.sort_unstable_by_key(|carry| (carry.stamp, carry.rank, carry.place));
        debug_assert!(
            carries
                .windows(2)
                .all(|pair| (pair[0].stamp, pair[0].rank, pair[0].place)
                    != (pair[1].stamp, pair[1].rank, pair[1].place)),
            "a value is held once across an event"
        );
        for carry in carries {
            let (ty, value) = match carry.value {
                Value::Held(held) => match self.held(held) {
                    Some(found) => found,
                    None => continue,
                },
                Value::Other(ty, value) => (ty, value),
            };
            let origin = if self.reliable {
                Provenance::at(KindOrigin {
                    span: Span {
                        file: self.file,
                        range: self.body.exprs[carry.at].range,
                    },
                    reason: KindReason::CarriedAcross {
                        value,
                        multi: carry.multi,
                        call: carry.call,
                    },
                })
            } else {
                Provenance::Suppressed
            };
            let previous = self.table.set_kind_origin(origin);
            self.table.carry(ty, &[carry.mult]);
            self.table.set_kind_origin(previous);
        }
    }

    /// 報告が指す `multi` の操作。row を解き、`multi` の操作を持つ最初のラベルのエフェクトから、宣言の順で最初の `multi`
    /// の操作を選ぶ。row を束縛するのはこの本体の検査だけで、このパスはその後に動くので、報告のときに解いても同じ結果に
    /// なる。
    fn multi_operation(&self, across: Across<'_>) -> Option<OperationId> {
        let program = self.program;
        match across {
            Across::Operation(op) => Some(op),
            Across::Row(row) => self
                .table
                .resolve_row(row)
                .effects()
                .multi()
                .find_map(|leaf| {
                    program[leaf.effect]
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

    use crate::kind::{Bound, CarriedValue, Carry, KindReason, Provenance};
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

    /// 後の腕だけが読む値は、`match`の前の出来事をまたぐ。ここでは照合している式の`choose`である。
    #[test]
    fn a_value_read_only_by_a_later_arm_is_carried_across_the_scrutinee() {
        let text = "effect Choice where\n  multi choose : Unit -> Bool\n\n\
                    pass : a -> b -> b\npass _ y = y\n\n\
                    m8 : Int -> a -> <Choice> Int\n\
                    m8 n x = match pass (choose ()) n with\n  | 0 -> 0\n  | _ -> pass x 1\n";
        assert!(carried_names(text, "m8").iter().any(|name| name == "x"));
    }

    /// `name`の本体の持ち越しの制約が持つ値の名前。途中の値は`temporary`と書く。
    fn carried_names(text: &str, name: &str) -> Vec<String> {
        carries(text, name)
            .iter()
            .map(|carry| {
                let Provenance::At(origin) = &carry.origin else {
                    panic!("a reliable body gives every carry an origin");
                };
                let KindReason::CarriedAcross { value, .. } = &origin.reason else {
                    panic!("the carry pass gives `CarriedAcross`");
                };
                match value {
                    CarriedValue::Local { name, .. } => name.clone(),
                    _ => "temporary".to_string(),
                }
            })
            .collect()
    }

    /// 後の腕だけが読む値は、前の腕のガードの出来事をまたぐ。前の腕の本体は出来事を持たないので、ガードの`choose`は
    /// 後の腕が閉じた直後の出来事である。
    #[test]
    fn a_value_read_only_by_a_later_arm_is_carried_across_an_earlier_guard() {
        let text = "effect Choice where\n  multi choose : Unit -> Bool\n\n\
                    pass : a -> b -> b\npass _ y = y\n\n\
                    g : Int -> a -> <Choice> Int\n\
                    g n x = match n with\n  | 0 when choose () -> 0\n  | _ -> pass x 1\n";
        assert!(carried_names(text, "g").iter().any(|name| name == "x"));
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

    /// `t`の`match`の腕を検査し、値ごとに「値 across またぐ式」の行を作る。またぐ式は、範囲が最も前の出来事のものだけを
    /// 書く。報告が読むのはそれだけだからである。`c0`から`c2`はどれも`multi`の操作なので、どの出来事をまたいだかは操作の
    /// 名前で分かる。
    fn crossed(scrutinee: &str, arms: &[&str]) -> String {
        let text = format!(
            "effect Choice where\n  multi c0 : Unit -> Bool\n  multi c1 : Unit -> Bool\n  multi c2 : Unit -> Bool\n\n\
             effect Fail where\n  never fail : Bool -> a\n\n\
             pass : a -> b -> b\npass _ y = y\n\n\
             t : Int -> a -> b -> c -> <Choice, Fail> Int\n\
             t n x y z = match {scrutinee} with\n  | {}\n",
            arms.join("\n  | ")
        );
        let mut first = std::collections::BTreeMap::new();
        for carry in carries(&text, "t") {
            let Provenance::At(origin) = &carry.origin else {
                panic!("a reliable body gives every carry an origin");
            };
            let KindReason::CarriedAcross { value, .. } = &origin.reason else {
                panic!("the carry pass gives `CarriedAcross`");
            };
            let at = origin.span.range;
            let at = (at.start(), at.end(), &text[at]);
            let earliest = first.entry(&text[value.key()]).or_insert(at);
            *earliest = at.min(*earliest);
        }
        let lines: Vec<String> = first
            .iter()
            .map(|(value, (_, _, call))| format!("{value} across {call}"))
            .collect();
        lines.join("\n")
    }

    /// 腕の本体の値は、自分の腕と前の腕のガードをまたぎ、後の腕のガードはまたがない。
    #[test]
    fn a_middle_body_value_crosses_its_own_and_earlier_guards_only() {
        let arms = |g0, g1, g2| {
            let guarded =
                |pat: u32, guard: &str, body: &str| format!("{pat} when {guard} -> {body}");
            let arms = [
                guarded(0, g0, "0"),
                guarded(1, g1, "pass y 1"),
                guarded(2, g2, "2"),
            ];
            crossed("n", &[&arms[0], &arms[1], &arms[2], "_ -> 3"])
        };
        insta::assert_snapshot!(arms("c0 ()", "c1 ()", "c2 ()"), @"y across c0 ()");
        insta::assert_snapshot!(arms("n == 5", "c1 ()", "c2 ()"), @"y across c1 ()");
        insta::assert_snapshot!(arms("n == 5", "n == 6", "c2 ()"), @"");
    }

    /// ガードだけが使う値は前の腕のガードをまたぎ、前の腕の本体はまたがない。
    #[test]
    fn a_value_used_only_in_a_guard_crosses_the_earlier_guards() {
        let arms = |g0, g1, body| {
            let first = format!("0 when {g0} -> {body}");
            let second = format!("1 when {g1} -> pass x 1");
            crossed(
                "n",
                &[&first, &second, "2 when c2 (pass y ()) -> 2", "_ -> 3"],
            )
        };
        insta::assert_snapshot!(arms("c0 ()", "c1 ()", "0"), @"
        x across c0 ()
        y across c0 ()
        ");
        insta::assert_snapshot!(arms("n == 5", "c1 ()", "0"), @"
        x across c1 ()
        y across c1 ()
        ");
        insta::assert_snapshot!(arms("n == 5", "n == 6", "pass (c0 ()) 0"), @"pass across c0 ()");
    }

    /// 照合している途中の値は、どの腕のガードもまたぎ、本体はまたがない。
    #[test]
    fn a_temporary_scrutinee_crosses_the_guards_and_no_body() {
        let arms = |g0, g1| {
            let first = format!("_ when {g0} -> pass (c2 ()) 0");
            let second = format!("_ when {g1} -> pass y 1");
            crossed("pass 0 x", &[&first, &second, "_ -> 2"])
        };
        insta::assert_snapshot!(arms("c0 ()", "c1 ()"), @"
        pass across c2 ()
        pass 0 x across c0 ()
        y across c0 ()
        ");
        insta::assert_snapshot!(arms("n == 5", "c1 ()"), @"
        pass across c2 ()
        pass 0 x across c1 ()
        y across c1 ()
        ");
        insta::assert_snapshot!(arms("n == 5", "n == 6"), @"pass across c2 ()");
    }

    /// 入れ子の`match`のガードは、外の`match`のガードの中にあれば後の腕の値がまたぎ、本体の中にあればまたがない。
    #[test]
    fn a_guarded_match_nests_in_a_guard_and_in_a_body() {
        let inner =
            "(match n with | 7 when c0 () -> True | 8 when c1 (pass z ()) -> False | _ -> True)";
        let in_guard = format!("0 when {inner} -> pass x 0");
        insta::assert_snapshot!(crossed("n", &[&in_guard, "1 when c2 () -> pass y 1", "_ -> 2"]), @"
        x across c0 ()
        y across c0 ()
        z across c0 ()
        ");
        let in_body = format!("0 when n == 5 -> pass {inner} (pass x 0)");
        insta::assert_snapshot!(crossed("n", &[&in_body, "1 when c2 () -> pass y 1", "_ -> 2"]), @"
        pass across c0 ()
        x across c0 ()
        y across c2 ()
        z across c0 ()
        ");
    }

    /// 戻らない腕が暗黙に手放す値は、その腕の呼び出しの引数の評価と、その腕と前の腕のガードをまたぐ。`x`がその腕のガードを
    /// またぐ理由は、その腕が手放すことだけである。
    #[test]
    fn a_diverging_arm_holds_the_dropped_value_across_its_arguments_and_the_guards() {
        let arms = |g0, g1, argument| {
            let first = format!("0 when {g0} -> pass x 0");
            let diverging = format!("1 when {g1} -> fail ({argument})");
            crossed("n", &[&first, &diverging, "2 -> pass y 2", "_ -> 3"])
        };
        insta::assert_snapshot!(arms("c0 ()", "c1 ()", "c2 ()"), @"
        fail across c2 ()
        x across c0 ()
        y across c0 ()
        ");
        insta::assert_snapshot!(arms("n == 5", "c1 ()", "c2 ()"), @"
        fail across c2 ()
        x across c1 ()
        y across c1 ()
        ");
        insta::assert_snapshot!(arms("n == 5", "n == 6", "c2 ()"), @"
        fail across c2 ()
        x across c2 ()
        y across c2 ()
        ");
    }

    /// ガードの中の`handle`とラムダは自分の範囲を持つ。腕の値がまたぐのは`handle`の式とラムダの呼び出しで、範囲の中の
    /// 出来事ではない。範囲が捕まえた値は、前の腕のガードをまたぐ。
    #[test]
    fn a_handle_and_a_lambda_in_a_guard_are_crossed_as_one_event() {
        let handle = "1 when (handle c1 (pass z ()) with | ctl fail _ -> False) -> pass y 1";
        insta::assert_snapshot!(crossed("n", &["0 when n == 5 -> 0", handle, "_ -> 2"]), @"y across handle c1 (pass z ()) with | ctl fail _ -> False");
        insta::assert_snapshot!(crossed("n", &["0 when c0 () -> 0", handle, "_ -> 2"]), @"
        y across c0 ()
        z across c0 ()
        ");
        let lambda = "1 when (fn u -> c1 (pass z u)) () -> pass y 1";
        insta::assert_snapshot!(crossed("n", &["0 when n == 5 -> 0", lambda, "_ -> 2"]), @"y across (fn u -> c1 (pass z u)) ()");
        insta::assert_snapshot!(crossed("n", &["0 when c0 () -> 0", lambda, "_ -> 2"]), @"
        y across c0 ()
        z across c0 ()
        ");
    }
}
