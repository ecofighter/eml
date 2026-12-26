//! 使用回数の数え上げ (docs/spec/linearity.md の「基本の規則」と「線形性の検査パス」)。線形な値の誤りは、ここで出した
//! `Unr` の制約が `Lin` と矛盾したときに見つかる。由来に使った位置と使わなかった経路を入れ、報告がそこを指す
//! (docs/implementation/diagnostics.md の「線形性の診断」)。持ち越し規則は別のパス (`carry`) で検査する。

use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::ops::Bound as Edge;
use std::sync::Arc;

use eml_diagnostics::{FileId, TextRange, TextSize};
use eml_hir::{
    Body, ClauseSource, Closure, ConstructorId, ExprId, ExprKind, FieldName, IndexBase,
    LocalFunction, LocalGroup, LocalId, MatchArm, OpClause, PatId, PatKind, Program, Res,
    ReturnClause, Segment, Stmt, VarId,
};
use la_arena::RawIdx;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::check::{BodyTyping, Signatures};
use crate::diverge::diverging_call;
use crate::kind::{
    Bound, DiscardSite, KindOrigin, KindReason, ProjectionSites, Provenance, Span, UntakenPath,
    UnusedPath, VarMisuse,
};
use crate::shape::FieldNodes;
use crate::store::TypeStore;
use crate::table::{ExportMemo, Exporter, Table, Ty, TyShape};
use crate::ty::Linearity;
use crate::{FieldTarget, VarClass};

/// 制御フローの経路ごとの変数の使い方。
#[derive(Debug, Default)]
struct Uses {
    locals: FxHashMap<LocalId, Use>,
    /// 配列の変数の取り出し。取り出しは、範囲の中にある線形な局所変数の消費と同じく経路ごとに数える
    /// (docs/spec/linearity.md の「配列の変数」)。
    takes: FxHashMap<VarId, Use>,
    /// すべての経路が戻らない呼び出しで終わるときの、経路ごとに評価の順で最初の呼び出し。戻る経路があれば空である。
    /// 後ろの呼び出しには実行が届かないので、手放すのは最初の呼び出しの前だけにする
    /// (docs/spec/linearity.md の「戻らない経路の検査」)。
    diverges: Vec<ExprId>,
}

impl Uses {
    fn new() -> Uses {
        Uses::default()
    }

    fn used(&self, local: LocalId) -> Use {
        self.locals.get(&local).copied().unwrap_or_default()
    }

    /// 囲む関数が捕まえる局所変数。番号の順に並ぶ。
    fn captured(&self) -> Vec<LocalId> {
        #[expect(clippy::disallowed_methods, reason = "直後に整列する")]
        let mut captured: Vec<LocalId> = self.locals.keys().copied().collect();
        captured.sort();
        captured
    }
}

