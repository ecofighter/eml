use std::borrow::Cow;

use eml_diagnostics::{
    Diagnostic, FileId, LISTED_NAMES, Label, SourceFiles, TextEdit, TextRange, TextSize, count,
    list_names,
};
use eml_hir::{
    Body, ConstructorId, EffectId, ExprId, ExprKind, FunctionKind, NamesView, OperationId, PatId,
    Program, Res, RowRef, Signature, TypeDefKind, TypeRefKind,
};

use crate::codes;
use crate::context::Context;
use crate::kind::{
    CallKind, CarriedInner, CarriedValue, DiscardSite, InnerLabel, KindOrigin, KindReason,
    OperationSide, Span, UntakenPath, UnusedPath, VarMisuse,
};
use crate::store::TypeStore;
use crate::table::{Exporter, Label as RowLabel, Row, Ty, TyShape, UnifyError, VarNames};
use eml_extern::ExternType;
use rustc_hash::FxHashSet;

use super::body::{AmbientId, BodyCheck};
use crate::effects::EffectSet;

/// 型の不一致の由来。診断のラベルと note を決める (docs/implementation/diagnostics.md の「型エラー」)。
#[derive(Debug, Clone)]
pub(super) enum Origin {
    Argument {
        callee: ExprId,
        /// 診断の文に埋める呼ばれる側の呼び方。`callee_subject` が作る。
        name: String,
        index: usize,
    },
    /// 作る式のフィールドの値。フィールドは宣言の中の番号である
    /// (docs/implementation/diagnostics.md の「番号ごとの出し方」)。
    Field {
        ctor: ConstructorId,
        field: u32,
    },
    Return,
    Annotation(TextRange),
    /// コマンドリテラルの穴。lowering が組んだ型の明示なので、型の明示とは呼ばない
    /// (docs/spec/expressions.md の「コマンドリテラル」)。
    CommandHole,
    /// コマンドリテラルの広げ。脱糖が作る`cmd_args`の引数でなく、書いた`\{..xs}`を指す。
    CommandSpread(TextRange),
    IfCondition,
    /// `match`の腕のガード。
    Guard,
    IfBranches(TextRange),
    IfWithoutElse,
    /// `match` の2つ目以降の枝。最初の枝の本体の範囲を持つ。
    MatchArms(TextRange),
    /// リストの2つ目以降の要素。最初の要素の範囲を持つ。
    ListElements(TextRange),
    /// コンストラクタのパターン。コンストラクタと、それが作る型の名前を持つ。
    ConstructorPattern {
        constructor: String,
        ty: String,
    },
    /// タプルのパターン。パターンの要素の数を持つ。
    TuplePattern(usize),
    /// `Int` か `String` のリテラルのパターン。
    LiteralPattern,
    Statement,
    UnitPattern,
    LambdaParameter,
    /// orパターンの2つ目以降の選択肢が結ぶ変数。変数の名前と、最初の選択肢で結んだ位置を持つ。
    OrAlternative {
        name: String,
        first: TextRange,
    },
    /// 型を明示したパターン。明示した型が、パターンが受ける値の型と一致しなければならない。
    AnnotatedPattern,
    LambdaBody,
    /// handler の節の本体。handle 式全体の型を持つ。
    HandlerClause,
    /// `fn` の節の書いた本体。操作の名前と、パラメータ付き handler の節かどうかを持つ。
    FnClauseBody {
        op: String,
        stateful: bool,
    },
    /// `var` の変数の型。変数の名前と `var` の文の範囲を持つ。
    VarType {
        name: String,
        decl: TextRange,
    },
    /// 変数でない式の添字の左側。
    IndexBase,
    /// 添字で読み書きする `var` の変数。変数の名前と `var` の文の範囲、書き込みかどうかを持つ。
    IndexedVar {
        name: String,
        decl: TextRange,
        write: bool,
    },
    /// 添字 `[i]` の `i`。
    Index,
    /// 推論で決まる型。根拠の場所はない。
    Inferred,
}

/// 今の row がどこから来たか。E2002 の言い方を決める (docs/implementation/diagnostics.md の E2002)。
#[derive(Debug, Clone)]
pub(super) enum AmbientSource {
    Signature,
    /// REPL の入力の本体。入力は `IO` と `Panic` だけを起こせる
    /// (docs/spec/types.md の「REPL の入力」)。
    Input,
    /// ラムダの最後の矢印の row。ラムダの期待する型の由来を持つ。
    Lambda(Origin),
}

/// 報告を待つ、今のrowに足りないエフェクト。
pub(super) struct MissingEffects {
    pub(super) effects: EffectSet,
    /// `effects`のうち、型引数で見分けるエフェクトのラベル。
    pub(super) sets: Vec<RowLabel>,
    pub(super) ambient: AmbientId,
    pub(super) source: AmbientSource,
    pub(super) range: TextRange,
    pub(super) name: String,
}

/// 今のrowに足りないもの。診断は並べる分の名前だけを綴るので、エフェクトはIDで持つ。
enum Missing {
    /// 型引数で見分けるエフェクトは、足りないラベルの型引数を綴って2つ目に持つ。エフェクトの名前は、文とソースに足す
    /// 例で綴りが違う。
    Effects(EffectSet, Vec<(EffectId, String)>),
    RowVar(String),
}

impl Missing {
    fn effects(&self) -> EffectSet {
        match self {
            Missing::Effects(effects, _) => effects.clone(),
            Missing::RowVar(_) => EffectSet::default(),
        }
    }

    fn is_empty(&self) -> bool {
        matches!(self, Missing::Effects(effects, _) if effects.is_empty())
    }

    fn without(self, table: &crate::table::Table<'_>, effect: EffectId) -> Missing {
        match self {
            Missing::Effects(effects, sets) => {
                let removed = table.context.collect([effect]);
                Missing::Effects(table.context.without(&effects, &removed), sets)
            }
            Missing::RowVar(_) => self,
        }
    }

    /// `labels`のラベルを除く。ラベルの残らないエフェクトも除く。
    fn without_labels(
        self,
        table: &crate::table::Table<'_>,
        labels: &[(EffectId, String)],
    ) -> Missing {
        let Missing::Effects(effects, mut sets) = self else {
            return self;
        };
        sets.retain(|label| !labels.contains(label));
        let gone = labels
            .iter()
            .map(|&(effect, _)| effect)
            .filter(|&effect| sets.iter().all(|&(own, _)| own != effect));
        let gone = table.context.collect(gone);
        Missing::Effects(table.context.without(&effects, &gone), sets)
    }

    fn quoted<'n>(&self, name: &dyn Fn(EffectId) -> Cow<'n, str>) -> String {
        match self {
            Missing::Effects(effects, sets) => list_names(
                effects
                    .iter()
                    .map(|effect| format!("`{}`", spell(effect, sets, name, "`, `"))),
                ", ",
            ),
            Missing::RowVar(var) => format!("`{var}`"),
        }
    }

    /// rowに書く形。
    fn labels<'n>(&self, name: &dyn Fn(EffectId) -> Cow<'n, str>) -> String {
        match self {
            Missing::Effects(effects, sets) => {
                let labels: Vec<_> = effects
                    .iter()
                    .map(|effect| spell(effect, sets, name, ", "))
                    .collect();
                labels.join(", ")
            }
            Missing::RowVar(var) => var.clone(),
        }
    }
}

/// 開いた領域のセルに触る呼び出しは、その持ち主を渡した`within`か`finish`の中に書く
/// (docs/implementation/diagnostics.mdのE2002)。
fn with_owner_help(
    diagnostic: Diagnostic,
    opened: &[(EffectId, String)],
    names: NamesView<'_>,
) -> Diagnostic {
    let [(effect, args), ..] = opened else {
        return diagnostic;
    };
    let effect = names.effect(*effect);
    diagnostic.with_help(format!(
        "only `within` and `finish` of the region's own `Arena` allow `{effect}{args}`, as in `within a (fn _ -> …)`, and nothing allows it once that arena is closed"
    ))
}

