use eml_diagnostics::{Diagnostic, ErrorCode, Label, TextRange};
#[cfg(feature = "hir")]
use eml_test_support::lower_clean;
#[cfg(feature = "run")]
use eml_test_support::run;
#[cfg(feature = "types")]
use eml_test_support::{check, lower, parse, with_modules};
#[cfg(feature = "core")]
use eml_test_support::{core_until, lir, lir_until};
#[cfg(feature = "run")]
use eml_test_support::{fixture_gate_open, fixture_gate_wait, fixture_symbols};
use eml_test_support::{full, parse_clean, short, short_text, source, with_diagnostics};

fn range(start: u32, end: u32) -> TextRange {
    TextRange::new(start.into(), end.into())
}

#[test]
fn short_puts_code_position_and_message_on_one_line() {
    let (files, file) = source("a\nbcd");
    let diagnostic = Diagnostic::error(ErrorCode(1), "bad", Label::new(file, range(3, 4), "here"));
    assert_eq!(short(&files, &[diagnostic]), ["E0001 2:2 bad"]);
}

#[test]
fn full_adds_labels_notes_and_help() {
    let (files, file) = source("ab\ncd");
    let diagnostic = Diagnostic::error(
        ErrorCode(2001),
        "bad",
        Label::new(file, range(1, 2), "here"),
    )
    .with_secondary(Label::new(file, range(3, 4), "there"))
    .with_note("a note")
    .with_help("a help");
    assert_eq!(
        full(&files, &[diagnostic]),
        "E2001 1:2 bad\n  1:2 here\n  2:1 there\n  note: a note\n  help: a help\n"
    );
}

#[cfg(feature = "types")]
#[test]
fn stages_collect_the_diagnostics_of_earlier_stages() {
    // `€` は字句の E0001、`g` は HIR の E1001 (未定義の名前) になる。
    let text = "€\nf : Int -> Int\nf x = g x";
    let codes = |diagnostics: &[Diagnostic]| -> Vec<String> {
        diagnostics.iter().map(|d| d.code.to_string()).collect()
    };
    assert_eq!(codes(&parse(text).diagnostics), ["E0001"]);
    assert_eq!(codes(&lower(text).diagnostics), ["E0001", "E1001"]);
    assert_eq!(codes(&check(text).diagnostics), ["E0001", "E1001"]);
}

#[cfg(feature = "types")]
#[test]
fn the_files_variants_read_modules_from_memory() {
    let entry = "import Util\n\nmain : Unit -> <IO> Unit\nmain () = println \"hi\"";
    let codes = |diagnostics: &[Diagnostic]| -> Vec<String> {
        diagnostics.iter().map(|d| d.code.to_string()).collect()
    };
    // 依存先の字句の誤りも、読み込みの段の診断として結果に入る
    let broken = [("Util.em", "€")];
    assert_eq!(
        codes(&lower(with_modules(entry, &broken)).diagnostics),
        ["E0001"]
    );
    assert_eq!(
        codes(&check(with_modules(entry, &broken)).diagnostics),
        ["E0001"]
    );
    #[cfg(feature = "run")]
    let clean = [("Util.em", "pub x : Int\nx = 1")];
    #[cfg(feature = "run")]
    assert_eq!(
        run(with_modules(entry, &clean)),
        ("hi\n".to_string(), Ok(()))
    );
    let missing = lower(with_modules("import Util", &[]));
    assert_eq!(
        short(missing.files(), &missing.diagnostics),
        ["E1026 1:8 cannot find module `Util`"]
    );
    // エントリ以外のモジュールの `main` は、実行を始める関数でも E2004 の対象でもない (docs/spec/types.md)
    let library_main = [("Util.em", "pub main : Int\nmain = 1")];
    assert_eq!(
        codes(&check(with_modules(entry, &library_main)).diagnostics),
        Vec::<String>::new()
    );
    #[cfg(feature = "run")]
    assert_eq!(
        run(with_modules(entry, &library_main)),
        ("hi\n".to_string(), Ok(()))
    );
}

#[test]
#[cfg(feature = "run")]
fn run_executes_with_the_heap_checks() {
    let (stdout, result) = run("main : Unit -> <IO> Unit\nmain () = println \"hi\"");
    assert_eq!(stdout, "hi\n");
    assert_eq!(result, Ok(()));
}

#[cfg(feature = "core")]
#[test]
#[should_panic]
fn lir_rejects_programs_with_errors() {
    lir("f : Int -> Int\nf x = g x");
}

/// 使われない純粋な `let` を持つプログラム。
#[cfg(feature = "core")]
const UNUSED: &str = "f : Int -> Int\nf x =\n  let s = \"unused\"\n  x\n\nmain : Unit -> <IO> Unit\nmain () = println (show (f 1))";

