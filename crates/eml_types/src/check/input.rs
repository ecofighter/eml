//! REPL の入力の関数の検査 (docs/spec/types.md の「REPL の入力」)。入力は`Unit -> <IO, Panic> T`の関数
//! (そのrowで通らず`Unit -> <IO, Panic, Async> T`で通るなら、そちら。`:type`の問い合わせは`Unit -> <ρ> T`)で、`T`を
//! シグネチャなしで、局所の`let`と同じく単相に推論する。入力の関数はほかの関数から参照されないので、1つだけのSCCとして、
//! ほかの関数と同じ道でKindを解いて書き出す。

use eml_diagnostics::{Diagnostic, Label, SourceFiles};
use eml_hir::{EffectId, FunctionId, Generics, InputKind, Program, ValueItem};
use rustc_hash::FxHashMap;

use crate::context::Context;
use crate::kind::problem::{KindScheme, OwnVars};
use crate::shape::{Own, Rigids, closed_shape};
use crate::store::{EffectLabel, Lin, RowType, TypeId, TypeKind, TypeStore};
use crate::table::{ArrowLin, Label as RowLabel, Row, Table, Tail, Ty};
use crate::ty::Linearity;
use crate::{BodyTypes, InputDisplay, InputType, codes, satisfies};

use super::body::{BodyCheck, BodyTyping};
use super::constraints::Defaulting;
use super::report::AmbientSource;
use super::{PendingBody, Signatures, query};

/// 入力の関数の本体を検査する。`check_body`と同じくKindの制約を持った本体を返し、検査に使ったrowのラベルも返す。
/// `finish_input`は、そのラベルを入力の関数の型に書く。
pub(super) fn check_input<'c>(
    program: &Program,
    files: &SourceFiles,
    context: &'c Context,
    signatures: &Signatures,
    id: FunctionId,
    kind: InputKind,
    types: &mut TypeStore,
) -> (PendingBody<'c>, Vec<Diagnostic>, Vec<EffectId>) {
    let labels = vec![program.io(), program.panic()];
    let (body, diagnostics) = check_input_under(
        program, files, context, signatures, id, kind, types, &labels,
    );
    // `Async`は、`<IO, Panic>`で通らない入力にだけ許す。そこで通る入力は根のタスクを持たず、どのタスクの外でも動く
    // (docs/spec/types.md の「REPL の入力」)
    if let Some(effect) = program.async_effect()
        && diagnostics.iter().any(|d| d.code == codes::INPUT_EFFECT)
    {
        let labels = vec![program.io(), program.panic(), effect];
        let (body, diagnostics) = check_input_under(
            program, files, context, signatures, id, kind, types, &labels,
        );
        return (body, diagnostics, labels);
    }
    (body, diagnostics, labels)
}