/// 足りないエフェクトの名前。型引数で見分けるエフェクトは、足りないラベルを`separator`でつなぐ。
fn spell<'n>(
    effect: EffectId,
    sets: &[(EffectId, String)],
    name: &dyn Fn(EffectId) -> Cow<'n, str>,
    separator: &str,
) -> String {
    let name = name(effect);
    let labels: Vec<String> = sets
        .iter()
        .filter(|(own, _)| *own == effect)
        .map(|(_, args)| format!("{name}{args}"))
        .collect();
    if labels.is_empty() {
        name.into_owned()
    } else {
        labels.join(separator)
    }
}

impl BodyCheck<'_, '_> {
    /// 診断の文言に書く型。推論の途中で書き出すので、その場で短命の `Exporter` を作る。診断にしか使わない型が表に
    /// 残っても、後の段階はIDで引かないので害はない。表示のための書き出しなので、深い型でも表示に要る節点だけを
    /// 書き出す。
    pub(super) fn show(&mut self, ty: Ty) -> String {
        let names = self.program.names.view(Some(self.function_id.module));
        let id = Exporter::for_text(self.table, self.types, &names).export(ty);
        self.types.display(id, &names).to_string()
    }

    /// `vars`が名前を付けた変数を、その名前で書く型。
    pub(super) fn show_named(&mut self, ty: Ty, vars: &VarNames) -> String {
        let names = self.program.names.view(Some(self.function_id.module));
        let id = Exporter::named(self.table, self.types, vars).export(ty);
        self.types.display(id, &names).to_string()
    }

    pub(super) fn show_label(&mut self, label: &RowLabel) -> String {
        let names = self.program.names.view(Some(self.function_id.module));
        let label = Exporter::for_text(self.table, self.types, &names).label(label);
        label.display(self.types, &names).to_string()
    }

    /// ラベルの型引数の綴り。前に空白を1つずつ置く。
    fn show_label_args(&mut self, label: &RowLabel) -> String {
        let text = self.show_label(label);
        let name = self.names().effect(label.effect);
        text[name.len()..].to_string()
    }

    /// 等式の引数が、シグネチャの矢印より多い。
    pub(super) fn signature_arity_error(&self, param: PatId, index: usize) -> Diagnostic {
        Diagnostic::error(
            codes::TYPE_MISMATCH,
            format!(
                "`{}` has {} but its signature has {}",
                self.function_name(),
                count(self.body.params.len(), "parameter"),
                count(index, "arrow"),
            ),
            Label::new(
                self.file(),
                self.body.pats[param].range,
                "this parameter has no arrow in the signature",
            ),
        )
        .with_secondary(Label::new(
            self.file(),
            self.signature_range(),
            "the signature",
        ))
    }

    /// ラムダの引数が、期待する型の矢印より多い。
    pub(super) fn lambda_arity_error(
        &mut self,
        expected: Ty,
        params: usize,
        param: PatId,
        index: usize,
    ) -> Diagnostic {
        let expected = self.show(expected);
        Diagnostic::error(
            codes::TYPE_MISMATCH,
            format!(
                "this lambda has {} but its expected type `{expected}` has {}",
                count(params, "parameter"),
                count(index, "arrow"),
            ),
            Label::new(
                self.file(),
                self.body.pats[param].range,
                "this parameter has no arrow in the expected type",
            ),
        )
    }

    /// 呼び出しの引数が、呼ばれる側の矢印より多い。
    pub(super) fn call_arity_error(
        &self,
        name: &str,
        index: usize,
        args: usize,
        arg: ExprId,
    ) -> Diagnostic {
        let message = if index == 0 {
            format!("{name} is not a function")
        } else {
            format!(
                "{name} takes {} but {} were given",
                count(index, "argument"),
                args
            )
        };
        Diagnostic::error(
            codes::TYPE_MISMATCH,
            message,
            Label::new(
                self.file(),
                self.body.exprs[arg].range,
                "unexpected argument",
            ),
        )
    }

    /// 呼び出し先のrowを今のrowに含める (docs/spec/types.mdの「推論」)。含められなければ、呼び出し`call`に1度だけ報告す
    /// る。`again`は、本体の後でもう一度見る呼び出しの番号である。
    pub(super) fn include_call_row(
        &mut self,
        row: &Row,
        call: ExprId,
        again: Option<u32>,
        name: &str,
    ) {
        let range = self.body.exprs[call].range;
        // ラベルの型引数の単一化は矢印の線形性の制約を作る。由来がないと、違反しても `solve_scc` が捨ててしまう
        // (docs/implementation/architecture.md)
        let included = self.with_kind_origin(range, KindReason::Unified, |this| {
            let ambient = &this.ambients[this.ambient.0 as usize];
            this.table.include(row, ambient, again)
        });
        if let Err(error) = included
            && self.failed_calls.insert(call)
        {
            self.report_call_row(error, row, range, name);
        }
    }

    /// 呼び出し先のrow `row`が今のrowに含まれないことを、誤り`error`から報告する。
    pub(super) fn report_call_row(
        &mut self,
        error: UnifyError,
        row: &Row,
        range: TextRange,
        name: &str,
    ) {
        let diagnostic = match error {
            UnifyError::MissingEffects(effects) => {
                // 領域の決まっていないラベルは、足りないかがまだ分からない。領域が決まってから確かめる
                let sets = self.table.absent_set_labels(row, self.ambient_row());
                self.missing_effects.push(MissingEffects {
                    effects,
                    sets,
                    ambient: self.ambient,
                    source: self.ambient_source.clone(),
                    range,
                    name: name.to_string(),
                });
                return;
            }
            UnifyError::MissingRowVar(var) => {
                self.missing_from_row(Missing::RowVar(var), &[], &[], range, name)
            }
            UnifyError::EffectArgs { left, right } => {
                // 呼び出し先のrowが左辺である(`Table::include`)
                self.mismatched_effects.push(left.effect);
                let found = self.show_label(&left);
                let allowed = self.show_label(&right);
                let diagnostic = Diagnostic::error(
                    codes::TYPE_MISMATCH,
                    format!("{name} performs `{found}`, but the row allows `{allowed}`"),
                    Label::new(self.file(), range, format!("this call performs `{found}`")),
                )
                .with_note("the type arguments of an effect must match those in the row");
                self.region_labels(diagnostic, &[], &[&left, &right])
            }
            // ラベルの型引数を通して、row 変数や型変数が自分自身の中に現れる
            UnifyError::Occurs => Diagnostic::error(
                codes::INFINITE_TYPE,
                "this expression would have an infinite type",
                Label::new(self.file(), range, "infinite type"),
            ),
            UnifyError::Grows(effects) => {
                let names = self.names();
                let added = list_names(
                    (effects.iter()).map(|effect| format!("`{}`", names.effect(effect))),
                    ", ",
                );
                Diagnostic::error(
                    codes::INFINITE_TYPE,
                    format!("the row grows without end: every call adds {added}"),
                    Label::new(self.file(), range, format!("this call adds {added}")),
                )
            }
            // `include`はrigidなrow変数を束縛しない。型引数の単一化の失敗は`EffectArgs`か`Occurs`になるので、
            // `Mismatch`は起きない
            UnifyError::Mismatch => unreachable!(
                "including a row reports only missing effects, a missing row variable, effect arguments, an infinite type or a row that grows"
            ),
        };
        self.diagnostics.push(diagnostic);
    }

