use std::borrow::Cow;
use std::sync::Arc;

use eml_diagnostics::{Diagnostic, FileId, Label, SourceFiles, TextRange};
use eml_hir::{
    Binding, ClassId, Constructor, ConstructorId, ExprId, Function, FunctionId, FunctionKind,
    Generics, InstanceId, InstanceOrigin, ItemMap, LocalId, Method, Operation, Program, RowRef,
    Signature, TypeDefKind, TypeRef, TypeRefId, TypeRefKind, TypeVarId, ValueItem,
};
use la_arena::Arena;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::context::Context;
use crate::effects::EffectSet;
use crate::kind::entail::unentailed;
use crate::kind::eval::scheme_facts;
use crate::kind::problem::{Instance, KindProblem, KindScheme};
use crate::kind::solve::{Solution, solve_scc};
use crate::kind::summary::BodyKinds;
use crate::kind::{
    Bound, DiscardSite, KindOrigin, KindReason, KindVar, ProjectionSites, Provenance, Span,
    Violation,
};
use crate::shape::{
    FieldTable, Fields, Own, Shape, constructor_shape, operation_shape, signature_shape,
};
use crate::store::{Lin, RowType, TypeKind, TypeStore};
use crate::table::{Exporter, RigidVar, Row, Table, TyShape};
use crate::ty::Linearity;
use crate::written::Arrows;
use crate::{
    BodyTypes, DeclType, InputType, Instantiation, RowYield, TypedProgram, Uniform, Update,
    VarType, carry, codes, exhaustive, ffi, scc, uniform, usage,
};
use constraints::{Defaulting, Failure, show_constraint, solve};

mod body;
mod constraints;
mod field;
mod handle;
mod heap;
mod inclusion;
mod input;
mod query;
mod report;
mod scope;
mod undecided;
mod var;

use body::BodyCheck;
pub(crate) use body::{BodyTyping, CallRows};
pub(crate) use constraints::structural;
use report::AmbientSource;

/// 段0の結果。宣言ごとの閉じた型の形である。
pub(crate) struct Signatures {
    pub functions: ItemMap<Function, Shape>,
    pub operations: ItemMap<Operation, Shape>,
    pub constructors: ItemMap<Constructor, Shape>,
    /// 射影と更新ができるコンストラクタ、つまりコンストラクタが1つの`data`の、名前付きのフィールドのコンストラクタの
    /// フィールド。
    fields: ItemMap<Constructor, FieldTable>,
    pub methods: ItemMap<Method, Shape>,
    /// REPL の `let` の束縛の型。束縛を作った入力の関数を書き出したときに入る (`input::finish_input`)。
    pub bindings: ItemMap<Binding, Shape>,
}

impl Signatures {
    pub fn get(&self, decl: ValueItem) -> Option<&Shape> {
        match decl {
            ValueItem::Function(id) => self.functions.get(id),
            ValueItem::Operation(id) => self.operations.get(id),
            ValueItem::Constructor(id) => self.constructors.get(id),
            ValueItem::Method(id) => self.methods.get(id),
            ValueItem::Binding(id) => self.bindings.get(id),
        }
    }

    /// 射影と更新がフィールドを名前で引けたコンストラクタの、フィールドの型とKind。
    pub fn fields(&self, ctor: ConstructorId) -> Fields<'_> {
        Fields {
            shape: &self.constructors[ctor],
            table: &self.fields[ctor],
        }
    }

    /// `sites`の`held`番の上限を持つ要素の番号。レコードのフィールドは、いくつもの葉がその上限を持てば重複する。
    pub fn elements<'a>(
        &'a self,
        sites: &'a ProjectionSites,
        held: u32,
    ) -> impl Iterator<Item = u32> + 'a {
        let table = sites.ctor.map(|ctor| self.fields(ctor).table);
        sites.held[held as usize]
            .iter()
            .flat_map(move |held| match table {
                None => std::slice::from_ref(held),
                Some(table) => table.leaf(*held),
            })
            .copied()
    }

    /// 宣言ごとの形。宣言の種類の順 (関数、操作、コンストラクタ、メソッド、束縛) に並ぶ。
    fn into_decls(self) -> impl Iterator<Item = (ValueItem, Shape)> {
        let Signatures {
            functions,
            operations,
            constructors,
            fields: _,
            methods,
            bindings,
        } = self;
        (functions
            .into_entries()
            .map(|(id, s)| (ValueItem::Function(id), s)))
        .chain(
            operations
                .into_entries()
                .map(|(id, s)| (ValueItem::Operation(id), s)),
        )
        .chain(
            constructors
                .into_entries()
                .map(|(id, s)| (ValueItem::Constructor(id), s)),
        )
        .chain(
            methods
                .into_entries()
                .map(|(id, s)| (ValueItem::Method(id), s)),
        )
        .chain(
            bindings
                .into_entries()
                .map(|(id, s)| (ValueItem::Binding(id), s)),
        )
    }
}

/// 段1を終えた本体。Kind を解いた後に型を書き出すので、推論用の表を SCC の解が出るまで持つ
/// (docs/implementation/architecture.md の「`eml_types` の内部」)。
pub(crate) struct PendingBody<'c> {
    table: Table<'c>,
    typing: BodyTyping,
    own: Own,
    instances: Vec<Instance>,
    /// 使った回数を正しく数えられる本体か (`usage::reliable`)。
    pub reliable: bool,
    /// `:type` の問い合わせの型の文字列。
    query: Option<String>,
    /// 戻らない呼び出しの前で暗黙に手放す変数 (`BodyTypes::implicit_drops`)。
    implicit_drops: FxHashMap<ExprId, Vec<LocalId>>,
}

impl PendingBody<'_> {
    /// 後に回したrowの関係で等しくなければならない矢印の線形性が、Kindの制約を解いた後で等しいか。等しくする制約は型の
    /// 単一化が足すので、関係を1つ失えば制約も失い、線形な関数を何度も使うプログラムを受け入れうる
    /// (docs/spec/types.mdの「呼び出しの包含を解く」)。
    fn arrows_agree(&self, kinds: &mut BodyKinds<'_>) -> bool {
        (self.table.arrows.iter()).all(|&(a, b)| kinds.same_arrows(a, b))
    }

    /// Kind の制約を取り出す。表の形は書き出しで使うので残す。
    pub fn take_problem(&mut self) -> KindProblem {
        self.table.take_problem(
            std::mem::take(&mut self.instances),
            std::mem::take(&mut self.own.vars),
        )
    }
}