impl FromIterator<(LocalId, Use)> for Uses {
    fn from_iter<I: IntoIterator<Item = (LocalId, Use)>>(locals: I) -> Uses {
        Uses {
            locals: locals.into_iter().collect(),
            ..Uses::default()
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Use {
    /// 経路ごとの使用回数の最小と最大。2回以上は区別しないので2で頭打ちにする。戻らない呼び出しで終わる枝のうち、
    /// 変数を使わない経路は最小に数えない。その経路では呼び出しの前で手放すためである。
    min: u8,
    max: u8,
    /// どこかの経路で最初に使った位置。
    first: Option<TextRange>,
    /// ある経路で2回目に使った位置。
    second: Option<TextRange>,
    /// 使わなかった経路。`min` が0のときだけ持つ。
    missing: Option<Missing>,
}

/// 変数を使わなかった経路。
#[derive(Debug, Clone, Copy)]
enum Missing {
    /// `if` の枝か、`match` の枝の本体。
    Branch(ExprId),
    /// `else` のない `if`。
    NoElse(ExprId),
}

impl Use {
    fn once(at: TextRange) -> Use {
        Use {
            min: 1,
            max: 1,
            first: Some(at),
            ..Use::default()
        }
    }

    fn unused(missing: Missing) -> Use {
        Use {
            missing: Some(missing),
            ..Use::default()
        }
    }
}

/// 使った回数を正しく数えられる本体か。型の誤りを報告済みの本体 (`well_typed` が偽) と、HIR の誤りがある本体では、
/// 捨てた式や節の中の使用が数えられない。構文解析の誤りは HIR の診断 (`has_errors`) に入らず `Missing` の跡だけが
/// 残るので、両方を見る。偽なら、使用回数のパスと持ち越しのパスは、E3xxx を連鎖させないよう制約の由来を記録しない。
/// 本体の型検査が出す制約 (`Passed` や `Unified` の由来) はこのパスの外なので、由来を記録したままである
/// (docs/spec/types.md の「エラーの扱い」)。
pub(crate) fn reliable(body: &Body, well_typed: bool) -> bool {
    well_typed
        && !body.has_errors
        && !body
            .exprs
            .iter()
            .any(|(_, expr)| matches!(expr.kind, ExprKind::Missing))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn constrain(
    program: &Program,
    file: FileId,
    body: &Body,
    typing: &mut BodyTyping,
    signatures: &Signatures,
    table: &mut Table,
    types: &mut TypeStore,
    reliable: bool,
) -> FxHashMap<ExprId, Vec<LocalId>> {
    let mut parents: Vec<Option<ExprId>> = vec![None; body.exprs.len()];
    for (id, _) in body.exprs.iter() {
        body.walk_child_exprs(id, |child| parents[expr_index(child)] = Some(id));
    }
    let mut lasts: FxHashMap<ExprId, Vec<VarId>> = FxHashMap::default();
    for (_, expr) in body.exprs.iter() {
        if let ExprKind::Var {
            var,
            last: Some(last),
            ..
        } = expr.kind
            && typing.var_classes.get(var) == Some(&VarClass::Array)
        {
            lasts.entry(last).or_default().push(var);
        }
    }
    // 再帰する組の関数は`local_functions`で型を`Unr`にする
    let recursive: FxHashSet<LocalId> = body
        .local_groups
        .iter()
        .filter(|group| group.recursive)
        .flat_map(|group| group.members.iter().copied())
        .collect();
    let field_nodes = std::mem::take(&mut typing.field_nodes);
    let mut usage = Usage {
        program,
        file,
        body,
        typing,
        signatures,
        table,
        types,
        reliable,
        scopes: FxHashMap::default(),
        scoped: FxHashMap::default(),
        parents,
        exports: ExportMemo::default(),
        omitted_states: FxHashSet::default(),
        implicit_drops: FxHashMap::default(),
        unr_types: FxHashMap::default(),
        lasts,
        inside: FxHashMap::default(),
        depth: 0,
        misused: FxHashSet::default(),
        guards: Vec::new(),
        guarded: guarded(body, &recursive),
        under: FxHashSet::default(),
        recursive,
        groups: Vec::new(),
        group_of: FxHashMap::default(),
        field_nodes,
    };
    let uses = usage.expr(body.root);
    for &param in &body.params {
        usage.check_pat(param, &uses, body.root);
    }
    usage.discard_projected();
    // 再帰する組の関数は `Unr` で、組の本体の中の参照は捕まえた値でもない。持ち上げた関数の中に手放す値はないので
    // 記録から除く
    let recursive = usage.recursive;
    let mut implicit_drops = usage.implicit_drops;
    #[expect(
        clippy::disallowed_methods,
        clippy::iter_over_hash_type,
        reason = "鍵ごとに別々に整列するだけで、回る順は結果に届かない"
    )]
    for locals in implicit_drops.values_mut() {
        locals.retain(|local| !recursive.contains(local));
        locals.sort();
        debug_assert!(
            locals.windows(2).all(|pair| pair[0] != pair[1]),
            "a path drops a variable once"
        );
    }
    implicit_drops.retain(|_, locals| !locals.is_empty());
    implicit_drops
}

/// 同じ値の型の節点を射影した所。
struct ProjectionGroup {
    node: Ty,
    /// レコードの射影ならコンストラクタ、タプルの射影なら`None`。
    ctor: Option<ConstructorId>,
    sites: Vec<(TextRange, u32, bool)>,
    /// 射影が取り出す要素が2つ以上あるか。そうなら、どの要素もどれかの射影が捨てる。
    mixed: bool,
}

struct Usage<'a, 'c> {
    /// パターンに書かなかったフィールドと、射影と更新が捨てるフィールドの名前を引く。
    program: &'a Program,
    file: FileId,
    body: &'a Body,
    typing: &'a BodyTyping,
    /// 射影と更新が捨てるフィールドの型とKindを引く。
    signatures: &'a Signatures,
    table: &'a mut Table<'c>,
    reliable: bool,
    /// 合成した `return` の節が捨てる状態の型を、診断に書くため。
    types: &'a mut TypeStore,
    /// `types`へ書き出した型の記録。`return`を省いたhandlerはそれぞれ状態の型を書き出すので、大きな型を共有すると、
    /// 記録を引き継がなければhandlerの数と型の大きさの積の時間がかかる。
    exports: ExportMemo,
    /// 変数が見える範囲の式。同じ名前の後の束縛が、ある位置で前の変数を隠すかを決めるのに使う。変数を数え終える前に
    /// 記録するので、その変数のスコープの中の束縛は、数えるときにはすべてそろっている。`set_scope`だけが書く。
    scopes: FxHashMap<LocalId, ExprId>,
    /// `scopes`の逆の索引。(スコープ、名前)ごとに、そのスコープを持つ局所変数を束縛の始まりの位置の順に持つ。
    /// 消費漏れの診断とfixが同じ名前の後の束縛を探すとき、本体の同じ名前の変数をすべて回らずに済む。
    scoped: FxHashMap<(ExprId, &'a str), BTreeSet<(TextSize, LocalId)>>,
    /// 式から、それを直接の子に持つ式。根では`None`である。
    parents: Vec<Option<ExprId>>,
    /// HIR が合成した `return` の節で、状態を受ける `_` のパターン。捨てたのは書き手の `_` ではないので、報告を変える。
    omitted_states: FxHashSet<PatId>,
    /// 戻らない呼び出しの前で暗黙に手放す変数 (`BodyTypes::implicit_drops`)。数えられる本体でだけ記録する。
    implicit_drops: FxHashMap<ExprId, Vec<LocalId>>,
    /// 型の節点ごとの`Table::known_unr`の答え。部分を共有する型を、変数ごと、合流ごとにたどり直さないために本体の
    /// 間だけ覚える。このパスはKindの制約を足すだけで型を束ねないので、答えは途中で変わらない。
    unr_types: FxHashMap<Ty, bool>,
    /// 配列の変数のブロックの最後の式から、その変数への対応。同じブロックの変数は同じ式を指す。
    lasts: FxHashMap<ExprId, Vec<VarId>>,
    /// 今たどっている最後の式の変数と、その最後の式に入ったときの `depth`。
    inside: FxHashMap<VarId, u32>,
    /// 入れ子になった関数 (ラムダ、局所関数、handle の本体と節) の深さ。取り出しは最後の式と同じ深さでだけ許す。
    depth: u32,
    /// 取り出しを数えない使い方の E3008 を出した変数。取り出しの回数の誤りを重ねて出さない。
    misused: FxHashSet<VarId>,
    /// たどっている腕のガード (外から順) の範囲と、そのガードが使う外の局所変数。
    guards: Vec<(TextRange, FxHashSet<LocalId>)>,
    /// 本体のどれかのガードが使う、そのガードの外の局所変数から、その変数に`GuardUse`の制約を付けるガードへの
    /// 対応。再帰する組の関数は入れない。
    guarded: FxHashMap<LocalId, ExprId>,
    /// `UnderAs`の制約をもう付けた変数と、その原因の`as`の名前を書いた範囲。
    under: FxHashSet<(LocalId, TextRange)>,
    /// 再帰する組の関数。
    recursive: FxHashSet<LocalId>,
    /// 射影した値の型の節点ごとの組。節点は初めて射影した順に並ぶ。`discard_projected`が組ごとに制約を出す。
    groups: Vec<ProjectionGroup>,
    /// 値の型の節点から、`groups`の中の番号への対応。
    group_of: FxHashMap<Ty, usize>,
    /// フィールドの型の節点。推論が作ったものに足していく(`BodyTyping::field_nodes`)。
    field_nodes: FieldNodes,
}

impl<'a> Usage<'a, '_> {
    /// 左から順に評価する部分 (タプルとリストの要素、作る式と更新のフィールド、補間の穴) の使用をつなぐ。
    #[inline(never)]
    fn in_order(&mut self, parts: impl Iterator<Item = ExprId>) -> Uses {
        let mut uses = Uses::new();
        for part in parts {
            let next = self.expr(part);
            sequence(&mut uses, next);
        }
        uses
    }

    fn expr(&mut self, id: ExprId) -> Uses {
        let Some(vars) = self.lasts.get(&id).cloned() else {
            return self.expr_kind(id);
        };
        for &var in &vars {
            self.inside.insert(var, self.depth);
        }
        let uses = self.expr_kind(id);
        for var in vars {
            self.inside.remove(&var);
        }
        uses
    }

    /// `use`やラムダの入れ子では、1段ごとにこの`match`を通る再帰が重なる。腕の値をフレームに残さないように、
    /// 重い腕と多くの値を持つ腕は`#[inline(never)]`のメソッドに分ける(docs/implementation/testing.mdの「深さのコーパス」)。
    fn expr_kind(&mut self, id: ExprId) -> Uses {
        let body = self.body;
        let at = body.exprs[id].range;
        match &body.exprs[id].kind {
            ExprKind::Missing | ExprKind::Literal(_) => Uses::new(),
            ExprKind::Path(Res::Local(local)) => local_use(*local, at),
            ExprKind::Path(_) => Uses::new(),
            ExprKind::Call { callee, args, .. } => self.call(id, *callee, args),
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => self.if_expr(id, *condition, *then_branch, *else_branch),
            ExprKind::Block { stmts, tail, .. } => self.block(id, stmts, *tail),
            ExprKind::Annot { expr, .. } => self.expr(*expr),
            ExprKind::Handle {
                body: handled,
                init,
                effect: _,
                clauses,
                ret,
            } => self.handle(handled, *init, clauses, ret),
            ExprKind::Match {
                scrutinee, arms, ..
            } => self.match_expr(*scrutinee, arms),
            ExprKind::Tuple(elements) | ExprKind::List(elements) => {
                self.in_order(elements.iter().copied())
            }
            ExprKind::Record { fields, .. } => {
                self.in_order(fields.iter().map(|&(_, value)| value))
            }
            ExprKind::Update { base, fields } => self.update(id, *base, fields),
            ExprKind::Field { base, .. } => self.field(id, *base),
            ExprKind::Interpolation(segments) => {
                self.in_order(segments.iter().filter_map(Segment::hole))
            }
            ExprKind::Drop(value) => self.expr(*value),
            ExprKind::Lambda(closure) => self.closure(id, closure, None).0,
            ExprKind::Var {
                var,
                init,
                body: scope,
                last,
            } => self.var(*var, *init, *scope, *last),
            ExprKind::VarGet(var) => self.var_get(*var, at),
            ExprKind::Assign { var, value } => {
                if self.is_array(*var) {
                    self.misuse(*var, at, VarMisuse::Assigned);
                }
                self.expr(*value)
            }
            ExprKind::IndexAssign { var, index, value } => {
                self.beside_take(*var, at);
                self.in_order([*index, *value].into_iter())
            }
            ExprKind::Index { base, index } => match base {
                IndexBase::Var(var) => {
                    self.beside_take(*var, at);
                    self.expr(*index)
                }
                IndexBase::Expr(base) => self.in_order([*base, *index].into_iter()),
            },
        }
    }

    /// 関数型の値を呼ぶことも、その値の1回の使用である (docs/spec/linearity.md の「基本の規則」)。
    #[inline(never)]
    fn call(&mut self, id: ExprId, callee: ExprId, args: &[ExprId]) -> Uses {
        let body = self.body;
        let mut uses = self.expr(callee);
        for &arg in args {
            let next = self.expr(arg);
            sequence(&mut uses, next);
        }
        // 引数の中の戻らない呼び出しのほうが先に実行される
        if uses.diverges.is_empty() && diverging_call(self.program, body, id) {
            uses.diverges.push(id);
        }
        uses
    }

    #[inline(never)]
    fn if_expr(
        &mut self,
        id: ExprId,
        condition: ExprId,
        then_branch: ExprId,
        else_branch: Option<ExprId>,
    ) -> Uses {
        let mut uses = self.expr(condition);
        let then_uses = self.expr(then_branch);
        let otherwise = match else_branch {
            Some(else_branch) => (self.expr(else_branch), Missing::Branch(else_branch)),
            None => (Uses::new(), Missing::NoElse(id)),
        };
        let joined = self.join(vec![(then_uses, Missing::Branch(then_branch)), otherwise]);
        sequence(&mut uses, joined);
        uses
    }

    #[inline(never)]
    fn block(&mut self, id: ExprId, stmts: &'a [Stmt], tail: Option<ExprId>) -> Uses {
        let body = self.body;
        let mut uses = Uses::new();
        let mut bound = Vec::new();
        // 束縛した変数が見え始める位置を、束縛ごとに覚えておく。戻らない呼び出しがそれより前にあれば、その
        // 時点で変数はまだないので手放せない
        for stmt in stmts {
            let next = match stmt {
                Stmt::Let { pat, init, .. } => {
                    bound.push((*pat, true, body.exprs[*init].range.end()));
                    self.expr(*init)
                }
                Stmt::Functions(functions) => {
                    // 再帰する組の関数は `local_functions` で型を `Unr` にするので、組の外の使用を数えない。
                    // 数えて誤りになるのは型が `Lin` のときだけで、そのときは E3001 がすでに出ている
                    let counted = !self
                        .group(functions)
                        .is_some_and(|(_, group)| group.recursive);
                    let visible = body.exprs[functions.last().expect("a function").lambda]
                        .range
                        .end();
                    bound.extend(
                        functions
                            .iter()
                            .map(|function| (function.pat, counted, visible)),
                    );
                    self.local_functions(functions)
                }
                Stmt::Expr(expr) => self.expr(*expr),
            };
            sequence(&mut uses, next);
        }
        if let Some(tail) = tail {
            let next = self.expr(tail);
            sequence(&mut uses, next);
        }
        self.close_block(id, bound, &mut uses);
        uses
    }

    /// ブロックが束縛した変数を数え終える。再帰の上に残らないように、文をたどる`block`と分ける。
    #[inline(never)]
    fn close_block(&mut self, id: ExprId, bound: Vec<(PatId, bool, TextSize)>, uses: &mut Uses) {
        let body = self.body;
        // ブロックの `let` は外から見えないので、ここで数え終える。外の `if` で枝を合わせると、片方の枝で
        // 束縛した変数が、もう片方の枝では「使わない」と数えられてしまうため
        // 同じブロックの後の `let` が前の変数を隠すかを、前の変数を数えるときに調べられるようにする
        for &(pat, _, _) in &bound {
            for local in body.pat_bindings(pat) {
                self.set_scope(local, id);
            }
        }
        for (pat, counted, visible) in bound {
            if counted {
                let before = uses
                    .diverges
                    .iter()
                    .any(|&call| body.exprs[call].range.start() < visible);
                let hidden = if before {
                    std::mem::take(&mut uses.diverges)
                } else {
                    Vec::new()
                };
                self.check_pat(pat, uses, id);
                uses.diverges.extend(hidden);
            }
            remove_bound(body, pat, uses);
        }
    }

    /// handle の本体と節は、捕まえた変数を先頭の引数に持つ関数に持ち上げる (docs/spec/core-ir.md)。ラムダと同じく、
    /// 捕まえることを handle 式の位置での1回の使用に数え、中の使用を別に数える。
    #[inline(never)]
    fn handle(
        &mut self,
        handled: &Closure,
        init: Option<ExprId>,
        clauses: &[OpClause],
        ret: &ReturnClause,
    ) -> Uses {
        let body = self.body;
        let mut uses = Uses::new();
        if let Some(init) = init {
            uses = self.expr(init);
        }
        let inner = self.nested(handled.body);
        let captured = self.captured_once(handled, inner, body.exprs[handled.body].range);
        sequence(&mut uses, captured);
        if ret.source == ClauseSource::Omitted
            && let Some(state) = ret.state()
        {
            self.omitted_states.insert(state);
        }
        let inner = self.nested(ret.closure.body);
        let captured = self.captured_once(&ret.closure, inner, body.exprs[ret.closure.body].range);
        sequence(&mut uses, captured);
        let mut clause_captures: BTreeMap<LocalId, TextRange> = BTreeMap::new();
        for clause in clauses {
            let clause_body = clause.closure.body;
            let mut inner = self.nested(clause_body);
            for &pat in &clause.closure.params {
                if Some(pat) == clause.k() {
                    self.check_continuation(pat, &inner, clause.range, clause_body);
                } else {
                    self.check_pat(pat, &inner, clause_body);
                }
                remove_bound(body, pat, &mut inner);
            }
            let captured = inner.captured();
            debug_assert_eq!(captured, body.closure_captures(&clause.closure));
            // 操作の節は、操作を起こすたびに呼ばれる。捕まえた変数は、何回使ってもよいものでなければならない
            for local in captured {
                let name = body.locals[local].name.clone();
                self.unr_local(local, KindReason::CapturedByClause(name));
                clause_captures.entry(local).or_insert(clause.range);
            }
        }
        // 操作の節への捕まえ方は、節ごとでなく handle ごとに1回の使用に数える。位置は、最初に捕まえた節に置く
        sequence(
            &mut uses,
            clause_captures
                .into_iter()
                .map(|(local, range)| (local, Use::once(range)))
                .collect(),
        );
        uses
    }

    /// 枝は `if` の枝と同じく別の経路である。枝のパターンの変数は枝の外から見えないので、枝ごとに数え終える。
    #[inline(never)]
    fn match_expr(&mut self, scrutinee: ExprId, arms: &[MatchArm]) -> Uses {
        let body = self.body;
        let mut uses = self.expr(scrutinee);
        let mut branches = Vec::new();
        for arm in arms {
            let mut inner = match arm.guard {
                Some(guard) => self.guard(guard),
                None => Uses::new(),
            };
            let mut arm_body = self.expr(arm.body);
            self.check_pat(arm.pat, &arm_body, arm.body);
            remove_bound(body, arm.pat, &mut arm_body);
            remove_bound(body, arm.pat, &mut inner);
            sequence(&mut inner, arm_body);
            branches.push((inner, Missing::Branch(arm.body)));
        }
        let joined = self.join(branches);
        sequence(&mut uses, joined);
        uses
    }

    #[inline(never)]
    fn update(&mut self, id: ExprId, base: ExprId, fields: &[(FieldName, ExprId)]) -> Uses {
        let uses =
            self.in_order(std::iter::once(base).chain(fields.iter().map(|&(_, value)| value)));
        self.discard_fields(id);
        uses
    }

    #[inline(never)]
    fn field(&mut self, id: ExprId, base: ExprId) -> Uses {
        let uses = self.expr(base);
        self.discard_fields(id);
        uses
    }

    #[inline(never)]
    fn var(&mut self, var: VarId, init: ExprId, scope: ExprId, last: Option<ExprId>) -> Uses {
        let mut uses = self.expr(init);
        let mut inner = self.expr(scope);
        if self.is_array(var) {
            self.check_take(var, &mut inner, scope, last);
        }
        sequence(&mut uses, inner);
        uses
    }

    #[inline(never)]
    fn var_get(&mut self, var: VarId, at: TextRange) -> Uses {
        let body = self.body;
        if !self.is_array(var) {
            return Uses::new();
        }
        if let Some(&(guard, _)) = self.guards.last()
            && !guard.contains_range(body.vars[var].range)
        {
            self.misused.insert(var);
            let reason = KindReason::GuardUse {
                name: body.vars[var].name.clone(),
                guard,
                array: true,
            };
            self.array_var_error(var, at, reason);
            return Uses::new();
        }
        match self.inside.get(&var) {
            Some(&depth) if depth == self.depth => Uses {
                takes: FxHashMap::from_iter([(var, Use::once(at))]),
                ..Uses::default()
            },
            Some(_) => self.misuse(var, at, VarMisuse::TakenInFunction),
            None => self.misuse(var, at, VarMisuse::TakenOutsideLast),
        }
    }

    /// 持ち上げる関数 (ラムダ、局所関数、handle の本体と節) の本体。中の取り出しは最後の式の中でも E3008 にする
    /// (docs/spec/linearity.md の「配列の変数」)。中で宣言した変数の取り出しは、その `var` のノードで数え終えている。
    fn nested(&mut self, root: ExprId) -> Uses {
        self.depth += 1;
        let uses = self.expr(root);
        self.depth -= 1;
        debug_assert!(
            uses.takes.is_empty(),
            "a function takes no outer array variable"
        );
        uses
    }

    /// 腕のガード。ガードは、外の局所変数を捕まえる、引数のない持ち上げた関数の本体として数える。捕まえた変数は
    /// `Unr`の制約 (E3009) を受け、使用回数の制約は受けない (`guarded`)。再帰する組の関数は、E3009の代わりに
    /// 組の制約を受ける。ガードの中の戻らない呼び出しは腕を
    /// 戻らないものにしない (docs/spec/linearity.mdの「ガード」)。
    /// 返すのは、捕まえた変数の使いである。位置はガードの中の位置のままにし、組の関数への参照の位置にも使う。
    fn guard(&mut self, guard: ExprId) -> Uses {
        let body = self.body;
        let range = body.exprs[guard].range;
        let outer: FxHashSet<LocalId> = body.scope_captures(guard).into_iter().collect();
        self.guards.push((range, outer));
        let mut uses = self.nested(guard);
        self.guards.pop();
        uses.diverges.clear();
        debug_assert_eq!(uses.captured(), body.scope_captures(guard));
        #[expect(clippy::disallowed_methods, reason = "直後に整列する")]
        let mut used: Vec<(LocalId, Use)> = uses.locals.iter().map(|(&l, &u)| (l, u)).collect();
        used.sort_by_key(|&(local, _)| local);
        for (local, used) in used {
            // 制約は`guarded`が選んだ1つのガードだけが付けるので、1つの変数にE3009は1つである。再帰する組の
            // 関数は表にない。`RecursiveLocal`の制約で`Unr`になり、そちらの報告が、`Lin`の値を捕まえたことを
            // 本当の原因として示す
            if self.guarded.get(&local) != Some(&guard) {
                continue;
            }
            let Some(&ty) = self.typing.locals.get(local) else {
                continue;
            };
            let reason = KindReason::GuardUse {
                name: body.locals[local].name.clone(),
                guard: range,
                array: false,
            };
            let at = used.first.expect("a used variable has a first use");
            self.with_origin(at, reason, |table| {
                table.kind_at_most(ty, Bound::Const(Linearity::Unr))
            });
        }
        uses
    }

    fn is_array(&self, var: VarId) -> bool {
        self.typing.var_classes.get(var) == Some(&VarClass::Array)
    }

    /// 最後の式の中では、配列の変数を取り出すほかに使えない。取り出しは変数を空の配列に替えるためである
    /// (docs/spec/linearity.md の「配列の変数」)。この使い方は取り出しの数を変えないので、取り出しの回数の誤りも
    /// 重ねて出す。
    fn beside_take(&mut self, var: VarId, at: TextRange) {
        if self.is_array(var) && self.inside.contains_key(&var) {
            self.report_misuse(var, at, VarMisuse::UsedBesideTake);
        }
    }

    /// 取り出しを数えない使い方の E3008。この変数には、取り出しの回数の誤りを重ねて出さない。
    fn misuse(&mut self, var: VarId, at: TextRange, misuse: VarMisuse) -> Uses {
        self.misused.insert(var);
        self.report_misuse(var, at, misuse);
        Uses::new()
    }

    fn report_misuse(&mut self, var: VarId, at: TextRange, misuse: VarMisuse) {
        let data = &self.body.vars[var];
        let reason = KindReason::ArrayVarMisused {
            name: data.name.clone(),
            decl: data.range,
            misuse,
        };
        self.array_var_error(var, at, reason);
    }

    /// 範囲を数え終える。取り出しは経路ごとにちょうど1回で、戻らない呼び出しで終わる経路は取り出さなくてよい。
    /// 状態の配列は、変数の handle が中断の経路で捨てるので、暗黙の後始末に記録しない
    /// (docs/spec/linearity.md の「配列の変数」)。
    fn check_take(&mut self, var: VarId, uses: &mut Uses, scope: ExprId, last: Option<ExprId>) {
        let used = uses.takes.remove(&var).unwrap_or_default();
        if self.misused.contains(&var) {
            return;
        }
        let data = &self.body.vars[var];
        let name = data.name.clone();
        let decl = data.range;
        let reason = if used.max >= 2 {
            KindReason::VarTakenTwice {
                name,
                first: used.first.expect("a taken variable has a first take"),
                second: used
                    .second
                    .expect("a variable taken twice on some path has a second take"),
            }
        } else if used.min == 0 {
            if used.max == 0 && !uses.diverges.is_empty() {
                return;
            }
            let range = |id: ExprId| self.body.exprs[id].range;
            let path = match (last, used.missing) {
                (None, _) => UntakenPath::NoLast(TextRange::empty(self.scope_end(scope))),
                (Some(_), Some(Missing::Branch(branch))) => UntakenPath::Branch(range(branch)),
                (Some(_), Some(Missing::NoElse(if_expr))) => UntakenPath::NoElse(range(if_expr)),
                (Some(last), None) => UntakenPath::Last(range(last)),
            };
            KindReason::VarNotTaken { name, path }
        } else {
            return;
        };
        self.array_var_error(var, decl, reason);
    }

    /// 配列の変数の型は `MutArray` で、いつも `Lin` である。`Unr` の制約はかならず破れ、`reason` のとおりに報告される。
    fn array_var_error(&mut self, var: VarId, at: TextRange, reason: KindReason) {
        if let Some(&ty) = self.typing.vars.get(var) {
            self.with_origin(at, reason, |table| {
                table.kind_at_most(ty, Bound::Const(Linearity::Unr))
            });
        }
    }

    /// ローカル関数の組。組の中の参照は、捕まえた値ではない。再帰する組の関数は何度も呼ばれうるので、回数を数えずに
    /// 各関数の型を `Unr` にする。捕まえた値は矢印の線形性以下なので、`Lin` の値を捕まえると、この制約と矛盾する。
    /// 相互に呼ぶ組では、自分を参照しない関数も何度も呼ばれうる。そのような関数の制約の由来は、組の中で最初に見つけた
    /// 参照にし、報告がその関数を名指しできるよう、名前と束縛の位置を由来に入れる (docs/spec/linearity.md の
    /// 「基本の規則」)。返すのは組の外からの使用である。
    fn local_functions(&mut self, functions: &[LocalFunction]) -> Uses {
        let body = self.body;
        let group = self.group(functions);
        let number = group.map(|(number, _)| number);
        let mut uses = Uses::new();
        let mut references = Vec::new();
        for function in functions {
            let ExprKind::Lambda(closure) = &body.exprs[function.lambda].kind else {
                unreachable!("a local function is a lambda")
            };
            let (next, reference) = self.closure(function.lambda, closure, number);
            sequence(&mut uses, next);
            if let Some(&own) = body.defining.get(function.lambda) {
                references.push((own, reference));
            }
        }
        let first = references
            .iter()
            .filter_map(|&(own, reference)| Some((own, reference?)))
            .min_by_key(|&(_, (_, at))| at.start());
        debug_assert_eq!(
            group.is_some_and(|(_, group)| group.recursive),
            first.is_some()
        );
        if let Some(first) = first {
            for (own, reference) in references {
                let (referrer, (callee, at), member) = match reference {
                    Some(reference) => (own, reference, None),
                    None => {
                        let binding = &body.locals[own];
                        (
                            first.0,
                            first.1,
                            Some((binding.name.clone(), binding.range)),
                        )
                    }
                };
                let reason = KindReason::RecursiveLocal {
                    name: body.locals[referrer].name.clone(),
                    callee: body.locals[callee].name.clone(),
                    member,
                };
                self.at_most_unr(own, at, reason);
            }
        }
        uses
    }

    /// `functions`が属するローカル関数の組と、`Body::local_groups`の中のその番号。
    fn group(&self, functions: &[LocalFunction]) -> Option<(u32, &'a LocalGroup)> {
        let body = self.body;
        let &local = functions
            .iter()
            .find_map(|function| body.defining.get(function.lambda))?;
        let member = body.group_member(local)?;
        Some((member.group, &body.local_groups[member.group as usize]))
    }

    /// `local`が番号`group`の組の関数なら、組の中のその位置。
    fn position_in(&self, local: LocalId, group: Option<u32>) -> Option<u32> {
        let member = self.body.group_member(local)?;
        (Some(member.group) == group).then_some(member.position)
    }

    /// ラムダの使用。`group`はラムダが属するローカル関数の組の`Body::local_groups`の中の番号で、本体の中の組の
    /// 関数への参照は捕まえた値に数えない。返すのは捕まえた変数の使用と、組の関数への最初の参照(参照先と位置)である。
    fn closure(
        &mut self,
        id: ExprId,
        closure: &Closure,
        group: Option<u32>,
    ) -> (Uses, Option<(LocalId, TextRange)>) {
        let inner = self.nested(closure.body);
        self.close_closure(id, closure, group, inner)
    }

    /// ラムダの本体の使いから、引数を数え終え、捕まえた変数を数える。再帰の上に残らないように`closure`と分ける。
    #[inline(never)]
    fn close_closure(
        &mut self,
        id: ExprId,
        closure: &Closure,
        group: Option<u32>,
        mut inner: Uses,
    ) -> (Uses, Option<(LocalId, TextRange)>) {
        let body = self.body;
        let at = body.exprs[id].range;
        let Closure {
            params,
            body: lambda_body,
        } = closure;
        for &param in params {
            self.check_pat(param, &inner, *lambda_body);
            remove_bound(body, param, &mut inner);
        }
        // 組の関数への参照の位置が同じなら、組の中の順で前の関数を選ぶ
        let mut reference: Option<(LocalId, TextRange, u32)> = None;
        let mut captured = Vec::new();
        for local in inner.captured() {
            let Some(order) = self.position_in(local, group) else {
                captured.push(local);
                continue;
            };
            let used = inner
                .locals
                .remove(&local)
                .expect("a captured variable is used");
            let at = used.first.expect("a used variable has a first use");
            if reference.is_none_or(|(_, first, first_order)| {
                (at.start(), order) < (first.start(), first_order)
            }) {
                reference = Some((local, at, order));
            }
        }
        let reference = reference.map(|(local, at, _)| (local, at));
        // 残りは捕まえた変数である。捕まえることは外から見て1回の使用で、本体の中で1回でなければ `Unr`
        // にする。ラムダとその部分適用の線形性は、捕まえた値の Kind 以上になる (docs/spec/linearity.md)
        // 捕まえた変数の集合は、Core IR の変換が使う `closure_captures` から組の関数を除いたものと同じでなければ
        // ならない
        debug_assert_eq!(
            captured,
            body.closure_captures(closure)
                .into_iter()
                .filter(|&local| self.position_in(local, group).is_none())
                .collect::<Vec<_>>()
        );
        let mut captured_types = Vec::new();
        for &local in &captured {
            self.count(local, inner.used(local), *lambda_body);
            if let Some(&ty) = self.typing.locals.get(local) {
                captured_types.push(ty);
            }
        }
        if let Some(&ty) = self.typing.exprs.get(id) {
            self.with_origin(at, KindReason::CapturedByLambda, |table| {
                table.closure_kinds(ty, params.len(), &captured_types);
            });
        }
        (captures_at(captured, at), reference)
    }

    /// パターンが束縛した変数を数え終える。`scope` は変数が見える範囲の式で、どの経路でも使わなかったときに
    /// その終わりを指す。`_` で受けた値も使わない値なので、その型に `Unr` の制約を出す
    /// (docs/spec/linearity.md の「基本の規則」)。
    fn check_pat(&mut self, pat: PatId, uses: &Uses, scope: ExprId) {
        self.pattern(pat, Some((uses, scope)), None);
    }

    /// パターンを1度だけたどる。`counted`は変数を数えるための使いと範囲で、orパターンの2つ目以降の選択肢では
    /// `None`になる。選択肢は同じ局所変数を結ぶので、最初の選択肢で数えれば足りる。`whole`は、`pat`を囲む
    /// いちばん内側の`as`の名前と、それを書いた範囲である。`as`の名前は中の変数と同じ値を持つので、中の変数には
    /// `Unr`の制約を出し、中の`_`と書かないフィールドには出さない。何も捨てないからである
    /// (docs/spec/linearity.mdの「パターンの規則」、docs/spec/linearity.mdの「orパターン」)。
    fn pattern(
        &mut self,
        pat: PatId,
        counted: Option<(&Uses, ExprId)>,
        whole: Option<(LocalId, TextRange)>,
    ) {
        match self.body.pats[pat].kind {
            PatKind::Bind(local) => {
                let at = self.body.pats[pat].range;
                self.bound(local, at, counted, whole);
            }
            PatKind::As { pat: inner, local } => {
                let at = self.as_name_range(pat, local);
                self.pattern(inner, counted, Some((local, at)));
                self.bound(local, at, counted, whole);
            }
            PatKind::Wildcard if whole.is_none() => self.discard_wildcard(pat),
            PatKind::Annot { pat, .. } => self.pattern(pat, counted, whole),
            PatKind::Con { ref args, .. } | PatKind::Tuple(ref args) => {
                for &arg in args {
                    self.pattern(arg, counted, whole);
                }
            }
            // `_`はどの選択肢でも値を捨て、`as`の中の変数はどの選択肢でも同じ値を2つの名前で持たない。どちらの制約も
            // 選択肢ごとに出す
            PatKind::Or(ref alternatives) => {
                self.pattern(alternatives[0], counted, whole);
                for &alternative in &alternatives[1..] {
                    self.pattern(alternative, None, whole);
                }
            }
            PatKind::Wildcard | PatKind::Unit | PatKind::Missing | PatKind::Literal(_) => {}
        }
    }

    /// パターンが結んだ変数。`at`は、その選択肢で変数を書いた範囲である。
    fn bound(
        &mut self,
        local: LocalId,
        at: TextRange,
        counted: Option<(&Uses, ExprId)>,
        whole: Option<(LocalId, TextRange)>,
    ) {
        // 戻らない呼び出しでの後始末は`as`の中の変数にも記録するので、`whole`によらず確かめる
        let mut dropped = true;
        if let Some((uses, scope)) = counted {
            self.set_scope(local, scope);
            dropped = self.dropped_at_divergence(local, uses);
        }
        match (whole, counted) {
            // `as`の中の変数は`Unr`の制約だけを受ける。数えても同じ型に`Unr`の制約を足すだけなので、数えずに
            // E3010だけを出す。同じ`as`の下の同じ変数は、orパターンのどの選択肢でも原因が同じなので、1度だけ出す
            // (docs/spec/linearity.mdの「`as`パターン」)
            (Some((whole, whole_range)), _) => {
                if self.under.insert((local, whole_range)) {
                    self.under_as(local, at, whole, whole_range);
                }
            }
            (None, Some((uses, scope))) if !dropped => self.count(local, uses.used(local), scope),
            _ => {}
        }
    }

    /// `_`で受けた値は使わない値なので、その型に`Unr`の制約を出す。
    fn discard_wildcard(&mut self, pat: PatId) {
        if let Some(&ty) = self.typing.pats.get(pat) {
            let range = self.body.pats[pat].range;
            // 合成した`_`の範囲は`from`の初期値の式なので、報告はそこを指す
            // (docs/implementation/diagnostics.mdのE3004)
            let reason = if self.omitted_states.contains(&pat) {
                // 表示は破れた制約を報告するときだけにする。誤りのない経路で型を表示すると、型の木の大きさの
                // 時間がかかるため
                let mut exporter = Exporter::diagnostic_with(
                    self.table,
                    self.types,
                    std::mem::take(&mut self.exports),
                );
                let ty = exporter.export(ty);
                self.exports = exporter.into_memo();
                KindReason::OmittedReturn { ty }
            } else if let Some(&(ctor, field)) = self.body.omitted_fields.get(pat) {
                let names = self.program[ctor]
                    .field_names
                    .as_ref()
                    .expect("an omitted field belongs to a record");
                KindReason::DiscardedField {
                    name: names[field as usize].name.clone(),
                    site: DiscardSite::Pattern,
                }
            } else {
                KindReason::Discarded
            };
            self.with_origin(range, reason, |table| {
                table.kind_at_most(ty, Bound::Const(Linearity::Unr))
            });
        }
    }

    /// `as`の中で束縛した変数は、`as`の名前と同じ値の部分を持つので`Unr`でなければならない (E3010)。範囲は、
    /// 報告が指す、その選択肢で書いた変数と`as`の名前である。
    fn under_as(&mut self, local: LocalId, at: TextRange, whole: LocalId, whole_range: TextRange) {
        let reason = KindReason::UnderAs {
            name: self.body.locals[local].name.clone(),
            whole: self.body.locals[whole].name.clone(),
            whole_range,
        };
        if let Some(&ty) = self.typing.locals.get(local) {
            self.with_origin(at, reason, |table| {
                table.kind_at_most(ty, Bound::Const(Linearity::Unr))
            });
        }
    }

    /// `as`パターンの名前の範囲。HIRは名前の位置を局所変数に1つだけ持つので、orの選択肢1以降で書いた名前は、
    /// パターンの範囲の終わりから求める。`AS_PAT`のノードは名前で終わる。
    fn as_name_range(&self, pat: PatId, local: LocalId) -> TextRange {
        let end = self.body.pats[pat].range.end();
        let len = TextSize::of(self.body.locals[local].name.as_str());
        TextRange::new(end - len, end)
    }

    /// 射影と更新が捨てるフィールドは、`_`で受けた値と同じく`Unr`でなければならない
    /// (docs/spec/records.mdの「線形性の規則」)。射影は、読んだ値の型の組に射影した所を足すだけで、制約は
    /// `discard_projected`が出す。
    fn discard_fields(&mut self, id: ExprId) {
        let body = self.body;
        let range = body.exprs[id].range;
        if let ExprKind::Field { base, .. } = &body.exprs[id].kind {
            let Some(&target) = self.typing.fields.get(id) else {
                return;
            };
            let (index, ctor) = match target {
                FieldTarget::Tuple { index, .. } => (index, None),
                FieldTarget::Constructor { ctor, field } => (field, Some(ctor)),
            };
            let section = self.is_section(*base);
            let group = self.projection_group(self.typing.bases[id], ctor);
            let group = &mut self.groups[group];
            group.mixed |= group
                .sites
                .first()
                .is_some_and(|&(_, first, _)| first != index);
            group.sites.push((range, index, section));
            return;
        }
        let Some(update) = self.typing.updates.get(id) else {
            return;
        };
        let ctor = update.ctor;
        let node = self.typing.bases[id];
        for &field in &update.written {
            let fields = self.signatures.fields(ctor);
            let ty = fields.ty(self.table, node, field, &mut self.field_nodes);
            let reason = KindReason::DiscardedField {
                name: field_name(self.program, ctor, field).to_string(),
                site: DiscardSite::Update,
            };
            self.with_origin(range, reason, |table| {
                table.kind_at_most(ty, Bound::Const(Linearity::Unr))
            });
        }
    }

    /// 射影の値が、セクション`(.f)`の引数か。その引数は脱糖が作った隠れた変数である。
    fn is_section(&self, base: ExprId) -> bool {
        matches!(&self.body.exprs[base].kind,
            ExprKind::Path(Res::Local(local)) if self.body.locals[*local].is_hidden())
    }

    /// 値の型の節点`node`の組の番号。`ctor`はレコードの射影のコンストラクタで、タプルなら`None`である。
    fn projection_group(&mut self, node: Ty, ctor: Option<ConstructorId>) -> usize {
        *self.group_of.entry(node).or_insert_with(|| {
            self.groups.push(ProjectionGroup {
                node,
                ctor,
                sites: Vec::new(),
                mixed: false,
            });
            self.groups.len() - 1
        })
    }

    /// 射影が捨てる要素とフィールドは、`_`で受けた値と同じく`Unr`でなければならない。制約は、値の型の節点と、その要素が
    /// 持つ違うKindの上限の組ごとに1つ出す。レコードのフィールドは、型の葉ごとの上限で縛る(`Fields::held`)。
    fn discard_projected(&mut self) {
        for group in mem::take(&mut self.groups) {
            let (bounds, held) = self.held(&group);
            let only = (!group.mixed).then(|| group.sites[0].1);
            let sites = Arc::new(ProjectionSites {
                file: self.file,
                sites: group.sites,
                ctor: group.ctor,
                held,
            });
            for (index, bound) in (0..).zip(bounds) {
                // 射影がどれも同じ要素を取り出し、その上限を持つ要素がほかになければ、捨てる射影はない
                let mut elements = self.signatures.elements(&sites, index);
                if only.is_some_and(|only| elements.all(|element| element == only)) {
                    continue;
                }
                let origin = if self.reliable {
                    Provenance::Discards(sites.clone(), index)
                } else {
                    Provenance::Suppressed
                };
                let previous = self.table.set_kind_origin(origin);
                self.table.require_lin(bound, Bound::Const(Linearity::Unr));
                self.table.set_kind_origin(previous);
            }
        }
    }

    /// 組の値の型の要素が持つ、定数の`Unr`でない違うKindの上限と、その上限ごとの`ProjectionSites::held`。定数の`Unr`の
    /// 要素の制約は必ず成り立つので出さない。
    fn held(&mut self, group: &ProjectionGroup) -> (Vec<Bound<Linearity>>, Vec<Vec<u32>>) {
        let elements = match group.ctor {
            Some(ctor) => self.signatures.fields(ctor).held(self.table, group.node),
            None => {
                let TyShape::Tuple(elements) = self.table.shape(group.node) else {
                    unreachable!("a projection by index records the node of a tuple");
                };
                (0..)
                    .zip(elements.clone())
                    .map(|(index, ty)| (index, self.table.kind_bound(ty)))
                    .filter(|&(_, bound)| bound != Bound::Const(Linearity::Unr))
                    .collect()
            }
        };
        let (mut bounds, mut held) = (Vec::new(), Vec::<Vec<u32>>::new());
        let mut index_of = FxHashMap::default();
        for (element, bound) in elements {
            let index = *index_of.entry(bound).or_insert_with(|| {
                bounds.push(bound);
                held.push(Vec::new());
                bounds.len() - 1
            });
            held[index].push(element);
        }
        (bounds, held)
    }

    /// 操作の節の `k`。ある経路で使わなければ、変数ではなく節を指す
    /// (docs/implementation/diagnostics.md の「線形性の診断」の、継続の扱い忘れ)。
    fn check_continuation(&mut self, pat: PatId, uses: &Uses, clause: TextRange, scope: ExprId) {
        let PatKind::Bind(local) = &self.body.pats[pat].kind else {
            return self.check_pat(pat, uses, scope);
        };
        let local = *local;
        self.set_scope(local, scope);
        if self.dropped_at_divergence(local, uses) {
            return;
        }
        let used = uses.used(local);
        if used.max < 2 && used.min == 0 {
            let name = self.body.locals[local].name.clone();
            self.unr_local(local, KindReason::ContinuationNotUsed { name, clause });
        } else {
            self.count(local, used, scope);
        }
    }

    /// 1回だけ動く部分 (handle の本体と `return` の節) の使用回数を、捕まえた変数の1回の使用にまとめる。`at` は
    /// その部分の範囲で、捕まえた変数の使用の位置にする。
    fn captured_once(&mut self, closure: &Closure, mut inner: Uses, at: TextRange) -> Uses {
        let Closure { params, body: root } = closure;
        let root = *root;
        for &param in params {
            self.check_pat(param, &inner, root);
            remove_bound(self.body, param, &mut inner);
        }
        let captured = inner.captured();
        // 捕まえた変数の集合は、Core IR の変換が使う `captures` と同じでなければならない
        debug_assert_eq!(captured, self.body.closure_captures(closure));
        for &local in &captured {
            self.count(local, inner.used(local), root);
        }
        captures_at(captured, at)
    }

    /// スコープの終わりで、どの経路でも使わなかった変数を、すべての経路が戻らない呼び出しで終わるなら、それぞれの
    /// 呼び出しの前で手放すものとして記録する。どこかの経路で使った変数は、使わない経路を枝の合流 (`join`) で記録
    /// 済みか、使わない経路が誤りかのどちらかなので、ここでは記録しない。
    fn dropped_at_divergence(&mut self, local: LocalId, uses: &Uses) -> bool {
        if uses.diverges.is_empty() || uses.locals.contains_key(&local) {
            return false;
        }
        if self.droppable(local) {
            for &call in &uses.diverges {
                self.record_drop(call, local);
            }
        }
        true
    }

    /// 手放す記録に入れる変数か。記録は数えられる本体でだけ作る。ガードの外の局所変数は、ガードの中では手放さない。
    /// `$guardN`の引数で、外のフレームが持つためである(docs/spec/linearity.mdの「ガード」)。Kindが定数の`Unr`だと
    /// 分かる型(`Table::known_unr`)の変数も入れない。translateはその変数を手放さないので、入れると、戻らない枝の数と
    /// 変数の数の積だけ、何も出さない記録ができる(docs/spec/linearity.mdの「線形性の検査パス」)。呼び手は、合流ごとに
    /// 変数ごとに1回だけこれを調べ、真のときだけ戻らない枝を回る。
    fn droppable(&mut self, local: LocalId) -> bool {
        if !self.reliable || self.guards.iter().any(|(_, outer)| outer.contains(&local)) {
            return false;
        }
        let Some(&ty) = self.typing.locals.get(local) else {
            return true;
        };
        !self.table.known_unr(ty, &mut self.unr_types)
    }

    fn record_drop(&mut self, call: ExprId, local: LocalId) {
        self.implicit_drops.entry(call).or_default().push(local);
    }

    /// 分岐の枝の使い方を合わせる。枝に現れない変数は、その枝では使われない。ただし戻らない呼び出しで終わる枝は、
    /// どの消費の集合とも合う。その枝が使わない変数は、ほかの枝が使うなら、その枝の呼び出しの前で手放すものとして
    /// 記録し、使用回数の最小に数えない。二重使用は戻らない枝でも誤りなので、最大と使った位置はすべての枝から取る
    /// (docs/spec/linearity.md の「戻らない経路の検査」)。使った位置は回数の多い枝から取り、使わなかった経路は前の
    /// 枝から取る。すべての枝が戻らなければ、分岐全体が戻らない。
    ///
    /// 時間は、枝が使った変数の数の和と、手放す記録の数に比例する。変数ごとに、使った枝と、使わずに戻る最初の枝だけを
    /// 合わせる。使わずに戻る枝を1つ合わせた後は、最小が0になり、使わなかった経路も決まる。後の使わない枝は何も変えない
    /// (`either`)。
    fn join(&mut self, branches: Vec<(Uses, Missing)>) -> Uses {
        let (diverging, returning): (Vec<usize>, Vec<usize>) =
            (0..branches.len()).partition(|&i| !branches[i].0.diverges.is_empty());
        let mut out = Uses::new();
        for (local, users) in users_of(&branches, |uses| &uses.locals) {
            if !diverging.is_empty() && self.droppable(local) {
                for branch in not_in(&diverging, &users) {
                    for &call in &branches[branch].0.diverges {
                        self.record_drop(call, local);
                    }
                }
            }
            let joined = joined_use(&branches, &returning, &users, |uses| uses.locals[&local]);
            out.locals.insert(local, joined);
        }
        // 戻らない枝は取り出さなくてよい。状態の配列は変数のhandleが捨てるので、手放す記録もしない
        for (var, users) in users_of(&branches, |uses| &uses.takes) {
            let joined = joined_use(&branches, &returning, &users, |uses| uses.takes[&var]);
            out.takes.insert(var, joined);
        }
        if branches.iter().all(|(uses, _)| !uses.diverges.is_empty()) {
            out.diverges = branches
                .into_iter()
                .flat_map(|(uses, _)| uses.diverges)
                .collect();
        }
        out
    }

    /// 経路ごとの使用回数が1回でなければ、`Unr` の制約を出す。
    fn count(&mut self, local: LocalId, used: Use, scope: ExprId) {
        if (used.min, used.max) == (1, 1) {
            return;
        }
        let name = self.body.locals[local].name.clone();
        let reason = if used.max >= 2 {
            let first = used
                .first
                .expect("a variable used on some path has a first use");
            KindReason::UsedMoreThanOnce {
                name,
                first,
                second: used
                    .second
                    .expect("a variable used twice on some path has a second use"),
            }
        } else {
            let fix = match used.missing {
                Some(Missing::Branch(branch)) => self.drop_fix(local, branch),
                Some(Missing::NoElse(_)) => None,
                None => self.drop_fix(local, scope),
            };
            KindReason::NotUsed {
                name,
                path: self.unused_path(local, used.missing, scope),
                fix,
            }
        };
        self.unr_local(local, reason);
    }

    /// 経路の式がブロックのとき、その最後の文の前に `drop x` の行を入れる位置。最後の文が束縛より前 (束縛する `let`
    /// そのもの) のときと、入れる位置で同じ名前の後の束縛が見えているときは付けない。後者では、入れた `drop x` が
    /// シャドーイングした別の変数を指してしまう。最後の文が行の最初のトークンかは、報告するときにソースで調べる
    /// (`check::report`)。
    fn drop_fix(&self, local: LocalId, target: ExprId) -> Option<TextSize> {
        let ExprKind::Block {
            last_start: Some(offset),
            ..
        } = self.body.exprs[target].kind
        else {
            return None;
        };
        let binding = &self.body.locals[local];
        if offset < binding.range.end() {
            return None;
        }
        // 入れた`drop`を隠しうるのは、`offset`より前に束縛し、スコープが`offset`を含む同じ名前の変数である。`target`
        // より内側で`offset`を含むスコープは、最後の文か、その中で`offset`から始まる式なので、そこで`offset`より前に
        // 束縛した変数はない。だから`target`とその先祖だけを調べればよい。先祖の数は式の入れ子の深さまでなので、同じ
        // 名前の変数をすべて回るより少ない
        let mut scope = Some(target);
        while let Some(at) = scope {
            if self.body.exprs[at].range.contains(offset)
                && self
                    .later_in(at, local)
                    .and_then(|mut later| later.next())
                    .is_some_and(|&(start, _)| start < offset)
            {
                return None;
            }
            scope = self.parents[expr_index(at)];
        }
        Some(offset)
    }

    fn unused_path(&self, local: LocalId, missing: Option<Missing>, scope: ExprId) -> UnusedPath {
        let range = |id: ExprId| self.body.exprs[id].range;
        match missing {
            Some(Missing::Branch(branch)) => UnusedPath::Branch(range(branch)),
            Some(Missing::NoElse(if_expr)) => UnusedPath::NoElse(range(if_expr)),
            None => match self.shadowed_by(local, scope) {
                Some(other) => UnusedPath::Shadowed(self.body.locals[other].range),
                None => UnusedPath::ScopeEnd(TextRange::empty(self.scope_end(scope))),
            },
        }
    }

    /// 同じブロックの後の `let` で隠された変数は、隠された後に使えないので、スコープの終わりではなく隠した束縛を指す。
    /// 入れ子のスコープ (ラムダの引数など) の同じ名前は、その外で前の変数がまた見えるので数えない。
    fn shadowed_by(&self, local: LocalId, scope: ExprId) -> Option<LocalId> {
        self.later_in(scope, local)?.next().map(|&(_, other)| other)
    }

    /// スコープが`scope`で、`local`より後に束縛した同じ名前の変数。始まりの位置の順に並ぶ。
    fn later_in(
        &self,
        scope: ExprId,
        local: LocalId,
    ) -> Option<impl Iterator<Item = &(TextSize, LocalId)>> {
        let binding = &self.body.locals[local];
        let locals = self.scoped.get(&(scope, binding.name.as_str()))?;
        let last = LocalId::from_raw(RawIdx::from_u32(u32::MAX));
        Some(locals.range((Edge::Excluded((binding.range.end(), last)), Edge::Unbounded)))
    }

    /// 変数のスコープを記録する。前のスコープの索引からは外す。
    fn set_scope(&mut self, local: LocalId, scope: ExprId) {
        let binding = &self.body.locals[local];
        let entry = (binding.range.start(), local);
        let name = binding.name.as_str();
        if let Some(old) = self.scopes.insert(local, scope) {
            if old == scope {
                return;
            }
            if let Some(locals) = self.scoped.get_mut(&(old, name)) {
                locals.remove(&entry);
            }
        }
        self.scoped.entry((scope, name)).or_default().insert(entry);
    }

    /// スコープの終わり。ブロックでは、最後の文の直後を指す。
    fn scope_end(&self, scope: ExprId) -> TextSize {
        let exprs = &self.body.exprs;
        if let ExprKind::Block { stmts, tail, .. } = &exprs[scope].kind {
            let last = tail.or_else(|| {
                stmts.last().map(|stmt| match stmt {
                    Stmt::Let { init, .. } => *init,
                    Stmt::Functions(functions) => functions.last().expect("a function").lambda,
                    Stmt::Expr(expr) => *expr,
                })
            });
            if let Some(last) = last {
                return exprs[last].range.end();
            }
        }
        exprs[scope].range.end()
    }

    fn unr_local(&mut self, local: LocalId, reason: KindReason) {
        let range = self.body.locals[local].range;
        self.at_most_unr(local, range, reason);
    }

    /// 局所変数の型に`Unr`の制約を付ける。ガードが使う変数 (`guarded`) には付けない。その変数はガードの
    /// `GuardUse`の制約で`Unr`になるので、使用回数と節の捕まえ方の制約は、破れても同じ誤りを重ねて報告するだけで
    /// ある (docs/spec/linearity.mdの「ガード」)。
    fn at_most_unr(&mut self, local: LocalId, at: TextRange, reason: KindReason) {
        if self.guarded.contains_key(&local) {
            return;
        }
        if let Some(&ty) = self.typing.locals.get(local) {
            self.with_origin(at, reason, |table| {
                table.kind_at_most(ty, Bound::Const(Linearity::Unr))
            });
        }
    }

    /// `constrain` の間だけ、作る Kind の制約の由来を設定する。誤りのある本体では由来を `Provenance::Suppressed` にし、
    /// 違反しても報告しない。
    fn with_origin(
        &mut self,
        range: TextRange,
        reason: KindReason,
        constrain: impl FnOnce(&mut Table),
    ) {
        let origin = if self.reliable {
            Provenance::at(KindOrigin {
                span: Span {
                    file: self.file,
                    range,
                },
                reason,
            })
        } else {
            Provenance::Suppressed
        };
        let previous = self.table.set_kind_origin(origin);
        constrain(&mut *self.table);
        self.table.set_kind_origin(previous);
    }
}

/// 射影と更新が引いた`ctor`の、`field`番のフィールドの名前。
pub(crate) fn field_name(program: &Program, ctor: ConstructorId, field: u32) -> &str {
    let names = program[ctor].field_names.as_ref();
    &names.expect("a resolved field belongs to a record")[field as usize].name
}

fn expr_index(id: ExprId) -> usize {
    u32::from(id.into_raw()) as usize
}

fn remove_bound(body: &Body, pat: PatId, uses: &mut Uses) {
    for local in body.pat_bindings(pat) {
        uses.locals.remove(&local);
    }
}

/// 本体のどれかのガードが使う、そのガードの外の局所変数から、その変数に`GuardUse`の制約を付けるガードへの対応。
/// 変数を使うガードが2つ以上あれば、本体の式の順で最初のガードが付ける。どの順でたどっても変数ごとに付けるガードが
/// 1つに決まるので、制約はちょうど1つになる。再帰する組の関数 (`recursive`) は除く。それらは`GuardUse`でなく
/// `RecursiveLocal`の制約だけを受ける。
fn guarded(body: &Body, recursive: &FxHashSet<LocalId>) -> FxHashMap<LocalId, ExprId> {
    let mut guarded = FxHashMap::default();
    for (_, expr) in body.exprs.iter() {
        if let ExprKind::Match { arms, .. } = &expr.kind {
            for guard in arms.iter().filter_map(|arm| arm.guard) {
                for local in body.scope_captures(guard) {
                    if !recursive.contains(&local) {
                        guarded.entry(local).or_insert(guard);
                    }
                }
            }
        }
    }
    guarded
}

/// 関数が捕まえた変数を、外から見た使いにする。捕まえることは、位置`at`での1回の使用である。
fn captures_at(captured: Vec<LocalId>, at: TextRange) -> Uses {
    captured
        .into_iter()
        .map(|local| (local, Use::once(at)))
        .collect()
}

/// 局所変数を1回使う使い。`expr_kind`のフレームに表の値を残さないように分ける。
#[inline(never)]
fn local_use(local: LocalId, at: TextRange) -> Uses {
    Uses::from_iter([(local, Use::once(at))])
}

/// 続けて実行する2つの部分の使い方を足す。2回目の位置は、経路の上で早いものを選ぶ。前の部分がすべての経路で
/// 戻らなければ、その呼び出しが評価の順で最初なので残す。
fn sequence(uses: &mut Uses, next: Uses) {
    if uses.diverges.is_empty() {
        uses.diverges = next.diverges;
    }
    #[expect(
        clippy::iter_over_hash_type,
        reason = "変数ごとに別々に使い方を足すだけで、回る順は結果に届かない"
    )]
    for (local, b) in next.locals {
        then(uses.locals.entry(local).or_default(), b);
    }
    #[expect(
        clippy::iter_over_hash_type,
        reason = "変数ごとに別々に使い方を足すだけで、回る順は結果に届かない"
    )]
    for (var, b) in next.takes {
        then(uses.takes.entry(var).or_default(), b);
    }
}