    /// 足りないエフェクトを報告する。型引数の不一致を報告したエフェクトは、本体のどこで足りなくても除く
    /// (docs/spec/diagnostics.mdの「連鎖する診断の抑止」)。同じエフェクトのラベルが足りないことは、名前を1回書けば
    /// 伝わる。有限の解のない呼び出しの輪では、上限まで足したラベルが並ぶので、名前を重ねると読みにくい
    /// (docs/spec/types.mdの「呼び出しの包含を解く」)。
    pub(super) fn report_missing_effects(&mut self) {
        let mismatched = self
            .table
            .context
            .collect(self.mismatched_effects.iter().copied());
        for mut missing in std::mem::take(&mut self.missing_effects) {
            missing.effects = self.table.context.without(&missing.effects, &mismatched);
            if missing.effects.is_empty() {
                continue;
            }
            // 1つの診断に並ぶ領域は、シグネチャのもの、開いた順の開いた領域の順に書く
            let opened = |label: &RowLabel| self.opening(label.args[0]);
            missing.sets.sort_by_cached_key(opened);
            let spelled = missing
                .sets
                .iter()
                .map(|label| (label.effect, self.show_label_args(label)))
                .collect();
            let opened = self.opened_regions(&missing.sets);
            let chosen = self.caller_regions(&missing.sets);
            let diagnostic = self.with_ambient(missing.ambient, missing.source, |this| {
                let effects = Missing::Effects(missing.effects, spelled);
                this.missing_from_row(effects, &opened, &chosen, missing.range, &missing.name)
            });
            let labels: Vec<&RowLabel> = missing.sets.iter().collect();
            let diagnostic = self.region_labels(diagnostic, &[], &labels);
            self.diagnostics.push(diagnostic);
        }
    }

    /// 足りないラベルのうち、本体のパターンが開いた領域のもの。その名前はシグネチャに書けない。
    fn opened_regions(&mut self, labels: &[RowLabel]) -> Vec<(EffectId, String)> {
        let opened: Vec<&RowLabel> = labels
            .iter()
            .filter(|label| label.args.iter().any(|&region| self.is_opened(region)))
            .collect();
        opened
            .into_iter()
            .map(|label| (label.effect, self.show_label_args(label)))
            .collect()
    }

    /// 足りないラベルのうち、呼び出し側が選ぶ領域のもの。シグネチャのコールバックの引数だけが領域のセルを述べるなら、
    /// 本体はその領域のセルを1つも持たず、rowにラベルを足してもコールバックを呼べない。
    fn caller_regions(&mut self, labels: &[RowLabel]) -> Vec<(EffectId, String)> {
        let Some(signature) = &self.function.signature else {
            return Vec::new();
        };
        let types = &signature.types;
        let mut callback = Vec::new();
        let mut held = Vec::new();
        let mut spine = signature.ty;
        while let TypeRefKind::Fn { param, ret, .. } = &types[spine].kind {
            let mut inner = *param;
            if !matches!(types[inner].kind, TypeRefKind::Fn { .. }) {
                eml_hir::visit_type_vars(types, inner, &mut |var| held.push(var));
            }
            while let TypeRefKind::Fn { param, ret, .. } = &types[inner].kind {
                eml_hir::visit_type_vars(types, *param, &mut |var| callback.push(var));
                inner = *ret;
            }
            spine = *ret;
        }
        let vars = self.rigids.vars();
        let chosen: Vec<&RowLabel> = labels
            .iter()
            .filter(|label| {
                label.args.first().is_some_and(|&arg| {
                    let &TyShape::Rigid(region) = self.table.shape(arg) else {
                        return false;
                    };
                    let is =
                        |var: &eml_hir::TypeVarId| vars[super::constraints::index(*var)] == region;
                    callback.iter().any(is) && !held.iter().any(is)
                })
            })
            .collect();
        chosen
            .into_iter()
            .map(|label| (label.effect, self.show_label_args(label)))
            .collect()
    }

