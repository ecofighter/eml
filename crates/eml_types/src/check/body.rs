use std::borrow::Cow;

use eml_diagnostics::{Diagnostic, FileId, Label, SourceFiles, TextRange};
use eml_hir::{
    Body, Closure, ConstructorId, EffectId, ExprId, ExprKind, Function, FunctionId, Literal,
    LocalFunction, LocalId, MatchArm, NamesView, OperationId, PatId, PatKind, Program, Res,
    Segment, Stmt, TypeRefId, TypeRefKind, ValueItem, VarId,
};
use la_arena::ArenaMap;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::MaskIdx;
use crate::kind::problem::Instance;
use crate::kind::{KindOrigin, KindReason, Provenance, Span};
use crate::shape::{FieldNodes, Instantiated, Rigids};
use crate::store::TypeStore;
use crate::table::Use;
use crate::table::{MaskTable, Row, RowVar, Table, Tail, Token, Ty, TyShape, UnifyError};
use crate::written::lower_type;
use crate::{FieldTarget, IndexTarget, Update, VarClass, codes};

use super::Signatures;
use super::inclusion::Call;
use super::report::{AmbientSource, MissingEffects, Origin, callee_subject};
use super::scope::{Leaving, Mark, Scope, ScopeKind};

/// 呼び出しの row。持ち越しのパスが読む (docs/spec/effects.md の「継続の多重度と持ち越し規則」)。
#[derive(Debug, Clone)]
pub(crate) enum CallRows {
    /// 矢印ごとの row。トップレベルの値を呼ぶときは、開く前の宣言の row である。`performs` は、操作を起こす矢印の
    /// 番号とその操作である。
    Call {
        arrows: Vec<Row>,
        performs: Option<(usize, OperationId)>,
    },
    /// handle。本体の row と、外側の row。
    Handle { body: Row, outer: Row },
}

/// 宣言の参照を具体化した型、型引数、row変数、隠した領域の型。
pub(super) type Reference = (Ty, Vec<Ty>, Vec<RowVar>, Vec<Ty>);

/// 1つの本体の推論結果。使用回数のパス (`usage`) と持ち越しのパス (`carry`) が読む。
#[derive(Default)]
pub(crate) struct BodyTyping {
    pub exprs: ArenaMap<ExprId, Ty>,
    pub locals: ArenaMap<LocalId, Ty>,
    /// パターンが受けた値の型。`_` で受けた値の Kind に制約を出すのに使う。
    pub pats: ArenaMap<PatId, Ty>,
    /// 参照ごとの具体化。型引数と row 変数は表の変数のままで、`check_body` が carry の後で書き出し、分類する。
    pub instantiations: ArenaMap<ExprId, (ValueItem, Vec<Ty>, Vec<RowVar>)>,
    /// 領域を隠すコンストラクタの参照が、隠した領域に置いた型。`Constructor::hidden`の順に並ぶ。E2027だけが読む。
    pub hidden: ArenaMap<ExprId, Vec<Ty>>,
    /// 本体が動く row。引数をたどり終えた後の今の row である。`check_body` が `RowYield` に分類する。
    pub ambient: Option<Row>,
    /// ラムダの本体が動く row。キーはラムダの式である。
    pub lambdas: ArenaMap<ExprId, Row>,
    /// 呼び出しの矢印の row。キーは `masks` と同じく、呼び出しの式と矢印の番号である。
    pub arrows: FxHashMap<(ExprId, usize), Row>,
    /// 呼び出しの row。持ち越しのパスが読む。
    pub calls: ArenaMap<ExprId, CallRows>,
    /// 本体の`mask`の表。`check_body`が`BodyTypes::mask_table`にする。
    pub mask_table: MaskTable,
    /// 呼び出しの矢印ごとの`mask`。キーは呼び出しの式と矢印の番号である。空の`mask`は入れない
    /// (docs/spec/types.mdの「推論」)。
    pub masks: FxHashMap<(ExprId, usize), MaskIdx>,
    /// 射影が指すフィールド。
    pub fields: ArenaMap<ExprId, FieldTarget>,
    /// 射影と更新が読んだ値の型の節点。使用回数のパスが、捨てる要素とフィールドの型をここから求める。値の式の型は
    /// 本体の終わりの閉路の切りで`Error`になりうるが、節点は変数でないので、束縛されずに要素を持ち続ける。
    pub bases: ArenaMap<ExprId, Ty>,
    /// 射影と更新が推論の間に作ったフィールドの型の節点。使用回数のパスが引き取る。
    pub field_nodes: FieldNodes,
    /// 更新が作り直すコンストラクタとフィールド。書いたフィールドの古い値は、使用回数のパスが`_`で受けた値と同じく扱う。
    pub updates: ArenaMap<ExprId, Update<Ty>>,
    /// `var` の変数のノードと型 (docs/spec/types.md の「`var` の変数」)。
    pub vars: ArenaMap<VarId, Ty>,
    /// 変数の分類。推論を終えた後に `var::classify` が入れる。
    pub var_classes: ArenaMap<VarId, VarClass>,
    /// 添字のノードの読み方。
    pub indexes: ArenaMap<ExprId, IndexTarget>,
    /// 範囲を持つ定数の範囲。型検査で入った順に並ぶ (docs/spec/types.mdの「範囲の外へ出る閉包」)。
    pub scopes: Vec<Scope>,
}

/// `BodyCheck::ambients`の添字。1つの今のrowの下の呼び出しは、どれも同じ番号を持つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct AmbientId(pub(super) u32);