pub(crate) fn check_module(
    program: &Program,
    files: &SourceFiles,
) -> (TypedProgram, Vec<Diagnostic>) {
    let mut diagnostics = Vec::new();
    let context = Context::new(program);
    // 宣言と本体の型を1つの表に登録する。表は追記だけするので、本体を独立に検査する順は結果の意味を変えない
    // (docs/implementation/architecture.md の「`eml_types` の内部」)
    let mut types = TypeStore::new(program, context.data_kinds.clone());
    check_instances(program, &context, &mut types, &mut diagnostics);
    let mut signatures = signatures(program, &context);
    let mut schemes = declaration_schemes(program, &context, &signatures);
    let main = program.main();
    if let Some(id) = main {
        check_main(
            program,
            &context,
            &signatures,
            id,
            &mut types,
            &mut diagnostics,
        );
    }
    // 等式のない関数も参照されうるので、制約のないスキームを持たせる。extern の関数のスキームは宣言から作ってあるので
    // 上書きしない
    for (id, function) in program.functions() {
        if function.signature.is_some() && program.body(id).is_none() {
            schemes.entry(ValueItem::Function(id)).or_default();
        }
    }
    // 呼ばれる側の SCC から順に、検査、Kind の解決、型の書き出しをする。書き出す型に Kind の解を入れるため、
    // 表は SCC の解が出るまで持つ。診断の順は表示する側が決める (docs/spec/diagnostics.md の「診断の順」)
    let mut bodies = ItemMap::default();
    let mut joins = FxHashMap::default();
    let mut unreliable = FxHashSet::default();
    let mut violated = Vec::new();
    let mut inputs = ItemMap::default();
    let mut query = None;
    let mut verified = true;
    for component in &scc::components(program) {
        let mut pending: Vec<(FunctionId, PendingBody<'_>)> = Vec::new();
        let mut input_rows = FxHashMap::default();
        for &id in component {
            let result = match program[id].kind {
                FunctionKind::Input(kind) => {
                    let (body, found, labels) = input::check_input(
                        program,
                        files,
                        &context,
                        &signatures,
                        id,
                        kind,
                        &mut types,
                    );
                    input_rows.insert(id, labels);
                    Some((body, found))
                }
                _ => check_body(program, files, &context, &signatures, id, &mut types),
            };
            if let Some((body, found)) = result {
                diagnostics.extend(found);
                if !body.reliable {
                    unreliable.insert(id);
                }
                pending.push((id, body));
            }
        }
        let problems: Vec<(ValueItem, KindProblem)> = pending
            .iter_mut()
            .map(|(id, body)| (ValueItem::Function(*id), body.take_problem()))
            .collect();
        let members: Vec<(ValueItem, &KindProblem)> = problems
            .iter()
            .map(|(decl, problem)| (*decl, problem))
            .collect();
        let Solution {
            schemes: solved,
            violated: found,
            lin,
        } = solve_scc(&members, &schemes);
        for (&(decl, _), scheme) in members.iter().zip(solved) {
            schemes.insert(decl, scheme);
        }
        // 1つの節点の射影の違反は続けて並ぶ。まとめて展開し、いくつもの上限に違反したフィールドを1度だけ作る
        let same = |a: &Violation, b: &Violation| match (a, b) {
            (Violation::Discards(a, _), Violation::Discards(b, _)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        for run in found.chunk_by(same) {
            report_origins(program, &signatures, run, &mut violated);
        }
        for (member, (id, mut body)) in pending.into_iter().enumerate() {
            // 宣言自身の変数の畳み込みは、この SCC の解が残した新しいスキームで決める
            let scheme = &schemes[&ValueItem::Function(id)];
            // 入力の関数は宣言の型を持たず、宣言自身の Kind 変数もない
            let lin_vars = signatures
                .functions
                .get(id)
                .map_or(0, |shape| shape.lin_vars);
            let mut kinds = BodyKinds::new(&lin, member, scheme, lin_vars);
            verified &= !body.table.unverified && body.arrows_agree(&mut kinds);
            if let Some(shown) = body.query.take() {
                query = Some(shown);
            }
            let file = program.file(id.module);
            let source = program.body(id).expect("a checked function has a body");
            let range = source.exprs[source.root].range;
            let (body_types, body_joins, missed) =
                export_body(body, kinds, &mut types, file, range);
            debug_assert!(missed.is_none(), "a final export met a cycle");
            diagnostics.extend(missed);
            if let FunctionKind::Input(kind) = program[id].kind
                && let Some(input) = input::finish_input(
                    program,
                    &context,
                    id,
                    kind,
                    &input_rows[&id],
                    &body_types,
                    &mut types,
                    &mut signatures,
                    &mut schemes,
                    &mut diagnostics,
                )
            {
                inputs.insert(id, input);
            }
            bodies.insert(id, body_types);
            joins.insert(id, body_joins);
        }
    }
    diagnostics.extend(check_method_kinds(
        program,
        &context,
        &signatures,
        &bodies,
        &unreliable,
        &schemes,
    ));
    diagnostics.extend(report_violations(program, files, &types, &bodies, violated));
    let mut c_shapes = FxHashMap::default();
    for (id, function) in program.functions() {
        if !matches!(function.kind, FunctionKind::C(_)) || function.signature.is_none() {
            continue;
        }
        match ffi::check(program, id) {
            Ok(shape) => {
                c_shapes.insert(id, shape);
            }
            Err(found) => diagnostics.extend(found),
        }
    }
    let mut typed = typed_program(signatures, schemes, joins, bodies, inputs, query, types);
    typed.c_shapes = c_shapes;
    let (uniform, found) = uniform::uniform(program, &typed.types, &typed.decls, &typed.bodies);
    typed.uniform = uniform;
    diagnostics.extend(found);
    // 網羅性は型推論と使用回数のパスの後に、書き出した型の上で調べる (docs/spec/exhaustiveness.md の「検査パス」)
    diagnostics.extend(exhaustive::check(program, &typed));
    typed.verified = verified;
    (typed, diagnostics)
}

/// instance ごとに、頭が `Unr` であることと、クラスの直接の上位クラスの instance が頭の型にあり、その文脈が
/// この instance の文脈から導けることを確かめる。導出した instance は、フィールドの制約が解けることも確かめる
/// (docs/spec/types.md の「`Unr` のクラス」、「instance と既定のメソッドの検査」と
/// 「導出した instance の検査」)。上位クラスの instance の頭の型変数は、同じ `data` の型引数なので、番号でこの instance の
/// 型変数に対応する。
fn check_instances(
    program: &Program,
    context: &Context,
    types: &mut TypeStore,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for (id, instance) in program.instances() {
        // 診断の主のラベルはinstanceの頭にあるので、instanceのモジュールから綴る
        let names = program.names.view(Some(id.module));
        let class = instance.class;
        let vars: Vec<&str> = instance
            .generics
            .type_vars()
            .values()
            .map(|var| var.name.as_str())
            .collect();
        let head = instance_head(program, id);
        // 頭の型変数を `Unr` とすれば、頭が `Lin` になるのは定数の `Lin` を含むときだけである
        let linear = context.data_kinds[instance.head].lin;
        if linear {
            diagnostics.push(
                Diagnostic::error(
                    codes::LINEAR_INSTANCE_HEAD,
                    format!(
                        "`{head}` is linear, so it cannot have an instance of `{}`",
                        names.class(class)
                    ),
                    Label::new(program.file(id.module), instance.head_range, "a linear type"),
                )
                .with_note(
                    "the methods of a class may copy or drop their arguments, which a linear value forbids",
                ),
            );
        }
        // `Lin` のフィールドには instance がないので、E2010 に E2006 を重ねない
        if let InstanceOrigin::Derived(_) = instance.origin
            && !linear
        {
            diagnostics.extend(check_derived_fields(program, context, types, id));
        }
        let given: Vec<(ClassId, TypeVarId)> = instance
            .context
            .iter()
            .flat_map(|constraint| {
                std::iter::once(constraint.class)
                    .chain(program.superclasses(constraint.class))
                    .map(|class| (class, constraint.var))
            })
            .collect();
        let at = |message: String, label: String| {
            Diagnostic::error(
                codes::NO_INSTANCE,
                message,
                Label::new(program.file(id.module), instance.head_range, label),
            )
        };
        for &superclass in &program[class].superclasses {
            let Some(found) = program.instance(superclass, instance.head) else {
                diagnostics.push(at(
                    format!("no instance of `{}` for `{head}`", names.class(superclass)),
                    format!(
                        "`{}` requires `{}`, its superclass",
                        names.class(class),
                        names.class(superclass)
                    ),
                ));
                continue;
            };
            for constraint in &program[found].context {
                if given.contains(&(constraint.class, constraint.var)) {
                    continue;
                }
                let needed = names.class(constraint.class);
                let var = vars[u32::from(constraint.var.into_raw()) as usize];
                let wanted = format!("{needed} {var}");
                diagnostics.push(
                    at(
                        format!("no instance of `{needed}` for `{var}`"),
                        format!(
                            "the instance of `{}` for `{head}` requires `{wanted}`",
                            names.class(superclass)
                        ),
                    )
                    // 導出した instance の文脈は `deriving` が決めるので、書き足す場所がない
                    // (docs/spec/declarations.md の「`deriving`」)
                    .with_help(match instance.origin {
                        InstanceOrigin::Written => {
                            format!("add `{wanted}` to the context of this instance")
                        }
                        InstanceOrigin::Derived(_) => format!(
                            "a derived instance cannot have `{wanted}` in its context; write the instance by hand"
                        ),
                    }),
                );
            }
        }
    }
}

/// 導出した instance の各フィールドの型 `F` について、文脈を与えられた制約として `C F` を解く。解けなければ
/// `deriving` のクラス名を指して E2006 にする。フィールドの型は、`data` の型引数を rigid 変数として使い捨ての表に
/// 下ろす。同じ位置に誤りを重ねないよう、報告は instance ごとに最初のフィールドの1つだけにする。
fn check_derived_fields(
    program: &Program,
    context: &Context,
    types: &mut TypeStore,
    id: InstanceId,
) -> Option<Diagnostic> {
    let instance = &program[id];
    let def = &program[instance.head];
    let TypeDefKind::Data { constructors } = &def.kind else {
        return None;
    };
    for &constructor in constructors {
        let fields = program[constructor].fields.len();
        let mut table = Table::new(context);
        let own = constructor_shape(context, def, &program[constructor])
            .instantiate_rigid(&mut table, &def.generics);
        let givens: Vec<(ClassId, RigidVar)> = instance
            .context
            .iter()
            .flat_map(|constraint| {
                let var = own.rigids.vars()[u32::from(constraint.var.into_raw()) as usize];
                std::iter::once(constraint.class)
                    .chain(program.superclasses(constraint.class))
                    .map(move |class| (class, var))
            })
            .collect();
        let mut spine = own.ty;
        for _ in 0..fields {
            let &TyShape::Fn { param, ret, .. } = table.shape(spine) else {
                break;
            };
            spine = ret;
            let Err(Failure::NoInstance { root, leaf }) = solve(
                program,
                &table,
                (instance.class, param),
                &givens,
                false,
                Defaulting::None,
            ) else {
                continue;
            };
            let mut exporter = Exporter::diagnostic(&table, types);
            let (field, leaf_ty) = (exporter.export(root.1), exporter.export(leaf.1));
            if types.contains_error(field) {
                continue;
            }
            let names = program.names.view(Some(id.module));
            let class = names.class(instance.class);
            return Some(
                Diagnostic::error(
                    codes::NO_INSTANCE,
                    format!(
                        "no instance of `{}` for `{}`",
                        names.class(leaf.0),
                        types.display(leaf_ty, &names)
                    ),
                    Label::new(
                        program.file(id.module),
                        instance.head_range,
                        format!(
                            "`deriving {class}` needs it for a field of `{}`",
                            names.constructor(constructor)
                        ),
                    ),
                )
                .with_note(format!(
                    "the field of type `{}` needs `{}`",
                    types.display(field, &names),
                    show_constraint(names, types, root.0, field)
                )),
            );
        }
    }
    None
}

/// メソッドと、それを定義する関数の矢印の決め方。本体の検査の `instantiate_rigid` は形から作るので、既定のメソッドと
/// instance のメソッドの本体も同じ矢印で検査する
/// (docs/spec/types.md の「`Unr` のクラス」)。
const METHOD_ARROWS: Arrows = Arrows::Method { outermost: true };

/// instanceの頭の型の表示 (`Box a`)。これを書く診断はinstanceの中を指すので、instanceのモジュールから綴る。
pub(crate) fn instance_head(program: &Program, id: InstanceId) -> String {
    let instance = &program[id];
    std::iter::once(program.names.view(Some(id.module)).ty(instance.head))
        .chain(
            instance
                .generics
                .type_vars()
                .values()
                .map(|var| Cow::Borrowed(var.name.as_str())),
        )
        .collect::<Vec<_>>()
        .join(" ")
}

/// 段0: すべての宣言のシグネチャを閉じた形にする。宣言ごとに独立している。
pub(crate) fn signatures(program: &Program, context: &Context) -> Signatures {
    let functions = program
        .functions()
        .filter_map(|(id, function)| {
            let signature = function.signature.as_ref()?;
            let arrows = match function.kind {
                FunctionKind::DefaultMethod(_) | FunctionKind::InstanceMethod(..) => METHOD_ARROWS,
                FunctionKind::Defined
                | FunctionKind::Extern(_)
                | FunctionKind::C(_)
                | FunctionKind::Input(_) => Arrows::OutermostUnr,
            };
            Some((id, signature_shape(context, signature, arrows)))
        })
        .collect();
    let operations = program
        .operations()
        .map(|(id, operation)| (id, operation_shape(context, operation)))
        .collect();
    let constructors: ItemMap<Constructor, Shape> = program
        .constructors()
        .map(|(id, constructor)| {
            let def = &program[constructor.ty];
            (id, constructor_shape(context, def, constructor))
        })
        .collect();
    let fields = program
        .constructors()
        .filter(|(_, constructor)| {
            let one = matches!(&program[constructor.ty].kind,
                TypeDefKind::Data { constructors } if constructors.len() == 1);
            one && constructor.field_names.is_some()
        })
        .map(|(id, constructor)| {
            let arity = constructor.fields.len();
            let table = FieldTable::new(&constructors[id], arity, &context.data_kinds);
            (id, table)
        })
        .collect();
    let methods = program
        .methods()
        .map(|(id, method)| {
            (
                id,
                signature_shape(context, &method.signature, METHOD_ARROWS),
            )
        })
        .collect();
    Signatures {
        functions,
        operations,
        constructors,
        fields,
        methods,
        bindings: ItemMap::default(),
    }
}

/// 段1: 1つの関数の本体を、全宣言の型の形だけを見て検査する。呼び出し先の本体の検査の結果は要らない
/// (docs/spec/types.md の「推論」)。シグネチャと本体の両方がある関数だけを検査する。
pub(crate) fn check_body<'c>(
    program: &Program,
    files: &SourceFiles,
    context: &'c Context,
    signatures: &Signatures,
    id: FunctionId,
    types: &mut TypeStore,
) -> Option<(PendingBody<'c>, Vec<Diagnostic>)> {
    let function = &program[id];
    let (Some(signature), Some(body), Some(shape)) = (
        &function.signature,
        program.body(id),
        signatures.functions.get(id),
    ) else {
        return None;
    };
    let mut table = Table::new(context);
    let own = shape.instantiate_rigid(&mut table, &signature.generics);
    // 部分適用のクロージャは、それまでの引数を捕まえる (docs/spec/types.md の「関数型」)
    table.closure_kinds(own.ty, body.params.len(), &[]);
    let previous = table.set_kind_origin(Provenance::Given);
    for var in unrestricted_vars(program, function, signature) {
        table.kind_at_most(own.rigids.ty(var), Bound::Const(Linearity::Unr));
    }
    table.set_kind_origin(previous);
    let mut diagnostics = Vec::new();
    let mut checker = BodyCheck::new(
        program,
        files,
        id,
        &own.rigids,
        signatures,
        &mut table,
        types,
        &mut diagnostics,
        AmbientSource::Signature,
    );
    checker.check_function(own.ty);
    checker.start_solving();
    checker.solve_inclusions(&[]);
    checker.settle();
    checker.solve_constraints(Defaulting::None);
    checker.settle();
    if !checker.check_uses() {
        checker.table.unverified = true;
    }
    let (typing, instances) = (checker.typing, checker.instances);
    // 頭が線形な instance (E2010) のメソッドは、頭の値を `Unr` とみなして書いた本体なので、線形性の診断を重ねない
    // (docs/spec/types.md の「`Unr` のクラス」)
    let linear_head = matches!(function.kind, FunctionKind::InstanceMethod(instance, _)
        if context.data_kinds[program[instance].head].lin);
    Some(finish_body(
        program,
        id,
        table,
        types,
        typing,
        own,
        instances,
        None,
        diagnostics,
        linear_head,
        signatures,
    ))
}

/// 閉路のパスを走らせ、切った結び目ごとにE2005を積む。位置は結び目の最後の束ねの由来で、由来がなければ本体の
/// 範囲である。本体の推論の4つの決まった所で呼ぶ(docs/spec/types.mdの「推論」)。
pub(super) fn settle(
    table: &mut Table<'_>,
    file: FileId,
    body_range: TextRange,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for span in table.cut_cycles() {
        let range = span.map_or(body_range, |span| span.range);
        diagnostics.push(infinite_type(file, range));
    }
}

fn infinite_type(file: FileId, range: TextRange) -> Diagnostic {
    Diagnostic::error(
        codes::INFINITE_TYPE,
        "this expression would have an infinite type",
        Label::new(file, range, "infinite type"),
    )
}

/// 最後のモードの書き出しが閉路に出会っていれば、本体の範囲のE2005を返す。閉路のパスが閉路を残したときだけで、
/// 起きないはずである。起きても本体を受け入れずに報告し、呼ぶ側がdebugビルドで止める
/// (docs/implementation/architecture.mdの「`eml_types`の内部」)。
fn missed_cycle(table: &Table<'_>, file: FileId, body_range: TextRange) -> Option<Diagnostic> {
    table
        .take_cycle_seen()
        .then(|| infinite_type(file, body_range))
}

/// 段1の本体の検査の後半。`var` の変数を分類し、使用回数と持ち越しの制約を足して、段2を待つ本体にする。
/// `check_body` と `check_input` が共有する。
#[allow(clippy::too_many_arguments)]
fn finish_body<'c>(
    program: &Program,
    id: FunctionId,
    mut table: Table<'c>,
    types: &mut TypeStore,
    mut typing: BodyTyping,
    own: Own,
    instances: Vec<Instance>,
    query: Option<String>,
    mut diagnostics: Vec<Diagnostic>,
    linear_head: bool,
    signatures: &Signatures,
) -> (PendingBody<'c>, Vec<Diagnostic>) {
    let file = program.file(id.module);
    let body = program.body(id).expect("a checked function has a body");
    let body_range = body.exprs[body.root].range;
    settle(&mut table, file, body_range, &mut diagnostics);
    // ここまでの最後のモードの書き出しは`:type`の書き出しだけである
    let missed = missed_cycle(&table, file, body_range);
    debug_assert!(missed.is_none(), "a `:type` export met a cycle");
    diagnostics.extend(missed);
    // ここから後は型を束ねない。Kindは、解けた型にだけ問う(docs/spec/types.mdの「推論」)
    table.solve_kinds();
    var::classify(file, body, &mut table, types, &mut typing);
    scope::report(
        program,
        file,
        body,
        &mut table,
        types,
        &typing,
        &mut diagnostics,
    );
    let has_errors = eml_diagnostics::has_errors(&diagnostics);
    // 失敗を捨てると、合わない型を持つ本体や、失敗した呼び出しの許しの関係を捨てた本体を受理する
    // (`Table::settle_permits`)
    assert!(
        has_errors || !table.failed,
        "a failed unification is never silent"
    );
    // 誤りのある本体は確かめられない。誤りの診断があることは`Session`が確かめる
    table.unverified |= body.has_errors
        || has_errors
        || !scope::openings_hold(program, &table, &typing.scopes)
        || scope::escaping(body, &table, &typing).is_some();
    let reliable = usage::reliable(body, diagnostics.is_empty()) && !linear_head;
    let implicit_drops = usage::constrain(
        program,
        file,
        body,
        &mut typing,
        signatures,
        &mut table,
        types,
        reliable,
    );
    carry::constrain(
        program,
        file,
        body,
        &typing,
        &mut table,
        reliable,
        &implicit_drops,
    );
    (
        PendingBody {
            table,
            typing,
            own,
            instances,
            reliable,
            query,
            implicit_drops,
        },
        diagnostics,
    )
}

/// 段1の本体の型を、SCCの解から求めたKind変数の値`kinds`を使って`TypeStore`に書き出し、本体の`joins`も返す。
/// rowの分類は生きている表が要るので、ここでする。書き出しが閉路に出会えば、本体の範囲`body_range`のE2005も返す。
pub(crate) fn export_body(
    pending: PendingBody<'_>,
    kinds: BodyKinds<'_>,
    types: &mut TypeStore,
    file: FileId,
    body_range: TextRange,
) -> (BodyTypes, Vec<Vec<u32>>, Option<Diagnostic>) {
    let PendingBody {
        table,
        typing,
        own,
        implicit_drops,
        ..
    } = pending;
    // 式、局所変数、パターン、具体化の型は表の同じ節点を共有するので、1つの `Exporter` で書き出し、各節点を1回だけ
    // 書き出す。`joins` の番号は初めて現れた順に振るので、この書き出しの順 (式、局所変数、パターン、具体化、更新、
    // 捨てたフィールド、`var` の変数) が番号を決める (docs/spec/types.md の
    // 「宣言の Kind 変数の番号」)
    let mut exporter = Exporter::solved(&table, types, kinds);
    let mut body_types = BodyTypes::default();
    for (expr, &ty) in typing.exprs.iter() {
        body_types.exprs.insert(expr, exporter.export(ty));
    }
    for (local, &ty) in typing.locals.iter() {
        body_types.locals.insert(local, exporter.export(ty));
    }
    for (pat, &ty) in typing.pats.iter() {
        body_types.pats.insert(pat, exporter.export(ty));
    }
    // row は型引数と同じく本体全体の単一化が終わってから分類する。rigid な row 変数がこの定義のものかを見分けられる
    // のは、表が生きている今だけである (docs/spec/types.md の
    // 「row の具体化の記録」)
    let own_rows = own.rigids.row_vars();
    let classify = |row: &Row| table.row_yield(row, &own_rows);
    // 本体全体の検査が終わってから `exprs` と一緒に書き出す。後の文の単一化で決まった型引数を含めるためで、
    // carry が足すのは Kind の制約だけである
    for (expr, (decl, args, rows)) in typing.instantiations.iter() {
        let args = args.iter().map(|&arg| exporter.export(arg)).collect();
        let rows = rows
            .iter()
            .map(|&var| table.row_var_yield(var, &own_rows))
            .collect();
        body_types.instantiations.insert(
            expr,
            Instantiation {
                decl: *decl,
                args,
                rows,
            },
        );
    }
    body_types.body_yield = typing.ambient.as_ref().map_or(RowYield::Never, classify);
    body_types.first_arrow_yield = match table.shape(own.ty) {
        TyShape::Fn { row, .. } => classify(row),
        _ => RowYield::Never,
    };
    for (expr, row) in typing.lambdas.iter() {
        body_types.lambda_yields.insert(expr, classify(row));
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "鍵ごとに行の分類を写すだけで、回る順は結果に届かない"
    )]
    let arrow_yields = typing
        .arrows
        .iter()
        .map(|(&key, row)| (key, classify(row)))
        .collect();
    body_types.arrow_yields = arrow_yields;
    body_types.mask_table = typing.mask_table.into_items().into();
    body_types.masks = typing.masks;
    body_types.implicit_drops = implicit_drops;
    body_types.fields = typing.fields;
    for (expr, update) in typing.updates.iter() {
        let update = Update {
            ctor: update.ctor,
            written: update.written.clone(),
            fields: update
                .fields
                .iter()
                .map(|&ty| exporter.export(ty))
                .collect(),
        };
        body_types.updates.insert(expr, update);
    }
    for (var, &ty) in typing.vars.iter() {
        let var_type = VarType {
            ty: exporter.export(ty),
            class: typing.var_classes[var],
        };
        body_types.vars.insert(var, var_type);
    }
    body_types.indexes = typing.indexes;
    let joins = exporter.into_joins();
    let missed = missed_cycle(&table, file, body_range);
    (body_types, joins, missed)
}

