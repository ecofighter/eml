//! 推論の結果の型のdump。`eml debug types`とテストが読む。形はdocs/implementation/testing.mdの「型のdump」にある。

use std::fmt::Write;

use eml_diagnostics::SourceFiles;
use eml_hir::{ModuleId, NamesView, Program, ValueItem};

use crate::kind::Bound;
use crate::kind::problem::KindScheme;
use crate::shape::Shape;
use crate::store::{TypeNames, TypeStore};
use crate::ty::{KindConstraint, KindTerm, Linearity, Multiplicity, RowTerm};
use crate::{DeclType, TypedProgram};

/// 読み込んだどのモジュールも、組み込みのものを含めてモジュールの番号の順に書く。各モジュールの塊は`-- <名前>`の
/// 見出しで始まる。
pub fn dump(program: &Program, typed: &TypedProgram, files: &SourceFiles) -> String {
    let mut out = String::new();
    for (module, data) in program.modules.iter() {
        writeln!(out, "-- {}", data.name).unwrap();
        out.push_str(&dump_module(program, typed, files, module));
    }
    out
}

/// 1つのモジュールの塊を、見出しなしで書く。操作、メソッド、関数の順で、それぞれ宣言の順に並ぶ。関数のすぐ下には
/// その局所を、位置、名前、型の文の順に並べて書く。
pub fn dump_module(
    program: &Program,
    typed: &TypedProgram,
    files: &SourceFiles,
    module: ModuleId,
) -> String {
    // ダンプは場所によらない正式な名前で修飾する (docs/spec/modules.mdの「標準ライブラリ」)
    let names = &NamesView::canonical(&program.names);
    // `Shape::kind_names` が表示のために作る型を登録するので、型検査の結果の表は変えずに複製する
    let mut types = typed.types.clone();
    let file = program.modules[module].file;
    let mut out = String::new();
    let declarations = program
        .operations()
        .filter(|(id, _)| id.module == module)
        .map(|(id, _)| ValueItem::Operation(id))
        .chain(
            program
                .methods()
                .filter(|(id, _)| id.module == module)
                .map(|(id, _)| ValueItem::Method(id)),
        );
    for decl in declarations {
        write_decl(&mut out, &mut types, names, program, decl, typed);
    }
    for (id, _) in program.functions().filter(|(id, _)| id.module == module) {
        write_decl(
            &mut out,
            &mut types,
            names,
            program,
            ValueItem::Function(id),
            typed,
        );
        let (Some(body), Some(body_types)) = (program.body(id), typed.bodies.get(id)) else {
            continue;
        };
        // 局所の番号はHIRが割り当てた順なので見せず、ソースの位置で並べる。同じ位置の局所(脱糖が作った`$`の局所)は
        // 名前と型の文で決める。型の文は切ったテキストなので、名前も文も同じ2つの局所は同じ行になり、順は出力に
        // 現れない
        let mut locals: Vec<(u32, u32, &str, String)> = body
            .locals
            .iter()
            .filter_map(|(local, data)| {
                let ty = *body_types.locals.get(local)?;
                let at = files.line_col(file, data.range.start());
                let shown = types.display_kinds(ty, names).to_string();
                Some((at.line, at.column, data.name.as_str(), shown))
            })
            .collect();
        locals.sort_by(|a, b| {
            (a.0, a.1, a.2.as_bytes(), a.3.as_bytes()).cmp(&(
                b.0,
                b.1,
                b.2.as_bytes(),
                b.3.as_bytes(),
            ))
        });
        for (line, column, name, ty) in locals {
            writeln!(out, "  {name}@{line}:{column} : {ty}").unwrap();
        }
    }
    out
}

/// 宣言の型と、Kindの制約と`joins`があればその行を書く。型のない宣言は書かない。
fn write_decl(
    out: &mut String,
    types: &mut TypeStore,
    names: &dyn TypeNames,
    program: &Program,
    decl: ValueItem,
    typed: &TypedProgram,
) {
    let Some(declared) = typed.decls.get(&decl) else {
        return;
    };
    let ty = types.display_kinds(declared.ty, names).to_string();
    writeln!(out, "{} : {ty}", program.value_name(decl)).unwrap();
    write_kinds(out, types, names, declared);
    if !declared.joins.is_empty() {
        let first = declared.shape.lin_vars;
        let joins: Vec<String> = declared
            .joins
            .iter()
            .enumerate()
            .map(|(k, set)| {
                let vars: Vec<String> = set.iter().map(|var| format!("poly{var}")).collect();
                format!("poly{} = {}", first + k, vars.join(" | "))
            })
            .collect();
        writeln!(out, "  joins: {}", joins.join(", ")).unwrap();
    }
}

fn write_kinds(
    out: &mut String,
    types: &mut TypeStore,
    names: &dyn TypeNames,
    declared: &DeclType,
) {
    let constraints = kind_constraints(types, &declared.shape, &declared.kinds);
    if !constraints.is_empty() {
        let kinds: Vec<String> = constraints
            .iter()
            .map(|constraint| constraint.show(types, names))
            .collect();
        writeln!(out, "  kinds: {}", kinds.join(", ")).unwrap();
    }
}

/// スキームに残った制約のうち、定数を片側に持つものを表示用にする。多重度の境界と、変数どうしの制約は出さない。
/// テストで確かめたいのは`Unr`の上限が付いたかどうかで、変数どうしの制約は部分適用のたびに増えて読みにくくなるため。
fn kind_constraints(
    types: &mut TypeStore,
    shape: &Shape,
    scheme: &KindScheme,
) -> Vec<KindConstraint> {
    let names = shape.kind_names(types);
    let rows = shape.row_names();
    let term = |bound: Bound<Linearity>| match bound {
        Bound::Const(Linearity::Unr) => Some(KindTerm::Unr),
        Bound::Const(Linearity::Lin) => Some(KindTerm::Lin),
        Bound::Var(var) => names.get(&var).copied().map(KindTerm::Of),
    };
    let row_term = |bound: Bound<Multiplicity>| match bound {
        Bound::Const(Multiplicity::Multi) => Some(RowTerm::Multi),
        Bound::Const(_) => None,
        Bound::Var(var) => rows.get(&var).cloned().map(RowTerm::Of),
    };
    let mut constraints: Vec<KindConstraint> = scheme
        .lin
        .iter()
        .filter(|(lower, upper)| {
            matches!(lower, Bound::Const(_)) != matches!(upper, Bound::Const(_))
        })
        .filter_map(|&(lower, upper)| {
            Some(KindConstraint::Linearity {
                lower: term(lower)?,
                upper: term(upper)?,
            })
        })
        .collect();
    for carry in &scheme.carries {
        let (Some(value), Some(row)) = (term(carry.lin), row_term(carry.mult)) else {
            continue;
        };
        let constraint = KindConstraint::Carry { value, row };
        if !constraints.contains(&constraint) {
            constraints.push(constraint);
        }
    }
    constraints
}