/// 式と`let`の入力は、`labels`の閉じたrowの下で検査する。
#[expect(
    clippy::too_many_arguments,
    reason = "check_input's arguments and the row"
)]
fn check_input_under<'c>(
    program: &Program,
    files: &SourceFiles,
    context: &'c Context,
    signatures: &Signatures,
    id: FunctionId,
    kind: InputKind,
    types: &mut TypeStore,
    labels: &[EffectId],
) -> (PendingBody<'c>, Vec<Diagnostic>) {
    let mut table = Table::new(context);
    let result = table.fresh_var();
    let ambient = match kind {
        // 問い合わせは `<IO, Panic>` に閉じない。E2015 は起きない
        InputKind::Query => Row {
            labels: Vec::new(),
            tail: Tail::Var(table.fresh_row_var()),
        },
        InputKind::Expr | InputKind::Let(_) => Row::closed(
            labels
                .iter()
                .map(|&effect| RowLabel {
                    effect,
                    args: Vec::new(),
                })
                .collect(),
        ),
    };
    let unit = table.unit;
    let own = table.function_with(
        unit,
        ArrowLin::Known(Linearity::Unr),
        ambient.clone(),
        result,
    );
    let rigids = Rigids::new(&mut table, &Generics::default());
    let mut diagnostics = Vec::new();
    let mut checker = BodyCheck::new(
        program,
        files,
        id,
        &rigids,
        signatures,
        &mut table,
        types,
        &mut diagnostics,
        AmbientSource::Input,
    );
    checker.check_function(own);
    checker.start_solving();
    // 包含は、決まらない型を `Error` にする `undecided_binding` より前に解く。問い合わせの型に現れる row 変数は閉じない。
    // 閉じると `:type fn f -> f ()` の row が消え、型の一般さを失うためである (docs/spec/types.md の「REPL の入力」)
    let keep_open = match kind {
        InputKind::Query => vec![result],
        InputKind::Expr | InputKind::Let(_) => Vec::new(),
    };
    checker.solve_inclusions(&keep_open);
    checker.settle();
    if let InputKind::Let(binding) = kind {
        checker.undecided_binding(binding, result);
    }
    // 式の入力の決まらない型は、制約を解くときに `Unit` とみなす。問い合わせは型変数に残った制約を返させ、下の
    // `split_residuals` で文脈と `Unit` に分ける。`let` は決まらない型を誤りにしてあるので、決めない
    let defaulting = match kind {
        InputKind::Expr => Defaulting::Unit,
        InputKind::Query => Defaulting::Query,
        InputKind::Let(_) => Defaulting::None,
    };
    let residuals = checker.solve_constraints(defaulting);
    checker.settle();
    // 問い合わせの型の文字列は、変数を決める前の表で作る。書き出した型では、残った変数がすべて同じ `_` になるため
    let query = (kind == InputKind::Query).then(|| {
        let shown = query::shown_vars(checker.table, result);
        let context = checker.split_residuals(residuals, &shown);
        query::render(program, checker.table, result, &context)
    });
    let (typing, instances) = (checker.typing, checker.instances);
    default_unsolved(&mut table, &typing, result, kind == InputKind::Expr);
    // 問い合わせの row (ρ) が `default_unsolved` の後も開いていれば、ここで閉じる。`closed_shape` に開いた row を
    // 渡さないため
    if let Tail::Var(var) = table.resolve_row(&ambient).tail {
        table
            .close_row(var)
            .expect("an unsolved row variable closes to `<>`");
    }
    let own = Own {
        ty: own,
        rigids,
        vars: OwnVars::default(),
    };
    super::finish_body(
        program,
        id,
        table,
        types,
        typing,
        own,
        instances,
        query,
        diagnostics,
        false,
        signatures,
    )
}

/// 決まらずに残った変数を決める。row 変数はどの入力でも `<>` にする。型変数は、式の入力なら `Unit` にする。
/// 制約はもう `Unit` とみなして解いてあるので、書き出す型をそれに合わせる。
fn default_unsolved(table: &mut Table<'_>, typing: &BodyTyping, result: Ty, types: bool) {
    let roots = typing
        .exprs
        .values()
        .chain(typing.locals.values())
        .chain(typing.pats.values())
        .chain(typing.instantiations.values().flat_map(|(_, args, _)| args))
        .copied()
        .chain([result]);
    let (vars, rows) = table.unsolved(roots);
    if types {
        let unit = table.unit;
        for var in vars {
            table
                .unify(var, unit)
                .expect("an unsolved type variable unifies with `Unit`");
        }
    }
    for row in rows {
        table
            .close_row(row)
            .expect("an unsolved row variable closes to `<>`");
    }
}

