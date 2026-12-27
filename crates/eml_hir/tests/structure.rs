//! HIR のデータ構造と走査関数のテスト。

use eml_hir::{
    Body, ExprId, ExprKind, Function, FunctionId, FunctionKind, LocalId, PatKind, Program,
    TypeRefKind,
};

/// 診断がないことを確かめて HIR を返す。
fn module(text: &str) -> Program {
    eml_test_support::lower_clean(text).into_stage().program
}

fn function_id(program: &Program, name: &str) -> FunctionId {
    program
        .functions()
        .find(|(_, function)| function.name == name)
        .map(|(id, _)| id)
        .expect("the function")
}

fn function<'m>(program: &'m Program, name: &str) -> &'m Function {
    &program[function_id(program, name)]
}

#[test]
fn signature_and_body_annotations_live_in_separate_arenas() {
    // 本体を書き換えても、シグネチャのアリーナは変わらない。本体の注釈の型変数は、シグネチャの表を指す
    let module = module("f : a -> a\nf x = (x : a)");
    let f = function(&module, "f");
    let signature = f.signature.as_ref().expect("a signature");
    assert_eq!(signature.generics.type_vars().len(), 1);
    let body = body(&module, "f");
    assert_eq!(body.types.len(), 1);
    let (_, annotation) = body.types.iter().next().expect("an annotation");
    let TypeRefKind::Var(var) = annotation.kind else {
        panic!("a type variable");
    };
    assert_eq!(signature.generics.type_vars()[var].name, "a");
}

fn body<'m>(program: &'m Program, name: &str) -> &'m Body {
    program.body(function_id(program, name)).expect("a body")
}

fn children(body: &Body, id: ExprId) -> Vec<ExprId> {
    let mut out = Vec::new();
    body.walk_child_exprs(id, |child| out.push(child));
    out
}

/// 引数の名前が `param` のラムダ。
fn lambda(body: &Body, param: &str) -> ExprId {
    body.exprs
        .iter()
        .find(|(_, expr)| match &expr.kind {
            ExprKind::Lambda(closure) => closure.params.iter().any(|&pat| {
                body.pat_bindings(pat)
                    .iter()
                    .any(|&local| body.locals[local].name == param)
            }),
            _ => false,
        })
        .map(|(id, _)| id)
        .expect("the lambda")
}

fn lambda_closure<'a>(body: &'a Body, param: &str) -> &'a eml_hir::Closure {
    let ExprKind::Lambda(closure) = &body.exprs[lambda(body, param)].kind else {
        unreachable!();
    };
    closure
}

fn names(body: &Body, locals: &[LocalId]) -> Vec<String> {
    locals
        .iter()
        .map(|&local| body.locals[local].name.clone())
        .collect()
}

#[test]
fn child_expressions_include_let_initializers_and_lambda_bodies() {
    let module = module("f : Int -> Int\nf x =\n  let y = x + 1\n  (fn z -> z) y");
    let body = body(&module, "f");
    let root = children(body, body.root);
    assert_eq!(root.len(), 2, "the let initializer and the tail");
    assert!(matches!(body.exprs[root[0]].kind, ExprKind::Call { .. }));
    let call = children(body, root[1]);
    let ExprKind::Lambda(eml_hir::Closure {
        body: lambda_body, ..
    }) = body.exprs[call[0]].kind
    else {
        panic!("the callee is the lambda");
    };
    assert_eq!(children(body, call[0]), [lambda_body]);
}

#[test]
fn bindings_look_inside_annotated_patterns() {
    let module = module("f : Int -> Int\nf x = (fn (y : Int) -> y) x");
    let body = body(&module, "f");
    let ExprKind::Lambda(closure) = &body.exprs[lambda(body, "y")].kind else {
        unreachable!();
    };
    let params = &closure.params;
    assert!(matches!(body.pats[params[0]].kind, PatKind::Annot { .. }));
    assert_eq!(names(body, &body.pat_bindings(params[0])), ["y"]);
}

