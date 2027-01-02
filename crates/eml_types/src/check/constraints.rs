//! 制約の解決 (docs/spec/types.md の「制約の解決」)。参照ごとに具体化した
//! 制約を、本体の単一化が終わってから解く。証拠は記録しない。translate と一様な位置の計算が、参照ごとの型引数から
//! instance を引き直す。

use eml_diagnostics::{Diagnostic, Label};
use eml_hir::{ClassId, ExprId, FunctionKind, NamesView, Program, TypeVarId, ValueItem};
use rustc_hash::FxHashSet;

use crate::codes;
use crate::kind::{Bound, KindReason};
use crate::store::{TypeId, TypeKind, TypeStore};
use crate::table::{Exporter, RigidVar, Table, Ty, TyShape};
use crate::ty::Linearity;

use super::body::BodyCheck;

/// 求める制約 `C T`。
pub(super) type Wanted = (ClassId, Ty);

/// 決まらない型変数に残った制約の扱い (docs/spec/types.md の「REPL の入力」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Defaulting {
    /// 決まらない型は E2009 にする。
    None,
    /// REPL の式の入力。決まらない型を `Unit` とみなす。
    Unit,
    /// `:type` の問い合わせ。決まらない型に残った制約を、残りの制約として返す。
    Query,
}

/// `solve` が解いた結果。
pub(super) struct Solved {
    /// instance とタプルで解いた節点の型引数。呼び出し側が `Unr` を求める。
    pub args: Vec<Ty>,
    /// `Defaulting::Query` で、型変数に残った制約。
    pub residual: Vec<Wanted>,
}

/// 問い合わせの参照のうち、型変数に残った制約を持つもの。
pub(super) struct Residual {
    expr: ExprId,
    decl: ValueItem,
    resolved: Vec<Ty>,
    left: Vec<Wanted>,
}

/// 解けなかった制約。`root` は参照が求めた制約で、`leaf` は解いた先で解けなかった制約である。
pub(super) enum Failure {
    NoInstance {
        root: (ClassId, Ty),
        leaf: (ClassId, Ty),
    },
    /// `root` は、型が `Error` を含むかを確かめるためだけに持つ。
    Ambiguous { root: (ClassId, Ty), class: ClassId },
}

impl BodyCheck<'_, '_> {
    /// 本体に誤りがあるか。決まらない型の診断を、誤りの連鎖として出さないために引く。記録した脱出は後で必ず診断に
    /// なり(`scope::report`)、外へ出た型は`Error`に替わって、その中で決まるはずの型を決めないので、誤りに数える。
    pub(super) fn has_error(&self) -> bool {
        self.table.escape_count() > 0 || self.diagnostics.iter().any(Diagnostic::is_error)
    }

    /// 本体の検査が終わってから、`usage::reliable` より前に呼ぶ。制約の型は後の文の単一化で決まることがあるためと、
    /// E2006 と E2009 を本体の誤りに数え、線形性の診断を連鎖させないためである。
    ///
    /// instance とタプルで解いた節点の型引数には、参照を由来に `Unr` を求める (`solve`)。誤りになった参照には求めない。
    /// 誤りは報告済みで、線形性の診断を重ねないため。`Defaulting::Query` で型変数に制約が残った参照にも、ここでは
    /// 求めない。残りの制約を `split_residuals` で分けるまで、その参照が誤りになるかが決まらないためである。
    pub(super) fn solve_constraints(&mut self, defaulting: Defaulting) -> Vec<Residual> {
        let body_has_error = self.has_error();
        let givens = self.givens();
        let references: Vec<(ExprId, ValueItem, Vec<Wanted>)> = self
            .typing
            .instantiations
            .iter()
            .map(|(expr, (decl, args, _))| (expr, *decl, self.wanted(*decl, args)))
            .collect();
        let mut found = Vec::new();
        let mut residuals = Vec::new();
        for (expr, decl, wanted) in references {
            let mut resolved = Vec::new();
            let mut left = Vec::new();
            let mut failed = None;
            // 決まらない型より、instance がないという決まった誤りを報告する (`solve` と同じ)
            for wanted in wanted {
                match solve(
                    self.program,
                    self.table,
                    wanted,
                    &givens,
                    body_has_error,
                    defaulting,
                ) {
                    Ok(solved) => {
                        resolved.extend(solved.args);
                        left.extend(solved.residual);
                    }
                    Err(failure @ Failure::NoInstance { .. }) => {
                        failed = Some(failure);
                        break;
                    }
                    Err(failure @ Failure::Ambiguous { .. }) => {
                        failed.get_or_insert(failure);
                    }
                }
            }
            match failed {
                // 1つの参照から出た誤りは1つにまとめる
                Some(failure) => found.push((expr, decl, failure)),
                None if left.is_empty() => self.bound_resolved(expr, decl, &resolved),
                None => residuals.push(Residual {
                    expr,
                    decl,
                    resolved,
                    left,
                }),
            }
        }
        self.report_failures(found);
        residuals
    }