/// 枝の使い方の表`of`に現れる鍵と、それを使った枝の番号。鍵の順に並び、番号は昇順である。
fn users_of<K: Copy + Ord>(
    branches: &[(Uses, Missing)],
    of: impl Fn(&Uses) -> &FxHashMap<K, Use>,
) -> Vec<(K, Vec<usize>)> {
    #[expect(clippy::disallowed_methods, reason = "直後に整列する")]
    let mut pairs: Vec<(K, usize)> = branches
        .iter()
        .enumerate()
        .flat_map(|(branch, (uses, _))| of(uses).keys().map(move |&key| (key, branch)))
        .collect();
    pairs.sort_unstable();
    let mut users: Vec<(K, Vec<usize>)> = Vec::new();
    for (key, branch) in pairs {
        match users.last_mut() {
            Some((last, branches)) if *last == key => branches.push(branch),
            _ => users.push((key, vec![branch])),
        }
    }
    users
}

/// 昇順の`all`のうち、昇順の`users`にない番号。時間は、返す数と`users`の長さに比例する。
fn not_in<'s>(all: &'s [usize], users: &'s [usize]) -> impl Iterator<Item = usize> + 's {
    let mut rest = users.iter().copied().peekable();
    all.iter().copied().filter(move |&branch| {
        while rest.next_if(|&user| user < branch).is_some() {}
        rest.next_if_eq(&branch).is_none()
    })
}