#[test]
fn a_lambda_captures_what_its_nested_lambdas_capture() {
    // 入れ子のラムダが捕まえる変数は、内側のクロージャを作る外側のラムダも捕まえる (docs/spec/core-ir.md)
    let text = "f : Int -> Int -> Int\nf a b =\n  let g = fn x ->\n    let c = x + b\n    fn y -> a + c + y\n  g 1 2";
    let module = module(text);
    let body = body(&module, "f");
    assert_eq!(
        names(body, &body.closure_captures(lambda_closure(body, "x"))),
        ["a", "b"]
    );
    assert_eq!(
        names(body, &body.closure_captures(lambda_closure(body, "y"))),
        ["a", "c"]
    );
}

#[test]
fn prelude_extern_signatures_are_extern_functions() {
    let module = module("f : Int\nf = 1");
    for name in ["println", "++"] {
        let function = function(&module, name);
        assert!(
            matches!(function.kind, FunctionKind::Extern(Some(_))),
            "{name}"
        );
        assert!(function.signature.is_some(), "{name}");
        assert!(module.body(function_id(&module, name)).is_none(), "{name}");
    }
    // eml で書いた Prelude の関数は extern ではない (docs/spec/declarations.md の標準の演算子の表)
    for name in ["not", "&&", "||", ">>", "<<", "|>", "<|"] {
        assert_eq!(
            function(&module, name).kind,
            FunctionKind::Defined,
            "{name}"
        );
        assert!(module.body(function_id(&module, name)).is_some(), "{name}");
    }
    assert_eq!(function(&module, "f").kind, FunctionKind::Defined);
    assert_eq!(module.arity(function_id(&module, "++")), Some(2));
    assert_eq!(module.arity(function_id(&module, ">>")), Some(2));
}

#[test]
fn prelude_functions_with_equations_are_not_extern() {
    // Prelude の関数は本体を持てる (docs/spec/declarations.md の標準の演算子の表)。extern は `extern` と書いた
    // シグネチャだけである
    let prelude = format!(
        "{}\npub twice : Int -> Int\ntwice x = x + x\n",
        eml_hir::PRELUDE_SOURCE
    );
    let lowered = eml_test_support::lower(eml_test_support::with_std(
        &[("Prelude.em", &prelude)],
        &[eml_hir::STD[0], eml_hir::STD[1]],
        "",
    ));
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let program = lowered.into_stage().program;
    let twice = function_id(&program, "twice");
    assert_eq!(program[twice].kind, FunctionKind::Defined);
    assert!(program.body(twice).is_some());
    assert_eq!(
        program[function_id(&program, "++")].kind,
        FunctionKind::Extern(Some(eml_extern::Extern::StrConcat))
    );
}

#[test]
fn internal_builtins_cannot_be_named() {
    let lowered = eml_test_support::lower("f : Int -> Int\nf x = panicked \"stop\"");
    let codes: Vec<String> = lowered
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert_eq!(codes, ["E1001"]);
}

#[test]
fn a_block_records_where_its_last_statement_starts() {
    // fix が最後の文の前に行を入れるので、その位置を持つ。行の最初のトークンかどうかは問わない
    // (docs/implementation/diagnostics.md の「線形性の診断」)
    let last_start = |text: &str| {
        let module = module(text);
        let body = body(&module, "f");
        let ExprKind::Block { last_start, .. } = body.exprs[body.root].kind else {
            panic!("the body is a block");
        };
        last_start
    };
    assert_eq!(
        last_start("f : Int -> Int\nf x =\n  let y = x\n  y"),
        Some(35.into())
    );
    assert_eq!(
        last_start("f : Int -> Int\nf x =\n  let y = x; y"),
        Some(34.into())
    );
}