/// `Unr` とみなすシグネチャの型変数。制約 `C a` は `a ≤ Unr` を意味し、instance の本体は頭の型変数を、既定のメソッドは
/// クラスの型変数を `Unr` とみなして検査する
/// (docs/spec/types.md の「`Unr` のクラス」)。既定のメソッドのクラスの型変数は
/// 制約 `C a` にも現れるが、instance のメソッドの頭の型変数とそろえて並べる。
fn unrestricted_vars(
    program: &Program,
    function: &Function,
    signature: &Signature,
) -> Vec<TypeVarId> {
    let class_side = match function.kind {
        FunctionKind::InstanceMethod(instance, _) => program[instance].generics.type_vars().len(),
        FunctionKind::DefaultMethod(_) => 1,
        FunctionKind::Defined
        | FunctionKind::Extern(_)
        | FunctionKind::C(_)
        | FunctionKind::Input(_) => 0,
    };
    let mut vars: Vec<TypeVarId> = signature
        .generics
        .type_vars()
        .iter()
        .take(class_side)
        .map(|(var, _)| var)
        .collect();
    vars.extend(
        signature
            .constraints
            .iter()
            .map(|constraint| constraint.var),
    );
    vars
}

/// 本体のない宣言の Kind のスキーム。宣言から出る制約だけを持つ問題を、1つの宣言だけの SCC として解く。
fn declaration_schemes(
    program: &Program,
    context: &Context,
    signatures: &Signatures,
) -> FxHashMap<ValueItem, KindScheme> {
    let mut problems: Vec<(ValueItem, KindProblem)> = Vec::new();
    // extern の関数は本体を持たないので、部分適用のクロージャの Kind だけを宣言から出す
    // (docs/spec/types.md の「関数型」)
    for (id, function) in program.functions().filter(|(_, function)| {
        matches!(function.kind, FunctionKind::Extern(_) | FunctionKind::C(_))
    }) {
        let (Some(shape), Some(signature)) = (signatures.functions.get(id), &function.signature)
        else {
            continue;
        };
        let arity = signature.arity();
        let problem = declaration_problem(context, shape, &signature.generics, |table, own| {
            table.closure_kinds(own.ty, arity, &[]);
            // 引数に現れる型変数は`Unr`である。本体がないので、externが引数をどう使うかをKindに推論できない。
            // 結果だけに現れる型変数 (`exit`、`MutArray.empty`) と、関数型の引数の最後の結果にだけ現れる型変数は縛らない
            // (docs/spec/internal.mdの「`extern`」)
            let held = match function.kind {
                FunctionKind::Extern(Some(e)) => e.row().held,
                _ => &[],
            };
            // 番地の型 (`Ref h a`) はハンドルでない。その行は番地の値を読み書きするので、型引数を`Unr`に縛る
            // (docs/spec/internal.mdの「`extern`」)。領域は値を持たないので、どの型の領域の型引数も縛らない
            // (docs/spec/types.mdの「領域の型引数」)
            let inert = |def: eml_hir::TypeDefId, index: usize| {
                program[def].region_params[index]
                    || matches!(program[def].kind, TypeDefKind::Extern(Some(ty))
                        if !ty.row().kind_follows_params && ty.row().address.is_none())
            };
            for var in param_type_vars(signature, arity, held, &inert) {
                table.kind_at_most(own.rigids.ty(var), Bound::Const(Linearity::Unr));
            }
        });
        problems.push((ValueItem::Function(id), problem));
    }
    // メソッドも本体を持たないので、extern の関数と同じく宣言だけから作る
    // (docs/spec/types.md の「instance と既定のメソッドの検査」)
    for (id, method) in program.methods() {
        let shape = &signatures.methods[id];
        let generics = &method.signature.generics;
        let arity = method.signature.arity();
        let problem = declaration_problem(context, shape, generics, |table, own| {
            table.closure_kinds(own.ty, arity, &[]);
            // クラスの型変数 (番号 0) とメソッド自身の制約の型変数は、制約 `C a` があるので `Unr` である
            let class_var = generics.type_vars().iter().map(|(var, _)| var).take(1);
            let constrained = method.signature.constraints.iter().map(|c| c.var);
            for var in class_var.chain(constrained) {
                table.kind_at_most(own.rigids.ty(var), Bound::Const(Linearity::Unr));
            }
        });
        problems.push((ValueItem::Method(id), problem));
    }
    for (id, operation) in program.operations() {
        let shape = &signatures.operations[id];
        let generics = &operation.signature.generics;
        let problem = declaration_problem(context, shape, generics, |table, own| {
            table.closure_kinds(own.ty, operation.arity, &[]);
            // エフェクトの型引数は handle ごとに具体的な型で節を検査するので、`Unr` に固定しない
            let effect_kinds: Vec<KindVar> = own
                .rigids
                .effect_args(operation)
                .into_iter()
                .map(|ty| table.kind_bound(ty))
                .filter_map(|bound| match bound {
                    Bound::Var(var) => Some(var),
                    Bound::Const(_) => None,
                })
                .collect();
            // 結果の型は縛らない。`never fail : String -> a` をどの型としても使えるようにするため。呼ぶ側から節へ渡る位置の
            // 矢印は、形がすでに `Unr` に固定している (`Arrows::OperationResult`)
            let mut spine = own.ty;
            for _ in 0..operation.arity {
                let &TyShape::Fn { param, ret, .. } = table.shape(spine) else {
                    break;
                };
                table.unrestricted(param, &effect_kinds);
                spine = ret;
            }
        });
        problems.push((ValueItem::Operation(id), problem));
    }
    let mut schemes = FxHashMap::default();
    for (decl, problem) in &problems {
        schemes.insert(*decl, declaration_scheme(*decl, problem, &schemes));
    }
    for (id, constructor) in program.constructors() {
        let shape = &signatures.constructors[id];
        let generics = &program[constructor.ty].generics;
        let mut joins = Vec::new();
        let mut problem = declaration_problem(context, shape, generics, |table, own| {
            joins = table.closure_kinds(own.ty, constructor.fields.len(), &[]);
        });
        // 部分適用のjoinの変数を補助の変数として残す。宣言自身の変数だけでは、矢印ごとに前のどのフィールドとも組を
        // 持つことになり、フィールドの数の2乗の組になる(docs/spec/types.mdの「推論」)
        problem.own.lin.extend(&joins);
        let decl = ValueItem::Constructor(id);
        let mut scheme = declaration_scheme(decl, &problem, &schemes);
        scheme.aux_lin = joins.len() as u32;
        debug_assert!(
            bounds_only_fresh_variables(shape, &scheme),
            "the scheme of `{}` bounds a type parameter",
            constructor.name
        );
        schemes.insert(decl, scheme);
    }
    schemes
}