/// 使った枝`users`の使い方と、使わずに戻る最初の枝の`Use::unused`を、枝の順に`either`で合わせる。
fn joined_use(
    branches: &[(Uses, Missing)],
    returning: &[usize],
    users: &[usize],
    used: impl Fn(&Uses) -> Use,
) -> Use {
    let mut unused = not_in(returning, users).next();
    let mut joined: Option<Use> = None;
    for &branch in users {
        if let Some(first) = unused.take_if(|&mut first| first < branch) {
            joined = Some(either(joined, Use::unused(branches[first].1)));
        }
        joined = Some(either(joined, used(&branches[branch].0)));
    }
    if let Some(first) = unused {
        joined = Some(either(joined, Use::unused(branches[first].1)));
    }
    joined.expect("a key of some branch is used on that branch")
}

/// 分岐の2つの枝の使い方を合わせる。使った位置は回数の多い枝から取り、使わなかった経路は前の枝から取る。
fn either(joined: Option<Use>, used: Use) -> Use {
    let Some(j) = joined else {
        return used;
    };
    let min = j.min.min(used.min);
    let (first, second) = if used.max > j.max {
        (used.first, used.second)
    } else {
        (j.first, j.second)
    };
    let missing = match (min, j.min) {
        (0, 0) => j.missing,
        (0, _) => used.missing,
        _ => None,
    };
    Use {
        min,
        max: j.max.max(used.max),
        first,
        second,
        missing,
    }
}