pub(super) struct BodyCheck<'a, 'c> {
    pub(super) program: &'a Program,
    /// E2002 の fix が、書いた row の中の位置をソースの文字列から読む。
    pub(super) files: &'a SourceFiles,
    /// 検査している本体のモジュールのファイル。診断が指す。
    pub(super) file: FileId,
    pub(super) function: &'a Function,
    pub(super) function_id: FunctionId,
    pub(super) body: &'a Body,
    pub(super) rigids: &'a Rigids,
    /// 全宣言の閉じた型の形。本体の検査が呼び出し先について見るのは、これだけである (docs/spec/types.md の「推論」)。
    pub(super) signatures: &'a Signatures,
    pub(super) table: &'a mut Table<'c>,
    /// 書き出した型を登録する表。本体の検査が書き出すのは診断の文言に使う型だけである。
    pub(super) types: &'a mut TypeStore,
    pub(super) diagnostics: &'a mut Vec<Diagnostic>,
    /// 本体で今のrowになったrow。包含は番号で指し、写しを持たない。
    pub(super) ambients: Vec<Row>,
    /// 本体が起こしてよいエフェクト。シグネチャで最後にたどった矢印のrowか、本体を囲むラムダで最後にたどった
    /// 矢印のrowである。
    pub(super) ambient: AmbientId,
    pub(super) ambient_source: AmbientSource,
    pub(super) typing: BodyTyping,
    /// Kind の具体化の記録 (`Instance`)。段2が展開する。
    pub(super) instances: Vec<Instance>,
    /// 呼び出し先のrowの末尾がrow変数か、領域のラベルを持つ呼び出し。本体の検査の後で`solve_inclusions`がもう一度見る。
    pub(super) calls: Vec<Call>,
    /// 本体の読みが使った所 (`check_uses`)。読みだけが足す。
    pub(super) uses: Vec<Use>,
    /// row の包含で誤りを報告した呼び出し。1回の呼び出しの E2002 は、どの矢印で起きても、呼び出しの位置で確かめても
    /// 本体の後で解いても1つだけ報告する。
    pub(super) failed_calls: FxHashSet<ExprId>,
    /// 足りないエフェクトの誤り。`mismatched_effects`が出そろってから報告する。
    pub(super) missing_effects: Vec<MissingEffects>,
    /// ラベルの型引数の不一致を報告したエフェクト(docs/spec/diagnostics.mdの「連鎖する診断の抑止」)。
    pub(super) mismatched_effects: Vec<EffectId>,
    /// `fn` の節の本体に期待する型と由来。キーは書いた本体の式である。HIR が本体を `let` の右辺に下ろすので、その
    /// `let` で本体を期待する型に照らす。隠れた `k` の引数の誤りとして報告しないため (docs/spec/expressions.md の
    /// 「handler」)。
    pub(super) fn_clause_bodies: FxHashMap<ExprId, (Ty, Origin)>,
    /// 本体で作った領域の定数の数。表示名`h1`、`h2`の番号に使う。
    opened: usize,
}

impl<'a, 'c> BodyCheck<'a, 'c> {
    /// 関数 `id` の本体の検査を始める。ここから後の制約は、由来を付け忘れたら `Unattributed` になり、違反すれば
    /// 段2が見つける。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        program: &'a Program,
        files: &'a SourceFiles,
        id: FunctionId,
        rigids: &'a Rigids,
        signatures: &'a Signatures,
        table: &'a mut Table<'c>,
        types: &'a mut TypeStore,
        diagnostics: &'a mut Vec<Diagnostic>,
        ambient_source: AmbientSource,
    ) -> Self {
        let function = &program[id];
        let file = program.file(id.module);
        table.set_kind_origin(Provenance::Unattributed(Span {
            file,
            range: function.name_range,
        }));
        BodyCheck {
            program,
            files,
            file,
            function,
            function_id: id,
            body: program.body(id).expect("a checked function has a body"),
            rigids,
            signatures,
            table,
            types,
            diagnostics,
            ambients: vec![Row::pure()],
            ambient: AmbientId(0),
            ambient_source,
            typing: BodyTyping::default(),
            instances: Vec::new(),
            calls: Vec::new(),
            uses: Vec::new(),
            failed_calls: FxHashSet::default(),
            missing_effects: Vec::new(),
            mismatched_effects: Vec::new(),
            fn_clause_bodies: FxHashMap::default(),
            opened: 0,
        }
    }
}

/// 式に期待する型。check と infer で `if` とブロックの処理を共有するため。
pub(super) enum Expectation {
    Has(Ty, Origin),
    None,
}

/// 呼び出しで後に回したラムダの引数 (引数、矢印の引数の型、由来) と、後に回した矢印の row (引数の番号、row)。
#[derive(Default)]
struct Postponed {
    lambdas: Vec<(ExprId, Ty, Origin)>,
    rows: Vec<(usize, Row)>,
}

impl Postponed {
    fn is_empty(&self) -> bool {
        self.lambdas.is_empty() && self.rows.is_empty()
    }
}

/// 関数型として見たときの最初の矢印。
pub(super) enum Arrow {
    Fn { param: Ty, row: Row, ret: Ty },
    Error,
    NotFunction,
}