/// コンストラクタのスキームが、部分適用の矢印とjoinの変数だけを縛るか。射影と更新は矢印を使わず、フィールドの型を
/// 代入で作ってスキームを写さない(docs/spec/types.mdの「フィールドの解決」)。スキームが型引数やrowの引数を縛れば、
/// その制約が射影と更新から落ちる。
fn bounds_only_fresh_variables(shape: &Shape, scheme: &KindScheme) -> bool {
    let params: FxHashSet<KindVar> = shape.rigids.iter().map(|&(_, mu)| mu).collect();
    scheme.mult.is_empty()
        && scheme.carries.is_empty()
        && scheme.lin.iter().all(|&(_, upper)| match upper {
            Bound::Var(var) => !params.contains(&var),
            Bound::Const(_) => false,
        })
}

/// 本体のない宣言の問題を、1つの宣言だけのSCCとして解いたスキーム。
fn declaration_scheme(
    decl: ValueItem,
    problem: &KindProblem,
    schemes: &FxHashMap<ValueItem, KindScheme>,
) -> KindScheme {
    let solution = solve_scc(&[(decl, problem)], schemes);
    // 宣言の問題の制約はすべて宣言の由来(`Provenance::Declaration`)で、それだけでは破れないので、報告する違反はない
    debug_assert!(solution.violated.is_empty());
    solution.schemes.into_iter().next().unwrap_or_default()
}

