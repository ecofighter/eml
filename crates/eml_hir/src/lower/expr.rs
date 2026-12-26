use eml_diagnostics::{Diagnostic, FileId, Label, TextRange, count, was};
use eml_extern::{ExternType, FloatBits};
use eml_syntax::{SyntaxKind, SyntaxToken, ast};
use la_arena::{Arena, ArenaMap, Idx, RawIdx};
use rustc_hash::{FxHashMap, FxHashSet};

use super::ops::non_associative;
use super::types::{TypeLowering, Vars};
use super::{NameKind, NameUse, PathName, path_name, unresolved};
use crate::codes;
use crate::def_map::{NameRef, Resolved, Resolver};
use crate::hir::*;
use crate::item_tree::Fixity;
use crate::program::Module;

pub(super) struct BodyLowering<'a> {
    pub(super) file: FileId,
    pub(super) items: Resolver<'a>,
    /// item を引くモジュール。本体は Prelude のコンストラクタ (`True` など) や操作も引くので、モジュールをまたいで読む。
    /// handler の節の検査が操作の引数の個数とエフェクトの操作の並びを、コンストラクタのパターンが引数の個数 (E1016)
    /// を引く。
    modules: &'a Arena<Module>,
    /// `&&` と `||` の脱糖が引く `Bool` のコンストラクタと、前置の `-` の脱糖が呼ぶ `negate`。
    pub(super) lang: LangItems,
    /// 本体の型の注釈。
    types: Arena<TypeRef>,
    /// 本体の注釈が引く、シグネチャの型変数と row 変数の表。
    generics: &'a mut Generics,
    pub(super) diagnostics: &'a mut Vec<Diagnostic>,
    pub(super) exprs: Arena<Expr>,
    pub(super) pats: Arena<Pat>,
    locals: Arena<Local>,
    pub(super) continuations: ArenaMap<LocalId, usize>,
    pub(super) omitted_fields: ArenaMap<PatId, (ConstructorId, u32)>,
    use_lambdas: FxHashSet<ExprId>,
    command_holes: FxHashSet<ExprId>,
    command_spreads: FxHashMap<ExprId, TextRange>,
    local_functions: ArenaMap<LocalId, ExprId>,
    defining: ArenaMap<ExprId, LocalId>,
    groups: Vec<Vec<LocalId>>,
    pub(super) fn_clauses: Vec<FnClause>,
    /// `fn` の節の本体 (入れ子のラムダを含む) を変換しているか。そこで `k` が見つからなければ、E1001 に `ctl` を
    /// 勧める note を付ける (docs/implementation/diagnostics.md の E1001)。
    pub(super) in_fn_clause: bool,
    /// 後の`let`や`var`が前の同じ名前を隠す(docs/spec/expressions.md)。
    pub(super) scope: Scope,
    /// 今変換しているパターンの組が `scope` に積み始めた位置。組の中で同じ名前を2回束縛したら E1017 にする。
    pub(super) group_start: usize,
    /// 今下ろしているorパターンの選択肢。入れ子のorパターンほど後ろにある。
    or_frames: Vec<OrFrame>,
    vars: Arena<Var>,
    heap_sites: Vec<ExprId>,
    /// `heap_sites`の頭の集合。同じ頭を2度記録しないことを、列を端から探さずに確かめる。
    heap_site_set: FxHashSet<ExprId>,
    /// 本体の最初の `var` の地点が使う、合成のエフェクトの番号。本体を下ろした後で `lower_bodies` が `vars` の順に
    /// この番号からエフェクトを置く。本体の変換はモジュールの表を書き換えられないためである。
    first_var_effect: EffectId,
}

/// 下ろしているorパターンの選択肢の1つ。2つ目以降の選択肢は、前の選択肢が結んだ名前の局所変数を使う
/// (docs/spec/expressions.mdの「orパターンと`as`パターン」)。
struct OrFrame {
    /// 前の選択肢が結んだ名前と局所変数、その位置。最初の選択肢では`None`である。
    shared: Option<Vec<(String, LocalId, TextRange)>>,
    /// この選択肢が結んだ名前。
    bound: Vec<(String, LocalId, TextRange)>,
}

/// スコープの名前が指すもの。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Binding {
    Local(LocalId),
    Var(VarId),
}

/// 局所のスコープ。内側の束縛ほど後ろにある。名前の参照ごとに列を端から探すと、本体の名前の数の2乗になるので、
/// 名前ごとに積んだ位置の索引を列と一緒に保つ。
#[derive(Default)]
pub(super) struct Scope {
    entries: Vec<(String, Binding)>,
    /// 名前ごとの`entries`の位置。昇順に並ぶ。
    by_name: FxHashMap<String, Vec<u32>>,
}

impl Scope {
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn push(&mut self, name: String, binding: Binding) {
        let position = u32::try_from(self.entries.len()).expect("a scope fits in u32");
        self.by_name.entry(name.clone()).or_default().push(position);
        self.entries.push((name, binding));
    }

    /// 束縛を`mark`の長さまで降ろす。降ろす束縛ごとに索引の項目を1つ降ろすので、積んだ回数でならすと1回の操作は
    /// 定数の手間である。
    pub(super) fn truncate(&mut self, mark: usize) {
        while self.entries.len() > mark {
            let (name, _) = self.entries.pop().expect("longer than the mark");
            let positions = self
                .by_name
                .get_mut(&name)
                .expect("a bound name is indexed");
            positions.pop();
            if positions.is_empty() {
                self.by_name.remove(&name);
            }
        }
    }

    /// `name`のいちばん内側の束縛。
    pub(super) fn lookup(&self, name: &str) -> Option<Binding> {
        let &position = self.by_name.get(name)?.last()?;
        Some(self.entries[position as usize].1)
    }

    /// 位置`start`以降で最初に積んだ`name`の位置。
    pub(super) fn first_since(&self, start: usize, name: &str) -> Option<usize> {
        let positions = self.by_name.get(name)?;
        let first = positions.partition_point(|&position| (position as usize) < start);
        positions.get(first).map(|&position| position as usize)
    }

    pub(super) fn binding(&self, position: usize) -> Binding {
        self.entries[position].1
    }
}