impl<'c> BodyCheck<'_, 'c> {
    pub(super) fn file(&self) -> FileId {
        self.file
    }

    /// 診断の文に書く表示名。主のラベルは本体のモジュールにあるので、そのモジュールから綴る
    /// (docs/spec/modules.mdの「名前の解決」)。
    pub(super) fn names(&self) -> NamesView<'_> {
        self.program.names.view(Some(self.function_id.module))
    }

    /// 診断の文に書く本体の関数の名前。instanceのメソッドは場所から綴る。
    pub(super) fn function_name(&self) -> Cow<'_, str> {
        self.program
            .shown_function_name(self.function_id, self.names())
    }

    pub(super) fn signature_range(&self) -> TextRange {
        self.function
            .signature
            .as_ref()
            .map_or(self.function.name_range, |signature| signature.range)
    }

    /// 本体の row が入る矢印の部分の型の範囲。シグネチャの型を、引数の数より1つ少ない回数だけ戻り値の側にたどる。
    /// たどれないときと引数が1つ以下のときは、シグネチャの型全体を指す (docs/implementation/diagnostics.md の E2002)。
    pub(super) fn body_arrow_range(&self) -> TextRange {
        let Some(signature) = &self.function.signature else {
            return self.function.name_range;
        };
        match self.body_arrow() {
            Some(id) if self.body.params.len() > 1 => signature.types[id].range,
            _ => signature.range,
        }
    }

    /// 本体の row を持つシグネチャの矢印。引数がないときと、引数の数だけ矢印をたどれないときは `None` である。
    pub(super) fn body_arrow(&self) -> Option<TypeRefId> {
        let signature = self.function.signature.as_ref()?;
        let mut id = signature.ty;
        for _ in 1..self.body.params.len() {
            match &signature.types[id].kind {
                TypeRefKind::Fn { ret, .. } => id = *ret,
                _ => return None,
            }
        }
        let is_arrow = matches!(signature.types[id].kind, TypeRefKind::Fn { .. });
        (is_arrow && !self.body.params.is_empty()).then_some(id)
    }

    /// 等式 `f x y = e` は `fn x -> fn y -> e` と同じなので、引数を1つ消費するごとにシグネチャの矢印を1つたどる。
    /// 本体の row は、最後にたどった矢印の row になる。
    pub(super) fn check_function(&mut self, signature: Ty) {
        let body = self.body;
        let inside = body.exprs[body.root].range;
        let mark = self.mark();
        let mut expected = signature;
        let mut ambient = Row::pure();
        for (index, &pat) in body.params.iter().enumerate() {
            match self.next_arrow(expected) {
                Arrow::Fn { param, row, ret } => {
                    self.bind_pat(pat, param, inside);
                    ambient = row;
                    expected = ret;
                }
                Arrow::Error => {
                    let error = self.table.error;
                    self.bind_pat(pat, error, inside);
                    // 期待する型が壊れていれば、どのエフェクトも受け入れて診断を連鎖させない (ラムダの検査と同じ)
                    ambient = Row::error();
                }
                Arrow::NotFunction => {
                    let diagnostic = self.signature_arity_error(pat, index);
                    self.diagnostics.push(diagnostic);
                    let error = self.table.error;
                    for &rest in &body.params[index..] {
                        self.bind_pat(rest, error, inside);
                    }
                    expected = error;
                    // 期待する型が壊れていれば、どのエフェクトも受け入れて診断を連鎖させない (ラムダの検査と同じ)
                    ambient = Row::error();
                    break;
                }
            }
        }
        self.typing.ambient = Some(ambient.clone());
        self.ambient = self.add_ambient(ambient);
        self.check_expr(body.root, expected, Origin::Return);
        self.leave(mark, Leaving::Checked(expected));
    }

    pub(super) fn check_expr(&mut self, id: ExprId, expected: Ty, origin: Origin) {
        let body = self.body;
        let expr = &body.exprs[id];
        match &expr.kind {
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let expectation = Expectation::Has(expected, origin);
                self.if_expr(
                    expr.range,
                    *condition,
                    *then_branch,
                    *else_branch,
                    expectation,
                );
                self.typing.exprs.insert(id, expected);
            }
            ExprKind::Match {
                scrutinee, arms, ..
            } => {
                self.match_expr(*scrutinee, arms, Expectation::Has(expected, origin));
                self.typing.exprs.insert(id, expected);
            }
            ExprKind::Block { stmts, tail, .. } => {
                self.block(expr.range, stmts, *tail, Expectation::Has(expected, origin));
                self.typing.exprs.insert(id, expected);
            }
            ExprKind::List(elements) => match self.list_element(expected) {
                Some(element_ty) => {
                    for &element in elements {
                        let origin = match self.body.command_spreads.get(&element) {
                            Some(&hole) => Origin::CommandSpread(hole),
                            None => origin.clone(),
                        };
                        self.check_expr(element, element_ty, origin);
                    }
                    self.typing.exprs.insert(id, expected);
                }
                None => {
                    let found = self.infer_expr(id);
                    self.expect(expr.range, expected, found, &origin);
                }
            },
            ExprKind::Call { callee, args, .. } => {
                let found = self.call(id, *callee, args, Expectation::Has(expected, origin));
                self.typing.exprs.insert(id, found);
            }
            ExprKind::Var {
                var, init, body, ..
            } => {
                self.var_scope(id, *var, *init, *body, Expectation::Has(expected, origin));
                self.typing.exprs.insert(id, expected);
            }
            ExprKind::Lambda(Closure {
                params,
                body: lambda_body,
            }) => {
                if matches!(
                    self.table.shape(expected),
                    TyShape::Fn { .. } | TyShape::Error
                ) {
                    self.check_lambda(id, params, *lambda_body, expected, origin);
                } else {
                    let found = self.infer_expr(id);
                    self.expect(expr.range, expected, found, &origin);
                }
            }
            _ => {
                let found = self.infer_expr(id);
                self.expect(expr.range, expected, found, &origin);
            }
        }
    }

    /// 型が `List t` の形に決まっていれば、要素の型 `t` を返す。
    fn list_element(&self, ty: Ty) -> Option<Ty> {
        match self.table.shape(ty) {
            TyShape::Con(list, args, _) if *list == self.program.lang.list && args.len() == 1 => {
                Some(args[0])
            }
            _ => None,
        }
    }

    /// 期待する型のないリスト (docs/spec/expressions.md の「リスト」)。最初の要素の型を推論し、残りをそれに合わせる。
    /// `List t` は、コンストラクタのパターンと同じく `Nil` のスキームを `KindReason::Unified` で具体化して作る。
    /// Kind の誤りの由来を、コンストラクタで組む値とそろえるためである。
    fn list(&mut self, range: TextRange, elements: &[ExprId]) -> Ty {
        let nil = ValueItem::Constructor(self.program.lang.nil);
        let instantiated =
            self.with_kind_origin(range, KindReason::Unified, |this| this.instantiate(nil));
        let Some((list, ..)) = instantiated else {
            return self.table.error;
        };
        let TyShape::Con(_, args, _) = self.table.shape(list) else {
            unreachable!("`Nil` makes a `List`")
        };
        let element = args[0];
        if let Some((&first, rest)) = elements.split_first() {
            let found = self.infer_expr(first);
            let first_range = self.body.exprs[first].range;
            self.expect(first_range, element, found, &Origin::Inferred);
            for &later in rest {
                self.check_expr(later, element, Origin::ListElements(first_range));
            }
        }
        list
    }

    /// 作る式。コンストラクタを参照と同じく具体化し、矢印を剥がしてフィールドの型を宣言の順に得る。フィールドの式は
    /// 書いた順に、そのフィールドの型に対して検査する。結果の型は位置のコンストラクタの呼び出しと同じである
    /// (docs/spec/types.md の「フィールドの解決」)。
    fn record(
        &mut self,
        id: ExprId,
        ctor: ConstructorId,
        fields: &[(u32, ExprId)],
        range: TextRange,
    ) -> Ty {
        let mut ty = self.path(id, Res::Item(ValueItem::Constructor(ctor)), range, false);
        let mut declared = Vec::new();
        for _ in &self.program[ctor].fields {
            match *self.table.shape(ty) {
                TyShape::Fn { param, ret, .. } => {
                    declared.push(param);
                    ty = ret;
                }
                _ => declared.push(self.table.error),
            }
        }
        for &(field, value) in fields {
            self.check_expr(
                value,
                declared[field as usize],
                Origin::Field { ctor, field },
            );
        }
        ty
    }

    pub(super) fn infer_expr(&mut self, id: ExprId) -> Ty {
        let body = self.body;
        let expr = &body.exprs[id];
        let ty = match &expr.kind {
            ExprKind::Lambda(Closure {
                params,
                body: lambda_body,
            }) => {
                let ty = self.table.fresh_var();
                self.check_lambda(id, params, *lambda_body, ty, Origin::Inferred);
                ty
            }
            ExprKind::Missing => self.table.error,
            ExprKind::Literal(Literal::Int(_)) => self.table.int,
            ExprKind::Literal(Literal::Float(_)) => self.table.float,
            ExprKind::Literal(Literal::Byte(_)) => self.table.byte,
            ExprKind::Literal(Literal::Char(_)) => self.table.char,
            ExprKind::Literal(Literal::String(_)) => self.table.string,
            ExprKind::Literal(Literal::Unit) => self.table.unit,
            ExprKind::Path(res) => self.path(id, *res, expr.range, true),
            ExprKind::Call { callee, args, .. } => self.call(id, *callee, args, Expectation::None),
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => self.if_expr(
                expr.range,
                *condition,
                *then_branch,
                *else_branch,
                Expectation::None,
            ),
            ExprKind::Block { stmts, tail, .. } => {
                self.block(expr.range, stmts, *tail, Expectation::None)
            }
            ExprKind::Annot { expr: inner, ty } => {
                let annotated = lower_type(self.table, &self.body.types, self.rigids, *ty);
                let origin = if self.body.command_holes.contains(&id) {
                    Origin::CommandHole
                } else {
                    Origin::Annotation(self.body.types[*ty].range)
                };
                self.check_expr(*inner, annotated, origin);
                annotated
            }
            ExprKind::Handle {
                body: handled,
                init,
                effect,
                clauses,
                ret,
            } => self.handle(id, *effect, *init, handled, clauses, ret),
            ExprKind::Match {
                scrutinee, arms, ..
            } => self.match_expr(*scrutinee, arms, Expectation::None),
            ExprKind::Tuple(elements) => {
                let fields = elements
                    .iter()
                    .map(|&element| self.infer_expr(element))
                    .collect();
                self.table.tuple(fields)
            }
            ExprKind::List(elements) => self.list(expr.range, elements),
            ExprKind::Record { ctor, fields } => self.record(id, *ctor, fields, expr.range),
            ExprKind::Update { base, fields } => self.update(id, *base, fields),
            ExprKind::Field { base, field } => {
                let ty = self.projection(id, *base, field);
                self.table.widen_outer_lin(ty)
            }
            // 文字列の穴は `display e` の呼び出しで、穴の式の型には `display` の参照が `Show` の制約を付ける
            // (docs/spec/expressions.md の「補間」)。コマンドリテラルの穴は `(e : String)` の型の明示である
            // (docs/spec/expressions.md の「コマンドリテラル」)。どちらも `String` を返す
            ExprKind::Interpolation(segments) => {
                for hole in segments.iter().filter_map(Segment::hole) {
                    let string = self.table.string;
                    self.check_expr(hole, string, Origin::Inferred);
                }
                self.table.string
            }
            // `drop` はどんな値も受け取る。値を捨てることは使用の1回に数える (docs/spec/linearity.md)
            ExprKind::Drop(value) => {
                self.infer_expr(*value);
                self.table.unit
            }
            ExprKind::Var {
                var, init, body, ..
            } => self.var_scope(id, *var, *init, *body, Expectation::None),
            ExprKind::VarGet(var) => self.var_get(id, *var),
            ExprKind::Assign { var, value } => self.assign(id, *var, *value),
            ExprKind::IndexAssign { var, index, value } => {
                self.index_assign(id, *var, *index, *value)
            }
            ExprKind::Index { base, index } => {
                let ty = self.index(id, *base, *index);
                self.table.widen_outer_lin(ty)
            }
        };
        self.typing.exprs.insert(id, ty);
        ty
    }

    /// 期待する型があれば、両方の枝をその型で検査する。なければ then 節の型を推論し、else 節をそれに合わせる。
    /// `else` がなければ then 節は `Unit` で、式の型も `Unit` になる (docs/spec/expressions.md の「`if`」)。
    fn if_expr(
        &mut self,
        range: TextRange,
        condition: ExprId,
        then_branch: ExprId,
        else_branch: Option<ExprId>,
        expectation: Expectation,
    ) -> Ty {
        let bool = self.table.bool;
        self.check_expr(condition, bool, Origin::IfCondition);
        match (else_branch, expectation) {
            (Some(else_branch), Expectation::Has(expected, origin)) => {
                self.check_expr(then_branch, expected, origin.clone());
                self.check_expr(else_branch, expected, origin);
                expected
            }
            (Some(else_branch), Expectation::None) => {
                let ty = self.infer_expr(then_branch);
                let then_range = self.body.exprs[then_branch].range;
                self.check_expr(else_branch, ty, Origin::IfBranches(then_range));
                ty
            }
            (None, expectation) => {
                let unit = self.table.unit;
                self.check_expr(then_branch, unit, Origin::IfWithoutElse);
                match expectation {
                    Expectation::Has(expected, origin) => {
                        self.expect(range, expected, unit, &origin);
                        expected
                    }
                    Expectation::None => unit,
                }
            }
        }
    }

    /// 各枝のパターンをscrutineeの型で検査し、ガードを`Bool`で検査する。期待する型があれば枝の本体をその型で検査し、なければ最初の枝の型を
    /// 推論して後の枝をそれに合わせる (`if` と同じ)。
    fn match_expr(&mut self, scrutinee: ExprId, arms: &[MatchArm], expectation: Expectation) -> Ty {
        let scrutinee_ty = self.infer_expr(scrutinee);
        let body = self.body;
        // 枝のガードと本体は、パターンが開いた範囲の中で検査する。枝の範囲は互いに外にある
        let scopes: Vec<(Mark, u32)> = arms
            .iter()
            .map(|arm| {
                let mark = self.mark();
                let start = arm.guard.unwrap_or(arm.body);
                let inside = body.exprs[start].range.cover(body.exprs[arm.body].range);
                let outer = self.table.level;
                self.bind_pat(arm.pat, scrutinee_ty, inside);
                (mark, std::mem::replace(&mut self.table.level, outer))
            })
            .collect();
        let bool = self.table.bool;
        for (arm, &(_, level)) in arms.iter().zip(&scopes) {
            if let Some(guard) = arm.guard {
                let outer = std::mem::replace(&mut self.table.level, level);
                self.check_expr(guard, bool, Origin::Guard);
                self.table.level = outer;
            }
        }
        let mut expectation = expectation;
        let mut result = None;
        for (arm, &(mark, level)) in arms.iter().zip(&scopes) {
            self.table.level = level;
            let range = body.exprs[arm.body].range;
            let ty = match &expectation {
                Expectation::Has(expected, origin) => {
                    self.check_expr(arm.body, *expected, origin.clone());
                    self.leave(mark, Leaving::Checked(*expected))
                }
                Expectation::None => {
                    let ty = self.infer_expr(arm.body);
                    let ty = self.leave(mark, Leaving::Inferred(ty, range));
                    expectation = Expectation::Has(ty, Origin::MatchArms(range));
                    ty
                }
            };
            result.get_or_insert(ty);
        }
        match (result, expectation) {
            (Some(ty), _) | (None, Expectation::Has(ty, _)) => ty,
            (None, Expectation::None) => self.table.fresh_var(),
        }
    }

    /// 最後の文が `let` なら、ブロックの値は `()` である (docs/spec/expressions.md)。
    fn block(
        &mut self,
        range: TextRange,
        stmts: &[Stmt],
        tail: Option<ExprId>,
        expectation: Expectation,
    ) -> Ty {
        let mark = self.mark();
        self.stmts(stmts, range);
        let value = match (tail, expectation) {
            (Some(tail), Expectation::Has(expected, origin)) => {
                self.check_expr(tail, expected, origin);
                Leaving::Checked(expected)
            }
            (Some(tail), Expectation::None) => {
                Leaving::Inferred(self.infer_expr(tail), self.body.exprs[tail].range)
            }
            (None, Expectation::Has(expected, origin)) => {
                let unit = self.table.unit;
                self.expect(range, expected, unit, &origin);
                Leaving::Checked(expected)
            }
            (None, Expectation::None) => Leaving::Checked(self.table.unit),
        };
        self.leave(mark, value)
    }

    /// `let`のパターンが開いた範囲は、右辺の後からブロックの終わりまでである。右辺はパターンを結ぶ前に、外の深さで
    /// 検査する (docs/spec/types.mdの「隠した領域」)。`block`はブロックの範囲である。
    fn stmts(&mut self, stmts: &[Stmt], block: TextRange) {
        for stmt in stmts {
            match stmt {
                Stmt::Let { pat, ty, init } => {
                    let ty = match ty {
                        Some(ty) => {
                            let annotated =
                                lower_type(self.table, &self.body.types, self.rigids, *ty);
                            let range = self.body.types[*ty].range;
                            self.check_expr(*init, annotated, Origin::Annotation(range));
                            annotated
                        }
                        None => match self.fn_clause_bodies.remove(init) {
                            Some((expected, origin)) => {
                                self.check_expr(*init, expected, origin);
                                expected
                            }
                            None => self.infer_expr(*init),
                        },
                    };
                    let start = self.body.exprs[*init].range.end();
                    let inside = TextRange::new(start.min(block.end()), block.end());
                    self.bind_pat(*pat, ty, inside);
                }
                Stmt::Functions(functions) => self.local_functions(functions),
                Stmt::Expr(expr) => {
                    let unit = self.table.unit;
                    self.check_expr(*expr, unit, Origin::Statement);
                }
            }
        }
    }

    /// ローカル関数の組 (docs/spec/types.md の「ローカル関数の推論」)。各関数の型を先に置いて名前を束縛し、本体を
    /// ラムダとして検査する。組の関数の呼び出しも、ほかの呼び出しと同じく包含として本体の後で解く。
    fn local_functions(&mut self, functions: &[LocalFunction]) {
        let body = self.body;
        let mut types = Vec::new();
        for function in functions {
            let ExprKind::Lambda(closure) = &body.exprs[function.lambda].kind else {
                unreachable!("a local function is a lambda")
            };
            let ty = self.local_function_type(closure.params.len());
            // パターンは関数の名前なので、何も開かない
            self.bind_pat(function.pat, ty, body.exprs[function.lambda].range);
            types.push(ty);
        }
        for (function, ty) in functions.iter().zip(types) {
            self.check_expr(function.lambda, ty, Origin::Inferred);
        }
    }

    /// 引数が `arity` 個のローカル関数の型。最後でない矢印は引数を受け取るだけなので、トップレベルの関数と同じく
    /// row を `<>` に閉じる (docs/spec/types.md の「ローカル関数の推論」)。
    fn local_function_type(&mut self, arity: usize) -> Ty {
        let mut ty = self.table.fresh_var();
        for index in (0..arity).rev() {
            let row = if index + 1 == arity {
                Row::end(Tail::Var(self.table.fresh_row_var()))
            } else {
                Row::pure()
            };
            let param = self.table.fresh_var();
            let lin = self.table.fresh_arrow_lin();
            ty = self.table.function_with(param, lin, row, ty);
        }
        ty
    }

    /// トップレベルの値を参照するたびに、宣言の型の形を具体化する。呼び出し先の Kind の制約は複写せず、Kind の具体化の
    /// 記録を残して段2で展開する (docs/spec/types.md の「推論」)。シグネチャがなければ `None` である。
    pub(super) fn instantiate(&mut self, decl: ValueItem) -> Option<Reference> {
        let shape = self.signatures.get(decl)?;
        let instantiated = shape.instantiate(self.table);
        Some(self.record_instance(decl, instantiated))
    }

    /// 領域を隠すコンストラクタのパターンが値を開く。1つ深い範囲に入り、隠した領域をその深さの新しい定数にする。
    /// 定数は初めから範囲の深さで作るので、範囲の外の型へは束縛の走査を通ってしか出ない
    /// (docs/spec/types.mdの「隠した領域」)。
    fn open(&mut self, pat: PatId, ctor: ConstructorId, inside: TextRange) -> Option<Reference> {
        let decl = ValueItem::Constructor(ctor);
        let shape = self.signatures.get(decl)?;
        self.table.level += 1;
        let mut tokens = Vec::new();
        let opened = &mut self.opened;
        let mut instantiated = shape.instantiate_hiding(self.table, |table, name, linearity| {
            *opened += 1;
            let (ty, rigid) = table.fresh_region_rigid(&format!("{name}{opened}"), linearity);
            tokens.push(Token::Rigid(rigid));
            ty
        });
        self.typing.scopes.push(Scope {
            kind: ScopeKind::Opening {
                ctor,
                hidden: std::mem::take(&mut instantiated.hidden),
            },
            tokens,
            head: self.body.pats[pat].range,
            inside,
            value: None,
        });
        Some(self.record_instance(decl, instantiated))
    }

    fn record_instance(&mut self, decl: ValueItem, instantiated: Instantiated) -> Reference {
        let Instantiated {
            ty,
            args,
            hidden,
            rows,
            lin,
            mult,
        } = instantiated;
        self.instances.push(Instance {
            decl,
            lin,
            mult,
            origin: self.table.kind_origin(),
        });
        (ty, args, rows, hidden)
    }

    /// `check` の間だけ、作る Kind の制約の由来を設定する。
    pub(super) fn with_kind_origin<T>(
        &mut self,
        range: TextRange,
        reason: KindReason,
        check: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let origin = self.kind_origin_at(range, reason);
        let previous = self.table.set_kind_origin(origin);
        let result = check(self);
        self.table.set_kind_origin(previous);
        result
    }

    pub(super) fn kind_origin_at(&self, range: TextRange, reason: KindReason) -> Provenance {
        let span = Span {
            file: self.file(),
            range,
        };
        Provenance::at(KindOrigin { span, reason })
    }

    /// 名前の参照の型。`open` が偽なら、トップレベルの値の戻り値の側の row を開かない。呼び出しが矢印の row を宣言のまま
    /// 記録し、部分適用の残りだけを開くため (docs/spec/effects.md の「継続の多重度と持ち越し規則」)。
    ///
    /// 関数と組み込みの参照は、`open` なら、具体化した後に戻り値の側の閉じた row を開く。純粋な関数を、エフェクトを持つ関数型の
    /// 引数に渡せるようにするため (docs/spec/types.md の「推論」)。局所変数とローカル関数の型は開かない。row 変数を
    /// そのまま共有し、呼び出しの包含で row を決める。スキームから複写する Kind
    /// の制約は、参照した場所を由来にする。
    ///
    /// トップレベルの値の参照は、参照ごとの具体化の表に型引数を記録する。単相化の instance の表と型クラスの制約が
    /// 型ごとの解決に使う (docs/implementation/architecture.md の「`eml_types` の内部」)。
    fn path(&mut self, id: ExprId, res: Res, range: TextRange, open: bool) -> Ty {
        let item = match res {
            Res::Local(local) => {
                let ty = self
                    .typing
                    .locals
                    .get(local)
                    .copied()
                    .unwrap_or(self.table.error);
                return self.table.widen_outer_lin(ty);
            }
            Res::Item(item) => item,
        };
        let name = self.program.value_name(item).to_string();
        let instantiated = self.with_kind_origin(range, KindReason::Passed(name), |this| {
            this.instantiate(item)
        });
        let Some((ty, args, rows, hidden)) = instantiated else {
            return self.table.error;
        };
        if !hidden.is_empty() {
            self.typing.hidden.insert(id, hidden);
        }
        // 宣言の参照も、局所変数の参照と同じく矢印を広げる。呼び出しの位置でも同じにする。制約がなければ `Unr` に解けるので、
        // 呼び出しの意味は変わらない。この変数は宣言の `Shape` の番号を持たないので、`Instance.lin` には入れない
        // (docs/spec/types.md の「値を読む式の矢印の線形性」)
        let ty = self.table.widen_outer_lin(ty);
        self.typing.instantiations.insert(id, (item, args, rows));
        if open {
            self.read_open(ty, usize::MAX)
        } else {
            ty
        }
    }

    /// 呼ばれる値や期待する型がまだ推論用の変数のとき、それを関数型に決める。
    /// 推論用の変数なら、新しい関数型と単一化してから矢印を返す。呼び出しとラムダで、型の決まっていない値を関数として
    /// 使えるようにするため。シグネチャの型は推論用の変数を含まないので、等式の検査でも同じ関数を使える。
    fn next_arrow(&mut self, ty: Ty) -> Arrow {
        if let TyShape::Var(_) = self.table.shape(ty) {
            let function = self.fresh_function();
            // 新しい変数だけでできた関数型なので、単一化は失敗しない
            let unified = self.equate(ty, function);
            debug_assert!(
                unified.is_ok(),
                "a fresh function type always unifies with a variable"
            );
        }
        match self.table.shape(ty) {
            &TyShape::Fn {
                param,
                ref row,
                ret,
                ..
            } => Arrow::Fn {
                param,
                row: row.clone(),
                ret,
            },
            TyShape::Error => Arrow::Error,
            _ => Arrow::NotFunction,
        }
    }

    fn fresh_function(&mut self) -> Ty {
        let param = self.table.fresh_var();
        let ret = self.table.fresh_var();
        let lin = self.table.fresh_arrow_lin();
        let row = Row::end(Tail::Var(self.table.fresh_row_var()));
        self.table.function_with(param, lin, row, ret)
    }

    /// 等式と同じく、引数を1つ受けるごとに型の矢印を1つたどる。たどった矢印の row はすべて今の row に含まれなければ
    /// ならない。矢印が余れば部分適用で、残りの関数型が値の型になる (docs/spec/expressions.md の「関数適用」)。
    ///
    /// 引数のラムダは、ほかの引数の後に検査する。`map (.name) people` で、ラムダの引数の型を `people` から決めるため
    /// である。期待する型があれば、結果の型をその型と合わせる (docs/spec/types.md
    /// の「引数のラムダを後で検査する」)。
    fn call(
        &mut self,
        id: ExprId,
        callee: ExprId,
        args: &[ExprId],
        expectation: Expectation,
    ) -> Ty {
        let body = self.body;
        let callee_expr = &body.exprs[callee];
        let name = callee_subject(self.program, body, callee);
        let (mut ty, declared) = match &callee_expr.kind {
            // 呼ばれる位置のトップレベルの値は開かずに具体化し、矢印の row を宣言のまま記録する。持ち越し規則は宣言の
            // rowで判定する(docs/spec/effects.mdの「継続の多重度と持ち越し規則」)。宣言の矢印は、型変数に型が
            // 入る前のここで数える
            ExprKind::Path(res @ Res::Item(_)) => {
                let ty = self.path(callee, *res, callee_expr.range, false);
                self.typing.exprs.insert(callee, ty);
                (ty, self.table.spine_len(ty))
            }
            _ => (self.infer_expr(callee), 0),
        };
        let performs = match &callee_expr.kind {
            ExprKind::Path(Res::Item(ValueItem::Operation(op))) => {
                Some((self.program[*op].arity.saturating_sub(1), *op))
            }
            _ => None,
        };
        let mut arrows = Vec::new();
        let mut postponed = Postponed::default();
        let argument = |index| Origin::Argument {
            callee: callee_expr.range,
            name: name.clone(),
            index,
        };
        for (index, &arg) in args.iter().enumerate() {
            let origin = argument(index);
            // 呼ばれる側の型が変数なら、`next_arrow` がそれを新しい関数型に決める前に、後に回したラムダを検査する。
            // その変数を決めるのはラムダかもしれないためである (`apply (fn x -> x) 1 2`)
            if !postponed.is_empty() && matches!(self.table.shape(ty), TyShape::Var(_)) {
                self.check_postponed(&mut postponed, id, &name);
            }
            match self.next_arrow(ty) {
                Arrow::Fn { param, row, ret } => {
                    arrows.push(row.clone());
                    self.typing.arrows.insert((id, index), row.clone());
                    if self.postponable(arg) {
                        postponed.lambdas.push((arg, param, origin));
                        postponed.rows.push((index, row));
                    } else {
                        self.check_expr(arg, param, origin);
                        // ラムダを後に回した後は、row を引数の順に入れるため、この row も後に回す
                        if postponed.is_empty() {
                            self.include_arg_row(row, id, index, &name);
                        } else {
                            postponed.rows.push((index, row));
                        }
                    }
                    ty = ret;
                }
                Arrow::Error => {
                    self.check_postponed(&mut postponed, id, &name);
                    self.check_against_error(arg, origin);
                }
                Arrow::NotFunction => {
                    let diagnostic = self.call_arity_error(&name, index, args.len(), arg);
                    self.diagnostics.push(diagnostic);
                    self.check_postponed(&mut postponed, id, &name);
                    for (rest_index, &rest) in args.iter().enumerate().skip(index) {
                        self.check_against_error(rest, argument(rest_index));
                    }
                    // 期待する型を `Error` と合わせ、外側の呼び出しに誤りを連鎖させないため、下の共通の後始末を通る
                    ty = self.table.error;
                    break;
                }
            }
        }
        self.typing
            .calls
            .insert(id, CallRows::Call { arrows, performs });
        ty = self.table.widen_outer_lin(ty);
        // 部分適用の残りは、宣言に書いた矢印の戻り値の側のrowを開く。引数が閉じた宣言のrow変数も開くため、
        // 引数を合わせた後で開く
        ty = self.read_open(ty, declared.saturating_sub(args.len()));
        let range = body.exprs[id].range;
        let expectation = if postponed.is_empty() {
            expectation
        } else {
            // `people |> map (.name)` では、期待する型が `map` の型変数を決めてから、ラムダを検査する
            if let Expectation::Has(expected, origin) = expectation {
                self.expect(range, expected, ty, &origin);
            }
            self.check_postponed(&mut postponed, id, &name);
            Expectation::None
        };
        if let Expectation::Has(expected, origin) = expectation {
            self.expect(range, expected, ty, &origin);
        }
        ty
    }

    /// 後に回す引数か。`use` が組んだラムダは後に回さない。`use` のブロックの型の誤りを、シグネチャを指す今の報告の
    /// まま保つためである (docs/spec/types.md の「引数のラムダを後で検査する」)。
    fn postponable(&self, arg: ExprId) -> bool {
        matches!(self.body.exprs[arg].kind, ExprKind::Lambda(_))
            && !self.body.use_lambdas.contains(&arg)
    }

    /// 後に回したラムダを左から検査し、後に回した row を引数の順に今の row に入れる。ラムダの本体が row 変数を決めて
    /// から row を入れるため、この順にする (`try (fn () -> deploy ())`)。ラムダは、後に回したときの矢印の引数の型に
    /// 対して検査する。後の引数で呼び出しが誤りになっても同じである。ラムダの型は誤りより前の矢印で決まっているので、
    /// ラムダの中の誤りを、ラムダを後に回さないときと同じく報告するためである。
    fn check_postponed(&mut self, postponed: &mut Postponed, call: ExprId, name: &str) {
        for (arg, param, origin) in std::mem::take(&mut postponed.lambdas) {
            self.check_expr(arg, param, origin);
        }
        for (index, row) in std::mem::take(&mut postponed.rows) {
            self.include_arg_row(row, call, index, name);
        }
    }

    /// 呼び出し先の矢印のrowを今のrowに入れる (docs/spec/types.mdの「推論」)。
    fn include_arg_row(&mut self, row: Row, call: ExprId, index: usize, name: &str) {
        // 型引数を持つexternのエフェクトは操作を持たず、宣言したモジュールの本体ではどの呼び出しも起こしてよい。その
        // モジュールの関数がこれでラベルを取り除く (docs/spec/effects.mdの「組み込みの`Heap`」)
        self.uses
            .push(Use::Call(row.clone(), self.ambient_row().clone()));
        let row = self.table.without_sets_of(&row, self.function_id.module);
        let key = (call, index);
        let again = (matches!(row.tail, Tail::Var(_)) || !row.args().is_empty()).then(|| {
            self.calls.push(Call {
                callee: row.clone(),
                ambient: self.ambient,
                source: self.ambient_source.clone(),
                key,
                name: name.to_string(),
            });
            self.calls.len() as u32 - 1
        });
        self.include_call_row(&row, call, again, name);
    }

    /// 矢印に当たらない、型の壊れた呼び出しの引数。ラムダは `Error` の型に対して検査し、引数を `Error` で束縛する。
    /// 推論すると引数に新しい変数が付き、射影の E2013 が連鎖するためである。
    fn check_against_error(&mut self, arg: ExprId, origin: Origin) {
        if matches!(self.body.exprs[arg].kind, ExprKind::Lambda(_)) {
            let error = self.table.error;
            self.check_expr(arg, error, origin);
        } else {
            self.infer_expr(arg);
        }
    }

    /// rowを今のrowにする番号を作る。
    pub(super) fn add_ambient(&mut self, row: Row) -> AmbientId {
        self.ambients.push(row);
        AmbientId(self.ambients.len() as u32 - 1)
    }

    pub(super) fn ambient_row(&self) -> &Row {
        self.ambient(self.ambient)
    }

    /// 番号の指す今のrow。
    pub(super) fn ambient(&self, ambient: AmbientId) -> &Row {
        &self.ambients[ambient.0 as usize]
    }

    /// `check` の間だけ今の row とその由来を替え、終わったら戻す。ラムダの本体は、外側の関数ではなく、ラムダで最後に
    /// たどった矢印の row で検査する (docs/spec/types.md の「推論」)。
    pub(super) fn with_ambient<T>(
        &mut self,
        ambient: AmbientId,
        source: AmbientSource,
        check: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let saved = std::mem::replace(&mut self.ambient, ambient);
        let saved_source = std::mem::replace(&mut self.ambient_source, source);
        let result = check(self);
        self.ambient = saved;
        self.ambient_source = saved_source;
        result
    }

    /// ラムダを、期待する関数型の矢印を引数ごとにたどって検査する。本体のエフェクトは、外側の関数ではなく、最後に
    /// たどった矢印の row に入る (docs/spec/types.md の「推論」)。
    fn check_lambda(
        &mut self,
        id: ExprId,
        params: &[PatId],
        lambda_body: ExprId,
        expected: Ty,
        origin: Origin,
    ) {
        let inside = self.body.exprs[lambda_body].range;
        let mark = self.mark();
        let mut current = expected;
        let mut row = None;
        for (index, &pat) in params.iter().enumerate() {
            match self.next_arrow(current) {
                Arrow::Fn {
                    param,
                    row: arrow,
                    ret,
                } => {
                    self.bind_param(pat, param, inside);
                    row = Some(arrow);
                    current = ret;
                }
                Arrow::Error => {
                    let error = self.table.error;
                    self.bind_pat(pat, error, inside);
                    row = None;
                }
                Arrow::NotFunction => {
                    let diagnostic = self.lambda_arity_error(expected, params.len(), pat, index);
                    self.diagnostics.push(diagnostic);
                    let error = self.table.error;
                    for &rest in &params[index..] {
                        self.bind_pat(rest, error, inside);
                    }
                    current = error;
                    // 矢印が足りないときは最後の矢印の row を使わず、本体のエフェクトを受け入れて診断を連鎖させない
                    row = None;
                    break;
                }
            }
        }
        // 期待する型が壊れていれば、どのエフェクトも受け入れて診断を連鎖させない
        let row = row.unwrap_or_else(Row::error);
        self.typing.lambdas.insert(id, row.clone());
        let ambient = self.add_ambient(row);
        self.with_ambient(ambient, AmbientSource::Lambda(origin), |this| {
            this.check_expr(lambda_body, current, Origin::LambdaBody)
        });
        self.leave(mark, Leaving::Checked(current));
        self.typing.exprs.insert(id, expected);
    }

    /// ラムダの引数を束縛する。型を明示した引数は、明示した型が、ラムダが期待される引数の型と一致しなければならない。
    fn bind_param(&mut self, pat: PatId, ty: Ty, inside: TextRange) {
        let body = self.body;
        if let PatKind::Annot {
            pat: inner,
            ty: annotation,
        } = &body.pats[pat].kind
        {
            let annotated = lower_type(self.table, &body.types, self.rigids, *annotation);
            self.expect(
                body.pats[pat].range,
                ty,
                annotated,
                &Origin::LambdaParameter,
            );
            self.bind_pat(*inner, annotated, inside);
            return;
        }
        self.bind_pat(pat, ty, inside);
    }

    /// パターンの変数に型を与える。`inside`はパターンの変数が見えるコードの範囲である。領域を隠すコンストラクタの
    /// パターンは、新しい範囲に入る。範囲を出るのは、変数の見える所を検査し終えた呼び出し側である
    /// (docs/spec/types.mdの「隠した領域」)。
    pub(super) fn bind_pat(&mut self, pat: PatId, ty: Ty, inside: TextRange) {
        self.typing.pats.insert(pat, ty);
        let body = self.body;
        match &body.pats[pat].kind {
            PatKind::Bind(local) => self.bind_local(*local, ty, body.pats[pat].range),
            PatKind::Annot {
                pat: inner,
                ty: annotation,
            } => {
                let annotated = lower_type(self.table, &body.types, self.rigids, *annotation);
                self.expect(
                    body.pats[pat].range,
                    ty,
                    annotated,
                    &Origin::AnnotatedPattern,
                );
                self.bind_pat(*inner, annotated, inside);
            }
            PatKind::As { pat: inner, local } => {
                self.bind_pat(*inner, ty, inside);
                self.bind_local(*local, ty, body.pats[pat].range);
            }
            // どの選択肢も同じ値を調べる。`Missing`の選択肢は何も結ばない
            PatKind::Or(alternatives) => {
                for &alternative in alternatives {
                    self.bind_pat(alternative, ty, inside);
                }
            }
            PatKind::Con { ctor, args } => self.constructor_pattern(pat, *ctor, args, ty, inside),
            PatKind::Tuple(elements) => self.tuple_pattern(pat, elements, ty, inside),
            PatKind::Literal(literal) => self.literal_pattern(pat, literal, ty),
            PatKind::Wildcard | PatKind::Missing => {}
            PatKind::Unit => {
                let unit = self.table.unit;
                self.expect(body.pats[pat].range, ty, unit, &Origin::UnitPattern);
            }
        }
    }

    /// パターンの変数に型を与える。局所変数を結ぶ場所は1つだけだが、orパターンの選択肢は同じ局所変数を結ぶ。2つ目
    /// 以降の選択肢では、最初の選択肢で与えた型と単一化する (docs/spec/expressions.mdの「orパターンと`as`パターン」)。
    fn bind_local(&mut self, local: LocalId, ty: Ty, range: TextRange) {
        let Some(&first) = self.typing.locals.get(local) else {
            self.typing.locals.insert(local, ty);
            return;
        };
        let binding = &self.body.locals[local];
        let origin = Origin::OrAlternative {
            name: binding.name.clone(),
            first: binding.range,
        };
        self.expect(range, first, ty, &origin);
    }

    /// コンストラクタのパターン。スキームを具体化し、結果の型を期待する型と単一化してから、引数のパターンを
    /// フィールドの型で検査する。HIR が引数の個数を確かめている (E1016) ので、引数とフィールドは同じ数である。
    fn constructor_pattern(
        &mut self,
        pat: PatId,
        ctor: ConstructorId,
        args: &[PatId],
        expected: Ty,
        inside: TextRange,
    ) {
        let range = self.body.pats[pat].range;
        let instantiated = self.with_kind_origin(range, KindReason::Unified, |this| {
            if this.program[ctor].hidden.is_empty() {
                this.instantiate(ValueItem::Constructor(ctor))
            } else {
                this.open(pat, ctor, inside)
            }
        });
        let mut ty = instantiated.map_or(self.table.error, |(ty, ..)| ty);
        let mut fields = Vec::new();
        for _ in args {
            match *self.table.shape(ty) {
                TyShape::Fn { param, ret, .. } => {
                    fields.push(param);
                    ty = ret;
                }
                _ => fields.push(self.table.error),
            }
        }
        let unified =
            self.with_kind_origin(range, KindReason::Unified, |this| this.equate(ty, expected));
        if unified.is_err() {
            let names = self.names();
            let origin = Origin::ConstructorPattern {
                constructor: names.constructor(ctor).to_string(),
                ty: names.ty(self.program[ctor].ty).to_string(),
            };
            self.mismatch(range, expected, ty, &origin);
            // 型の合わないパターンの中は検査しない。網羅性の検査は、`Error` の型のパターンを含む `match` を飛ばす
            // (docs/spec/exhaustiveness.md)
            let error = self.table.error;
            self.typing.pats.insert(pat, error);
            fields = vec![error; args.len()];
        }
        for (&arg, field) in args.iter().zip(fields) {
            self.bind_pat(arg, field, inside);
        }
    }

    /// タプルのパターン。期待する型を、要素の数だけの新しい変数でできたタプルと単一化してから、要素のパターンを検査
    /// する。要素の数が違えば、型の合わないコンストラクタのパターンと同じく、中を検査しない。
    fn tuple_pattern(&mut self, pat: PatId, elements: &[PatId], expected: Ty, inside: TextRange) {
        let range = self.body.pats[pat].range;
        let fields: Vec<Ty> = elements.iter().map(|_| self.table.fresh_var()).collect();
        let tuple = self.table.tuple(fields.clone());
        let unified = self.with_kind_origin(range, KindReason::Unified, |this| {
            this.equate(tuple, expected)
        });
        let fields = if unified.is_ok() {
            fields
        } else {
            self.mismatch(
                range,
                expected,
                tuple,
                &Origin::TuplePattern(elements.len()),
            );
            // 網羅性の検査は、`Error` の型のパターンを含む `match` を飛ばす (docs/spec/exhaustiveness.md)
            let error = self.table.error;
            self.typing.pats.insert(pat, error);
            vec![error; elements.len()]
        };
        for (&element, field) in elements.iter().zip(fields) {
            self.bind_pat(element, field, inside);
        }
    }

    /// `Int`、`Byte`、`Char`、`String` のリテラルのパターン。リテラルの型を期待する型と単一化する。浮動小数のリテラルのパターンは
    /// HIR が E1052 にして `Missing` に下ろすので、ここには来ないが、型は式と同じに決めておく。
    fn literal_pattern(&mut self, pat: PatId, literal: &Literal, expected: Ty) {
        let range = self.body.pats[pat].range;
        let found = match literal {
            Literal::Int(_) => self.table.int,
            Literal::Float(_) => self.table.float,
            Literal::Byte(_) => self.table.byte,
            Literal::Char(_) => self.table.char,
            Literal::String(_) => self.table.string,
            Literal::Unit => self.table.unit,
        };
        let unified = self.with_kind_origin(range, KindReason::Unified, |this| {
            this.equate(found, expected)
        });
        if unified.is_err() {
            self.mismatch(range, expected, found, &Origin::LiteralPattern);
            // 網羅性の検査は、`Error` の型のパターンを含む `match` を飛ばす (docs/spec/exhaustiveness.md)
            let error = self.table.error;
            self.typing.pats.insert(pat, error);
        }
    }

    pub(super) fn expect(&mut self, range: TextRange, expected: Ty, found: Ty, origin: &Origin) {
        let unified =
            self.with_kind_origin(range, KindReason::Unified, |this| this.fit(found, expected));
        match unified {
            Ok(()) => {}
            Err(UnifyError::Occurs) => self.diagnostics.push(Diagnostic::error(
                codes::INFINITE_TYPE,
                "this expression would have an infinite type",
                Label::new(self.file(), range, "infinite type"),
            )),
            Err(error) => {
                if let UnifyError::EffectArgs { left, .. } = error {
                    self.mismatched_effects.push(left.effect);
                }
                self.mismatch(range, expected, found, origin);
            }
        }
    }
}