/// シグネチャの一番外側の `arity` 個の矢印の引数の型に現れる型変数。row の型引数も含む。関数型の引数については、
/// 最後の結果にだけ現れる型変数を除く。`held` は表の預かる印で、印の立つ引数の型変数は集めない。`inert` が真の型引数
/// (領域と、Kindに効かないハンドルの型引数) の中の型変数も集めない。
fn param_type_vars(
    signature: &Signature,
    arity: usize,
    held: &[bool],
    inert: &dyn Fn(eml_hir::TypeDefId, usize) -> bool,
) -> Vec<TypeVarId> {
    let mut vars = Vec::new();
    let mut spine = signature.ty;
    for index in 0..arity {
        let TypeRefKind::Fn { param, ret, .. } = &signature.types[spine].kind else {
            break;
        };
        // 預かる引数の値を処理系は写さず、高々1回返すか落とすだけである (docs/spec/internal.mdの「`extern`」)
        if held.get(index).copied().unwrap_or(false) {
            spine = *ret;
            continue;
        }
        let mut collect = |var| {
            if !vars.contains(&var) {
                vars.push(var);
            }
        };
        let mut callback = *param;
        if matches!(signature.types[callback].kind, TypeRefKind::Fn { .. }) {
            // コールバックの最後の結果は extern が受け取る値で、extern はそれを高々1回使う。
            // そこにだけ現れる型変数は`Unr`に固定しない (docs/spec/internal.mdの「`extern`」)
            while let TypeRefKind::Fn {
                param, row, ret, ..
            } = &signature.types[callback].kind
            {
                eml_hir::visit_type_vars(&signature.types, *param, &mut collect);
                eml_hir::visit_row_type_vars(&signature.types, row, &mut collect);
                callback = *ret;
            }
        } else {
            visit_values(signature, callback, inert, &mut collect);
        }
        spine = *ret;
    }
    vars
}

/// `visit_type_vars`と同じだが、`inert`が真の型引数の中には下りない。ハンドル(`Chan a`)なら、処理系はその番号だけを
/// 読み、中身の値に触れないためである(docs/spec/internal.mdの「`extern`」)。
fn visit_values(
    signature: &Signature,
    id: eml_hir::TypeRefId,
    inert: &dyn Fn(eml_hir::TypeDefId, usize) -> bool,
    visit: &mut impl FnMut(TypeVarId),
) {
    let types = &signature.types;
    match &types[id].kind {
        eml_hir::TypeRefKind::Con(def, args, rows) => {
            for (index, &arg) in args.iter().enumerate() {
                if !inert(*def, index) {
                    visit_values(signature, arg, inert, visit);
                }
            }
            for row in rows {
                eml_hir::visit_row_type_vars(types, row, visit);
            }
        }
        eml_hir::TypeRefKind::Tuple(args) => {
            for &arg in args {
                visit_values(signature, arg, inert, visit);
            }
        }
        _ => eml_hir::visit_type_vars(types, id, visit),
    }
}