#[test]
fn the_prelude_and_the_entry_are_separate_modules() {
    let lowered = eml_test_support::lower_clean("f : Int\nf = 1");
    let program = &lowered.program;
    let prelude = &program.modules[program.prelude];
    let entry = &program.modules[program.entry.unwrap()];
    assert_eq!(prelude.name, "core.Prelude");
    assert_eq!(entry.name, "Main");
    assert_eq!(lowered.files().path(prelude.file), "<core>/Prelude.em");
    assert_eq!(entry.file, lowered.file());
    // Prelude の item は Prelude のモジュールに、ユーザーの関数はエントリのモジュールにある
    let (concat, _) = program.functions().find(|(_, f)| f.name == "++").unwrap();
    let (f, _) = program.functions().find(|(_, f)| f.name == "f").unwrap();
    assert_eq!(concat.module, program.prelude);
    assert_eq!(f.module, program.entry.unwrap());
    assert_eq!(program.lang.bool.module, program.prelude);
    // 本体はエントリのモジュールの表にある
    assert!(program.body(f).is_some());
    assert!(program.body(concat).is_none());
    assert_eq!(program.arity(concat), Some(2));
    // `f` は引数のない値である
    assert_eq!(program.arity(f), Some(0));
}

#[test]
fn imported_modules_follow_the_entry() {
    let lowered = eml_test_support::lower(eml_test_support::with_modules(
        "import Report.Csv\n\nf : Int\nf = 1",
        &[("Report/Csv.em", "pub g : Int\ng = 2")],
    ));
    assert!(
        lowered.diagnostics.is_empty(),
        "{}",
        eml_test_support::short_text(lowered.files(), &lowered.diagnostics)
    );
    let program = &lowered.program;
    let names: Vec<&str> = program
        .modules
        .iter()
        .map(|(_, module)| module.name.as_str())
        .collect();
    assert_eq!(names, ["core.Prelude", "std.Prelude", "Main", "Report.Csv"]);
    let g = function_id(program, "g");
    assert_eq!(
        lowered.files().path(program.file(g.module)),
        "Report/Csv.em"
    );
    assert!(program.body(g).is_some());
}

#[test]
fn main_is_the_entry_function_named_main() {
    let program = module("f : Int\nf = 1\n\nmain : Unit -> <IO> Unit\nmain () = ()");
    let main = program.main().expect("main");
    assert_eq!(main.module, program.entry.unwrap());
    assert_eq!(main, function_id(&program, "main"));
}

#[test]
fn a_program_without_main_has_no_entry_function() {
    assert_eq!(module("f : Int\nf = 1").main(), None);
}

#[test]
fn an_operation_named_main_is_not_the_entry_function() {
    assert_eq!(module("effect E where\n  main : Unit -> Unit").main(), None);
}

#[test]
fn a_main_in_the_prelude_is_not_the_entry_function() {
    // `main` はエントリのモジュールからだけ探す (docs/implementation/architecture.md の「CLI と lib API」)
    let prelude = format!(
        "{}\nmain : Unit -> <IO> Unit\nmain () = ()\n",
        eml_hir::STD_PRELUDE_SOURCE
    );
    let lowered = eml_test_support::lower(eml_test_support::with_std(
        eml_hir::CORE,
        &[("Prelude.em", &prelude), eml_hir::STD[1]],
        "",
    ));
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let program = lowered.into_stage().program;
    assert!(
        program
            .functions()
            .any(|(_, function)| function.name == "main")
    );
    assert_eq!(program.main(), None);
}

#[test]
fn a_local_function_captures_itself_and_its_free_variables() {
    // 自分は束縛の外から見ると自由な変数なので、ラムダの捕まえる変数に入る。除くのは使う側の仕事である
    let module = module("f : Int -> Int -> Int\nf a b =\n  let go k = go (k + a)\n  go b");
    let body = body(&module, "f");
    assert_eq!(
        names(body, &body.closure_captures(lambda_closure(body, "k"))),
        ["a", "go"]
    );
}

#[test]
fn a_local_function_is_registered_by_name_and_by_lambda() {
    let module = module("f : Int -> Int\nf n =\n  let go k = k\n  go n");
    let body = body(&module, "f");
    let lambda = lambda(body, "k");
    let name = body.defining[lambda];
    assert_eq!(body.locals[name].name, "go");
    assert_eq!(body.local_functions[name], lambda);
}