    /// 問い合わせの残りの制約を分ける。`shown` (書く型に現れる型変数の代表) の型変数の制約は、文脈として返す。
    /// ほかの型変数は式の入力と同じく `Unit` とみなし、構造的なクラスなら解けたとし、そうでなければ E2009 にする。
    /// E2009 にならなかった参照だけに `Unr` を求める。誤りを出した参照に求めないのは `solve_constraints` と同じ理由
    /// である (docs/spec/types.md の「REPL の入力」)。`usage::reliable` より前に呼ぶ。
    pub(super) fn split_residuals(
        &mut self,
        residuals: Vec<Residual>,
        shown: &FxHashSet<Ty>,
    ) -> Vec<Wanted> {
        let mut context = Vec::new();
        let mut found = Vec::new();
        for residual in residuals {
            let mut failed = None;
            for &(class, var) in &residual.left {
                if shown.contains(&self.table.resolve(var)) {
                    context.push((class, var));
                } else if !structural(self.program, class) {
                    failed.get_or_insert(Failure::Ambiguous {
                        root: (class, var),
                        class,
                    });
                }
            }
            match failed {
                Some(failure) => found.push((residual.expr, residual.decl, failure)),
                None => self.bound_resolved(residual.expr, residual.decl, &residual.resolved),
            }
        }
        self.report_failures(found);
        context
    }

    /// 制約がすべて解けた参照の、解いた型引数に `Unr` を求める。
    fn bound_resolved(&mut self, expr: ExprId, decl: ValueItem, resolved: &[Ty]) {
        if resolved.is_empty() {
            return;
        }
        let range = self.body.exprs[expr].range;
        let name = self.program.value_name(decl).to_string();
        self.with_kind_origin(range, KindReason::Passed(name), |this| {
            for &ty in resolved {
                this.table
                    .kind_at_most_when_solved(ty, Bound::Const(Linearity::Unr));
            }
        });
    }

    fn report_failures(&mut self, found: Vec<(ExprId, ValueItem, Failure)>) {
        let diagnostics: Vec<Diagnostic> = found
            .into_iter()
            .filter_map(|(expr, decl, failure)| self.constraint_error(expr, decl, failure))
            .collect();
        self.diagnostics.extend(diagnostics);
    }

    /// 本体に与えられた制約。シグネチャの制約を、上位クラスでたどって閉じたもの。instance のメソッドと既定のメソッドの
    /// シグネチャは、instance の文脈とクラスの制約を HIR が先頭に足してあるので、ここでは区別しない。
    fn givens(&self) -> Vec<(ClassId, RigidVar)> {
        let Some(signature) = &self.function.signature else {
            return Vec::new();
        };
        let mut givens = Vec::new();
        for constraint in &signature.constraints {
            let var = self.rigids.vars()[index(constraint.var)];
            givens.push((constraint.class, var));
            for superclass in self.program.superclasses(constraint.class) {
                givens.push((superclass, var));
            }
        }
        givens
    }

    /// 参照が求める制約。関数はシグネチャの制約、メソッドはクラスの制約 `C T` (T は最初の型引数) とメソッド自身の制約
    /// である。具体化の型引数は `Generics` の順に並ぶので、制約の型変数の番号で引ける。
    fn wanted(&self, decl: ValueItem, args: &[Ty]) -> Vec<Wanted> {
        let (own, signature) = match decl {
            ValueItem::Function(id) => (None, self.program[id].signature.as_ref()),
            ValueItem::Method(id) => {
                let method = &self.program[id];
                (Some((method.class, args[0])), Some(&method.signature))
            }
            // REPL の `let` の束縛は単相で、制約を持たない
            ValueItem::Operation(_) | ValueItem::Constructor(_) | ValueItem::Binding(_) => {
                return Vec::new();
            }
        };
        let constraints = signature
            .into_iter()
            .flat_map(|signature| &signature.constraints)
            .map(|constraint| (constraint.class, args[index(constraint.var)]));
        own.into_iter().chain(constraints).collect()
    }