/// `s` を2回使うプログラム。
#[cfg(feature = "core")]
const TWICE: &str = "twice : String -> String\ntwice s = s ++ s\n\nmain : Unit -> <IO> Unit\nmain () = println (twice \"x\")";

#[cfg(feature = "core")]
#[test]
fn core_until_stops_after_the_named_pass() {
    // translateの直後には、optimizeが展開する前の`twice`の呼び出しが残り、Perceusの入れる`dup`はまだない
    let written = |text, last| eml_core_ir::text::write(&core_until(text, last));
    assert!(written(TWICE, eml_core_ir::Pass::Translate).contains("call twice("));
    assert!(!written(TWICE, eml_core_ir::Pass::Optimize).contains("call twice("));
    assert!(!written(TWICE, eml_core_ir::Pass::Translate).contains("dup"));
}

#[cfg(feature = "core")]
#[test]
fn lir_until_stops_after_the_named_pass() {
    use eml_lir::Pass;
    use eml_lir::text::write;
    // contract は、使われない純粋な `let` を消す
    assert!(!write(&lir_until(UNUSED, Pass::Contract)).contains("\"unused\""));
    // `s` を2回使うので、Perceus の後にだけ `dup` が入る。`twice` は小さいので `main` に展開され、`s` の番号は
    // 展開した先で決まる
    assert!(!write(&lir_until(TWICE, Pass::Contract)).contains("dup"));
    assert!(write(&lir_until(TWICE, Pass::Perceus)).contains("dup s."));
    assert_eq!(write(&lir_until(TWICE, Pass::Perceus)), write(&lir(TWICE)));
}

#[test]
fn with_diagnostics_leaves_a_dump_without_diagnostics_as_it_is() {
    assert_eq!(with_diagnostics("tree\n".to_string(), ""), "tree\n");
}

#[test]
fn with_diagnostics_separates_the_diagnostics_with_a_line() {
    assert_eq!(
        with_diagnostics("tree\n".to_string(), "E0001 1:1 bad\n"),
        "tree\n---\nE0001 1:1 bad\n"
    );
}

#[test]
fn short_text_ends_every_line_with_a_newline() {
    let (files, file) = source("a\nbcd");
    let diagnostics = [
        Diagnostic::error(ErrorCode(1), "bad", Label::new(file, range(0, 1), "here")),
        Diagnostic::error(ErrorCode(2), "worse", Label::new(file, range(3, 4), "here")),
    ];
    assert_eq!(
        short_text(&files, &diagnostics),
        "E0001 1:1 bad\nE0002 2:2 worse\n"
    );
    assert_eq!(short_text(&files, &[]), "");
}

#[test]
fn parse_clean_returns_a_tree_without_diagnostics() {
    let parsed = parse_clean("x = 1");
    assert!(parsed.diagnostics.is_empty());
    assert_eq!(parsed.parse.tree().items().count(), 1);
}

#[test]
#[should_panic(expected = "unexpected diagnostics")]
fn parse_clean_rejects_a_syntax_error() {
    parse_clean("x = €");
}

#[cfg(feature = "hir")]
#[test]
fn lower_clean_returns_a_module_without_diagnostics() {
    let lowered = lower_clean("f : Int -> Int\nf x = x");
    assert!(lowered.diagnostics.is_empty());
    assert!(
        lowered
            .program
            .functions()
            .any(|(_, function)| function.name == "f")
    );
}

#[cfg(feature = "hir")]
#[test]
#[should_panic(expected = "unexpected diagnostics")]
fn lower_clean_rejects_an_undefined_name() {
    lower_clean("f : Int -> Int\nf x = g x");
}

#[cfg(feature = "run")]
#[test]
fn an_open_pairs_with_one_wait() {
    fixture_gate_open(100200);
    assert_eq!(fixture_gate_wait(100200), 0);
    fixture_gate_open(100200);
    assert_eq!(fixture_gate_wait(100200), 0);
}

#[cfg(feature = "run")]
#[test]
fn a_wait_returns_after_another_thread_opens() {
    let waiter = std::thread::spawn(|| fixture_gate_wait(100201));
    fixture_gate_open(100201);
    assert_eq!(waiter.join().unwrap(), 0);
}

#[cfg(feature = "run")]
#[test]
fn fixture_symbols_lists_the_gates() {
    let names: Vec<&str> = fixture_symbols().iter().map(|(name, _)| *name).collect();
    for gate in [
        "fixture_gate_open",
        "fixture_gate_wait",
        "fixture_handle_wait",
    ] {
        assert!(names.contains(&gate), "{gate} is missing");
    }
}