/// 続けて実行する2つの部分のうち、後の部分の使い方 `b` を前の部分の使い方 `a` に足す。
fn then(a: &mut Use, b: Use) {
    let min = (a.min + b.min).min(2);
    let max = (a.max + b.max).min(2);
    let second = a
        .second
        .or(if a.first.is_some() { b.first } else { None })
        .or(b.second);
    *a = Use {
        min,
        max,
        first: a.first.or(b.first),
        second,
        missing: if min == 0 {
            a.missing.or(b.missing)
        } else {
            None
        },
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 枝の1つ。`DivergingUsed`は、変数を使ってから戻らない呼び出しで終わる枝である。
    #[derive(Clone, Copy)]
    enum Branch {
        Diverging,
        DivergingUsed(Use),
        Unused,
        Used(Use),
    }

    fn range(at: u32) -> Option<TextRange> {
        Some(TextRange::empty(TextSize::from(at)))
    }

    fn expr(at: u32) -> ExprId {
        ExprId::from_raw(RawIdx::from_u32(at))
    }

    fn uses() -> Vec<Use> {
        let mut all = Vec::new();
        for (min, max) in [(0, 1), (1, 1), (0, 2), (1, 2), (2, 2)] {
            for missing in [
                None,
                Some(Missing::Branch(expr(90))),
                Some(Missing::NoElse(expr(91))),
            ] {
                let second = if max == 2 {
                    range(20 + min as u32)
                } else {
                    None
                };
                all.push(Use {
                    min,
                    max,
                    first: range(10 + min as u32 + max as u32),
                    second,
                    missing,
                });
            }
        }
        all
    }

    /// `joined_use`が、すべての枝を順に`either`で合わせたものと同じ`Use`を返すこと。4本までの枝のどの並びでも
    /// 確かめる。
    #[test]
    fn joined_use_agrees_with_the_fold_over_every_branch() {
        let samples = uses();
        let mut kinds = vec![Branch::Diverging, Branch::Unused];
        kinds.extend(samples.iter().map(|&used| Branch::Used(used)));
        kinds.extend(
            samples
                .iter()
                .step_by(5)
                .map(|&used| Branch::DivergingUsed(used)),
        );
        let mut checked = 0;
        for len in 1..=4u32 {
            let total = (kinds.len() as u32).pow(len);
            for code in 0..total {
                let mut digits = code;
                let row: Vec<Branch> = (0..len)
                    .map(|_| {
                        let kind = kinds[(digits % kinds.len() as u32) as usize];
                        digits /= kinds.len() as u32;
                        kind
                    })
                    .collect();
                let used_on =
                    |branch: &Branch| matches!(branch, Branch::Used(_) | Branch::DivergingUsed(_));
                if !row.iter().any(used_on) {
                    continue;
                }
                let branches: Vec<(Uses, Missing)> = row
                    .iter()
                    .enumerate()
                    .map(|(index, branch)| {
                        let mut uses = Uses::new();
                        match *branch {
                            Branch::Diverging => uses.diverges.push(expr(index as u32)),
                            Branch::Unused => {}
                            Branch::Used(used) => {
                                uses.locals
                                    .insert(LocalId::from_raw(RawIdx::from_u32(0)), used);
                            }
                            Branch::DivergingUsed(used) => {
                                uses.diverges.push(expr(index as u32));
                                uses.locals
                                    .insert(LocalId::from_raw(RawIdx::from_u32(0)), used);
                            }
                        }
                        (uses, Missing::Branch(expr(100 + index as u32)))
                    })
                    .collect();
                let mut expected: Option<Use> = None;
                for (index, branch) in row.iter().enumerate() {
                    let used = match *branch {
                        Branch::Diverging => continue,
                        Branch::Unused => Use::unused(branches[index].1),
                        Branch::Used(used) | Branch::DivergingUsed(used) => used,
                    };
                    expected = Some(either(expected, used));
                }
                let (diverging, returning): (Vec<usize>, Vec<usize>) =
                    (0..branches.len()).partition(|&i| !branches[i].0.diverges.is_empty());
                let users: Vec<usize> = (0..row.len()).filter(|&i| used_on(&row[i])).collect();
                let local = LocalId::from_raw(RawIdx::from_u32(0));
                let got = joined_use(&branches, &returning, &users, |uses| uses.locals[&local]);
                assert_eq!(format!("{got:?}"), format!("{:?}", expected.unwrap()));
                let dropped: Vec<usize> = not_in(&diverging, &users).collect();
                let expected_dropped: Vec<usize> = (0..row.len())
                    .filter(|&i| matches!(row[i], Branch::Diverging))
                    .collect();
                assert_eq!(dropped, expected_dropped);
                checked += 1;
            }
        }
        assert!(checked > 10_000);
    }

    #[test]
    fn users_are_sorted_by_key_and_branch() {
        let local = |at: u32| LocalId::from_raw(RawIdx::from_u32(at));
        let branches: Vec<(Uses, Missing)> = [vec![2, 0], vec![1], vec![0, 2]]
            .into_iter()
            .map(|locals| {
                let uses: Uses = locals
                    .into_iter()
                    .map(|at| (local(at), Use::once(TextRange::default())))
                    .collect();
                (uses, Missing::Branch(expr(0)))
            })
            .collect();
        let users = users_of(&branches, |uses| &uses.locals);
        assert_eq!(
            users,
            vec![
                (local(0), vec![0, 2]),
                (local(1), vec![1]),
                (local(2), vec![0, 2])
            ]
        );
    }
}