    /// `module`のソースに書くエフェクトの綴り。書ける綴りがなければ表示名にする。
    fn written(&self, module: eml_hir::ModuleId, effect: EffectId) -> Cow<'_, str> {
        let program = self.program;
        program
            .names
            .written_effect(module, effect, &program[effect].name)
            .map_or_else(|| self.names().effect(effect), Cow::Borrowed)
    }

    /// 今のrowに足りないエフェクトのE2002 (入力ではE2015)。`opened`はシグネチャに書けない領域の、`chosen`は呼び出し側が
    /// 選ぶ領域のラベルで、どちらもrowに足しても直らない。
    fn missing_from_row(
        &mut self,
        missing: Missing,
        opened: &[(EffectId, String)],
        chosen: &[(EffectId, String)],
        range: TextRange,
        name: &str,
    ) -> Diagnostic {
        let names = self.names();
        let quoted = missing.quoted(&|effect| names.effect(effect));
        let kept = missing
            .without_labels(self.table, opened)
            .without_labels(self.table, chosen);
        let added = self.labels_to_add(kept);
        // rowを直すソースは、クラスのメソッドならクラスのモジュールにある
        let module = match (&self.ambient_source, self.function.kind) {
            (
                AmbientSource::Signature,
                FunctionKind::InstanceMethod(_, method) | FunctionKind::DefaultMethod(method),
            ) => self.program[method].class.module,
            _ => self.function_id.module,
        };
        let written = |effect| self.written(module, effect);
        let added_quoted = added.quoted(&written);
        // 書ける綴りでない表示名と、文に書ききれない並びは、helpの例にもfixにも挿さない
        // (docs/implementation/diagnostics.mdのE2002)
        let insertable =
            added.effects().distinct() <= LISTED_NAMES && self.writable(module, &added.effects());
        let example = |text: &dyn Fn(String) -> String| {
            if insertable {
                format!(", as in {}", text(added.labels(&written)))
            } else {
                String::new()
            }
        };
        let file = self.file();
        match &self.ambient_source {
            AmbientSource::Signature => {
                let function = &self.function_name();
                let method = match self.function.kind {
                    FunctionKind::InstanceMethod(_, method)
                    | FunctionKind::DefaultMethod(method) => Some(&self.program[method]),
                    FunctionKind::Defined
                    | FunctionKind::Extern(_)
                    | FunctionKind::C(_)
                    | FunctionKind::Input(_) => None,
                };
                let help = match method {
                    _ if added.is_empty() => None,
                    // メソッドのシグネチャはクラスが決めるので、`()` を取る関数に変えられない。クラスの row が
                    // エフェクトを許す矢印まで引数を書けば、本体の row がその矢印の row になる。そのような矢印がなければ、
                    // 直す先はクラスのシグネチャである。標準ライブラリのクラスは書き換えられず、矢印のないメソッドには
                    // row がないので、help を出さない
                    Some(method) => {
                        let arrow = allowing_arrow(
                            self.table.context,
                            &method.signature,
                            self.body.params.len(),
                            &added,
                        );
                        match arrow {
                            Some(arrow) => {
                                let count = arrow + 1;
                                let noun = if count == 1 { "parameter" } else { "parameters" };
                                Some(format!(
                                    "define `{}` with {count} {noun}, so that it performs {added_quoted} when it is called",
                                    method.name
                                ))
                            }
                            None if self.program.origin(method.class.module).is_builtin() => {
                                let class = self.names().class(method.class);
                                Some(if added.effects().iter().eq([self.program.panic()]) {
                                    format!("methods of `{class}` cannot perform {added_quoted}; catch it inside the body with `try_panic`")
                                } else {
                                    format!("methods of `{class}` cannot perform {added_quoted}")
                                })
                            }
                            None => (method.signature.arity() > 0).then(|| {
                                format!(
                                    "the signature of `{}` comes from the class `{}`; add {added_quoted} to its row there{}",
                                    method.name,
                                    self.names().class(method.class),
                                    example(&|labels| format!("`-> <{labels}> ...`"))
                                )
                            }),
                        }
                    }
                    // 引数のない関数は矢印を持たず、row を足す先がない。`()` を取る関数にする規則を案内する
                    // (docs/spec/declarations.md)
                    None if self.body.params.is_empty() => Some(format!(
                        "`{function}` takes no parameters, so it cannot perform {added_quoted}; make it a function taking `()`{}",
                        example(&|labels| format!(
                            "`{function} : Unit -> <{labels}> ...` with `{function} () = ...`"
                        ))
                    )),
                    None => Some(format!(
                        "add {added_quoted} to the row of the signature of `{function}`{}",
                        example(&|labels| format!("`-> <{labels}> ...`"))
                    )),
                };
                let secondary = match method {
                    Some(method) => format!(
                        "the class `{}` fixes the row of `{}`",
                        self.names().class(method.class),
                        method.name
                    ),
                    None => "the row of this signature does not include it".to_string(),
                };
                let diagnostic = Diagnostic::error(
                    codes::EFFECT_NOT_IN_ROW,
                    format!(
                        "{name} performs {quoted}, which the signature of `{function}` does not allow"
                    ),
                    Label::new(self.file(), range, format!("this call performs {quoted}")),
                )
                .with_secondary(Label::new(
                    self.file(),
                    self.body_arrow_range(),
                    secondary,
                ));
                let diagnostic = match help {
                    Some(help) => diagnostic.with_help(help),
                    None => diagnostic,
                };
                let diagnostic = with_owner_help(diagnostic, opened, names);
                let diagnostic = match chosen {
                    [(effect, args), ..] => {
                        let args = args.trim_start();
                        let effect = names.effect(*effect);
                        diagnostic.with_help(format!(
                            "the caller of `{function}` chooses `{args}`, and only a callback mentions a cell of it, so no arena opened here can allow `{effect} {args}`; let the caller open the region and pass the value that holds its cells"
                        ))
                    }
                    [] => diagnostic,
                };
                // メソッドのシグネチャはクラスのものなので、本体の側では直せない。row変数は書く場所が違うので、
                // エフェクトにだけfixを付ける
                let edit = (method.is_none() && insertable)
                    .then(|| self.row_edit(&added.effects()))
                    .flatten();
                match edit {
                    Some(edit) => diagnostic.with_fix(
                        format!("add {added_quoted} to the signature of `{function}`"),
                        vec![edit],
                    ),
                    None => diagnostic,
                }
            }
            AmbientSource::Input => {
                // `std.Async`を読み込んでいれば、入力は`Async`も行える (docs/spec/types.mdの「REPL の入力」)
                let allowed = if self.program.async_effect().is_some() {
                    "`IO`, `Panic` and `Async`"
                } else {
                    "`IO` and `Panic`"
                };
                let diagnostic = Diagnostic::error(
                    codes::INPUT_EFFECT,
                    format!("{name} performs {quoted}, but an input may perform only {allowed}"),
                    Label::new(file, range, format!("this call performs {quoted}")),
                );
                // `Heap`は操作を持たず、`within`と`finish`だけが取り除く (docs/spec/effects.mdの「組み込みの`Heap`」)。入力には
                // シグネチャがないので、決まっている領域はどれも入力が開いたもので、`added`には残らない
                let diagnostic = if opened.is_empty() {
                    diagnostic
                } else {
                    diagnostic.with_help(
                        "`Heap` cannot be handled; use the cells inside `within` or `finish` of their `Arena`, as in `finish a (fn r -> …)`",
                    )
                };
                if added.is_empty() {
                    return diagnostic;
                }
                diagnostic.with_help(format!(
                    "handle {} inside the input, as in `handle … with …`",
                    added.quoted(&|effect| names.effect(effect))
                ))
            }
            AmbientSource::Lambda(origin) => {
                let diagnostic = Diagnostic::error(
                    codes::EFFECT_NOT_IN_ROW,
                    format!("{name} performs {quoted}, which this lambda does not allow"),
                    Label::new(file, range, format!("this call performs {quoted}")),
                );
                // ラムダの row を決めた場所を secondary にする (docs/implementation/diagnostics.md の E2002)
                let diagnostic = with_owner_help(diagnostic, opened, names);
                match origin {
                    Origin::Argument {
                        callee,
                        name: callee_name,
                        index,
                    } => diagnostic.with_secondary(Label::new(
                        file,
                        self.body.exprs[*callee].range,
                        format!("argument {} of {callee_name} does not allow it", index + 1),
                    )),
                    Origin::Field { ctor, field } => {
                        let (file, range, text) = self.field_origin(*ctor, *field);
                        diagnostic.with_secondary(Label::new(
                            file,
                            range,
                            format!("{text} does not allow it"),
                        ))
                    }
                    Origin::Annotation(annotation) => diagnostic.with_secondary(Label::new(
                        file,
                        *annotation,
                        "this annotation does not allow it",
                    )),
                    Origin::Return => diagnostic.with_secondary(Label::new(
                        file,
                        self.signature_range(),
                        format!(
                            "the signature of `{}` does not allow it",
                            self.function_name()
                        ),
                    )),
                    _ => diagnostic,
                }
            }
        }
    }

    /// helpとfixで足すラベル。足りないラベルから、すでに`Async`を持つ`main`か入力のrowに
    /// 足りない`Async`を除く。`main`のrowに`Async`は高々1回しか書けず、入力のrowはすでに`Async`を1つ許すので、
    /// 2つ目を足しても誤りは直らない (docs/spec/types.mdの「推論」と「REPL の入力」)。
    fn labels_to_add(&self, missing: Missing) -> Missing {
        let once = match self.ambient_source {
            AmbientSource::Signature => self.program.main() == Some(self.function_id),
            AmbientSource::Input => true,
            AmbientSource::Lambda(_) => false,
        };
        let repeated = self.program.async_effect().filter(|&effect| {
            let ambient = self.table.resolve_row(self.ambient_row());
            let context = self.table.context;
            once && context.contains(&missing.effects(), effect)
                && context.contains(ambient.effects(), effect)
        });
        match repeated {
            Some(effect) => missing.without(self.table, effect),
            None => missing,
        }
    }

    /// どのエフェクトも、`module`のソースに書ける綴りを持つか。書けない表示名は、helpの例とfixに挿さない
    /// (docs/implementation/diagnostics.mdのE2002)。
    fn writable(&self, module: eml_hir::ModuleId, effects: &EffectSet) -> bool {
        let (names, program) = (&self.program.names, self.program);
        effects.iter().all(|effect| {
            names
                .written_effect(module, effect, &program[effect].name)
                .is_some()
        })
    }

    /// 本体のrowを持つ矢印のrowに`effects`のラベルを足す編集 (docs/implementation/diagnostics.mdのE2002)。書いた
    /// rowがあれば`>`か`|`の前に、なければ`->`の後ろに`<…> `を入れる。矢印のない本体と、型引数かrowの引数を
    /// 持つエフェクトと、表示名が宣言の名前と違うエフェクトには作らない。
    fn row_edit(&self, effects: &EffectSet) -> Option<TextEdit> {
        let parameterized = |effect: EffectId| {
            let generics = &self.program[effect].generics;
            !generics.type_vars().is_empty() || !generics.row_vars().is_empty()
        };
        if effects.is_empty() || effects.iter().any(parameterized) {
            return None;
        }
        let labels: Vec<String> = effects
            .iter()
            .map(|effect| self.written(self.function_id.module, effect).into_owned())
            .collect();
        let labels = labels.join(", ");
        let signature = self.function.signature.as_ref()?;
        let arrow = self.body_arrow()?;
        let TypeRefKind::Fn { param, row, .. } = &signature.types[arrow].kind else {
            return None;
        };
        let text = self.files.text(self.file);
        let (at, replacement) = match row {
            RowRef::Closed {
                labels: listed,
                range,
            } => {
                let written = text.get(std::ops::Range::<usize>::from(*range))?;
                if !written.ends_with('>') {
                    return None;
                }
                let separator = if listed.effects.is_empty() { "" } else { ", " };
                (usize::from(range.end()) - 1, format!("{separator}{labels}"))
            }
            // 末尾の row 変数の前に置く。`<e>` には `|` がないので、`<` の直後に `Panic | ` と書く
            RowRef::Open { range, .. } => {
                let written = text.get(std::ops::Range::<usize>::from(*range))?;
                match written.rfind('|') {
                    Some(bar) => (
                        usize::from(range.start()) + written[..bar].trim_end().len(),
                        format!(", {labels}"),
                    ),
                    None if written.starts_with('<') => {
                        (usize::from(range.start()) + 1, format!("{labels} | "))
                    }
                    None => return None,
                }
            }
            // 括弧の中の型の範囲は括弧を含まないので、戻り値の型の位置からは書けない。引数の型の後ろで最初の `->` を探す
            RowRef::Omitted => {
                let from = usize::from(signature.types[*param].range.end());
                let to = usize::from(signature.types[arrow].range.end());
                let after = from + text.get(from..to)?.find("->")? + 2;
                let spaces = text[after..].len() - text[after..].trim_start_matches(' ').len();
                (after + spaces, format!("<{labels}> "))
            }
            RowRef::Error => return None,
        };
        let at = TextSize::try_from(at).ok()?;
        Some(TextEdit {
            file: self.file,
            range: TextRange::empty(at),
            replacement,
        })
    }

    /// フィールドの宣言の名前の位置と、「field `name` of `Person`」の言い方。期待する型は宣言に書いてあるので、別の
    /// モジュールの宣言でもそこを指す。
    fn field_origin(&self, ctor: ConstructorId, field: u32) -> (FileId, TextRange, String) {
        let constructor = &self.program[ctor];
        let declared = &constructor
            .field_names
            .as_ref()
            .expect("a record has named fields")[field as usize];
        let file = self.program.file(ctor.module);
        let text = format!(
            "field `{}` of `{}`",
            declared.name,
            self.names().constructor(ctor)
        );
        (file, declared.range, text)
    }

    pub(super) fn mismatch(&mut self, range: TextRange, expected: Ty, found: Ty, origin: &Origin) {
        let file = self.file();
        let tys = [expected, found];
        let expected = self.show(expected);
        let found = self.show(found);
        // 注記の Prelude の型も、同じ名前のユーザーの型と区別できるよう表示名で書く
        let names = self.names();
        let unit = names.unit();
        let bool = names.ty(self.program.lang.bool);
        let mut diagnostic = Diagnostic::error(
            codes::TYPE_MISMATCH,
            "mismatched types",
            Label::new(
                file,
                range,
                format!("expected `{expected}`, found `{found}`"),
            ),
        );
        diagnostic = match origin {
            Origin::Argument {
                callee,
                name,
                index,
            } => diagnostic.with_secondary(Label::new(
                file,
                self.body.exprs[*callee].range,
                format!("argument {} of {name}", index + 1),
            )),
            Origin::Field { ctor, field } => {
                let (file, range, text) = self.field_origin(*ctor, *field);
                diagnostic.with_secondary(Label::new(file, range, text))
            }
            Origin::Return => diagnostic.with_secondary(Label::new(
                file,
                self.signature_range(),
                format!(
                    "expected because of the signature of `{}`",
                    self.function_name()
                ),
            )),
            Origin::Annotation(annotation) => diagnostic.with_secondary(Label::new(
                file,
                *annotation,
                "expected because of this annotation",
            )),
            Origin::CommandSpread(hole) => {
                let string = names.ty(self.program.extern_type(ExternType::String));
                diagnostic.with_secondary(Label::new(
                    file,
                    *hole,
                    format!("a spread takes a `List {string}`"),
                ))
            }
            Origin::CommandHole => {
                let string = names.ty(self.program.extern_type(ExternType::String));
                diagnostic.with_note(format!(
                    "a hole in a command literal must have type `{string}`; write `\\{{show e}}`, or `\\{{..xs}}` to spread a `List {string}`"
                ))
            }
            Origin::IfCondition => {
                diagnostic.with_note(format!("the condition of `if` must have type `{bool}`"))
            }
            Origin::Guard => {
                diagnostic.with_note(format!("the guard of an arm must have type `{bool}`"))
            }
            Origin::IfBranches(then_branch) => diagnostic.with_secondary(Label::new(
                file,
                *then_branch,
                "the `then` branch has this type",
            )),
            Origin::MatchArms(first) => diagnostic.with_secondary(Label::new(
                file,
                *first,
                "the first arm has this type",
            )),
            Origin::ListElements(first) => diagnostic.with_secondary(Label::new(
                file,
                *first,
                "the first element has this type",
            )),
            Origin::ConstructorPattern { constructor, ty } => {
                diagnostic.with_note(format!("`{constructor}` is a constructor of `{ty}`"))
            }
            Origin::TuplePattern(elements) => diagnostic.with_note(format!(
                "this pattern matches a tuple of {elements} elements"
            )),
            Origin::LiteralPattern => diagnostic
                .with_note("a literal pattern matches only values of the type of the literal"),
            Origin::IfWithoutElse => {
                diagnostic.with_note(format!("an `if` without `else` must have type `{unit}`"))
            }
            Origin::Statement => diagnostic
                .with_note(format!(
                "a statement that is not the last one in a block must have type `{unit}`"
            )),
            Origin::UnitPattern => {
                diagnostic.with_note(format!("the pattern `()` matches only `{unit}`"))
            }
            Origin::HandlerClause => diagnostic.with_note(
                "each clause of a handler must have the type of the whole `handle` expression",
            ),
            Origin::FnClauseBody { op, stateful: false } => diagnostic.with_note(format!(
                "the `fn` clause for `{op}` must return the result type of `{op}`"
            )),
            Origin::FnClauseBody { op, stateful: true } => diagnostic.with_note(format!(
                "the `fn` clause for `{op}` must return a pair of the result of `{op}` and the next state"
            )),
            Origin::LambdaParameter => diagnostic.with_note(
                "an annotated lambda parameter must have the parameter type the lambda is expected to have",
            ),
            Origin::OrAlternative { name, first } => diagnostic.with_secondary(Label::new(
                file,
                *first,
                format!("`{name}` has type `{expected}` in the first alternative"),
            )),
            Origin::AnnotatedPattern => diagnostic
                .with_note("an annotated pattern must have the type of the value it matches"),
            Origin::LambdaBody => diagnostic.with_note(
                "the body of a lambda must have the return type the lambda is expected to have",
            ),
            Origin::VarType { name, decl } => diagnostic.with_secondary(Label::new(
                file,
                *decl,
                format!("the type of `{name}` comes from here"),
            )),
            Origin::IndexBase => diagnostic.with_note(
                "only an `Array` value can be indexed; keep a `MutArray` in a `var` variable to index it",
            ),
            Origin::IndexedVar { name, decl, write } => diagnostic
                .with_secondary(Label::new(
                    file,
                    *decl,
                    format!("the type of `{name}` comes from here"),
                ))
                .with_note(if *write {
                    "only a `var` variable that holds a `MutArray` can be written by index"
                } else {
                    "only a `var` variable that holds an `Array` or a `MutArray` can be indexed"
                }),
            Origin::Index => {
                let int = names.ty(self.program.extern_type(ExternType::Int));
                diagnostic.with_note(format!("an index must have type `{int}`"))
            }
            Origin::Inferred => diagnostic,
        };
        let mut diagnostic = self.region_labels(diagnostic, &tys, &[]);
        if tys.iter().any(|&ty| self.table.has_empty_region(ty)) {
            diagnostic = diagnostic.with_note(
                "`_` is a region that nothing decided where the value was bound, and no cell is in it",
            );
        }
        if let &Origin::Argument { callee, index, .. } = origin
            && let Some(ctor) = self.opening_of(tys, callee, index)
        {
            diagnostic = diagnostic.with_help(format!(
                "`{found}` hides its region; open it with a pattern first, as in `let {ctor} … = …`"
            ));
        }
        if matches!(origin, Origin::Return) && self.leaves_opening(tys) {
            diagnostic = diagnostic.with_help(super::heap::KEEP_WITH_ARENA);
        }
        if let Some(note) = self
            .not_an_alias(tys)
            .or_else(|| self.not_an_alias([tys[1], tys[0]]))
        {
            diagnostic = diagnostic.with_note(note);
        }
        self.diagnostics.push(diagnostic);
    }

    /// `data Id = Int`を型の別名のつもりで書いたとき、`Int`がコンストラクタの宣言になることを知らせるnote
    /// (docs/spec/declarations.mdの「`data` と `type`」)。
    fn not_an_alias(&self, [declared, meant]: [Ty; 2]) -> Option<String> {
        let (TyShape::Con(id, ..), TyShape::Con(other, ..)) =
            (self.table.shape(declared), self.table.shape(meant))
        else {
            return None;
        };
        if id.module != self.function_id.module {
            return None;
        }
        let TypeDefKind::Data { constructors } = &self.program[*id].kind else {
            return None;
        };
        let [ctor] = constructors[..] else {
            return None;
        };
        let name = &self.program[*other].name;
        // `data Row = Row Int`は型とコンストラクタを同じ名前にするふつうの書き方で、別名のつもりではない
        (self.program[ctor].name == *name && self.program[*id].name != *name).then(|| {
            let ty = self.names().ty(*id);
            format!("the declaration of `{ty}` makes a constructor `{name}`; it does not make `{ty}` another name of the type `{name}`")
        })
    }
}

