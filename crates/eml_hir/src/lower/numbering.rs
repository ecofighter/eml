//! 本体の番号の確かめ。下ろした本体を仕様の子の順でたどり、式、パターン、局所変数の各アリーナの番号が、たどった
//! 後順で厳しく増えることを求める。誤りの跡のパターンがある本体では、局所変数だけは確かめない
//! (docs/spec/modules.mdの「本体の番号」)。

use eml_diagnostics::TextRange;
use la_arena::Idx;
use rustc_hash::FxHashSet;

use crate::hir::*;

/// 本体を仕様の順でたどったときの、各アリーナのノードの並び。どのノードも、含むノードより前に現れる。
#[derive(Default)]
struct Order {
    exprs: Vec<ExprId>,
    pats: Vec<PatId>,
    locals: Vec<LocalId>,
}

fn order(body: &Body) -> Order {
    let mut walk = Walk {
        body,
        order: Order::default(),
        bound: FxHashSet::default(),
    };
    for &param in &body.params {
        walk.pat(param);
    }
    walk.expr(body.root);
    walk.order
}

struct Walk<'a> {
    body: &'a Body,
    order: Order,
    /// orパターンの後の選択肢は、最初の選択肢と同じ局所変数を結ぶ。局所変数は最初に結んだ所で番号を得る。
    bound: FxHashSet<LocalId>,
}

impl Walk<'_> {
    fn expr(&mut self, id: ExprId) {
        let body = self.body;
        match &body.exprs[id].kind {
            ExprKind::Missing | ExprKind::Literal(_) | ExprKind::Path(_) | ExprKind::VarGet(_) => {}
            ExprKind::Call { callee, args } => {
                self.expr(*callee);
                for &arg in args {
                    self.expr(arg);
                }
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.expr(*condition);
                self.expr(*then_branch);
                if let Some(else_branch) = else_branch {
                    self.expr(*else_branch);
                }
            }
            ExprKind::Block { stmts, tail, .. } => {
                for stmt in stmts {
                    match stmt {
                        Stmt::Let { pat, init, .. } => {
                            self.expr(*init);
                            self.pat(*pat);
                        }
                        Stmt::Functions(functions) => {
                            for function in functions {
                                self.pat(function.pat);
                            }
                            for function in functions {
                                self.expr(function.lambda);
                            }
                        }
                        Stmt::Expr(expr) => self.expr(*expr),
                    }
                }
                if let Some(tail) = tail {
                    self.expr(*tail);
                }
            }
            ExprKind::Annot { expr, .. } => self.expr(*expr),
            ExprKind::Lambda(closure) => self.closure(closure),
            ExprKind::Handle {
                body: handled,
                init,
                clauses,
                ret,
                ..
            } => {
                if let Some(init) = init {
                    self.expr(*init);
                }
                self.closure(handled);
                // 書いた節はソースの順にたどる。`return`の節はどこにでも書ける。省いた`return`の節は最後である
                let mut written: Vec<(TextRange, &Closure)> = clauses
                    .iter()
                    .map(|clause| (clause.range, &clause.closure))
                    .collect();
                if ret.source == ClauseSource::Written {
                    written.push((ret.range, &ret.closure));
                }
                written.sort_by_key(|(range, _)| range.start());
                for (_, closure) in written {
                    self.closure(closure);
                }
                if ret.source == ClauseSource::Omitted {
                    self.closure(&ret.closure);
                }
            }
            ExprKind::Match {
                scrutinee, arms, ..
            } => {
                self.expr(*scrutinee);
                for arm in arms {
                    self.pat(arm.pat);
                    if let Some(guard) = arm.guard {
                        self.expr(guard);
                    }
                    self.expr(arm.body);
                }
            }
            ExprKind::Tuple(elements) | ExprKind::List(elements) => {
                for &element in elements {
                    self.expr(element);
                }
            }
            ExprKind::Record { fields, .. } => {
                for &(_, value) in fields {
                    self.expr(value);
                }
            }
            ExprKind::Update { base, fields } => {
                self.expr(*base);
                for &(_, value) in fields {
                    self.expr(value);
                }
            }
            ExprKind::Field { base, .. } => self.expr(*base),
            ExprKind::Interpolation(segments) => {
                for hole in segments.iter().filter_map(Segment::hole) {
                    self.expr(hole);
                }
            }
            ExprKind::Drop(value) => self.expr(*value),
            ExprKind::Var { init, body, .. } => {
                self.expr(*init);
                self.expr(*body);
            }
            ExprKind::Assign { value, .. } => self.expr(*value),
            ExprKind::IndexAssign { index, value, .. } => {
                self.expr(*index);
                self.expr(*value);
            }
            ExprKind::Index { base, index } => {
                if let IndexBase::Expr(base) = base {
                    self.expr(*base);
                }
                self.expr(*index);
            }
        }
        self.order.exprs.push(id);
    }

    fn closure(&mut self, closure: &Closure) {
        for &param in &closure.params {
            self.pat(param);
        }
        self.expr(closure.body);
    }

    fn pat(&mut self, id: PatId) {
        let body = self.body;
        match &body.pats[id].kind {
            PatKind::Missing | PatKind::Wildcard | PatKind::Unit | PatKind::Literal(_) => {}
            PatKind::Bind(local) => self.local(*local),
            PatKind::Annot { pat, .. } => self.pat(*pat),
            PatKind::As { pat, local } => {
                self.pat(*pat);
                self.local(*local);
            }
            PatKind::Or(alternatives) | PatKind::Tuple(alternatives) => {
                for &alternative in alternatives {
                    self.pat(alternative);
                }
            }
            PatKind::Con { args, .. } => {
                // レコードのパターンの引数は宣言の順に並ぶ。書いたフィールドはソースの順、書かなかったフィールドの`_`は
                // その後に宣言の順でたどる
                let mut written: Vec<PatId> = args
                    .iter()
                    .copied()
                    .filter(|&arg| !body.omitted_fields.contains_idx(arg))
                    .collect();
                written.sort_by_key(|&arg| body.pats[arg].range.start());
                for arg in written {
                    self.pat(arg);
                }
                for &arg in args {
                    if body.omitted_fields.contains_idx(arg) {
                        self.pat(arg);
                    }
                }
            }
        }
        self.order.pats.push(id);
    }

    fn local(&mut self, local: LocalId) {
        if self.bound.insert(local) {
            self.order.locals.push(local);
        }
    }
}

/// 各アリーナの番号が、たどった順で厳しく増えることを確かめる。下ろしがノードを子より先に作ると、ここで落ちる。
/// 下ろしの途中で捨てたノード(誤りの回復で作り直した式など)はたどらないので、番号の飛びは許す。
pub(super) fn assert_post_order(body: &Body) {
    let order = order(body);
    assert_increasing("expression", &order.exprs);
    assert_increasing("pattern", &order.pats);
    // 誤りの跡に置き換えた選択肢の中で最初に結んだ局所変数を、orパターンの後の選択肢が共有すると、番号は残った
    // パターンの順に並ばない
    let dropped = body
        .pats
        .iter()
        .any(|(_, pat)| matches!(pat.kind, PatKind::Missing));
    if !dropped {
        assert_increasing("local", &order.locals);
    }
}

fn assert_increasing<T>(arena: &str, ids: &[Idx<T>]) {
    if let Some(pair) = ids.windows(2).find(|pair| pair[0] >= pair[1]) {
        panic!(
            "the {arena} {:?} follows {:?} in post-order but has a smaller number (docs/spec/modules.mdの「本体の番号」)",
            pair[1], pair[0]
        );
    }
}
