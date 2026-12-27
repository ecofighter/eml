//! 本体の番号(docs/spec/modules.mdの「本体の番号」)。式、パターン、局所変数の番号は、仕様の子の順の後順である。
//! debugビルドの確かめが下ろすたびにそれを求めるので、ディレクトリのテストはコーパスを下ろすだけでよい。

use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use eml_hir::{Body, ExprKind, PatKind, Res};

/// `tests/ui`の`run`、`run-fail`、`check-fail`、`bench`の`.em`、`bench/compiler`のエントリを下ろす。落ちたプログラムの
/// 名前をすべて挙げる。
#[test]
fn every_ui_program_numbers_in_post_order() {
    let failed: Vec<String> = corpus()
        .into_iter()
        .filter_map(|program| {
            let modules: Vec<(&str, &str)> = program
                .modules
                .iter()
                .map(|(path, text)| (path.as_str(), text.as_str()))
                .collect();
            let lowered = panic::catch_unwind(AssertUnwindSafe(|| {
                eml_test_support::lower(eml_test_support::with_modules(&program.entry, &modules));
            }));
            lowered.is_err().then_some(program.name)
        })
        .collect();
    assert!(failed.is_empty(), "not numbered in post-order: {failed:?}");
}

#[test]
fn let_binds_after_its_value() {
    let body = body("f : Unit -> Int\nf () =\n  let x = (let y = 1 in y)\n  x\n");
    assert_eq!(locals(&body), ["y", "x"]);
}

#[test]
fn a_lambda_numbers_its_body_first() {
    let body = body("f : Unit -> (Int -> Int)\nf () = fn x -> x\n");
    assert_eq!(exprs(&body), ["x", "Lambda"]);
}

#[test]
fn a_guard_numbers_after_its_pattern() {
    let body = body(
        "f : Int -> Int\nf n = match n with\n  | m when (let k = m in k > 0) -> (let j = m in j)\n  | _ -> 0\n",
    );
    assert_eq!(locals(&body), ["n", "m", "k", "j"]);
}

/// 引数が2つ以上の等式を並べると、引数を束ねるタプルのパターンができる。そのパターンは、ガードと本体より先である。
#[test]
fn equations_number_their_patterns_before_the_body() {
    let body = body(
        "f : Int -> Int -> Int\nf 0 y when (let g = y in g > 0) = let c = y in c\nf x y = x\n",
    );
    assert_eq!(locals(&body), ["$0", "$1", "y", "g", "c", "x", "y"]);
    let tuples: Vec<usize> = (0..)
        .zip(body.pats.iter())
        .filter(|(_, (_, pat))| matches!(pat.kind, PatKind::Tuple(_)))
        .map(|(number, _)| number)
        .collect();
    assert_eq!(tuples, [4, 9]);
}

/// 未定義のコンストラクタの引数は捨てるが、そこで結んだ`f`を次の選択肢が共有する。診断を出し、落ちない。
#[test]
fn a_dropped_alternative_may_bind_first() {
    let lowered = eml_test_support::lower(
        "data J = | R Int | C Int Int\nf : J -> Int\nf j = match j with\n  | Q f | C n f -> f\n",
    );
    let codes: Vec<u16> = lowered
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code.0)
        .collect();
    assert_eq!(codes, [1001]);
}

/// 右の被演算子が欠けた中置のパターンは、誤りの跡を最後の引数に持つ。診断を出し、落ちない。
#[test]
fn a_missing_operand_numbers_last() {
    for text in [
        "data L = | N | Int :+ L\nf : L -> Int\nf ((h) :+) = h\n",
        "f : List Int -> Int\nf l = match l with\n  | a :: b :: -> a\n",
    ] {
        let lowered = eml_test_support::lower(text);
        assert!(!lowered.diagnostics.is_empty(), "{text}");
    }
}

/// ガードのある等式は、1つだけでも等式の並びと同じ形に下りる。
#[test]
fn a_guarded_equation_numbers_its_patterns_before_the_guard() {
    let body = body("f : Int -> Int -> Int\nf x y when (let g = y in g > 0) = x\n");
    assert_eq!(locals(&body), ["$0", "$1", "x", "y", "g"]);
}