/// 診断の文で呼ばれる側を指す言い方。名前で呼んだときはその名前をコードとして引用し、名前のない式は
/// 地の文の `this expression` にする。名前のない式を引用符で囲むと、そういう名前があるように読めてしまうため。
pub(super) fn callee_subject(program: &Program, body: &Body, callee: ExprId) -> String {
    let name = match &body.exprs[callee].kind {
        ExprKind::Path(Res::Item(item)) => program.value_name(*item),
        ExprKind::Path(Res::Local(local)) => body.locals[*local].name.as_str(),
        _ => return "this expression".to_string(),
    };
    format!("`{name}`")
}

const LINEAR_NOTE: &str = "linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once";

/// 捨てたフィールドの E3004。射影の help は分解のパターンを示すが、セクションの隠れた引数は分解を書けないので
/// help を付けない (docs/spec/records.md の「線形性の規則」)。
fn discarded_field(file: FileId, range: TextRange, name: &str, site: DiscardSite) -> Diagnostic {
    let (message, label, help) = match site {
        DiscardSite::Pattern => (
            format!("the field `{name}` is discarded, but it holds a linear value"),
            format!("this pattern leaves out `{name}`"),
            Some(format!(
                "bind `{name}` in the pattern and pass it to `drop`"
            )),
        ),
        DiscardSite::Projection { tuple, section } => {
            let (field, help) = if tuple {
                (
                    format!("the element `{name}`"),
                    format!(
                        "take the tuple apart with a pattern and pass element `{name}` to `drop`"
                    ),
                )
            } else {
                (
                    format!("the field `{name}`"),
                    format!(
                        "take the value apart with a record pattern and pass `{name}` to `drop`"
                    ),
                )
            };
            (
                format!("{field} is discarded, but it holds a linear value"),
                format!("this projection leaves {field} behind"),
                (!section).then_some(help),
            )
        }
        DiscardSite::Update => (
            format!(
                "the old value of the field `{name}` is discarded, but it holds a linear value"
            ),
            format!("this update overwrites `{name}`"),
            Some(format!(
                "take the old `{name}` out with a record pattern and pass it to `drop`"
            )),
        ),
    };
    let diagnostic = Diagnostic::error(
        codes::LINEAR_VALUE_DISCARDED,
        message,
        Label::new(file, range, label),
    )
    .with_note(LINEAR_NOTE);
    match help {
        Some(help) => diagnostic.with_help(help),
        None => diagnostic,
    }
}