    /// 解けなかった制約の診断。型が `Error` を含めば、報告済みの誤りの連鎖なので `None` を返す。
    fn constraint_error(
        &mut self,
        expr: ExprId,
        decl: ValueItem,
        failure: Failure,
    ) -> Option<Diagnostic> {
        let program = self.program;
        let name = program.value_name(decl);
        let range = self.body.exprs[expr].range;
        match failure {
            Failure::NoInstance { root, leaf } => {
                let mut exporter = Exporter::diagnostic(self.table, self.types);
                let root_ty = exporter.export(root.1);
                let leaf_ty = exporter.export(leaf.1);
                if self.types.contains_error(root_ty) || self.types.contains_error(leaf_ty) {
                    return None;
                }
                let names = self.names();
                let root_shown = show_constraint(names, self.types, root.0, root_ty);
                let leaf_shown = show_constraint(names, self.types, leaf.0, leaf_ty);
                let mut diagnostic = Diagnostic::error(
                    codes::NO_INSTANCE,
                    format!(
                        "no instance of `{}` for `{}`",
                        names.class(leaf.0),
                        self.types.display(leaf_ty, &names)
                    ),
                    Label::new(
                        self.file(),
                        range,
                        format!("`{name}` requires `{root_shown}`"),
                    ),
                );
                // ラベルは根を書くので、note は根から葉への道を足す
                if root_shown != leaf_shown {
                    diagnostic =
                        diagnostic.with_note(format!("`{root_shown}` needs `{leaf_shown}`"));
                }
                // 操作ごとの型変数 (`OpVar`) はシグネチャに書けないので、help を出さない
                if matches!(self.types.kind(leaf_ty), TypeKind::Rigid(_))
                    && matches!(self.function.kind, FunctionKind::Defined)
                {
                    diagnostic = diagnostic.with_help(format!(
                        "add `{leaf_shown} =>` to the signature of `{}`",
                        self.function_name()
                    ));
                }
                Some(diagnostic)
            }
            Failure::Ambiguous { root, class } => {
                let root_ty = Exporter::diagnostic(self.table, self.types).export(root.1);
                if self.types.contains_error(root_ty) {
                    return None;
                }
                Some(
                    Diagnostic::error(
                        codes::AMBIGUOUS_CONSTRAINT,
                        format!(
                            "cannot decide which instance of `{}` to use for `{name}`",
                            self.names().class(class)
                        ),
                        Label::new(self.file(), range, "the type here is never decided"),
                    )
                    .with_help("add a type annotation"),
                )
            }
        }
    }
}

/// 制約 `C T` の表示。`T` が引数のある型構成子 (row の引数だけでもよい) か関数型なら、括弧で囲む (`Same (Box (Int -> Int))`)。タプルは
/// 自分の括弧を持つ。文字列の空白で決めないのは、`(Int, Int) -> Int` のように括弧で始まる関数型があるためである。
pub(super) fn show_constraint(
    names: NamesView<'_>,
    types: &TypeStore,
    class: ClassId,
    ty: TypeId,
) -> String {
    let shown = types.display(ty, &names);
    let class = names.class(class);
    match types.kind(ty) {
        TypeKind::Fn { .. } => format!("{class} ({shown})"),
        TypeKind::Con { args, rows, .. } if !args.is_empty() || !rows.is_empty() => {
            format!("{class} ({shown})")
        }
        _ => format!("{class} {shown}"),
    }
}

pub(super) fn index(var: TypeVarId) -> usize {
    u32::from(var.into_raw()) as usize
}