/// 書き出した入力の関数の本体から、入力の結果をまとめる。入力の関数の型と、`let` の束縛の型を、閉じた形として
/// `signatures` に入れる。後の入力は、それを宣言の型として参照する。問い合わせは結果を持たないので `None` を返す。
/// 問い合わせの入力の関数の型も `signatures` に入れるのは、`typed_program` がすべての関数に型を求めるためである。
#[expect(clippy::too_many_arguments, reason = "the tables an input adds to")]
pub(super) fn finish_input(
    program: &Program,
    id: FunctionId,
    kind: InputKind,
    labels: &[EffectId],
    body_types: &BodyTypes,
    types: &mut TypeStore,
    signatures: &mut Signatures,
    schemes: &mut FxHashMap<ValueItem, KindScheme>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<InputType> {
    let body = program.body(id).expect("an input has a body");
    let ty = body_types.exprs[body.root];
    // 問い合わせは値を残さないので、`Lin` の型も書ける (docs/spec/types.md の「REPL の入力」)
    if kind != InputKind::Query && !types.contains_error(ty) && types.linearity(ty) == Lin::Lin {
        diagnostics.push(linear_input(program, id, kind, ty, types));
    }
    let function_ty = types.intern(TypeKind::Fn {
        param: types.unit(),
        lin: Lin::Unr,
        row: RowType {
            effects: labels
                .iter()
                .map(|&id| EffectLabel {
                    id,
                    args: Vec::new(),
                })
                .collect(),
            tail: None,
        },
        ret: ty,
    });
    signatures
        .functions
        .insert(id, closed_shape(types, function_ty));
    let display = match kind {
        // 表示を読むのは translate だけで、問い合わせは translate に渡らない
        InputKind::Query => return None,
        InputKind::Let(binding) => {
            signatures.bindings.insert(binding, closed_shape(types, ty));
            schemes.insert(ValueItem::Binding(binding), KindScheme::default());
            InputDisplay::Unit
        }
        InputKind::Expr if ty == types.unit() => InputDisplay::Unit,
        InputKind::Expr if satisfies(program, types, program.lang.show, ty) => InputDisplay::Value,
        // REPLの出力はエントリの場所から綴る (docs/spec/modules.mdの「標準ライブラリ」)
        InputKind::Expr => {
            InputDisplay::Typed(types.display(ty, &program.names.view(None)).to_string())
        }
    };
    Some(InputType { ty, display })
}

/// 入力の結果が `Lin` の値である。入力をまたいで残せず、表示もできない。
fn linear_input(
    program: &Program,
    id: FunctionId,
    kind: InputKind,
    ty: TypeId,
    types: &TypeStore,
) -> Diagnostic {
    let shown = types
        .display(ty, &program.names.view(Some(id.module)))
        .to_string();
    let file = program.file(id.module);
    match kind {
        InputKind::Let(binding) => {
            let name = &program[binding].name;
            Diagnostic::error(
                codes::INPUT_LINEAR,
                format!("`{name}` cannot keep a value of the linear type `{shown}`"),
                Label::new(file, program[binding].name_range, "bound here"),
            )
            .with_note("only values that may be copied and dropped stay across inputs")
        }
        InputKind::Expr => {
            let body = program.body(id).expect("an input has a body");
            Diagnostic::error(
                codes::INPUT_LINEAR,
                format!("this input leaves a value of the linear type `{shown}`"),
                Label::new(file, body.exprs[body.root].range, "a linear value"),
            )
            .with_help("use up the value inside the input, as in `drop`")
        }
        InputKind::Query => unreachable!("a query reports no E2016"),
    }
}

impl BodyCheck<'_, '_> {
    /// `let` の束縛の型に決まらない型変数が残れば、誤りにする。束縛の型は後の入力の宣言の型になるので、推論で決めずに
    /// 残すと、型の誤りが何入力も後に、原因から離れて出るためである。残った変数は `Error` にして、制約の誤りを
    /// 重ねない。本体にほかの誤りがあれば、その連鎖なので報告しない。
    fn undecided_binding(&mut self, binding: eml_hir::BindingId, ty: Ty) {
        let (vars, _) = self.table.unsolved([ty]);
        if vars.is_empty() {
            return;
        }
        let error = self.table.error;
        for var in vars {
            self.table
                .unify(var, error)
                .expect("an unsolved type variable unifies with `Error`");
        }
        if self.has_error() {
            return;
        }
        let program = self.program;
        let name = &program[binding].name;
        self.diagnostics.push(
            Diagnostic::error(
                codes::BINDING_AMBIGUOUS,
                format!("the type of `{name}` is not decided"),
                Label::new(
                    self.file(),
                    program[binding].name_range,
                    "its type is never decided",
                ),
            )
            .with_help(format!(
                "write the type of `{name}`, as in `let {name} : List Int = …`"
            )),
        );
    }
}

#[cfg(test)]
mod tests {
    use eml_extern::ExternType;
    use eml_hir::{ItemId, Program, ValueItem};

    use crate::shape::closed_shape;
    use crate::store::{EffectLabel, Lin, RowType, TypeKind, TypeStore};
    use crate::{InputDisplay, InputType, TypedProgram, satisfies};

    #[test]
    fn show_is_satisfied_only_when_every_part_has_an_instance() {
        let program = crate::test_program("data Plain = | Plain");
        let mut types = TypeStore::for_program(&program);
        let int = types.intern(TypeKind::Con {
            id: program.extern_type(ExternType::Int),
            args: Vec::new(),
            rows: Vec::new(),
        });
        let list = |types: &mut TypeStore, element| {
            types.intern(TypeKind::Con {
                id: program.lang.list,
                args: vec![element],
                rows: Vec::new(),
            })
        };
        let function = types.intern(TypeKind::Fn {
            param: int,
            lin: Lin::Unr,
            row: RowType {
                effects: Vec::new(),
                tail: None,
            },
            ret: int,
        });
        let plain = program
            .types()
            .find(|(_, ty)| ty.name == "Plain")
            .map(|(id, _)| id)
            .unwrap();
        let plain = types.intern(TypeKind::Con {
            id: plain,
            args: Vec::new(),
            rows: Vec::new(),
        });
        let show = program.lang.show;
        let ints = list(&mut types, int);
        let functions = list(&mut types, function);
        let pair = types.intern(TypeKind::Tuple(vec![int, ints]));
        assert!(satisfies(&program, &types, show, ints));
        assert!(satisfies(&program, &types, show, pair));
        assert!(satisfies(&program, &types, show, types.unit()));
        assert!(!satisfies(&program, &types, show, functions));
        assert!(!satisfies(&program, &types, show, plain));
    }

    #[test]
    fn a_closed_shape_exports_back_to_the_same_type() {
        let program = crate::test_program("");
        let mut types = TypeStore::for_program(&program);
        let string = types.intern(TypeKind::Con {
            id: program.extern_type(ExternType::String),
            args: Vec::new(),
            rows: Vec::new(),
        });
        let function = types.intern(TypeKind::Fn {
            param: types.unit(),
            lin: Lin::Lin,
            row: RowType {
                effects: vec![EffectLabel {
                    id: program.io(),
                    args: Vec::new(),
                }],
                tail: None,
            },
            ret: string,
        });
        let pair = types.intern(TypeKind::Tuple(vec![function, string]));
        let shape = closed_shape(&types, pair);
        assert!(shape.rigids.is_empty() && shape.lin_vars == 0);
        assert_eq!(shape.export(&mut types, None), pair);
    }

    /// セッションを検査し、診断を `E2015 メッセージ` の形で並べる。
    fn session(inputs: &[&str]) -> (Program, TypedProgram, Vec<String>) {
        let (program, files) = crate::test_session(inputs);
        let (typed, diagnostics) = crate::check(&program, &files);
        let shown = diagnostics
            .iter()
            .map(|d| format!("{} {}", d.code, d.message))
            .collect();
        (program, typed, shown)
    }

    /// 最後の入力の結果。
    fn last_input<'a>(program: &Program, typed: &'a TypedProgram) -> &'a InputType {
        &typed.inputs[program
            .input()
            .expect("the last input is an input function")]
    }

    fn shown_input(program: &Program, typed: &TypedProgram) -> (String, InputDisplay) {
        let input = last_input(program, typed);
        let ty = typed
            .types
            .display(input.ty, &program.names.view(None))
            .to_string();
        (ty, input.display.clone())
    }

    fn binding_type(program: &Program, typed: &TypedProgram, name: &str) -> String {
        let id = program
            .modules
            .iter()
            .flat_map(|(module, m)| {
                m.items
                    .bindings
                    .iter()
                    .map(move |(local, binding)| (ItemId::new(module, local), binding))
            })
            .find(|(_, binding)| binding.name == name)
            .map(|(id, _)| id)
            .expect("the binding exists");
        let ty = typed.decls[&ValueItem::Binding(id)].ty;
        typed
            .types
            .display(ty, &program.names.view(None))
            .to_string()
    }

    #[test]
    fn a_let_binding_gets_its_inferred_type() {
        let (program, typed, diagnostics) = session(&["let x = 41 + 1", "x * 2"]);
        assert_eq!(diagnostics, Vec::<String>::new());
        assert_eq!(binding_type(&program, &typed, "x"), "Int");
        assert_eq!(
            shown_input(&program, &typed),
            ("Int".to_string(), InputDisplay::Value)
        );
    }

    #[test]
    fn an_expression_of_type_unit_shows_nothing() {
        let (program, typed, diagnostics) = session(&["println \"hi\""]);
        assert_eq!(diagnostics, Vec::<String>::new());
        assert_eq!(
            shown_input(&program, &typed),
            ("Unit".to_string(), InputDisplay::Unit)
        );
    }

    #[test]
    fn leftover_type_variables_of_an_expression_become_unit() {
        // 決まらない要素の型を `Unit` に決めるので、`Show (List Unit)` で表示できる
        let (program, typed, diagnostics) = session(&["[]"]);
        assert_eq!(diagnostics, Vec::<String>::new());
        assert_eq!(
            shown_input(&program, &typed),
            ("List Unit".to_string(), InputDisplay::Value)
        );
    }

    #[test]
    fn a_function_value_is_shown_by_its_type() {
        let (program, typed, diagnostics) = session(&["fn x -> x + 1", "[fn x -> x + 1]"]);
        assert_eq!(diagnostics, Vec::<String>::new());
        // `Show (List a)` があっても、要素の関数型が `Show` を持たないので型だけを表示する
        assert_eq!(
            shown_input(&program, &typed).1,
            InputDisplay::Typed("List (Int -> <Panic> Int)".to_string())
        );
    }

    /// instance があっても、文脈が型引数で解けなければ `Show` を持たない (docs/spec/types.md の「REPL の入力」)。
    #[test]
    fn an_instance_with_an_unsolved_context_does_not_show() {
        let wrap = "data Wrap a = | Wrap a";
        let instance = "instance Show a => Show (Wrap a) where\n  show _ = \"w\"";
        let (program, typed, diagnostics) = session(&[wrap, instance, "Wrap (fn x -> x + 1)"]);
        assert_eq!(diagnostics, Vec::<String>::new());
        assert_eq!(
            shown_input(&program, &typed).1,
            InputDisplay::Typed("Wrap (Int -> <Panic> Int)".to_string())
        );
        let (program, typed, diagnostics) = session(&[wrap, instance, "Wrap 1"]);
        assert_eq!(diagnostics, Vec::<String>::new());
        assert_eq!(shown_input(&program, &typed).1, InputDisplay::Value);
    }

    #[test]
    fn an_undecided_binding_is_an_error_and_an_annotated_one_is_not() {
        let (_, _, diagnostics) = session(&["let id = fn x -> x"]);
        assert_eq!(diagnostics, ["E2017 the type of `id` is not decided"]);
        let (program, typed, diagnostics) = session(&["let xs : List Int = []"]);
        assert_eq!(diagnostics, Vec::<String>::new());
        assert_eq!(binding_type(&program, &typed, "xs"), "List Int");
    }

    #[test]
    fn an_input_may_perform_only_io() {
        let (_, _, diagnostics) = session(&["effect Ask where\n  ask : Unit -> Int", "ask ()"]);
        assert_eq!(
            diagnostics,
            ["E2015 `ask` performs `Ask`, but an input may perform only `IO` and `Panic`"]
        );
    }

    /// 最後の入力の関数の型。
    fn input_function_type(program: &Program, typed: &TypedProgram) -> String {
        let input = program
            .input()
            .expect("the last input is an input function");
        let ty = typed.decls[&ValueItem::Function(input)].ty;
        typed
            .types
            .display(ty, &program.names.view(None))
            .to_string()
    }

    #[test]
    fn an_input_may_perform_async() {
        let (program, typed, diagnostics) = session(&[
            "import std.Async",
            "Async.await (Async.start (fn () -> (1, \"one\")))",
        ]);
        assert_eq!(diagnostics, Vec::<String>::new());
        assert_eq!(
            input_function_type(&program, &typed),
            "Unit -> <IO, Panic, Async> (Int, String)"
        );
        let (program, typed, diagnostics) = session(&[
            "import std.Async",
            "let x = Async.await (Async.start (fn () -> 1))",
        ]);
        assert_eq!(diagnostics, Vec::<String>::new());
        assert_eq!(binding_type(&program, &typed, "x"), "Int");
        assert_eq!(
            input_function_type(&program, &typed),
            "Unit -> <IO, Panic, Async> Int"
        );
        let (_, _, diagnostics) = session(&[
            "import std.Async",
            "effect Ask where\n  ask : Unit -> Int",
            "ask ()",
        ]);
        assert_eq!(
            diagnostics,
            ["E2015 `ask` performs `Ask`, but an input may perform only `IO`, `Panic` and `Async`"]
        );
    }

    /// セッションを検査し、E2015の見出しとhelpを並べる。
    fn input_effect_helps(inputs: &[&str]) -> Vec<(String, Vec<String>)> {
        let (program, files) = crate::test_session(inputs);
        let (_, diagnostics) = crate::check(&program, &files);
        diagnostics
            .into_iter()
            .filter(|d| d.code.to_string() == "E2015")
            .map(|d| (d.message, d.help))
            .collect()
    }

    #[test]
    fn a_second_async_in_an_input_is_not_suggested_to_be_handled() {
        assert_eq!(
            input_effect_helps(&[
                "import std.Async",
                "twice : Unit -> <Async.Async, Async.Async> Unit\ntwice () = ()",
                "twice ()"
            ]),
            [(
                "`twice` performs `Async`, but an input may perform only `IO`, `Panic` and `Async`"
                    .to_string(),
                Vec::new()
            )]
        );
        assert_eq!(
            input_effect_helps(&[
                "import std.Async",
                "effect Ask where\n  ask : Unit -> Int",
                "twice : Unit -> <Async.Async, Async.Async, Ask> Unit\ntwice () = ()",
                "twice ()"
            ]),
            [(
                "`twice` performs `Async`, `Ask`, but an input may perform only `IO`, `Panic` and `Async`"
                    .to_string(),
                vec!["handle `Ask` inside the input, as in `handle … with …`".to_string()]
            )]
        );
    }

    #[test]
    fn an_input_without_async_keeps_its_row() {
        let (program, typed, diagnostics) = session(&["import std.Async", "1 + 1"]);
        assert_eq!(diagnostics, Vec::<String>::new());
        assert_eq!(
            input_function_type(&program, &typed),
            "Unit -> <IO, Panic> Int"
        );
        let (program, typed, diagnostics) = session(&["println \"hi\""]);
        assert_eq!(diagnostics, Vec::<String>::new());
        assert_eq!(
            input_function_type(&program, &typed),
            "Unit -> <IO, Panic> Unit"
        );
    }

    #[test]
    fn an_input_cannot_leave_or_keep_a_linear_value() {
        let (_, _, diagnostics) = session(&["import std.FileIn", "FileIn.open \"x\""]);
        assert_eq!(
            diagnostics,
            ["E2016 this input leaves a value of the linear type `FileIn`"]
        );
        let (_, _, diagnostics) = session(&["import std.FileIn", "let f = FileIn.open \"x\""]);
        assert_eq!(
            diagnostics,
            ["E2016 `f` cannot keep a value of the linear type `FileIn`"]
        );
    }

    #[test]
    fn defaulting_reports_classes_without_a_unit_instance_as_ambiguous() {
        // 決めた `Unit` で解けない制約は、利用者が書いていない型なので E2006 でなく E2009 にする
        let (_, _, diagnostics) = session(&[
            "class Named a where\n  name : a -> String",
            "class Make a where\n  make : Unit -> a",
            "name (make ())",
        ]);
        assert_eq!(
            diagnostics,
            [
                "E2009 cannot decide which instance of `Named` to use for `name`",
                "E2009 cannot decide which instance of `Make` to use for `make`",
            ]
        );
    }

    #[test]
    fn a_binding_of_function_type_has_unrestricted_arrows() {
        // 残った矢印の Kind 変数は `Unr` に決まる。束縛の型は後の入力の宣言の型なので、Kind 変数を残さない
        let (program, typed, diagnostics) = session(&["let inc = fn x -> x + 1", "inc 3"]);
        assert_eq!(diagnostics, Vec::<String>::new());
        assert_eq!(binding_type(&program, &typed, "inc"), "Int -> <Panic> Int");
        let input = last_input(&program, &typed);
        assert_eq!(input.display, InputDisplay::Value);
    }

    #[test]
    fn a_function_definition_reads_a_binding() {
        let (program, typed, diagnostics) = session(&[
            "let base = 10",
            "f : Int -> <Panic> Int\nf n = n + base",
            "f 1",
        ]);
        assert_eq!(diagnostics, Vec::<String>::new());
        let f = program
            .functions()
            .find(|(_, function)| function.name == "f")
            .map(|(id, _)| id)
            .unwrap();
        let reads_binding = typed.bodies[f]
            .instantiations
            .values()
            .any(|instantiation| matches!(instantiation.decl, ValueItem::Binding(_)));
        assert!(reads_binding);
    }

    #[test]
    fn a_let_reads_the_previous_version_of_its_name() {
        // 束縛は自分の入力の中では見えないので、右辺の `x` は前の入力の `x` を指す
        let (program, typed, diagnostics) = session(&["let x = 1", "let x = x + 1", "x"]);
        assert_eq!(diagnostics, Vec::<String>::new());
        assert_eq!(
            shown_input(&program, &typed),
            ("Int".to_string(), InputDisplay::Value)
        );
    }

    #[test]
    fn a_main_in_a_session_is_not_checked() {
        let (_, _, diagnostics) = session(&["main : Int\nmain = 1"]);
        assert_eq!(diagnostics, Vec::<String>::new());
    }

    /// 問い合わせの型と、診断 (`E2009 メッセージ` の形)。
    fn query(inputs: &[&str], text: &str) -> (Option<String>, Vec<String>) {
        let (program, files) = crate::test_query(inputs, text);
        let (typed, diagnostics) = crate::check(&program, &files);
        let shown = diagnostics
            .iter()
            .map(|d| format!("{} {}", d.code, d.message))
            .collect();
        (typed.query, shown)
    }

    fn typed(inputs: &[&str], text: &str) -> String {
        let (ty, diagnostics) = query(inputs, text);
        assert_eq!(diagnostics, Vec::<String>::new(), "{text}");
        ty.unwrap_or_else(|| panic!("{text}: no type"))
    }

    const ASK: &str = "effect Ask where\n  ask : Unit -> Int";

    #[test]
    fn a_kept_tail_stays_open_for_type_queries() {
        // 問い合わせた型に現れるrow変数は、どの引数もエフェクトを持ち込まなくても閉じない
        assert_eq!(typed(&[], "fn f -> f ()"), "(Unit -> <e> a) -> <e> a");
    }

    #[test]
    fn a_query_names_its_variables_in_order() {
        assert_eq!(
            typed(&[], "(>>)"),
            "(a -> <e> b) -> (b -> <e> c) -> a -> <e> c"
        );
        assert_eq!(typed(&[], "[]"), "List a");
        assert_eq!(typed(&[], "fn x -> x"), "a -> a");
        // `e` で始まる名前は row 変数のために型変数に使わない
        assert_eq!(
            typed(&[], "fn a b c d f -> (a, b, c, d, f)"),
            "a -> b -> c -> d -> f -> (a, b, c, d, f)"
        );
    }

    #[test]
    fn a_query_writes_constraints_on_its_variables_as_a_context() {
        assert_eq!(typed(&[], "fn x -> show x"), "Show a => a -> String");
        // `Ord` の上位クラスの `Eq` は書かない
        assert_eq!(
            typed(&[], "fn x y -> x < y && x == y"),
            "Ord a => a -> a -> Bool"
        );
        assert_eq!(
            typed(&[], "fn x y -> x == x && show y == \"\""),
            "(Eq a, Show b) => a -> b -> Bool"
        );
    }

    #[test]
    fn a_query_writes_a_row_variable_only_when_it_is_shared() {
        assert_eq!(typed(&[], "fn f -> f ()"), "(Unit -> <e> a) -> <e> a");
        assert_eq!(typed(&[ASK], "fn u -> ask u"), "Unit -> <Ask> Int");
        assert_eq!(
            typed(&[ASK], "fn f -> ask (f ())"),
            "(Unit -> <Ask | e> Unit) -> <Ask | e> Int"
        );
    }

    /// 負の位置に1回だけ現れる row 変数は、閉じずに名前を付ける。閉じると、本当の型が受け付ける `ask` を、書いた型が
    /// 受け付けなくなるためである。引数の引数は正の位置なので閉じる。
    #[test]
    fn a_lone_row_variable_in_an_argument_is_named() {
        let ignore = "ignore_fn : (Unit -> <e> Int) -> Int\nignore_fn _ = 0";
        assert_eq!(typed(&[ignore], "ignore_fn"), "(Unit -> <e> Int) -> Int");
        let nested = "nested : ((Unit -> <e> Int) -> Int) -> Int\nnested _ = 0";
        assert_eq!(typed(&[nested], "nested"), "((Unit -> Int) -> Int) -> Int");
    }

    /// 同じ節点を2回指す型でも、書いた型の上で数える。`(g, g)` の2つの要素は推論の表で同じ節点なので、ラムダの
    /// row 変数は2回現れ、名前が付く。
    #[test]
    fn a_shared_function_type_counts_its_row_twice() {
        assert_eq!(
            typed(&[], "let g = fn x -> x in (g, g)"),
            "(a -> <e> a, a -> <e> a)"
        );
        assert_eq!(
            typed(&[], "fn f -> let g = fn u -> f u in (g, g)"),
            "(a -> <e> b) -> (a -> <e> b, a -> <e> b)"
        );
    }

    #[test]
    fn a_query_lifts_the_rules_of_an_expression_input() {
        assert_eq!(typed(&[ASK], "ask ()"), "Int");
        assert_eq!(typed(&["import std.FileIn"], "FileIn.open \"x\""), "FileIn");
        // Kind (矢印の線形性) は書かない
        assert_eq!(
            typed(
                &["import std.FileIn"],
                "fn f -> fn (u : Unit) -> FileIn.close f"
            ),
            "FileIn -> Unit -> <IO> Unit"
        );
        assert_eq!(typed(&["let n = 1"], "n"), "Int");
    }

    #[test]
    fn a_variable_outside_the_type_is_decided_as_unit() {
        assert_eq!(typed(&[], "show []"), "String");
        let (_, diagnostics) = query(&[], "show (fn x -> x)");
        assert!(
            diagnostics.iter().any(|d| d.starts_with("E2006")),
            "{diagnostics:?}"
        );
        let (_, diagnostics) = query(
            &[
                "class Named a where\n  name : a -> String",
                "class Make a where\n  make : Unit -> a",
            ],
            "name (make ())",
        );
        assert_eq!(
            diagnostics,
            [
                "E2009 cannot decide which instance of `Named` to use for `name`",
                "E2009 cannot decide which instance of `Make` to use for `make`",
            ]
        );
    }

    #[test]
    fn a_query_shows_an_old_version_with_its_input_number() {
        assert_eq!(
            typed(
                &[
                    "data Shape = | Circle",
                    "let s = Circle",
                    "data Shape = | Square"
                ],
                "s"
            ),
            "Shape#1"
        );
    }
}