/// 宣言の形を使い捨ての表に置き、宣言から出る制約だけを足したKindの問題。
fn declaration_problem(
    context: &Context,
    shape: &Shape,
    generics: &Generics,
    constrain: impl FnOnce(&mut Table<'_>, &Own),
) -> KindProblem {
    let mut table = Table::new(context);
    let own = shape.instantiate_rigid(&mut table, generics);
    constrain(&mut table, &own);
    table.into_problem(Vec::new(), own.vars)
}

/// instance のメソッドと既定のメソッドの Kind のスキームが、クラスの側のスキームから導けることを確かめる (E2011。
/// docs/spec/types.md の「instance と既定のメソッドの検査」)。クラスの側の
/// スキームは、関数の形に宣言から出る制約だけを足して作る。関数の形はクラスの型変数を頭の型に置き換えたメソッドの
/// シグネチャなので、前提の「頭の型に置き換えたこと」は形が受け持つ。関数のスキームと同じ形から作るので、2つの
/// スキームは同じ Kind 変数の番号を使う。
///
/// 使った回数を数えられない本体 (`unreliable`) は確かめない。その本体のスキームには、由来を記録しない使用回数の制約が
/// 残っていて、それをもとに E2011 を出すと誤りの連鎖になるためである (docs/spec/types.md の「エラーの扱い」)。
fn check_method_kinds(
    program: &Program,
    context: &Context,
    signatures: &Signatures,
    bodies: &ItemMap<Function, BodyTypes>,
    unreliable: &FxHashSet<FunctionId>,
    schemes: &FxHashMap<ValueItem, KindScheme>,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for (id, function) in program.functions() {
        let (instance, method) = match function.kind {
            FunctionKind::InstanceMethod(instance, method) => (Some(instance), method),
            FunctionKind::DefaultMethod(method) => (None, method),
            FunctionKind::Defined
            | FunctionKind::Extern(_)
            | FunctionKind::C(_)
            | FunctionKind::Input(_) => continue,
        };
        if unreliable.contains(&id) || bodies.get(id).is_none() {
            continue;
        }
        let decl = ValueItem::Function(id);
        let (Some(shape), Some(signature), Some(scheme)) = (
            signatures.functions.get(id),
            &function.signature,
            schemes.get(&decl),
        ) else {
            continue;
        };
        let arity = program[method].signature.arity();
        let unrestricted = unrestricted_vars(program, function, signature);
        let problem = declaration_problem(context, shape, &signature.generics, |table, own| {
            table.closure_kinds(own.ty, arity, &[]);
            for &var in &unrestricted {
                table.kind_at_most(own.rigids.ty(var), Bound::Const(Linearity::Unr));
            }
        });
        let solution = solve_scc(&[(decl, &problem)], schemes);
        debug_assert!(solution.violated.is_empty());
        let class_side = solution.schemes.into_iter().next().unwrap_or_default();
        // instanceのメソッドと既定のメソッドの関数を参照するものはないので、その関数自身の多重度の変数には
        // 境界が付かない (docs/spec/types.mdの「instance と既定のメソッドの検査」)。
        assert!(
            scheme.mult.is_empty(),
            "a method function bounds no multiplicity variable"
        );
        let missing = unentailed(&class_side, scheme);
        if missing.is_empty() {
            continue;
        }
        let name = &program[method].name;
        let message = match instance {
            Some(instance) => format!(
                "`{name}` in the instance for `{}` needs more than the signature of `{name}` allows",
                instance_head(program, instance)
            ),
            None => {
                format!("the default `{name}` needs more than the signature of `{name}` allows")
            }
        };
        let diagnostic = Diagnostic::error(
            codes::METHOD_KIND_MISMATCH,
            message,
            Label::new(
                program.file(id.module),
                function.name_range,
                "this definition",
            ),
        )
        .with_note(
            "the signature of a method leaves its own type variables free to be linear, and this definition copies, drops or keeps a value of such a type",
        );
        diagnostics.push(diagnostic);
    }
    diagnostics
}

/// 違反を報告する由来を`origins`に足す。`run`は1つの違反か、同じ節点の射影が捨てる要素の違反の列で、列なら、違反した
/// 上限を持つ要素と、それを捨てる射影の組ごとの由来になる。
fn report_origins(
    program: &Program,
    signatures: &Signatures,
    run: &[Violation],
    origins: &mut Vec<KindOrigin>,
) {
    let mut discarded: Option<(&ProjectionSites, Vec<u32>)> = None;
    for violation in run {
        match violation {
            Violation::At(origin) => origins.push(origin.clone()),
            Violation::Discards(sites, held) => {
                let (_, elements) = discarded.get_or_insert_with(|| (sites, Vec::new()));
                elements.extend(signatures.elements(sites, *held));
            }
        }
    }
    let Some((sites, mut elements)) = discarded else {
        return;
    };
    elements.sort_unstable();
    elements.dedup();
    for &(range, taken, section) in &sites.sites {
        for &element in elements.iter().filter(|&&element| element != taken) {
            let name = match sites.ctor {
                None => element.to_string(),
                Some(ctor) => usage::field_name(program, ctor, element).to_string(),
            };
            let tuple = sites.ctor.is_none();
            origins.push(KindOrigin {
                span: Span {
                    file: sites.file,
                    range,
                },
                reason: KindReason::DiscardedField {
                    name,
                    site: DiscardSite::Projection { tuple, section },
                },
            });
        }
    }
}

/// Kind の制約の違反は、線形な値の誤った使い方である (docs/spec/linearity.md)。ファイルと位置の順に並べ、同じ範囲の由来は `KindReason::order_key` の順に並べる。
/// 同じ値の持ち越しの違反は、呼び出しの位置が最も前のものだけを報告する (docs/implementation/diagnostics.md の E3006)。
fn report_violations(
    program: &Program,
    files: &SourceFiles,
    types: &TypeStore,
    bodies: &ItemMap<Function, BodyTypes>,
    mut origins: Vec<KindOrigin>,
) -> Vec<Diagnostic> {
    origins.sort_by_cached_key(|origin| {
        (
            origin.span.file,
            origin.span.range.start(),
            origin.span.range.end(),
            origin.reason.order_key(types, &program.names),
        )
    });
    origins.dedup();
    let twice = |origin: &KindOrigin| matches!(origin.reason, KindReason::UsedMoreThanOnce { .. });
    let losing = match origins.iter().any(twice) {
        true => heap::losing(program, bodies, types),
        false => FxHashSet::default(),
    };
    let mut carried = FxHashSet::default();
    let mut out = Vec::new();
    for origin in origins {
        // 値の範囲は由来と同じファイルにある。別のファイルの値は、範囲が同じでも別の値である
        if let KindReason::CarriedAcross { value, .. } = &origin.reason
            && !carried.insert((origin.span.file, value.key()))
        {
            continue;
        }
        out.push(report::linear_misuse(
            program, files, types, &losing, &origin,
        ));
    }
    out
}

/// 段0の形と段2のスキームを、宣言ごとの結果にまとめる。この時点で、形を持つ宣言はすべてスキームを持つ。extern の
/// 関数、メソッド、操作、コンストラクタは `declaration_schemes` が、本体に問題のない関数は `check_module` が
/// (制約がなければ空のスキームを)、解いた SCC の関数は SCC の解が入れるためである。`joins` は本体を書き出した関数の
/// ものである。
#[allow(clippy::too_many_arguments)]
fn typed_program(
    signatures: Signatures,
    mut schemes: FxHashMap<ValueItem, KindScheme>,
    mut joins: FxHashMap<FunctionId, Vec<Vec<u32>>>,
    bodies: ItemMap<Function, BodyTypes>,
    inputs: ItemMap<Function, InputType>,
    query: Option<String>,
    mut types: TypeStore,
) -> TypedProgram {
    let decls = signatures
        .into_decls()
        .map(|(decl, shape)| {
            let kinds = schemes
                .remove(&decl)
                .expect("every declaration has a Kind scheme");
            let joins = match decl {
                ValueItem::Function(id) => joins.remove(&id).unwrap_or_default(),
                ValueItem::Operation(_)
                | ValueItem::Constructor(_)
                | ValueItem::Method(_)
                | ValueItem::Binding(_) => Vec::new(),
            };
            let facts = scheme_facts(&kinds, shape.lin_vars);
            let declared = DeclType {
                ty: shape.export(&mut types, Some(&facts)),
                shape,
                kinds,
                facts,
                joins,
            };
            (decl, declared)
        })
        .collect();
    TypedProgram {
        types,
        decls,
        bodies,
        uniform: Uniform::default(),
        inputs,
        query,
        c_shapes: FxHashMap::default(),
        verified: true,
    }
}

fn check_main(
    program: &Program,
    context: &Context,
    signatures: &Signatures,
    id: FunctionId,
    types: &mut TypeStore,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let function = &program[id];
    let (Some(shape), Some(signature)) = (signatures.functions.get(id), &function.signature) else {
        return;
    };
    // 未定義のエフェクトや解決できなかった型変数・row 変数の跡から E2004 を連鎖させないため
    // (docs/spec/types.md の「エラーの扱い」)
    if has_error(&signature.types, signature.ty) {
        return;
    }
    let found = shape.export(types, None);
    // rowのラベルは`IO`、`Panic`と、`std.Async`を読み込んでいれば`Async`である。どれも省けて、順は問わない
    // (docs/spec/modules.md の「モジュール」)
    let allowed: Vec<_> = [
        Some(program.io()),
        Some(program.panic()),
        program.async_effect(),
    ]
    .into_iter()
    .flatten()
    .collect();
    let main_type = |types: &mut TypeStore, effects: EffectSet| {
        types.intern(TypeKind::Fn {
            param: types.unit(),
            lin: Lin::Unr,
            row: RowType::new(effects, Arc::default(), None),
            ret: types.unit(),
        })
    };
    let fits = match types.kind(found) {
        // 根のタスクの底は`Async`のhandlerを1つだけかぶせるので、`Async`は高々1回である。重ねた`IO`と`Panic`は
        // 1つにまとまる (docs/spec/modules.mdの「モジュール」)
        TypeKind::Fn { row, .. }
            if row.tail.is_none()
                && row.effects().repeat() <= 1
                && row.effects().iter().all(|effect| allowed.contains(&effect)) =>
        {
            // 同じ形の型は同じ ID なので、書いたラベルで作った型と ID を比べれば、ほかの部分を比べたことになる
            let effects = row.effects().clone();
            found == main_type(types, effects)
        }
        _ => false,
    };
    if !types.contains_error(found) && !fits {
        let expected = main_type(types, context.collect(allowed.iter().copied()));
        diagnostics.push(Diagnostic::error(
            codes::INVALID_MAIN_TYPE,
            format!(
                "`main` must have type `{}`, with {} label optional",
                types.display(expected, &program.names.view(Some(id.module))),
                if allowed.len() == 2 { "either" } else { "each" }
            ),
            Label::new(
                program.file(id.module),
                signature.range,
                format!(
                    "found `{}`",
                    types.display(found, &program.names.view(Some(id.module)))
                ),
            ),
        ));
    }
}

fn has_error(types: &Arena<TypeRef>, id: TypeRefId) -> bool {
    match &types[id].kind {
        TypeRefKind::Error => true,
        TypeRefKind::Con(_, args, rows) => {
            args.iter().any(|&arg| has_error(types, arg))
                || rows.iter().any(|row| row_has_error(types, row))
        }
        TypeRefKind::Tuple(elements) => elements.iter().any(|&element| has_error(types, element)),
        TypeRefKind::Var(_) | TypeRefKind::Hidden(_) => false,
        TypeRefKind::Fn {
            param, row, ret, ..
        } => row_has_error(types, row) || has_error(types, *param) || has_error(types, *ret),
    }
}

fn row_has_error(types: &Arena<TypeRef>, row: &RowRef) -> bool {
    match row {
        RowRef::Closed { labels, .. } | RowRef::Open { labels, .. } => {
            labels.args.iter().any(|&arg| has_error(types, arg))
        }
        RowRef::Omitted => false,
        RowRef::Error => true,
    }
}

#[cfg(test)]
mod tests {
    use eml_diagnostics::TextRange;

    use super::{Context, KindScheme, Lin, TypeKind, TypeStore, report_violations, scheme_facts};
    use crate::kind::Bound;
    use crate::kind::eval::values;
    use crate::kind::solve::residual_of;
    use crate::kind::{CallKind, CarriedValue, KindOrigin, KindReason, Span};
    use crate::ty::Linearity;

    #[test]
    fn settle_reports_a_bind_left_in_the_window() {
        let (program, _) = crate::test_program_with_files("");
        let context = crate::context::Context::new(&program);
        let file = program.file(program.entry.unwrap());
        let range = |start: u32| TextRange::new(start.into(), (start + 1).into());
        let body = range(0);
        let list = context.lang.list;
        let mut diagnostics = Vec::new();
        for origin in [Some(range(5)), None] {
            let mut table = crate::table::Table::new(&context);
            let x = table.fresh_var();
            let mut tower = x;
            for _ in 0..60 {
                tower = table.alloc(crate::table::TyShape::Con(list, vec![tower], Vec::new()));
            }
            let v = table.fresh_var();
            assert_eq!(table.unify(v, tower), Ok(()));
            table.set_kind_origin(match origin {
                Some(range) => crate::kind::Provenance::At(
                    KindOrigin {
                        span: Span { file, range },
                        reason: KindReason::Unified,
                    }
                    .into(),
                ),
                None => crate::kind::Provenance::Unattributed(Span { file, range: body }),
            });
            assert_eq!(table.unify(x, tower), Ok(()));
            super::settle(&mut table, file, body, &mut diagnostics);
            super::settle(&mut table, file, body, &mut diagnostics);
        }
        let reported: Vec<_> = diagnostics
            .iter()
            .map(|d| (d.code, d.primary.range))
            .collect();
        assert_eq!(
            reported,
            [
                (crate::codes::INFINITE_TYPE, range(5)),
                (crate::codes::INFINITE_TYPE, body)
            ]
        );
    }

    #[test]
    fn a_cycle_a_final_export_meets_is_reported_once_at_the_body() {
        let (program, _) = crate::test_program_with_files("");
        let context = crate::context::Context::new(&program);
        let file = program.file(program.entry.unwrap());
        let body = TextRange::new(0.into(), 1.into());
        let list = context.lang.list;
        let mut table = crate::table::Table::new(&context);
        let x = table.fresh_var();
        let mut tower = x;
        for _ in 0..60 {
            tower = table.alloc(crate::table::TyShape::Con(list, vec![tower], Vec::new()));
        }
        let v = table.fresh_var();
        assert_eq!(table.unify(v, tower), Ok(()));
        // 先送りした閉路を、パスを走らせずに最後のモードで書き出す
        assert_eq!(table.unify(x, tower), Ok(()));
        let mut types = crate::store::TypeStore::for_program(&program);
        let names = crate::table::VarNames::default();
        crate::table::Exporter::named(&table, &mut types, &names).export(tower);
        let missed = super::missed_cycle(&table, file, body).expect("the export met a cycle");
        assert_eq!(
            (missed.code, missed.primary.range),
            (crate::codes::INFINITE_TYPE, body)
        );
        assert!(super::missed_cycle(&table, file, body).is_none());
    }

    #[test]
    fn carried_values_in_different_files_are_reported_separately() {
        // 範囲が同じでも、ファイルが違えば別の値である
        let (program, files) = crate::test_program_with_files("");
        let prelude = program.file(program.prelude);
        let entry = program.file(program.entry.unwrap());
        let range = TextRange::new(0.into(), 1.into());
        let origin = |file| KindOrigin {
            span: Span { file, range },
            reason: KindReason::CarriedAcross {
                value: CarriedValue::Temporary(range),
                multi: None,
                call: CallKind::Call,
            },
        };
        let types = crate::TypeStore::for_program(&program);
        let reported = report_violations(
            &program,
            &files,
            &types,
            &eml_hir::ItemMap::default(),
            vec![origin(entry), origin(prelude)],
        );
        let files: Vec<_> = reported.iter().map(|d| d.primary.file).collect();
        assert_eq!(files, vec![prelude, entry]);
    }

    #[test]
    fn omitted_returns_with_equal_cut_texts_are_reported_in_any_order() {
        // 2つの状態の型は`TYPE_TEXT_LIMIT - 1`文字目より後でだけ違うので、鍵の切ったテキストは等しい。`dedup`は
        // 由来の全体を比べるので2件とも残り、文言も同じなので、入力の順によらず同じ報告になる
        let (program, files) = crate::test_program_with_files("");
        let file = program.file(program.entry.unwrap());
        let range = TextRange::new(0.into(), 1.into());
        let mut types = crate::TypeStore::for_program(&program);
        let mut omitted = |tail: &str| KindOrigin {
            span: Span { file, range },
            reason: KindReason::OmittedReturn {
                ty: types.intern(crate::store::TypeKind::Rigid(format!(
                    "{}{tail}",
                    "a".repeat(crate::store::TYPE_TEXT_LIMIT - 1)
                ))),
            },
        };
        let (first, second) = (omitted("xx"), omitted("yy"));
        let key = |origin: &KindOrigin| origin.reason.order_key(&types, &program.names);
        assert_eq!(key(&first), key(&second));
        let report = |origins| {
            report_violations(
                &program,
                &files,
                &types,
                &eml_hir::ItemMap::default(),
                origins,
            )
        };
        let reported = report(vec![first.clone(), second.clone()]);
        assert_eq!(reported.len(), 2);
        assert_eq!(reported, report(vec![second, first]));
    }

    #[test]
    fn a_held_parameter_leaves_its_type_variables_free() {
        // `std.MutArray.read : MutArray a -> Int -> <Panic> (a, MutArray a)` の `a` は1つ目の引数にだけ現れる
        let program = crate::test_program("import std.MutArray\n");
        let signature = program
            .functions()
            .find(|(_, function)| {
                function.kind
                    == eml_hir::FunctionKind::Extern(Some(eml_extern::Extern::MutArrayRead))
            })
            .and_then(|(_, function)| function.signature.as_ref())
            .expect("the std declares `read`");
        assert!(super::param_type_vars(signature, 2, &[true, false], &|_, _| false).is_empty());
        assert_eq!(
            super::param_type_vars(signature, 2, &[false, false], &|_, _| false).len(),
            1
        );
    }

    #[test]
    fn a_handle_parameter_leaves_its_type_variables_free() {
        // `MutArray.read` の `a` は `MutArray a` の中にだけ現れる。`MutArray` をハンドルとして渡すと、その中の `a` は数えない
        let program = crate::test_program("import std.MutArray\n");
        let signature = program
            .functions()
            .find(|(_, function)| {
                function.kind
                    == eml_hir::FunctionKind::Extern(Some(eml_extern::Extern::MutArrayRead))
            })
            .and_then(|(_, function)| function.signature.as_ref())
            .expect("the std declares `read`");
        let eml_hir::TypeRefKind::Fn { param, .. } = &signature.types[signature.ty].kind else {
            panic!("`read` is a function");
        };
        let eml_hir::TypeRefKind::Con(handle_def, ..) = &signature.types[*param].kind else {
            panic!("the first parameter is `MutArray a`");
        };
        let held = [false, false];
        assert_eq!(
            super::param_type_vars(signature, 2, &held, &|_, _| false).len(),
            1
        );
        assert!(
            super::param_type_vars(signature, 2, &held, &|def, _| def == *handle_def).is_empty()
        );
    }

    /// `n`個の型引数を持つ`data Big`と、それをそのままフィールドに持つコンストラクタ`Big`を検査した結果。
    fn big(
        n: usize,
    ) -> (
        eml_hir::Program,
        crate::TypedProgram,
        eml_hir::ConstructorId,
    ) {
        let params: Vec<String> = (0..n).map(|i| format!(" a{i}")).collect();
        let params = params.concat();
        let text = format!("data Big{params} =\n  | Big{params}\n");
        let (program, files) = crate::test_program_with_files(&text);
        let (typed, diagnostics) = crate::check(&program, &files);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let id = program
            .constructors()
            .find(|(_, constructor)| constructor.name == "Big")
            .map(|(id, _)| id)
            .expect("the program declares `Big`");
        (program, typed, id)
    }

    /// 射影と更新はコンストラクタのスキームを写さないので、スキームが矢印とjoinのほかを縛り始めたら、落としてはならない
    /// 制約を落とすことになる(`bounds_only_fresh_variables`)。
    #[test]
    fn constructor_schemes_bound_only_their_arrows() {
        let text = "\
import std.Async
import std.Atomic
import std.Chan
import std.Exec
import std.Gui
import std.Arena
import std.Http
import std.Net
import std.Signal
import std.Stream
import std.Test
import std.Tls

data Q a = | Q { q : a }
data P a b <e> =
  | P { x : a, y : (a, b), w : once Unit -> Unit, v : Unit -> <e> b, u : Q (a, b), t : List a }
data S a = | S { head : a, tail : Option (S a), step : a -> a }
data W a b = | W a b (a, once Unit -> b) Int
";
        let (program, files) = crate::test_program_with_files(text);
        let (typed, diagnostics) = crate::check(&program, &files);
        assert!(
            !eml_diagnostics::has_errors(&diagnostics),
            "{diagnostics:?}"
        );
        let mut bounded = Vec::new();
        for (id, constructor) in program.constructors() {
            let declared = &typed.decls[&eml_hir::ValueItem::Constructor(id)];
            assert!(
                super::bounds_only_fresh_variables(&declared.shape, &declared.kinds),
                "{}: {:?}",
                constructor.name,
                declared.kinds
            );
            if !declared.kinds.lin.is_empty() {
                bounded.push(constructor.name.as_str());
            }
        }
        for name in ["P", "S", "W"] {
            assert!(bounded.contains(&name), "{name} has no constraint to check");
        }
    }

    #[test]
    fn a_constructor_scheme_has_pairs_linear_in_its_fields() {
        // 矢印`k`の部分適用は前の`k`個のフィールドを捕まえる。joinの変数がなければ、組は{μ_j ≤ m_k : j < k}で
        // フィールドの数の2乗になる
        for n in [3, 64] {
            let (_, typed, id) = big(n);
            let declared = &typed.decls[&eml_hir::ValueItem::Constructor(id)];
            let pairs = declared.kinds.lin.len();
            assert!(pairs <= 3 * n, "{n} fields: {pairs} pairs");
        }
    }

    /// `name`のコンストラクタの問題を、joinの変数を補助の変数として残したスキームと、宣言自身の変数だけについて
    /// 残したスキーム(直の書き方)に解き、型引数に`Int`、`Lin`の矢印、`Poly`の矢印を置いたどの組でも、2つの
    /// `values`が同じになることを確かめる。`fix_last_arrow`なら最後の矢印の変数を`Unr`以下にし、`Unr`の固定が
    /// 補助の変数を通って伝わる道を試す。そうでなければ、`kind_values`も直の書き方と同じになることを確かめる
    fn agree(text: &str, name: &str, fix_last_arrow: bool) {
        let (program, files) = crate::test_program_with_files(text);
        let (mut typed, diagnostics) = crate::check(&program, &files);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let id = program
            .constructors()
            .find(|(_, constructor)| constructor.name == name)
            .map(|(id, _)| id)
            .expect("the program declares the constructor");
        let fields = program[id].fields.len();
        let decl = eml_hir::ValueItem::Constructor(id);
        let context = Context::new(&program);
        let generics = &program[program[id].ty].generics;
        let declared = &typed.decls[&decl];
        let lin_vars = declared.shape.lin_vars;
        let rigids: Vec<usize> = declared
            .shape
            .rigids
            .iter()
            .map(|(_, mu)| mu.index())
            .collect();
        let mut joins = Vec::new();
        let problem =
            super::declaration_problem(&context, &declared.shape, generics, |table, own| {
                joins = table.closure_kinds(own.ty, fields, &[]);
                if fix_last_arrow {
                    let arrow = (0..lin_vars)
                        .rev()
                        .find(|index| !rigids.contains(index))
                        .expect("the constructor has an arrow");
                    table.require_lin(
                        Bound::Var(own.vars.lin[arrow]),
                        Bound::Const(Linearity::Unr),
                    );
                }
            });
        let direct = KindScheme {
            lin: residual_of(&problem.lin, &problem.own.lin),
            ..KindScheme::default()
        };
        let mut kept = problem.own.lin.clone();
        kept.extend(&joins);
        let auxiliary = KindScheme {
            lin: residual_of(&problem.lin, &kept),
            aux_lin: joins.len() as u32,
            ..KindScheme::default()
        };
        let direct_facts = scheme_facts(&direct, lin_vars);
        let auxiliary_facts = scheme_facts(&auxiliary, lin_vars);
        let int = typed.types.int();
        let arrow = |types: &mut TypeStore, lin| {
            types.intern(TypeKind::Fn {
                param: int,
                lin,
                row: crate::effects::test_row(Vec::new(), None),
                ret: int,
            })
        };
        let args = [
            int,
            arrow(&mut typed.types, Lin::Lin),
            arrow(&mut typed.types, Lin::Poly),
        ];
        let n = rigids.len();
        for code in 0..args.len().pow(n as u32) {
            let chosen: Vec<_> = (0..n)
                .map(|i| args[code / args.len().pow(i as u32) % args.len()])
                .collect();
            let mut base = vec![Lin::Poly; lin_vars];
            for (&mu, &arg) in rigids.iter().zip(&chosen) {
                base[mu] = typed.types.linearity(arg);
            }
            let expected = values(lin_vars, |var| base[var], &direct_facts);
            assert_eq!(
                values(lin_vars, |var| base[var], &auxiliary_facts),
                expected,
                "{name} {chosen:?}"
            );
            if !fix_last_arrow {
                assert_eq!(
                    typed.kind_values(decl, &chosen, &typed.types),
                    expected,
                    "{name} {chosen:?}"
                );
            }
        }
    }

    #[test]
    fn constructor_kind_values_agree_with_the_scheme_without_joins() {
        let big = |n: usize| {
            let params: String = (0..n).map(|i| format!(" a{i}")).collect();
            format!("data Big{params} =\n  | Big{params}\n")
        };
        agree(&big(3), "Big", false);
        agree(&big(5), "Big", false);
        // 最後の矢印を`Unr`に固めると、それより前のフィールドはjoinの変数を通って`Unr`に固まる
        agree(&big(3), "Big", true);
        agree(&big(5), "Big", true);
        // 定数の`Lin`のフィールドは、joinの変数を通って後ろの矢印を`Lin`にする
        let lin_field = "data T : Lin =\n  | T\n\ndata L a b c =\n  | L a T b c\n";
        // 最後の矢印を`Unr`に固めると、`Lin`の値を捕まえる矢印を`Unr`にするので、問題が成り立たない。違反のある
        // スキームの値は決めないので、固めない場合だけを試す
        agree(lin_field, "L", false);
    }
}