/// 制約 `wanted` を、与えられた制約 `givens` のもとで作業の列で解く。instance の文脈は頭の型引数へ写し、タプルは要素へ
/// 進むので、列に足す型は元の型の部分になり、列はいつか尽きる。解ければ instance とタプルで解いた節点の型引数を、
/// 解けなければ最初の失敗を返す。ただし、決まらない型 (E2009) に会っても列を解き続け、instance がない制約
/// (E2006) があればそちらを返す。決まらない型は注釈で直せるが、instance がないことは注釈では直らないためである。
/// 本体の参照と導出した instance のフィールドが、同じ規則で解く。
///
/// 返す型引数には、呼び出し側が `Unr` を求める。instance の本体は頭の型変数を `Unr` とみなして検査するためである。
/// タプルの要素にも同じく求める。シグネチャの制約の型変数を `Unr` とみなして本体を検査できるのは、制約をどの解き方で
/// 解いても、解いた先の型にこの `Unr` を求めるからである
/// (docs/spec/types.md の「`Unr` のクラス」)。
///
/// `Defaulting::Unit` は REPL の式の入力で使う。決まらない型を `Unit` とみなし、タプルの構造的な instance を持つ
/// クラスだけを解けたとし、ほかのクラスは決めた型で解けないので E2009 にする。`Defaulting::Query` は `:type` の
/// 問い合わせで使い、決まらない型に残った制約を `Solved::residual` に入れて返す
/// (docs/spec/types.md の「REPL の入力」)。
///
/// 列には、同じクラスと同じ代表の組を1回だけ足す。推論の表は部分を共有するので、型を木としてたどると型の深さの
/// 指数の時間がかかるためである (docs/implementation/architecture.md の「`eml_types` の内部」)。代表で比べるのは、
/// `Pair a a` の2つの引数のように、別の変数が後で同じ節点に束縛されることがあるためである。
pub(super) fn solve(
    program: &Program,
    table: &Table<'_>,
    wanted: Wanted,
    givens: &[(ClassId, RigidVar)],
    body_has_error: bool,
    defaulting: Defaulting,
) -> Result<Solved, Failure> {
    let root = wanted;
    let (class, ty) = wanted;
    let mut seen = FxHashSet::from_iter([(class, table.resolve(ty))]);
    let mut work = vec![root];
    let mut next = 0;
    let mut resolved = Vec::new();
    let mut residual = Vec::new();
    let mut ambiguous = None;
    let no_instance = |leaf| Failure::NoInstance { root, leaf };
    while let Some(&(class, ty)) = work.get(next) {
        next += 1;
        let mut push = |class: ClassId, ty: Ty| {
            if seen.insert((class, table.resolve(ty))) {
                work.push((class, ty));
            }
        };
        match table.shape(ty) {
            TyShape::Con(id, args, _) => {
                let Some(instance) = program.instance(class, *id) else {
                    return Err(no_instance((class, ty)));
                };
                // 領域は値を持たないので、`Unr`を求めない (docs/spec/types.mdの「領域の型引数」)
                let regions = &program[*id].region_params;
                let types = args.iter().zip(regions).filter(|(_, region)| !**region);
                resolved.extend(types.map(|(&arg, _)| arg));
                for constraint in &program[instance].context {
                    push(constraint.class, args[index(constraint.var)]);
                }
            }
            // タプルと `Unit` は、`Eq`、`Ord`、`Show` だけを要素ごとに構造的に持つ
            TyShape::Tuple(elements) if structural(program, class) => {
                for &element in elements {
                    resolved.push(element);
                    push(class, element);
                }
            }
            TyShape::Rigid(var) => {
                // 操作ごとの型変数は与えられた制約に入らないので、ここで E2006 になる
                if !givens.contains(&(class, *var)) {
                    return Err(no_instance((class, ty)));
                }
            }
            // 同じ本体に別の誤りがあるとき、決まらない型はその誤りの連鎖である。誤りを直せば型が決まるので、
            // E2009 を重ねない
            TyShape::Var(_) if body_has_error => {}
            TyShape::Var(_) if defaulting == Defaulting::Unit && structural(program, class) => {}
            TyShape::Var(_) if defaulting == Defaulting::Query => residual.push((class, ty)),
            TyShape::Var(_) => {
                ambiguous.get_or_insert(Failure::Ambiguous { root, class });
            }
            TyShape::Tuple(_) | TyShape::Fn { .. } => return Err(no_instance((class, ty))),
            // 報告済みの誤りの跡には診断を重ねない
            TyShape::Error => {}
        }
    }
    match ambiguous {
        Some(failure) => Err(failure),
        None => Ok(Solved {
            args: resolved,
            residual,
        }),
    }
}

/// タプルと `Unit` が構造的な instance を持つクラス (Prelude の `Eq`、`Ord`、`Show`)。
pub(crate) fn structural(program: &Program, class: ClassId) -> bool {
    let lang = &program.lang;
    [lang.eq, lang.ord, lang.show].contains(&class)
}