/// 線形な値の誤った使い方。破れた Kind の制約の由来から番号と指す場所を決める (docs/implementation/diagnostics.md の
/// 「線形性の診断」)。表に当たらない由来 (受け渡し、単一化、捕獲、操作の型が節に求める制約) は E3001 にする。
pub(super) fn linear_misuse(
    program: &Program,
    files: &SourceFiles,
    types: &TypeStore,
    losing: &FxHashSet<Span>,
    origin: &KindOrigin,
) -> Diagnostic {
    let file = origin.span.file;
    let range = origin.span.range;
    // 主のラベルは由来の位置にあるので、そのファイルのモジュールから綴る (docs/spec/modules.mdの「名前の解決」)
    let names = program.names.view(program.module_of(file));
    match &origin.reason {
        KindReason::CarriedAcross {
            value,
            multi,
            call,
        } => carried_across(program, origin.span, value, *multi, call),
        KindReason::CarriedThrough { name, inner } => {
            carried_through(origin.span, name, inner.as_ref())
        }
        KindReason::UsedMoreThanOnce {
            name,
            first,
            second,
        } => {
            let diagnostic = Diagnostic::error(
                codes::LINEAR_VALUE_USED_TWICE,
                format!("`{name}` must be used exactly once, but it is used more than once"),
                Label::new(file, *second, "used again here"),
            )
            .with_secondary(Label::new(file, *first, "first used here"))
            .with_note(LINEAR_NOTE);
            let lambda = Span {
                file,
                range: *first,
            };
            if !losing.contains(&origin.span) || !losing.contains(&lambda) {
                return diagnostic;
            }
            diagnostic.with_help(format!(
                "a failure inside this lambda frees the arena of `{name}`; to keep it, catch the failure inside `within` and return the arena together with the result"
            ))
        }
        KindReason::NotUsed { name, path, fix } => {
            let mut help = format!("pass `{name}` to `drop`");
            let (how, label) = match path {
                UnusedPath::Branch(range) => (
                    "some paths do not use it",
                    Label::new(file, *range, format!("this branch does not use `{name}`")),
                ),
                UnusedPath::NoElse(range) => (
                    "some paths do not use it",
                    Label::new(
                        file,
                        *range,
                        format!("the omitted `else` does not use `{name}`"),
                    ),
                ),
                UnusedPath::ScopeEnd(range) => (
                    "it is not used",
                    Label::new(
                        file,
                        *range,
                        format!("`{name}` is not used before the end of this scope"),
                    ),
                ),
                // スコープの終わりでは、`x` はもう隠した側の変数を指すので、隠す前に捨てるよう伝える
                UnusedPath::Shadowed(range) => {
                    help.push_str(" before it is shadowed");
                    (
                        "it is not used",
                        Label::new(file, *range, format!("`{name}` is shadowed here")),
                    )
                }
            };
            let diagnostic = Diagnostic::error(
                codes::LINEAR_VALUE_NOT_CONSUMED,
                format!("`{name}` must be used exactly once, but {how}"),
                Label::new(file, range, format!("`{name}` is bound here")),
            )
            .with_secondary(label)
            .with_note(LINEAR_NOTE)
            .with_help(help);
            match fix.and_then(|offset| Some((offset, line_indent(files, file, offset)?))) {
                Some((offset, indent)) => diagnostic.with_fix(
                    format!("insert `drop {name}`"),
                    vec![TextEdit {
                        file,
                        range: TextRange::empty(offset),
                        replacement: format!("drop {name}\n{indent}"),
                    }],
                ),
                None => diagnostic,
            }
        }
        KindReason::Discarded => Diagnostic::error(
            codes::LINEAR_VALUE_DISCARDED,
            "a linear value cannot be discarded with `_`",
            Label::new(file, range, "this pattern discards it"),
        )
        .with_note(LINEAR_NOTE)
        .with_help("bind it to a name and pass the name to `drop`"),
        KindReason::DiscardedField { name, site } => discarded_field(file, range, name, *site),
        // `return` の節の本体は作れないので、fix は付けない
        KindReason::OmittedReturn { ty } => Diagnostic::error(
            codes::LINEAR_VALUE_DISCARDED,
            "the state of this handler is discarded by the omitted `return` clause",
            Label::new(
                file,
                range,
                format!(
                    "this state has a linear type `{}`",
                    types.display(*ty, &names)
                ),
            ),
        )
        .with_note(LINEAR_NOTE)
        .with_help(
            "write a `return` clause that takes the state, such as `| return x st -> ...`, and consume the state there",
        ),
        KindReason::ContinuationNotUsed { name, clause } => Diagnostic::error(
            codes::CONTINUATION_NOT_HANDLED,
            format!("the continuation `{name}` of a `once` operation must be called or dropped"),
            Label::new(file, *clause, "this clause"),
        )
        .with_secondary(Label::new(
            file,
            range,
            format!("`{name}` is bound here"),
        ))
        .with_note(LINEAR_NOTE)
        .with_help(format!("call `{name}` or `drop {name}` on every path")),
        KindReason::CapturedByClause(name) => misused(
            origin,
            format!("`{name}` must be used exactly once, but an operation clause captures it"),
            format!("`{name}` is bound here"),
        )
        .with_note("an operation clause runs each time its operation is performed"),
        KindReason::CapturedByLambda => misused(
            origin,
            "a lambda that captures a linear value is used where it may be called any number of times"
                .to_string(),
            "this lambda".to_string(),
        ),
        KindReason::RecursiveLocal {
            name,
            callee,
            member,
        } => {
            let diagnostic = misused(
                origin,
                "a recursive local function cannot capture a linear value".to_string(),
                format!(
                    "`{name}` refers to `{callee}` here, so it may be called any number of times"
                ),
            );
            match member {
                Some((member, binding)) => diagnostic.with_secondary(Label::new(
                    file,
                    *binding,
                    format!("`{member}` is in this recursive group and captures a linear value"),
                )),
                None => diagnostic,
            }
            .with_note("pass linear values to a recursive local function as arguments")
        }
        KindReason::Passed(name) => misused(
            origin,
            format!(
                "a linear value is passed to `{name}`, which may use it more than once or not at all"
            ),
            format!("`{name}` is used here"),
        ),
        KindReason::OperationType { name, side, lambda } => {
            let diagnostic = misused(
                origin,
                format!(
                    "a linear value is used where the type of `{name}` requires a value that may be used any number of times"
                ),
                format!("this clause handles `{name}`"),
            );
            match lambda {
                Some(lambda) => diagnostic.with_secondary(Label::new(
                    file,
                    *lambda,
                    "this lambda captures a linear value",
                )),
                None => diagnostic,
            }
        }
        .with_note(match side {
            OperationSide::Argument => format!(
                "the arguments of `{name}` may be used any number of times, so the clause cannot treat them as linear values"
            ),
            OperationSide::Result => format!(
                "the code that performs `{name}` may call the functions in its result any number of times"
            ),
        }),
        KindReason::Unified => misused(
            origin,
            "a linear value is used where an unrestricted value is expected".to_string(),
            "this expression".to_string(),
        ),
        KindReason::VarValue { name, ty, .. } => Diagnostic::error(
            codes::VAR_KIND,
            format!(
                "the variable `{name}` has the linear type `{}`",
                types.display(*ty, &names)
            ),
            Label::new(
                file,
                range,
                "a `var` variable must be unrestricted or a `MutArray`",
            ),
        )
        .with_note(
            "reading a `var` variable copies its value, so only a `MutArray` variable can hold a linear value",
        )
        .with_help(format!(
            "bind the value with `let` and pass `{name}` on instead of keeping it in a `var` variable"
        )),
        KindReason::VarTakenTwice {
            name,
            first,
            second,
        } => Diagnostic::error(
            codes::LINEAR_VALUE_USED_TWICE,
            format!("the array variable `{name}` is taken twice on this path"),
            Label::new(file, *second, "taken again here"),
        )
        .with_secondary(Label::new(file, *first, "first taken here"))
        .with_note(VAR_TAKE_NOTE),
        KindReason::VarNotTaken { name, path } => {
            let (how, label) = match *path {
                UntakenPath::Branch(range) => (
                    "on some paths",
                    Label::new(file, range, format!("this branch does not take `{name}`")),
                ),
                UntakenPath::NoElse(range) => (
                    "on some paths",
                    Label::new(
                        file,
                        range,
                        format!("the omitted `else` does not take `{name}`"),
                    ),
                ),
                UntakenPath::Last(range) => (
                    "on this path",
                    Label::new(
                        file,
                        range,
                        format!("this last expression does not take `{name}`"),
                    ),
                ),
                UntakenPath::NoLast(range) => (
                    "on this path",
                    Label::new(
                        file,
                        range,
                        "the block ends with a statement, so it has no last expression",
                    ),
                ),
            };
            Diagnostic::error(
                codes::LINEAR_VALUE_NOT_CONSUMED,
                format!("the array variable `{name}` is not taken {how}"),
                Label::new(file, range, format!("`{name}` is declared here")),
            )
            .with_secondary(label)
            .with_note(VAR_TAKE_NOTE)
            .with_help(format!(
                "end the block with an expression that takes `{name}`, such as `MutArray.freeze {name}` or `drop {name}`"
            ))
        }
        KindReason::ArrayVarMisused { name, decl, misuse } => {
            let (message, label, note, help) = match misuse {
                VarMisuse::TakenOutsideLast => (
                    format!(
                        "the array variable `{name}` can be taken only in the last expression of its block"
                    ),
                    format!("`{name}` is taken here"),
                    "taking an array variable hands over its array and leaves the variable empty, so only the last expression may take it",
                    format!(
                        "read and write `{name}` with indexing, and take it in the last expression of the block"
                    ),
                ),
                VarMisuse::TakenInFunction => (
                    format!("the array variable `{name}` cannot be taken inside a function"),
                    format!("`{name}` is taken here, inside a function"),
                    "a function may run any number of times, so the array could be taken more than once or not at all",
                    format!("take `{name}` in the last expression itself, outside every function"),
                ),
                VarMisuse::UsedBesideTake => (
                    format!(
                        "the array variable `{name}` cannot be read or written in the last expression of its block"
                    ),
                    format!("`{name}` is used here"),
                    "the last expression must take the array out of the variable, so it cannot also read or write it",
                    format!("read or write `{name}` in a statement before the last expression"),
                ),
                VarMisuse::Assigned => (
                    format!("the array variable `{name}` cannot be assigned with `<-`"),
                    format!("this assigns to `{name}`"),
                    "assigning would discard the old array, which is a linear value",
                    format!(
                        "write the elements with `{name}[i] <- e`, or keep the new array in another `var`"
                    ),
                ),
            };
            Diagnostic::error(codes::ARRAY_VAR_MISUSED, message, Label::new(file, range, label))
                .with_secondary(Label::new(
                    file,
                    *decl,
                    format!("`{name}` is declared here"),
                ))
                .with_note(note)
                .with_help(help)
        }
        KindReason::UnderAs {
            name,
            whole,
            whole_range,
        } => Diagnostic::error(
            codes::LINEAR_VALUE_UNDER_AS,
            format!("`{name}` is bound inside the `as` pattern of `{whole}`, but it is not `Unr`"),
            Label::new(file, range, format!("`{name}` is bound here")),
        )
        .with_secondary(Label::new(
            file,
            *whole_range,
            format!("`{whole}` holds the whole value, including `{name}`"),
        ))
        .with_help(format!(
            "write `_` for `{name}`, or bind the parts without `as`"
        )),
        KindReason::GuardUse {
            name,
            guard,
            array: false,
        } => Diagnostic::error(
            codes::LINEAR_VALUE_IN_GUARD,
            format!("`{name}` is used in a guard, but it is not `Unr`"),
            Label::new(file, range, format!("`{name}` is used here")),
        )
        .with_secondary(Label::new(file, *guard, "this guard may be false"))
        .with_note(GUARD_NOTE)
        .with_help(format!("use `{name}` in the body of the arm instead")),
        KindReason::GuardUse {
            name,
            guard,
            array: true,
        } => Diagnostic::error(
            codes::LINEAR_VALUE_IN_GUARD,
            format!("the array variable `{name}` cannot be taken in a guard"),
            Label::new(file, range, format!("`{name}` is taken here")),
        )
        .with_secondary(Label::new(file, *guard, "this guard may be false"))
        .with_note(GUARD_NOTE)
        .with_help(format!(
            "read `{name}` with indexing in the guard, or take it in the body of the arm"
        )),
    }
}

