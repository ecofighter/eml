//! 推論の結果の型のdump。`eml debug types`とテストが読む。形はdocs/implementation/testing.mdの「型のdump」にある。

use std::collections::HashMap;
use std::fmt::Write;

use eml_diagnostics::SourceFiles;
use eml_hir::{ModuleId, NamesView, Program, ValueItem};
use rustc_hash::FxHashSet;

use crate::kind::Bound;
use crate::kind::problem::KindScheme;
use crate::shape::Shape;
use crate::store::{TypeNames, TypeStore};
use crate::ty::{KindConstraint, KindTerm, Linearity, Multiplicity, RowTerm};
use crate::{DeclType, TypedProgram};

/// 読み込んだどのモジュールも、組み込みのものを含めてモジュールの番号の順に書く。各モジュールの塊は`-- <名前>`の
/// 見出しで始まる。型の表の複製と宣言の仕分けは、モジュールの数が入力の大きさなので、全体で1回だけ行う。
pub fn dump(program: &Program, typed: &TypedProgram, files: &SourceFiles) -> String {
    let mut declarations: HashMap<ModuleId, Vec<ValueItem>> = HashMap::new();
    for decl in declarations_of(program) {
        declarations.entry(decl.module()).or_default().push(decl);
    }
    let mut dumper = Dumper::new(program, typed, files);
    for (module, data) in program.modules.iter() {
        writeln!(dumper.out, "-- {}", data.name).unwrap();
        let own = declarations.get(&module).map_or(&[][..], Vec::as_slice);
        dumper.module(module, own);
    }
    dumper.out
}

/// 1つのモジュールの塊を、見出しなしで書く。操作、メソッド、関数の順で、それぞれ宣言の順に並ぶ。関数のすぐ下には
/// その局所を、位置、名前、型の文の順に並べて書く。
pub fn dump_module(
    program: &Program,
    typed: &TypedProgram,
    files: &SourceFiles,
    module: ModuleId,
) -> String {
    let own: Vec<ValueItem> = declarations_of(program)
        .filter(|decl| decl.module() == module)
        .collect();
    let mut dumper = Dumper::new(program, typed, files);
    dumper.module(module, &own);
    dumper.out
}

/// プログラムのすべての宣言を、操作、メソッド、関数の順に並べる。
fn declarations_of(program: &Program) -> impl Iterator<Item = ValueItem> + '_ {
    let operations = program.operations().map(|(id, _)| ValueItem::Operation(id));
    let methods = program.methods().map(|(id, _)| ValueItem::Method(id));
    let functions = program.functions().map(|(id, _)| ValueItem::Function(id));
    operations.chain(methods).chain(functions)
}

struct Dumper<'a> {
    program: &'a Program,
    typed: &'a TypedProgram,
    files: &'a SourceFiles,
    /// ダンプは場所によらない正式な名前で修飾する (docs/spec/modules.mdの「標準ライブラリ」)
    names: NamesView<'a>,
    /// `Shape::kind_names`が表示のために作る型を登録するので、型検査の結果の表は変えずに複製する
    types: TypeStore,
    out: String,
}

impl<'a> Dumper<'a> {
    fn new(program: &'a Program, typed: &'a TypedProgram, files: &'a SourceFiles) -> Self {
        Dumper {
            program,
            typed,
            files,
            names: NamesView::canonical(&program.names),
            types: typed.types.clone(),
            out: String::new(),
        }
    }

    /// `declarations`はモジュール`module`の宣言である。
    fn module(&mut self, module: ModuleId, declarations: &[ValueItem]) {
        let Dumper {
            program,
            typed,
            files,
            names,
            types,
            out,
        } = self;
        let file = program.modules[module].file;
        for &decl in declarations {
            write_decl(out, types, names, program, decl, typed);
            let ValueItem::Function(id) = decl else {
                continue;
            };
            let (Some(body), Some(body_types)) = (program.body(id), typed.bodies.get(id)) else {
                continue;
            };
            // 局所の番号はHIRが割り当てた順なので見せず、ソースの位置で並べる。同じ位置の局所(脱糖が作った`$`の
            // 局所)は名前と型の文で決める。型の文は切ったテキストなので、名前も文も同じ2つの局所は同じ行になり、
            // 順は出力に現れない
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
    }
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
    // 持ち越しの組はk個の値とm個のrowでk × m個になりうるので、出したものを列でなく集合で覚える
    let mut shown: FxHashSet<KindConstraint> = FxHashSet::default();
    for carry in &scheme.carries {
        let (Some(value), Some(row)) = (term(carry.lin), row_term(carry.mult)) else {
            continue;
        };
        let constraint = KindConstraint::Carry { value, row };
        if shown.insert(constraint.clone()) {
            constraints.push(constraint);
        }
    }
    constraints
}