impl<'a> BodyLowering<'a> {
    pub(super) fn operation(&self, id: OperationId) -> &'a Operation {
        &self.modules[id.module].items.operations[id.local]
    }

    pub(super) fn function(&self, id: FunctionId) -> &'a Function {
        &self.modules[id.module].items.functions[id.local]
    }

    pub(super) fn effect(&self, id: EffectId) -> &'a EffectDef {
        &self.modules[id.module].items.effects[id.local]
    }

    pub(super) fn constructor(&self, id: ConstructorId) -> &'a Constructor {
        &self.modules[id.module].items.constructors[id.local]
    }

    pub(super) fn new(
        file: FileId,
        items: Resolver<'a>,
        modules: &'a Arena<Module>,
        lang: LangItems,
        generics: &'a mut Generics,
        diagnostics: &'a mut Vec<Diagnostic>,
        first_var_effect: EffectId,
    ) -> Self {
        BodyLowering {
            file,
            items,
            modules,
            lang,
            types: Arena::new(),
            generics,
            diagnostics,
            exprs: Arena::new(),
            pats: Arena::new(),
            locals: Arena::new(),
            continuations: ArenaMap::default(),
            omitted_fields: ArenaMap::default(),
            use_lambdas: FxHashSet::default(),
            command_holes: FxHashSet::default(),
            command_spreads: FxHashMap::default(),
            local_functions: ArenaMap::default(),
            defining: ArenaMap::default(),
            groups: Vec::new(),
            fn_clauses: Vec::new(),
            in_fn_clause: false,
            scope: Scope::default(),
            group_start: 0,
            or_frames: Vec::new(),
            vars: Arena::new(),
            heap_sites: Vec::new(),
            heap_site_set: FxHashSet::default(),
            first_var_effect,
        }
    }

    /// 等式が1つなら、引数のパターンをそのまま関数の引数にする。2つ以上なら、引数を隠れた変数で受け、引数のタプルに
    /// 対する `match` に脱糖する (docs/spec/declarations.md)。
    pub(super) fn lower_equations(mut self, equations: &[(ast::Equation, TextRange)]) -> Body {
        let reported = self.diagnostics.len();
        let (params, root) = match equations {
            // ガードのある等式は、偽のときに進む先を持つ。1つでも`match`の腕にして、網羅性の検査に任せる
            [(equation, _)] if equation.guard().is_none() => {
                let range = equation.range();
                let params = self.lower_param_group(equation.params(), range);
                let root = self.lower_body(equation, range);
                (params, root)
            }
            _ => self.lower_equation_match(equations),
        };
        self.finish(params, root, reported)
    }

    /// REPL の入力の本体。引数 `()` を1つ受ける。`let x : T = e` の型の明示は、右辺 `e` の注釈にする
    /// (docs/spec/types.md の「REPL の入力」)。
    pub(super) fn lower_input(
        mut self,
        expr: Option<ast::Expr>,
        ty: Option<ast::Type>,
        range: TextRange,
    ) -> Body {
        let reported = self.diagnostics.len();
        let param = self.pats.alloc(Pat {
            kind: PatKind::Unit,
            range,
        });
        let mut root = self.lower_expr(expr, range);
        if let Some(ty) = ty {
            let ty = self.lower_type(Some(ty), range);
            root = self.alloc(ExprKind::Annot { expr: root, ty }, range);
        }
        self.finish(vec![param], root, reported)
    }

    /// `reported` は、本体の変換を始めたときの診断の数である。
    fn finish(self, params: Vec<PatId>, root: ExprId, reported: usize) -> Body {
        let groups = self.groups;
        let mut body = Body {
            params,
            root,
            exprs: self.exprs,
            pats: self.pats,
            locals: self.locals,
            types: self.types,
            has_errors: self.diagnostics.len() > reported,
            continuations: self.continuations,
            omitted_fields: self.omitted_fields,
            use_lambdas: self.use_lambdas,
            command_holes: self.command_holes,
            command_spreads: self.command_spreads,
            local_functions: self.local_functions,
            defining: self.defining,
            local_groups: Vec::new(),
            group_members: ArenaMap::default(),
            fn_clauses: self.fn_clauses,
            vars: self.vars,
            heap_sites: self.heap_sites,
        };
        // 地点は内側の適用から記録する。頭の式は引数より先に作るので、頭の順がソースの順である
        body.heap_sites.sort();
        // 節は本体を下ろした後で記録するので、入れ子の節が先に並ぶ。型検査は`k`で二分探索する
        body.fn_clauses.sort_by_key(|clause| clause.k);
        // 組は名前を束縛してから本体を変換するので、局所変数の番号の順が外側の組を先にする
        let mut local_groups: Vec<LocalGroup> = groups
            .into_iter()
            .map(|members| LocalGroup {
                members,
                recursive: false,
            })
            .collect();
        local_groups.sort_by_key(|group| group.members[0]);
        for (group, members) in (0..).zip(&local_groups) {
            for (position, &member) in (0..).zip(&members.members) {
                body.group_members
                    .insert(member, GroupMember { group, position });
            }
        }
        for (group, local_group) in (0..).zip(&mut local_groups) {
            local_group.recursive = local_group.members.iter().any(|&member| {
                let ExprKind::Lambda(closure) = &body.exprs[body.local_functions[member]].kind
                else {
                    return false;
                };
                body.closure_captures(closure).iter().any(|&local| {
                    body.group_members
                        .get(local)
                        .is_some_and(|other| other.group == group)
                })
            });
        }
        body.local_groups = local_groups;
        if cfg!(debug_assertions) {
            super::numbering::assert_post_order(&body);
        }
        body
    }

    fn lower_equation_match(
        &mut self,
        equations: &[(ast::Equation, TextRange)],
    ) -> (Vec<PatId>, ExprId) {
        let (first, first_name) = &equations[0];
        let name = first.name().map_or(String::new(), |name| name.text());
        let first_params: Vec<ast::Pat> = first.params().collect();
        let arity = first_params.len();
        // 隠れた変数の範囲は、最初の等式のその位置のパターンである。引数が矢印より多いときの診断がここを指す
        let (params, scrutinees): (Vec<PatId>, Vec<ExprId>) = first_params
            .iter()
            .enumerate()
            .map(|(position, pat)| self.hidden_param(&format!("${position}"), pat.range()))
            .unzip();
        let whole = first
            .range()
            .cover(equations[equations.len() - 1].0.range());
        let scrutinee = match scrutinees.as_slice() {
            [] => self.alloc(ExprKind::Literal(Literal::Unit), *first_name),
            [one] => *one,
            _ => self.alloc(ExprKind::Tuple(scrutinees), whole),
        };
        let mut arms = Vec::new();
        for (equation, name_range) in equations {
            let mark = self.scope.len();
            let pats = self.lower_param_group(equation.params(), equation.range());
            let given = pats.len();
            // 引数を束ねるパターンは、ガードと本体より先に番号を得る(docs/spec/modules.mdの「本体の番号」)
            let pat = match pats.as_slice() {
                [] => self.pats.alloc(Pat {
                    kind: PatKind::Unit,
                    range: *name_range,
                }),
                [one] => *one,
                _ => {
                    let range = self.pats[pats[0]]
                        .range
                        .cover(self.pats[pats[pats.len() - 1]].range);
                    self.pats.alloc(Pat {
                        kind: PatKind::Tuple(pats),
                        range,
                    })
                }
            };
            let guard = self.lower_guard(equation);
            let body = self.lower_body(equation, equation.range());
            self.scope.truncate(mark);
            if given != arity {
                self.diagnostics.push(
                    Diagnostic::error(
                        codes::EQUATION_ARITY_MISMATCH,
                        format!("the equations of `{name}` take different numbers of arguments"),
                        Label::new(
                            self.file,
                            *name_range,
                            format!("expected {}", count(arity, "argument")),
                        ),
                    )
                    .with_secondary(Label::new(
                        self.file,
                        *first_name,
                        "the first equation",
                    )),
                );
                continue;
            }
            arms.push(MatchArm { pat, guard, body });
        }
        let root = self.alloc(
            ExprKind::Match {
                scrutinee,
                arms,
                source: MatchSource::Equations,
            },
            whole,
        );
        (params, root)
    }

    /// 等式のガード。引数のパターンの後、本体の前に、等式のスコープで変換する。E0013で読み飛ばした等式は、本体と同じく
    /// 誤りの式にする。ガードの有無を変えると、後の等式の到達性の診断が連鎖するためである。
    fn lower_guard(&mut self, equation: &ast::Equation) -> Option<ExprId> {
        let Some(guard) = equation.guard() else {
            // 切れた等式は、ガードを書こうとしたものとして誤りの跡のガードを置く。ガードのない等式として読むと、
            // 全部を覆って後の等式に届かない警告が連鎖する
            return equation
                .is_cut_short()
                .then(|| self.alloc(ExprKind::Missing, equation.range()));
        };
        let range = guard.range();
        if equation.is_too_deep() {
            return Some(self.alloc(ExprKind::Missing, range));
        }
        Some(self.lower_expr(guard.expr(), range))
    }

    /// E0013 で一部を読み飛ばした等式の本体は、変換せずに誤りの式にする。読み残した形を組み上げると、構文の誤りに
    /// 名前や型の誤りが連鎖するためである (docs/spec/grammar.md)。
    fn lower_body(&mut self, equation: &ast::Equation, range: TextRange) -> ExprId {
        if equation.is_too_deep() {
            return self.alloc(ExprKind::Missing, range);
        }
        self.lower_expr(equation.body(), range)
    }

    /// 引数の並びを1つの組として変換する。組の中で同じ名前を2回束縛したら E1017 にする。
    pub(super) fn lower_param_group(
        &mut self,
        pats: impl IntoIterator<Item = ast::Pat>,
        fallback: TextRange,
    ) -> Vec<PatId> {
        let outer = std::mem::replace(&mut self.group_start, self.scope.len());
        let params = pats
            .into_iter()
            .map(|pat| self.lower_pat_in_group(Some(pat), fallback))
            .collect();
        self.group_start = outer;
        params
    }

    /// 脱糖で作る引数。名前は `$` で始まり、ソースの名前とぶつからない。スコープに積まないので、ソースからは引けない。
    pub(super) fn hidden_param(&mut self, name: &str, range: TextRange) -> (PatId, ExprId) {
        let (pat, local) = self.hidden_bind(name, range);
        (pat, self.local_path(local, range))
    }

    /// 脱糖で作る引数のパターンだけを作る。参照は、本体の中の後順の位置で`local_path`が作る
    /// (docs/spec/modules.mdの「本体の番号」)。
    pub(super) fn hidden_bind(&mut self, name: &str, range: TextRange) -> (PatId, LocalId) {
        let local = self.locals.alloc(Local {
            name: name.to_string(),
            range,
        });
        let pat = self.pats.alloc(Pat {
            kind: PatKind::Bind(local),
            range,
        });
        (pat, local)
    }

    pub(super) fn local_path(&mut self, local: LocalId, range: TextRange) -> ExprId {
        self.alloc(ExprKind::Path(Res::Local(local)), range)
    }

    pub(super) fn lower_expr(&mut self, expr: Option<ast::Expr>, fallback: TextRange) -> ExprId {
        let Some(expr) = expr else {
            return self.alloc(ExprKind::Missing, fallback);
        };
        let range = expr.range();
        match expr {
            ast::Expr::Literal(literal) => {
                // 壊れた値は字句解析が報告済み
                let kind = literal.value().map_or(ExprKind::Missing, |value| {
                    ExprKind::Literal(match value {
                        ast::LiteralValue::Int(n) => Literal::Int(n),
                        ast::LiteralValue::Float(x) => Literal::Float(FloatBits::new(x)),
                        ast::LiteralValue::Byte(b) => Literal::Byte(b),
                        ast::LiteralValue::Char(c) => Literal::Char(c),
                        ast::LiteralValue::String(s) => Literal::String(s),
                    })
                });
                self.alloc(kind, range)
            }
            ast::Expr::StringLit(string) => self.lower_string(&string, range),
            ast::Expr::CommandLit(command) => self.lower_command(&command, range),
            ast::Expr::UnitExpr(_) => self.alloc(ExprKind::Literal(Literal::Unit), range),
            ast::Expr::PathExpr(path) => self.lower_path(&path, range),
            ast::Expr::ParenExpr(paren) => self.lower_expr(paren.expr(), range),
            ast::Expr::AppExpr(app) => {
                let callee = self.lower_expr(app.callee(), range);
                let args = app
                    .args()
                    .map(|arg| {
                        let arg_range = arg.range();
                        self.lower_expr(Some(arg), arg_range)
                    })
                    .collect();
                self.call(callee, args, range)
            }
            ast::Expr::AnnotExpr(annot) => {
                let expr = self.lower_expr(annot.expr(), range);
                let ty = self.lower_type(annot.ty(), range);
                self.alloc(ExprKind::Annot { expr, ty }, range)
            }
            ast::Expr::IfExpr(if_expr) => {
                let condition = self.lower_expr(if_expr.condition(), range);
                let then_branch = self.lower_expr(if_expr.then_branch(), range);
                let else_branch = if_expr
                    .else_branch()
                    .map(|e| self.lower_expr(Some(e), range));
                self.alloc(
                    ExprKind::If {
                        condition,
                        then_branch,
                        else_branch,
                    },
                    range,
                )
            }
            ast::Expr::Block(block) => self.lower_block(&block, range),
            ast::Expr::OpSeq(seq) => self.lower_op_seq(&seq),
            ast::Expr::LambdaExpr(lambda) => {
                let mark = self.scope.len();
                // ラムダの引数の並びは、等式の引数と同じく1つの組である (E1017)
                let params = self.lower_param_group(lambda.params(), TextRange::default());
                let body = self.lower_expr(lambda.body(), range);
                self.scope.truncate(mark);
                self.alloc(ExprKind::Lambda(Closure { params, body }), range)
            }
            ast::Expr::MatchExpr(e) => self.lower_match(&e, range),
            ast::Expr::HandleExpr(e) => self.lower_handle(&e, range),
            ast::Expr::LetExpr(e) => {
                // ブロックの `let` と同じく右辺を先に変換し、束縛は `in` の後の式でだけ見える (docs/spec/expressions.md)
                let mark = self.scope.len();
                let stmt = match e.params() {
                    Some(params) => {
                        let ands = e.and_bindings().collect::<Vec<_>>();
                        self.lower_local_functions((e.pat(), params, e.init()), &ands, range)
                    }
                    None => {
                        let init = self.lower_expr(e.init(), range);
                        let ty = e.ty().map(|ty| self.lower_type(Some(ty), range));
                        let pat = self.lower_pat(e.pat(), range);
                        Stmt::Let { pat, ty, init }
                    }
                };
                let tail = self.lower_expr(e.body(), range);
                self.scope.truncate(mark);
                self.alloc(
                    ExprKind::Block {
                        stmts: vec![stmt],
                        tail: Some(tail),
                        last_start: None,
                    },
                    range,
                )
            }
            ast::Expr::DropExpr(e) => self.lower_drop(&e, range),
            ast::Expr::FieldExpr(field) => self.lower_field_expr(&field, range),
            ast::Expr::ListExpr(list) => {
                let elements = list
                    .elements()
                    .map(|element| {
                        let element_range = element.range();
                        self.lower_expr(Some(element), element_range)
                    })
                    .collect();
                self.alloc(ExprKind::List(elements), range)
            }
            ast::Expr::TupleExpr(tuple) => {
                let elements = tuple
                    .elements()
                    .map(|element| {
                        let element_range = element.range();
                        self.lower_expr(Some(element), element_range)
                    })
                    .collect();
                self.alloc(ExprKind::Tuple(elements), range)
            }
            ast::Expr::OpRef(op_ref) => self.lower_op_ref(&op_ref, range),
            ast::Expr::LeftSection(section) => self.lower_left_section(&section, range),
            ast::Expr::RightSection(section) => self.lower_right_section(&section, range),
            ast::Expr::FieldSection(section) => self.lower_field_section(&section, range),
            ast::Expr::RecordExpr(record) => self.lower_record(&record, range),
            ast::Expr::UpdateExpr(update) => self.lower_update(&update, range),
            ast::Expr::AssignExpr(assign) => self.lower_assign(&assign, range),
            ast::Expr::IndexExpr(index) => {
                let base = match index.base() {
                    Some(ast::Expr::PathExpr(path)) if let Some(var) = self.var_of(&path) => {
                        IndexBase::Var(var)
                    }
                    base => IndexBase::Expr(self.lower_expr(base, range)),
                };
                let index = self.lower_expr(index.index(), range);
                self.alloc(ExprKind::Index { base, index }, range)
            }
        }
    }

    fn lower_path(&mut self, path: &ast::PathExpr, range: TextRange) -> ExprId {
        let name = path_name(path.path());
        let Some(at) = name.at(range) else {
            return self.alloc(ExprKind::Missing, range);
        };
        let kind = if name
            .token()
            .is_some_and(|token| token.kind() == SyntaxKind::UIDENT)
        {
            NameKind::Constructor
        } else {
            NameKind::Value
        };
        self.lower_name(&at, kind, range)
    }

    /// 値の名前を引いた参照。`kind` は見つからないときの診断の言い方である。
    pub(super) fn lower_name(
        &mut self,
        at: &NameUse<'_>,
        kind: NameKind,
        range: TextRange,
    ) -> ExprId {
        let res = match self.scope_lookup(at.name) {
            Some(Binding::Local(local)) => Res::Local(local),
            Some(Binding::Var(var)) => return self.alloc(ExprKind::VarGet(var), range),
            None => match self.items.value(at.name) {
                Resolved::Found(item) => Res::Item(item),
                other => {
                    let k_in_fn_clause = self.in_fn_clause
                        && matches!(at.name, NameRef::Plain("k"))
                        && matches!(other, Resolved::NotFound);
                    let diagnostic = unresolved(&self.items, self.file, kind, at, other);
                    self.diagnostics.extend(diagnostic.map(|diagnostic| {
                        if k_in_fn_clause {
                            diagnostic.with_note(
                                "a `fn` clause has no `k`; write `ctl` to take the continuation",
                            )
                        } else {
                            diagnostic
                        }
                    }));
                    return self.alloc(ExprKind::Missing, range);
                }
            },
        };
        self.alloc(ExprKind::Path(res), range)
    }

    /// 局所の束縛は、修飾しない名前だけが引く (docs/spec/modules.md の「名前の解決」)。
    fn scope_lookup(&self, name: NameRef<'_>) -> Option<Binding> {
        match name {
            NameRef::Plain(text) => self.scope.lookup(text),
            NameRef::Qualified { .. } => None,
        }
    }

    /// 修飾しない名前が `var` の変数を指せば、その変数。
    fn var_of(&self, path: &ast::PathExpr) -> Option<VarId> {
        let PathName::Plain(name) = path_name(path.path()) else {
            return None;
        };
        match self.scope_lookup(NameRef::Plain(name.text()))? {
            Binding::Var(var) => Some(var),
            Binding::Local(_) => None,
        }
    }

    /// `<-` の左辺は `var` の名前か、`var` の名前の添字に限る。それ以外は E1053 にする。左辺は変換しない。左辺の
    /// 名前の誤りを E1053 に重ねないためである (docs/spec/expressions.md の「`var`」)。
    fn lower_assign(&mut self, assign: &ast::AssignExpr, range: TextRange) -> ExprId {
        let target = assign.target();
        let place = match &target {
            Some(ast::Expr::PathExpr(path)) => self.var_of(path).map(|var| (var, None)),
            Some(ast::Expr::IndexExpr(index)) => match index.base() {
                Some(ast::Expr::PathExpr(path)) => {
                    self.var_of(&path).map(|var| (var, Some(index.index())))
                }
                _ => None,
            },
            _ => None,
        };
        match place {
            Some((var, None)) => {
                let value = self.lower_expr(assign.value(), range);
                self.alloc(ExprKind::Assign { var, value }, range)
            }
            Some((var, Some(index))) => {
                let index = self.lower_expr(index, range);
                let value = self.lower_expr(assign.value(), range);
                self.alloc(ExprKind::IndexAssign { var, index, value }, range)
            }
            None => {
                let target_range = target.as_ref().map_or(range, |target| target.range());
                self.diagnostics.push(Diagnostic::error(
                    codes::ASSIGN_TARGET,
                    "only a `var` variable or an index of one can be assigned",
                    Label::new(self.file, target_range, "not a `var` variable"),
                ));
                self.lower_expr(assign.value(), range);
                self.alloc(ExprKind::Missing, range)
            }
        }
    }

    /// `(f a) b`を、引数の揃った1つの呼び出しとして型検査できるように、入れ子の呼び出しを平たくする。頭が
    /// `run_heap`なら、その地点を記録する (docs/spec/types.mdの「`run_heap`の適用」)。
    pub(super) fn call(
        &mut self,
        callee: ExprId,
        mut args: Vec<ExprId>,
        range: TextRange,
    ) -> ExprId {
        if let ExprKind::Path(Res::Item(ValueItem::Function(f))) = self.exprs[callee].kind
            && Some(f) == self.lang.run_heap
            && self.heap_site_set.insert(callee)
        {
            self.heap_sites.push(callee);
        }
        if let ExprKind::Call {
            callee: inner,
            args: inner_args,
        } = &self.exprs[callee].kind
        {
            let inner = *inner;
            let mut all = inner_args.clone();
            all.append(&mut args);
            return self.alloc(
                ExprKind::Call {
                    callee: inner,
                    args: all,
                },
                range,
            );
        }
        self.alloc(ExprKind::Call { callee, args }, range)
    }

    fn lower_block(&mut self, block: &ast::Block, range: TextRange) -> ExprId {
        let all: Vec<ast::Stmt> = block.stmts().collect();
        // 文のないブロックは、構文の誤りの回復 (字下げの足りない行の E0009 や、文のない行の E0011) でだけ作られる。
        // `Unit` の値と読むと、型の誤りが構文の誤りに連鎖する
        if all.is_empty() {
            return self.alloc(ExprKind::Missing, range);
        }
        self.lower_stmts(&all, range)
    }

    /// 文の並びをブロックにする。`use` の文に出会ったら、残りの文を包んだラムダを最後の引数に足した呼び出しを、この
    /// ブロックの値にする (docs/spec/expressions.md の「`use`」)。
    fn lower_stmts(&mut self, all: &[ast::Stmt], range: TextRange) -> ExprId {
        let mark = self.scope.len();
        let mut end = all.len();
        let mut stmts = Vec::new();
        let mut tail = None;
        for (index, stmt) in all.iter().enumerate() {
            let stmt_range = stmt.range();
            match stmt {
                ast::Stmt::ExprStmt(stmt) => {
                    let expr = self.lower_expr(stmt.expr(), stmt_range);
                    if index + 1 == all.len() {
                        tail = Some(expr);
                    } else {
                        stmts.push(Stmt::Expr(expr));
                    }
                }
                ast::Stmt::LetStmt(stmt) => {
                    if let Some(params) = stmt.params() {
                        let ands = stmt.and_bindings().collect::<Vec<_>>();
                        let functions = self.lower_local_functions(
                            (stmt.pat(), params, stmt.body()),
                            &ands,
                            stmt_range,
                        );
                        stmts.push(functions);
                        continue;
                    }
                    // 右辺を先に変換する。`let x = x + 1` の右辺の `x` は外側の `x` を指すため
                    let init = self.lower_expr(stmt.body(), stmt_range);
                    let ty = stmt.ty().map(|ty| self.lower_type(Some(ty), stmt_range));
                    let pat = self.lower_pat(stmt.pat(), stmt_range);
                    stmts.push(Stmt::Let { pat, ty, init });
                }
                ast::Stmt::VarStmt(stmt) => match stmt.name() {
                    Some(name) => {
                        tail = Some(self.lower_var(stmt, &name, &all[index + 1..], range));
                        end = index + 1;
                        break;
                    }
                    // 名前のない `var` はパーサが報告済み。残りの文は変数のない文として続ける
                    None => {
                        self.lower_expr(stmt.init(), stmt_range);
                        let expr = self.alloc(ExprKind::Missing, stmt_range);
                        if index + 1 == all.len() {
                            tail = Some(expr);
                        } else {
                            stmts.push(Stmt::Expr(expr));
                        }
                    }
                },
                ast::Stmt::UseStmt(stmt) => {
                    tail = Some(self.lower_use(stmt, &all[index + 1..], range));
                    end = index + 1;
                    break;
                }
            }
        }
        self.scope.truncate(mark);
        let last_start = all[..end].last().map(|stmt| stmt.range().start());
        self.alloc(
            ExprKind::Block {
                stmts,
                tail,
                last_start,
            },
            range,
        )
    }

    /// `var x = e`を同じブロックの残りの文と最後の式を本体に持つ`Var`のノードにする。`use`と同じく残りを入れ子の
    /// ブロックにする。変数の範囲がその文より後ろのすべてだからである (docs/spec/expressions.mdの「`var`」)。
    fn lower_var(
        &mut self,
        stmt: &ast::VarStmt,
        name: &ast::Name,
        rest: &[ast::Stmt],
        block_range: TextRange,
    ) -> ExprId {
        let stmt_range = stmt.range();
        // 初期値より先に置く。地点の番号を `var` を書いた順にするためである
        let ordinal = u32::try_from(self.vars.len()).expect("fewer than 2^32 vars");
        let base = u32::from(self.first_var_effect.local.into_raw());
        let effect = ItemId::new(
            self.first_var_effect.module,
            Idx::from_raw(RawIdx::from_u32(base + ordinal)),
        );
        let name = name.token().text().to_string();
        let var = self.vars.alloc(Var {
            name: name.clone(),
            ty: None,
            effect,
            range: stmt_range,
        });
        // 右辺の `x` は外側の `x` を指す (`let` と同じ)
        let init = self.lower_expr(stmt.init(), stmt_range);
        self.vars[var].ty = stmt.ty().map(|ty| self.lower_type(Some(ty), stmt_range));
        let mark = self.scope.len();
        self.scope.push(name, Binding::Var(var));
        let wrapped = TextRange::new(stmt_range.start(), block_range.end());
        let body = match rest.first() {
            Some(first) => self.lower_stmts(
                rest,
                TextRange::new(first.range().start(), block_range.end()),
            ),
            None => self.alloc(
                ExprKind::Block {
                    stmts: Vec::new(),
                    tail: None,
                    last_start: None,
                },
                TextRange::empty(stmt_range.end()),
            ),
        };
        self.scope.truncate(mark);
        let last = match &self.exprs[body].kind {
            ExprKind::Block { tail, .. } => tail.map(|tail| match self.exprs[tail].kind {
                ExprKind::Var { last, .. } => last,
                _ => Some(tail),
            }),
            _ => unreachable!("the rest of a block lowers to a block"),
        }
        .flatten();
        self.alloc(
            ExprKind::Var {
                var,
                init,
                body,
                last,
            },
            wrapped,
        )
    }

    /// 関数の形の `let f p1 … pn = e` と、続く `and` の定義を、名前を束縛する文とラムダにする。名前を先にすべて束縛する
    /// ので本体の `f` は自分を、`and` の組の別の名前も指し、引数は名前を隠せる。引数の有効範囲は本体で閉じ、名前は
    /// 呼び出し側のスコープに残る。`and` のない `let` の名前は、その後の文からだけ見える
    /// (docs/spec/expressions.md の「ローカル関数」)。
    fn lower_local_functions(
        &mut self,
        first: (Option<ast::Pat>, ast::ParamList, Option<ast::Expr>),
        ands: &[ast::AndBinding],
        range: TextRange,
    ) -> Stmt {
        let mut definitions = vec![(first.0, Some(first.1), first.2)];
        definitions.extend(ands.iter().map(|and| (and.pat(), and.params(), and.body())));
        let group_start = self.scope.len();
        let outer = std::mem::replace(&mut self.group_start, group_start);
        let pats: Vec<PatId> = definitions
            .iter()
            .map(|(name, _, _)| {
                let before = self.scope.len();
                let pat = self.lower_pat_in_group(name.clone(), range);
                // 組の中の2つ目以降の同名は E1017 にして束縛せず、参照は最初の定義を指す
                if let PatKind::Bind(local) = self.pats[pat].kind
                    && self
                        .scope
                        .first_since(group_start, &self.locals[local].name)
                        .is_some_and(|first| first < before)
                {
                    self.scope.truncate(before);
                }
                pat
            })
            .collect();
        self.group_start = outer;
        let mut functions = Vec::new();
        for (pat, (_, params, body)) in pats.into_iter().zip(definitions) {
            let mark = self.scope.len();
            let params = self.lower_param_group(params.iter().flat_map(|p| p.pats()), range);
            let body = self.lower_expr(body, range);
            self.scope.truncate(mark);
            let lambda = self.alloc(ExprKind::Lambda(Closure { params, body }), range);
            if let PatKind::Bind(local) = self.pats[pat].kind {
                self.local_functions.insert(local, lambda);
                self.defining.insert(lambda, local);
            }
            functions.push(LocalFunction { pat, lambda });
        }
        let members = functions
            .iter()
            .filter_map(|function| match self.pats[function.pat].kind {
                PatKind::Bind(local) => Some(local),
                _ => None,
            })
            .collect::<Vec<_>>();
        if !members.is_empty() {
            self.groups.push(members);
        }
        Stmt::Functions(functions)
    }

    /// `use f a b` を `f a b (fn () -> 残り)` に、`use p <- f a b` を `f a b (fn p -> 残り)` にする。ラムダと残りの
    /// ブロックの範囲は、`use` の文の始まりからブロックの終わりまでである。
    fn lower_use(
        &mut self,
        stmt: &ast::UseStmt,
        rest: &[ast::Stmt],
        block_range: TextRange,
    ) -> ExprId {
        let stmt_range = stmt.range();
        let callee = self.lower_expr(stmt.expr(), stmt_range);
        if rest.is_empty() {
            self.diagnostics.push(
                Diagnostic::error(
                    codes::USE_AT_END_OF_BLOCK,
                    "a `use` must be followed by the rest of its block",
                    Label::new(self.file, stmt_range, "nothing follows this `use`"),
                )
                .with_help(
                    "write the code that the `use` wraps after it, or call the function directly",
                ),
            );
            // 包む残りがないので、最後の引数を Missing にして型の誤りを連鎖させない
            let missing = self.alloc(ExprKind::Missing, stmt_range);
            return self.call(callee, vec![missing], stmt_range);
        }
        let wrapped = TextRange::new(stmt_range.start(), block_range.end());
        let mark = self.scope.len();
        let param = match stmt.pat() {
            Some(pat) => self.lower_pat(Some(pat), stmt_range),
            None => self.pats.alloc(Pat {
                kind: PatKind::Unit,
                range: stmt_range,
            }),
        };
        let body = self.lower_stmts(rest, wrapped);
        self.scope.truncate(mark);
        let lambda = self.alloc(
            ExprKind::Lambda(Closure {
                params: vec![param],
                body,
            }),
            wrapped,
        );
        self.use_lambdas.insert(lambda);
        self.call(callee, vec![lambda], wrapped)
    }

    fn lower_match(&mut self, expr: &ast::MatchExpr, range: TextRange) -> ExprId {
        let scrutinee = self.lower_expr(expr.scrutinee(), range);
        let arms = expr
            .arms()
            .map(|arm| {
                let arm_range = arm.range();
                let mark = self.scope.len();
                let pat = self.lower_pat(arm.pat(), arm_range);
                let guard = match arm.guard() {
                    Some(guard) => {
                        let range = guard.range();
                        Some(self.lower_expr(guard.expr(), range))
                    }
                    // `->`を読む前に切れた腕は、ガードを書こうとしたものとして誤りの跡のガードを置く
                    None if arm.is_cut_short() => Some(self.alloc(ExprKind::Missing, arm_range)),
                    None => None,
                };
                let body = self.lower_expr(arm.body(), arm_range);
                self.scope.truncate(mark);
                MatchArm { pat, guard, body }
            })
            .collect();
        self.alloc(
            ExprKind::Match {
                scrutinee,
                arms,
                source: MatchSource::Expr,
            },
            range,
        )
    }

    /// 1つのパターンを1つの組として変換する。
    pub(super) fn lower_pat(&mut self, pat: Option<ast::Pat>, fallback: TextRange) -> PatId {
        let outer = std::mem::replace(&mut self.group_start, self.scope.len());
        let id = self.lower_pat_in_group(pat, fallback);
        self.group_start = outer;
        id
    }

    pub(super) fn lower_pat_in_group(
        &mut self,
        pat: Option<ast::Pat>,
        fallback: TextRange,
    ) -> PatId {
        let Some(pat) = pat else {
            return self.pats.alloc(Pat {
                kind: PatKind::Missing,
                range: fallback,
            });
        };
        let range = pat.range();
        let kind = match pat {
            ast::Pat::BindPat(bind) => match bind.name().map(|name| name.token()) {
                Some(name) => self.bind(name.text().to_string(), range),
                None => PatKind::Missing,
            },
            ast::Pat::WildcardPat(_) => PatKind::Wildcard,
            ast::Pat::UnitPat(_) => PatKind::Unit,
            ast::Pat::ParenPat(paren) => return self.lower_pat_in_group(paren.pat(), range),
            ast::Pat::ConPat(con) => {
                let args = con
                    .args()
                    .map(|arg| {
                        let arg_range = arg.range();
                        self.lower_pat_in_group(Some(arg), arg_range)
                    })
                    .collect();
                let path = con.path();
                let name_range = path.as_ref().map_or(range, |path| path.range());
                match path_name(path).at(name_range) {
                    Some(at) => self.constructor_pat(&at, args, range),
                    None => PatKind::Missing,
                }
            }
            ast::Pat::InfixConPat(infix) => return self.lower_infix_pat(infix, range),
            ast::Pat::LiteralPat(literal) => match literal.value() {
                Some(ast::LiteralValue::Int(n)) => PatKind::Literal(Literal::Int(n)),
                Some(ast::LiteralValue::Float(_)) => self.float_pattern(range),
                Some(ast::LiteralValue::Byte(_)) if literal.is_negative() => {
                    self.negative_byte_literal(range);
                    PatKind::Missing
                }
                Some(ast::LiteralValue::Byte(b)) => PatKind::Literal(Literal::Byte(b)),
                Some(ast::LiteralValue::Char(c)) => PatKind::Literal(Literal::Char(c)),
                Some(ast::LiteralValue::String(s)) => PatKind::Literal(Literal::String(s)),
                // 範囲外の整数、壊れた文字と文字列は、字句解析が報告済み
                None => PatKind::Missing,
            },
            ast::Pat::ListPat(list) => return self.lower_list_pat(list, range),
            // 要素は外側のパターンと同じ組で変換する。`(x, x)` も1つのパターンの中の重複である (E1017)
            ast::Pat::TuplePat(tuple) => {
                let elements = tuple
                    .elements()
                    .map(|element| {
                        let element_range = element.range();
                        self.lower_pat_in_group(Some(element), element_range)
                    })
                    .collect();
                PatKind::Tuple(elements)
            }
            ast::Pat::AnnotPat(annot) => {
                // 型を先に変換する。ラムダの引数で使っていた順で、局所変数の番号を変えないため
                let ty = self.lower_type(annot.ty(), range);
                let pat = self.lower_pat_in_group(annot.pat(), range);
                PatKind::Annot { pat, ty }
            }
            ast::Pat::RecordPat(record) => return self.lower_record_pat(&record, range),
            ast::Pat::OrPat(or) => self.lower_or_pat(&or, range),
            // 名前は中のパターンの後に結ぶ。`Body::pat_bindings`の順と局所変数の番号をそろえるためである。名前の
            // 欠けた形はparserが報告済みなので、中のパターンとして読む
            ast::Pat::AsPat(named) => {
                let pat = self.lower_pat_in_group(named.pat(), range);
                let Some(name) = named.name().map(|name| name.token()) else {
                    return pat;
                };
                let PatKind::Bind(local) = self.bind(name.text().to_string(), name.text_range())
                else {
                    unreachable!("binding a name gives a variable pattern");
                };
                PatKind::As { pat, local }
            }
        };
        self.pats.alloc(Pat { kind, range })
    }

    /// 変数を今の組に束縛する。組の中で同じ名前を2回束縛したらE1017にする。orパターンの2つ目以降の選択肢では、
    /// 前の選択肢が結んだ名前に同じ局所変数を使う。
    pub(super) fn bind(&mut self, name: String, range: TextRange) -> PatKind {
        if let Some(local) = self.bind_shared(&name, range) {
            return PatKind::Bind(local);
        }
        // 組の中で積むのはパターンの変数だけなので、`var` は見つからない
        if let Some(Binding::Local(first)) = self
            .scope
            .first_since(self.group_start, &name)
            .map(|position| self.scope.binding(position))
        {
            let first = self.locals[first].range;
            self.duplicate_binding(&name, first, range);
        }
        PatKind::Bind(self.fresh_local(name, range))
    }

    fn fresh_local(&mut self, name: String, range: TextRange) -> LocalId {
        let local = self.locals.alloc(Local {
            name: name.clone(),
            range,
        });
        self.scope.push(name.clone(), Binding::Local(local));
        if let Some(frame) = self.or_frames.last_mut() {
            frame.bound.push((name, local, range));
        }
        local
    }

    /// orパターンの2つ目以降の選択肢の中なら、前の選択肢が結んだ同じ名前の局所変数を返す。この選択肢の中で2回目の
    /// 名前はE1017にし、前の選択肢にない名前と同じく新しい局所変数にする。選択肢の中は、いちばん内側の2つ目
    /// 以降の選択肢から下を見る。その外の名前は、最初の選択肢が結んで組のスコープに積んである。
    fn bind_shared(&mut self, name: &str, range: TextRange) -> Option<LocalId> {
        let depth = self
            .or_frames
            .iter()
            .rposition(|frame| frame.shared.is_some())?;
        let again = self.or_frames[depth..]
            .iter()
            .flat_map(|frame| &frame.bound)
            .find(|(bound, _, _)| bound == name)
            .map(|&(_, _, first)| first);
        if let Some(first) = again {
            self.duplicate_binding(name, first, range);
            return Some(self.fresh_local(name.to_string(), range));
        }
        let local = self.or_frames[..=depth]
            .iter()
            .rev()
            .filter_map(|frame| frame.shared.as_ref())
            .flatten()
            .find(|(bound, _, _)| bound == name)
            .map(|&(_, local, _)| local)?;
        let frame = self.or_frames.last_mut().expect("inside an alternative");
        frame.bound.push((name.to_string(), local, range));
        Some(local)
    }

    /// orパターン。選択肢を左から下ろし、最初の選択肢が結んだ名前を後の選択肢と共有する。前の選択肢にない名前は、
    /// 回復のために新しい局所変数にして、後の選択肢と共有する。最後に、2つ目以降の選択肢をそれぞれ最初の選択肢とだけ
    /// 比べ、結ぶ名前が違う選択肢ごとに1つのE1062にする。1つの誤りを1つの診断にするためである。欠けた選択肢は
    /// parserが報告済みなので、`Missing`の選択肢として置く。どれかの選択肢が`Missing`を含めば、比べない
    /// (docs/spec/expressions.mdの「orパターンと`as`パターン」)。
    fn lower_or_pat(&mut self, or: &ast::OrPat, range: TextRange) -> PatKind {
        let mut table: Vec<(String, LocalId, TextRange)> = Vec::new();
        let mut alternatives = Vec::new();
        // 選択肢ごとの、結んだ名前
        let mut names: Vec<Vec<String>> = Vec::new();
        for (index, alternative) in or.alternatives().enumerate() {
            let shared = (index > 0).then(|| std::mem::take(&mut table));
            self.or_frames.push(OrFrame {
                shared,
                bound: Vec::new(),
            });
            let alternative_range = alternative.range();
            alternatives.push(self.lower_pat_in_group(Some(alternative), alternative_range));
            let frame = self.or_frames.pop().expect("pushed above");
            table = frame.shared.unwrap_or_default();
            let mut bound = Vec::new();
            for (name, local, at) in frame.bound {
                if !table.iter().any(|(known, _, _)| *known == name) {
                    table.push((name.clone(), local, at));
                }
                bound.push(name);
            }
            names.push(bound);
        }
        if !or.is_complete() {
            alternatives.push(self.pats.alloc(Pat {
                kind: PatKind::Missing,
                range: TextRange::empty(range.end()),
            }));
        }
        // 誤りの跡のある選択肢では結ぶ名前が分からず、比べると先の誤りから続く診断になる
        if !alternatives.iter().any(|&pat| self.contains_missing(pat)) {
            let first = &names[0];
            for (&pat, bound) in alternatives.iter().zip(&names).skip(1) {
                let missing: Vec<&str> = first
                    .iter()
                    .map(String::as_str)
                    .filter(|name| !bound.iter().any(|bound| bound == name))
                    .collect();
                let extra: Vec<String> = bound
                    .iter()
                    .filter(|name| !first.contains(name))
                    .cloned()
                    .collect();
                if missing.is_empty() && extra.is_empty() {
                    continue;
                }
                let whole = match &self.pats[pat].kind {
                    PatKind::As { local, .. } if missing.is_empty() => {
                        Some(self.locals[*local].name.clone())
                    }
                    _ => None,
                }
                .filter(|whole| extra.as_slice() == std::slice::from_ref(whole));
                self.or_pattern_bindings(self.pats[pat].range, &missing, &extra, whole);
            }
        }
        // 外のorパターンの選択肢から見ると、このorパターンが結ぶ名前は最初の選択肢の名前である。後の選択肢が回復の
        // ために作った名前を渡すと、外の比べ方が同じ誤りをもう一度報告する
        if let Some(frame) = self.or_frames.last_mut() {
            frame.bound.extend(
                table
                    .into_iter()
                    .filter(|(name, _, _)| names[0].contains(name)),
            );
        }
        PatKind::Or(alternatives)
    }

    fn contains_missing(&self, pat: PatId) -> bool {
        match &self.pats[pat].kind {
            PatKind::Missing => true,
            PatKind::Bind(_) | PatKind::Wildcard | PatKind::Unit | PatKind::Literal(_) => false,
            PatKind::Annot { pat, .. } | PatKind::As { pat, .. } => self.contains_missing(*pat),
            PatKind::Con { args, .. } | PatKind::Tuple(args) | PatKind::Or(args) => {
                args.iter().any(|&arg| self.contains_missing(arg))
            }
        }
    }

    fn or_pattern_bindings(
        &mut self,
        range: TextRange,
        missing: &[&str],
        extra: &[String],
        whole: Option<String>,
    ) {
        let quoted = |names: &mut dyn Iterator<Item = &str>| {
            names
                .map(|name| format!("`{name}`"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut parts = Vec::new();
        if !missing.is_empty() {
            parts.push(format!(
                "does not bind {}",
                quoted(&mut missing.iter().copied())
            ));
        }
        if !extra.is_empty() {
            parts.push(format!(
                "binds {}, which the first alternative does not",
                quoted(&mut extra.iter().map(String::as_str))
            ));
        }
        let mut diagnostic = Diagnostic::error(
            codes::OR_PATTERN_BINDINGS,
            "every alternative of an or-pattern must bind the same names",
            Label::new(
                self.file,
                range,
                format!("this alternative {}", parts.join(" and ")),
            ),
        );
        if let Some(whole) = whole {
            diagnostic = diagnostic.with_help(format!(
                "to name the whole pattern, write `(… | …) as {whole}`"
            ));
        }
        self.diagnostics.push(diagnostic);
    }

    /// `[p1, …, pn]` を `p1 :: (… (pn :: Nil))` に組む。コンストラクタは名前を引かずに Prelude のものを指す
    /// (docs/spec/expressions.md の「リスト」)。要素は外側のパターンと同じ組で、左から
    /// 変換する。E1017 の組と局所変数の番号を、ソースの順にそろえるためである。組んだ木の範囲は
    /// docs/implementation/architecture.md のパターンのリストの範囲の項が定める。
    fn lower_list_pat(&mut self, list: ast::ListPat, range: TextRange) -> PatId {
        let elements: Vec<PatId> = list
            .elements()
            .map(|element| {
                let element_range = element.range();
                self.lower_pat_in_group(Some(element), element_range)
            })
            .collect();
        let lang = self.lang;
        // 閉じていない `[` の最後の文字は `]` と限らず、複数バイトのこともある。`]` の字句の範囲を使う
        let close = list
            .r_brack()
            .map_or(TextRange::empty(range.end()), |token| token.text_range());
        let nil_range = if elements.is_empty() { range } else { close };
        let mut tail = self.pats.alloc(Pat {
            kind: PatKind::Con {
                ctor: lang.nil,
                args: Vec::new(),
            },
            range: nil_range,
        });
        for (k, &head) in elements.iter().enumerate().rev() {
            let start = if k == 0 {
                range.start()
            } else {
                self.pats[head].range.start()
            };
            tail = self.pats.alloc(Pat {
                kind: PatKind::Con {
                    ctor: lang.cons,
                    args: vec![head, tail],
                },
                range: TextRange::new(start, range.end()),
            });
        }
        tail
    }

    /// パーサは中置のコンストラクタのパターンを右に入れ子の木で作る (docs/spec/grammar.md の `pat`)。式の演算子の列と
    /// 同じ fixity で組むため、木を被演算子と演算子の列に平らにしてから組み直す。fixity の宣言がない演算子は
    /// `infixl 9` なので (docs/spec/declarations.md)、`a :+ b :+ c` は式と同じく `(a :+ b) :+ c` になる。
    fn lower_infix_pat(&mut self, infix: ast::InfixConPat, range: TextRange) -> PatId {
        let mut operands = Vec::new();
        let mut operators = Vec::new();
        let mut current = infix;
        loop {
            operands.push(current.lhs());
            operators.push(
                current
                    .operator()
                    .expect("the parser makes an infix constructor pattern at its operator"),
            );
            match current.rhs() {
                // 括弧で囲んだ右辺は `ParenPat` なので、平らにせずに1つの被演算子のまま残る
                Some(ast::Pat::InfixConPat(next)) => current = next,
                rhs => {
                    operands.push(rhs);
                    break;
                }
            }
        }
        // fixity は値として引く。`:` で始まる演算子はコンストラクタにしかならないので、式と同じ fixity になる。
        // コンストラクタは `constructor_pat` が引き直す
        let mut fixities = Vec::new();
        let mut undecided = false;
        for operator in &operators {
            let resolved = self.items.value(NameRef::Plain(operator.text()));
            match self.items.fixity_of(&resolved) {
                Some(fixity) => fixities.push(fixity),
                None => {
                    self.report_undecided(operator.text(), operator.text_range(), &resolved);
                    undecided = true;
                }
            }
        }
        if undecided {
            // 組まないパターンでも、変数は束縛して枝の本体の名前の誤りを連鎖させない
            for pat in operands {
                self.lower_pat_in_group(pat, range);
            }
            return self.pats.alloc(Pat {
                kind: PatKind::Missing,
                range,
            });
        }
        let mut position = 0;
        let tree = self.climb_pat(&operators, &fixities, &mut position, 0, None);
        self.lower_pat_tree(&tree, &operands, &operators, range)
    }

    /// 式の`climb`と同じ優先順位の上昇法で、被演算子の位置の木を組む。`fixities`は`operators`と添字が揃っている。
    /// ユーザーは`:`で始まる演算子にfixityを宣言できるので、同じ優先順位で結合の向きが違う並びも起きる。その場合は式と
    /// 同じくE1006を報告し、パターンを`Missing`にする。`previous`は直前に組んだ演算子、または囲む演算子の添字である。
    fn climb_pat(
        &mut self,
        operators: &[SyntaxToken],
        fixities: &[Fixity],
        position: &mut usize,
        min_precedence: u8,
        mut previous: Option<usize>,
    ) -> PatTree {
        let mut lhs = PatTree::Operand(*position);
        while let Some(operator) = operators.get(*position) {
            let fixity = fixities[*position];
            if fixity.precedence < min_precedence {
                break;
            }
            let at = *position;
            *position += 1;
            let rhs = self.climb_pat(operators, fixities, position, fixity.right_min(), Some(at));
            let conflict = match previous {
                Some(before) if fixities[before].conflicts_with(fixity) => {
                    self.diagnostics.push(non_associative(
                        self.file,
                        operators[before].text(),
                        operator.text(),
                        operator.text_range(),
                    ));
                    true
                }
                _ => false,
            };
            lhs = PatTree::Con {
                at,
                conflict,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
            previous = Some(at);
        }
        lhs
    }

    /// 組んだ木を後順に下ろす。被演算子は左から順に下ろすので、変数もソースの順に束縛する(E1017の組と
    /// docs/spec/modules.mdの「本体の番号」)。
    fn lower_pat_tree(
        &mut self,
        tree: &PatTree,
        operands: &[Option<ast::Pat>],
        operators: &[SyntaxToken],
        range: TextRange,
    ) -> PatId {
        let (at, conflict, lhs, rhs) = match tree {
            PatTree::Operand(at) => {
                // 欠けた右の被演算子は演算子の直後に置く。全体の範囲を付けると、左の被演算子より前に並ぶ
                let fallback = at.checked_sub(1).map_or(range, |before| {
                    TextRange::empty(operators[before].text_range().end())
                });
                return self.lower_pat_in_group(operands[*at].clone(), fallback);
            }
            PatTree::Con {
                at,
                conflict,
                lhs,
                rhs,
            } => (*at, *conflict, lhs, rhs),
        };
        let lhs = self.lower_pat_tree(lhs, operands, operators, range);
        let rhs = self.lower_pat_tree(rhs, operands, operators, range);
        let whole = self.pats[lhs].range.cover(self.pats[rhs].range);
        let operator = &operators[at];
        let kind = if conflict {
            PatKind::Missing
        } else {
            self.constructor_pat(
                &NameUse::plain(operator.text(), operator.text_range()),
                vec![lhs, rhs],
                whole,
            )
        };
        self.pats.alloc(Pat { kind, range: whole })
    }

    /// 引数のパターンは呼び出し側が先に変換する。コンストラクタが決まらなくても引数の変数を束縛し、枝の本体で名前の
    /// 誤りを連鎖させないため。
    fn constructor_pat(&mut self, at: &NameUse<'_>, args: Vec<PatId>, range: TextRange) -> PatKind {
        let ctor = match self.items.constructor(at.name) {
            Resolved::Found(ctor) => ctor,
            other => {
                self.diagnostics.extend(unresolved(
                    &self.items,
                    self.file,
                    NameKind::Constructor,
                    at,
                    other,
                ));
                return PatKind::Missing;
            }
        };
        let expected = self.constructor(ctor).fields.len();
        if args.len() != expected {
            let given = format!("{} {} given", args.len(), was(args.len()));
            self.diagnostics.push(Diagnostic::error(
                codes::CONSTRUCTOR_ARITY,
                format!(
                    "`{}` takes {}, but {given}",
                    at.written(),
                    count(expected, "argument")
                ),
                Label::new(
                    self.file,
                    range,
                    format!("expected {}", count(expected, "argument")),
                ),
            ));
            return PatKind::Missing;
        }
        PatKind::Con { ctor, args }
    }

    fn duplicate_binding(&mut self, name: &str, first: TextRange, again: TextRange) {
        self.diagnostics.push(
            Diagnostic::error(
                codes::DUPLICATE_BINDING,
                format!("`{name}` is bound more than once"),
                Label::new(self.file, again, "bound again here"),
            )
            .with_secondary(Label::new(self.file, first, "first bound here")),
        );
    }

    fn lower_type(&mut self, ty: Option<ast::Type>, fallback: TextRange) -> TypeRefId {
        TypeLowering {
            file: self.file,
            types: &mut self.types,
            generics: &mut *self.generics,
            items: self.items,
            vars: Vars::Signature,
            public_item: None,
            c_widths: None,
            diagnostics: &mut *self.diagnostics,
        }
        .lower(ty, fallback)
    }

    fn lower_string(&mut self, string: &ast::StringLit, range: TextRange) -> ExprId {
        // 閉じていない文字列、不正なエスケープ、E0014 は字句解析が報告済み。誤りのある文字列の中の誤りを重ねて
        // 報告しないよう、穴も lower しない (docs/implementation/architecture.md の「`eml_hir` の内部」)
        let Some(parts) = string.parts() else {
            return self.alloc(ExprKind::Missing, range);
        };
        let mut holes = string.holes();
        let pieces = parts
            .into_iter()
            .map(|part| match part {
                ast::StringPart::Text(text) => Piece::Text(text),
                ast::StringPart::Hole(expr) => {
                    let hole = holes.next().expect("every hole part has an interp");
                    Piece::Hole(expr, hole.range())
                }
            })
            .collect();
        self.lower_pieces(pieces, range, Self::display_hole)
    }

    /// 文字列の穴。名前を引かずに Prelude の `display` を指す。ユーザーの `display` で補間の意味を変えないため
    fn display_hole(&mut self, expr: Option<ast::Expr>, hole_range: TextRange) -> ExprId {
        let callee = self.alloc(
            ExprKind::Path(Res::Item(ValueItem::Method(self.lang.display))),
            hole_range,
        );
        let arg = self.lower_expr(expr, hole_range);
        self.alloc(
            ExprKind::Call {
                callee,
                args: vec![arg],
            },
            hole_range,
        )
    }

    /// 本文と穴の並びを、穴がなければ文字列のリテラルに、あれば補間にする。穴の包み方は `wrap` が決める。
    fn lower_pieces(
        &mut self,
        pieces: Vec<Piece>,
        range: TextRange,
        wrap: fn(&mut Self, Option<ast::Expr>, TextRange) -> ExprId,
    ) -> ExprId {
        if !pieces.iter().any(|piece| matches!(piece, Piece::Hole(..))) {
            let text = pieces
                .into_iter()
                .filter_map(|piece| match piece {
                    Piece::Text(text) => Some(text),
                    Piece::Hole(..) => None,
                })
                .collect();
            return self.alloc(ExprKind::Literal(Literal::String(text)), range);
        }
        let mut segments = Vec::new();
        for piece in pieces {
            segments.push(match piece {
                Piece::Text(text) => Segment::Text(text),
                Piece::Hole(expr, hole_range) => Segment::Hole(wrap(self, expr, hole_range)),
            });
        }
        self.alloc(ExprKind::Interpolation(segments), range)
    }

    /// コマンドリテラルを、Prelude の `cmd_new` に引数のリストを渡す呼び出しにする
    /// (docs/spec/expressions.md の「コマンドリテラル」)。
    fn lower_command(&mut self, command: &ast::CommandLit, range: TextRange) -> ExprId {
        // `words` が `None` なら lexer が報告済み。文字列と同じく、穴も lower しない
        let Some(words) = command.words() else {
            return self.alloc(ExprKind::Missing, range);
        };
        // E1055 と E1056 のリテラルは、穴の中の誤りを重ねて報告しないよう、穴も lower しない
        if !self.check_command(&words, range) {
            return self.alloc(ExprKind::Missing, range);
        }
        // 呼び出しの頭は引数より先に作る(docs/spec/modules.mdの「本体の番号」)
        let new = self.alloc(
            ExprKind::Path(Res::Item(ValueItem::Function(self.lang.cmd_new))),
            range,
        );
        let mut words = words.into_iter();
        let program = words.next().expect("checked to have a program");
        let program = self.lower_command_word(program);
        let cmd_args = self.alloc(
            ExprKind::Path(Res::Item(ValueItem::Function(self.lang.cmd_args))),
            range,
        );
        // 語を1つずつ`::`の呼び出しにすると、HIRの深さが語の数だけ伸びる。続く語は1つのリストにまとめる
        let mut lists = Vec::new();
        let mut run = Vec::new();
        let mut run_range: Option<TextRange> = None;
        for word in words {
            match spread_hole(&word) {
                Some(hole) => {
                    if let Some(run_range) = run_range.take() {
                        let elements = std::mem::take(&mut run);
                        lists.push(self.alloc(ExprKind::List(elements), run_range));
                    }
                    let spread = self.lower_expr(hole.expr(), hole.range());
                    self.command_spreads.insert(spread, hole.range());
                    lists.push(spread);
                }
                None => {
                    run_range = Some(run_range.map_or(word.range, |range| range.cover(word.range)));
                    run.push(self.lower_command_word(word));
                }
            }
        }
        if let Some(run_range) = run_range {
            lists.push(self.alloc(ExprKind::List(run), run_range));
        }
        let lists = self.alloc(ExprKind::List(lists), range);
        let args = self.alloc(
            ExprKind::Call {
                callee: cmd_args,
                args: vec![lists],
            },
            range,
        );
        self.alloc(
            ExprKind::Call {
                callee: new,
                args: vec![program, args],
            },
            range,
        )
    }

    /// spread の穴の位置 (E1055) と、プログラムがあること (E1056) を確かめる。誤りがなければ真を返す
    /// (docs/spec/expressions.md の「コマンドリテラル」)。
    fn check_command(&mut self, words: &[ast::CommandWord], range: TextRange) -> bool {
        if words.is_empty() {
            self.diagnostics.push(Diagnostic::error(
                codes::COMMAND_WITHOUT_PROGRAM,
                "a command literal needs a program",
                Label::new(self.file, range, "no program to run"),
            ));
            return false;
        }
        let mut ok = true;
        for (index, word) in words.iter().enumerate() {
            let label = if index == 0 {
                "the first word is the program"
            } else if spread_hole(word).is_some() {
                continue;
            } else if word.quoted && word.parts.len() == 1 {
                // 穴1つだけの引数が spread にならない理由は引用だけなので、ラベルでそれを伝える
                "a quoted hole is not spread"
            } else {
                "not a whole argument on its own"
            };
            for part in &word.parts {
                if let ast::CommandPart::Hole(hole) = part
                    && hole.spread()
                {
                    self.diagnostics.push(Diagnostic::error(
                        codes::SPREAD_NOT_AN_ARGUMENT,
                        "a `\\{..}` hole must be a whole argument after the program",
                        Label::new(self.file, hole.range(), label),
                    ));
                    ok = false;
                }
            }
        }
        ok
    }

    /// コマンドリテラルの1つの引数。文字列と同じ形にし、各穴を `String` の型の明示で包む。
    fn lower_command_word(&mut self, word: ast::CommandWord) -> ExprId {
        let pieces = word
            .parts
            .into_iter()
            .map(|part| match part {
                ast::CommandPart::Text(text) => Piece::Text(text),
                ast::CommandPart::Hole(hole) => Piece::Hole(hole.expr(), hole.range()),
            })
            .collect();
        self.lower_pieces(pieces, word.range, Self::string_hole)
    }

    /// コマンドリテラルの穴。`display` を呼ばず、`String` だけを受ける (docs/spec/expressions.md の「コマンドリテラル」)。
    fn string_hole(&mut self, expr: Option<ast::Expr>, hole_range: TextRange) -> ExprId {
        let expr = self.lower_expr(expr, hole_range);
        let string = self
            .items
            .externs()
            .ty(ExternType::String)
            .expect("the Prelude declares `String`");
        let ty = self.types.alloc(TypeRef {
            kind: TypeRefKind::Con(string, Vec::new(), Vec::new()),
            range: hole_range,
        });
        let annot = self.alloc(ExprKind::Annot { expr, ty }, hole_range);
        self.command_holes.insert(annot);
        annot
    }

    /// 浮動小数のリテラルのパターン (E1052)。`==` で比べるよう案内する。`0.0` と `-0.0`、NaN のように、`==` と
    /// ビット列の一致が食い違う値があるので、パターンには書かせない (docs/spec/exhaustiveness.md)。
    fn float_pattern(&mut self, range: TextRange) -> PatKind {
        self.diagnostics.push(Diagnostic::error(
            codes::FLOAT_PATTERN,
            "floating-point literals cannot be patterns; compare with `==` instead",
            Label::new(self.file, range, "a floating-point literal"),
        ));
        PatKind::Missing
    }

    /// `Byte` の負のリテラル (E1054)。式でもパターンでも書かせない (docs/spec/expressions.md の「演算子の列と単項マイナス」)。
    pub(super) fn negative_byte_literal(&mut self, range: TextRange) {
        self.diagnostics.push(Diagnostic::error(
            codes::NEGATIVE_BYTE_LITERAL,
            "a `Byte` literal cannot be negative",
            Label::new(self.file, range, "`Byte` holds 0 to 255"),
        ));
    }

    pub(super) fn alloc(&mut self, kind: ExprKind, range: TextRange) -> ExprId {
        self.exprs.alloc(Expr { kind, range })
    }
}

/// 中置のコンストラクタのパターンを組んだ木。葉は被演算子の位置で、まだ下ろしていない。
enum PatTree {
    Operand(usize),
    Con {
        at: usize,
        conflict: bool,
        lhs: Box<PatTree>,
        rhs: Box<PatTree>,
    },
}

/// 文字列とコマンドリテラルの引数の部分。穴は式と `\{…}` 全体の範囲を持つ。
enum Piece {
    Text(String),
    Hole(Option<ast::Expr>, TextRange),
}

/// 引用のない、spread の穴1つだけの引数なら、その穴。プログラムの位置かは呼び出し側が見る。
fn spread_hole(word: &ast::CommandWord) -> Option<&ast::Interp> {
    match word.parts.as_slice() {
        [ast::CommandPart::Hole(hole)] if hole.spread() && !word.quoted => Some(hole),
        _ => None,
    }
}