const GUARD_NOTE: &str = "when a guard is false, the next arms still need the values it used, so a guard can only use values that may be used any number of times";

const VAR_TAKE_NOTE: &str = "taking an array variable hands over its array, so every path of the last expression takes it exactly once";

/// `offset` が行の最初のトークンのとき、その行の字下げ。行の先頭から `offset` までが空白とタブだけなら、それをそのまま
/// 写す。ほかの文字 (`{- c -}` や前の文) があれば、`offset` の前に行を入れられないので `None` を返す。
fn line_indent(files: &SourceFiles, file: FileId, offset: TextSize) -> Option<&str> {
    let before = &files.text(file)[..usize::from(offset)];
    let indent = before.rsplit_once('\n').map_or(before, |(_, line)| line);
    indent
        .chars()
        .all(|c| matches!(c, ' ' | '\t'))
        .then_some(indent)
}

/// E3001。違反した制約の由来を指す。
fn misused(origin: &KindOrigin, message: String, label: String) -> Diagnostic {
    Diagnostic::error(
        codes::LINEAR_VALUE_MISUSED,
        message,
        Label::new(origin.span.file, origin.span.range, label),
    )
    .with_note(LINEAR_NOTE)
}

const CARRY_NOTE: &str = "a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again";

/// E3006。呼び出しをまたいで持っている値 (docs/implementation/diagnostics.md の「線形性の診断」)。
fn carried_across(
    program: &Program,
    span: Span,
    value: &CarriedValue,
    multi: Option<OperationId>,
    call: &CallKind,
) -> Diagnostic {
    let Span { file, range } = span;
    let subject = match value {
        CarriedValue::Local { name, .. } | CarriedValue::ReturnCapture { name, .. } => {
            format!("`{name}`")
        }
        CarriedValue::Temporary(_) => "a linear value".to_string(),
        CarriedValue::HandlerState { .. } => "the state of this handler".to_string(),
        CarriedValue::FnClauseContinuation { .. } => {
            "the continuation of this `fn` clause".to_string()
        }
        CarriedValue::VarState { name, .. } => format!("the array variable `{name}`"),
    };
    let what = match call {
        CallKind::Call => "this call",
        CallKind::Handle => "this handle",
        CallKind::Var => "the scope of this `var`",
    };
    let operation = multi;
    let primary = match operation {
        Some(op) => format!(
            "{what} may perform `{}`, a `multi` operation",
            program[op].name
        ),
        None => format!("{what} may perform `multi` operations"),
    };
    let mut diagnostic = Diagnostic::error(
        codes::LINEAR_VALUE_KEPT_ACROSS_MULTI,
        format!(
            "{subject} must be used exactly once, but it is kept alive across a call that may resume more than once"
        ),
        Label::new(file, range, primary),
    );
    diagnostic = match value {
        CarriedValue::Local { name, binding } => diagnostic.with_secondary(Label::new(
            file,
            *binding,
            format!("`{name}` is bound here"),
        )),
        CarriedValue::Temporary(at) => diagnostic.with_secondary(Label::new(
            file,
            *at,
            "this value is kept alive across the call",
        )),
        CarriedValue::ReturnCapture { name, clause, .. } => diagnostic.with_secondary(Label::new(
            file,
            *clause,
            format!("the `return` clause captures `{name}`"),
        )),
        CarriedValue::HandlerState { init } => {
            diagnostic.with_secondary(Label::new(file, *init, "the state of this handler"))
        }
        CarriedValue::FnClauseContinuation { clause } => diagnostic.with_secondary(Label::new(
            file,
            *clause,
            "the continuation of this `fn` clause",
        )),
        CarriedValue::VarState { name, decl } => diagnostic.with_secondary(Label::new(
            file,
            *decl,
            format!("`{name}` holds its array until the end of its scope"),
        )),
    };
    if let Some(op) = operation {
        let declared = &program[op];
        // 宣言はどのモジュールにもありうるので、操作のモジュールのファイルを指す
        diagnostic = diagnostic.with_secondary(Label::new(
            program.file(op.module),
            declared.name_range,
            format!("`{}` is declared `multi` here", declared.name),
        ));
    }
    let help = match value {
        CarriedValue::Local { name, .. } => format!("finish using `{name}` before {what}"),
        CarriedValue::Temporary(_) => format!("finish using the value before {what}"),
        CarriedValue::ReturnCapture { name, .. } => {
            format!("do not capture `{name}` in the `return` clause")
        }
        CarriedValue::HandlerState { .. } => {
            "finish using the state before this handle, or give the handler a state that is not linear"
                .to_string()
        }
        // 継続は本体の値で再開するまで生きているので、本体の中では使い終えられない
        CarriedValue::FnClauseContinuation { .. } => {
            "perform this call outside the `fn` clause".to_string()
        }
        // 範囲の中では変数がいつも配列を持つので、範囲の中では使い終えられない
        CarriedValue::VarState { name, .. } => {
            format!("perform the `multi` operation outside the scope of `{name}`")
        }
    };
    diagnostic.with_note(CARRY_NOTE).with_help(help)
}