#[test]
fn a_desugared_operator_follows_the_rule() {
    let body = body("f : Int -> Int -> Int\nf a b = a + b\n");
    assert_eq!(exprs(&body), ["item", "a", "b", "Call"]);
}

/// エントリのモジュールのただ1つの本体。
fn body(text: &str) -> Body {
    let lowered = eml_test_support::lower(text);
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let mut program = lowered.into_stage().program;
    let entry = program.entry.expect("an entry module");
    let module = &mut program.modules[entry];
    let (id, _) = module.bodies.iter().next().expect("one function body");
    module.bodies.remove(id).expect("the body")
}

fn locals(body: &Body) -> Vec<&str> {
    body.locals
        .iter()
        .map(|(_, local)| local.name.as_str())
        .collect()
}

/// 式を番号の順に並べる。局所変数の参照はその名前、itemの参照は`item`、ほかは式の種類である。
fn exprs(body: &Body) -> Vec<String> {
    body.exprs
        .iter()
        .map(|(_, expr)| match &expr.kind {
            ExprKind::Path(Res::Local(local)) => body.locals[*local].name.clone(),
            ExprKind::Path(_) => "item".to_string(),
            kind => {
                let kind = format!("{kind:?}");
                kind.split(['(', ' ', '{']).next().unwrap_or("").to_string()
            }
        })
        .collect()
}

struct Program {
    name: String,
    entry: String,
    /// 根からの相対パスと本文。
    modules: Vec<(String, String)>,
}

fn program(name: String, entry: String, modules: Vec<(String, String)>) -> Program {
    Program {
        name,
        entry,
        modules,
    }
}

/// 名前の順に並ぶ。
fn corpus() -> Vec<Program> {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut programs = Vec::new();
    for top in ["run", "run-fail", "check-fail"] {
        for category in sorted_entries(&workspace.join("tests/ui").join(top)) {
            for entry in sorted_entries(&category) {
                let name = format!("{top}/{}/{}", file_name(&category), file_name(&entry));
                if entry.is_dir() {
                    let mut modules = Vec::new();
                    collect_modules(&entry, &entry, &mut modules);
                    modules.retain(|(path, _)| path != "main.em");
                    programs.push(program(name, read(&entry.join("main.em")), modules));
                } else if entry.extension().is_some_and(|ext| ext == "em") {
                    programs.push(program(name, read(&entry), Vec::new()));
                }
            }
        }
    }
    for entry in sorted_entries(&workspace.join("bench")) {
        if entry.extension().is_some_and(|ext| ext == "em") {
            programs.push(program(
                format!("bench/{}", file_name(&entry)),
                read(&entry),
                Vec::new(),
            ));
        }
    }
    let compiler = workspace.join("bench/compiler");
    let mut modules = Vec::new();
    collect_modules(&compiler.join("src"), &compiler.join("src"), &mut modules);
    let entries = sorted_entries(&compiler)
        .into_iter()
        .chain(sorted_entries(&compiler.join("tests")));
    for entry in entries {
        if entry.extension().is_some_and(|ext| ext == "em") {
            let relative = entry.strip_prefix(&compiler).unwrap().to_string_lossy();
            programs.push(program(
                format!("bench/compiler/{relative}"),
                read(&entry),
                modules.clone(),
            ));
        }
    }
    programs.sort_by(|a, b| a.name.cmp(&b.name));
    programs
}

fn collect_modules(root: &Path, dir: &Path, modules: &mut Vec<(String, String)>) {
    for entry in sorted_entries(dir) {
        if entry.is_dir() {
            collect_modules(root, &entry, modules);
        } else if entry.extension().is_some_and(|ext| ext == "em") {
            let relative = entry.strip_prefix(root).unwrap().to_string_lossy();
            modules.push((relative.replace('\\', "/"), read(&entry)));
        }
    }
}

fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    entries
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}