/// E3006。呼んだ関数のスキームから複写した持ち越しの制約が、呼んだ側で破れた
/// (docs/implementation/diagnostics.md の「線形性の診断」)。
/// secondary は、呼んだ関数の中で値をまたがせている位置で、1段だけたどる。
fn carried_through(span: Span, name: &str, inner: Option<&CarriedInner>) -> Diagnostic {
    let mut diagnostic = Diagnostic::error(
        codes::LINEAR_VALUE_KEPT_ACROSS_MULTI,
        format!("`{name}` keeps a linear value alive across a call that may resume more than once"),
        Label::new(span.file, span.range, format!("`{name}` is used here")),
    );
    if let Some(inner) = inner {
        let label = match &inner.label {
            InnerLabel::Kept(name) => format!("`{name}` is kept alive across this call"),
            InnerLabel::Through(name) => format!("through this use of `{name}`"),
            InnerLabel::Value => "a value is kept alive across this call".to_string(),
        };
        diagnostic =
            diagnostic.with_secondary(Label::new(inner.span.file, inner.span.range, label));
    }
    diagnostic.with_note(CARRY_NOTE)
}

/// 本体の引数の数 `params` より後ろの矢印のうち、row が `missing` をすべて許す最初の矢印の番号 (0 から数える)。
/// 開いた row は、row 変数を通してどのエフェクトも許すとみなす。
fn allowing_arrow(
    context: &Context,
    signature: &Signature,
    params: usize,
    missing: &Missing,
) -> Option<usize> {
    let mut id = signature.ty;
    let mut arrow = 0;
    while let TypeRefKind::Fn { row, ret, .. } = &signature.types[id].kind {
        let allows = match row {
            RowRef::Open { .. } => true,
            // 書いた並びを走査しない。診断はラベルごとに出るので、並びの長さに比例する仕事を繰り返すことになる
            RowRef::Closed { labels, .. } => match missing {
                Missing::Effects(missing, _) => context
                    .without(missing, &context.written(&labels.effects).effects)
                    .is_empty(),
                Missing::RowVar(_) => false,
            },
            RowRef::Omitted | RowRef::Error => false,
        };
        if arrow >= params && allows {
            return Some(arrow);
        }
        id = *ret;
        arrow += 1;
    }
    None
}
