pub mod programs;

use eml_core_ir::Pass;
use eml_core_ir::text::{read, write};

/// 誤りのないプログラムを、`last` のパスの直後の Core IR にして表示する。
pub fn core_text(text: &str, last: Pass) -> String {
    core_text_files(text, &[], last)
}

/// `modules`はライブラリのディレクトリからの相対パスと本文の組である (`eml_test_support::with_modules`)。
pub fn core_text_files(entry: &str, modules: &[(&str, &str)], last: Pass) -> String {
    let shown = write(&eml_test_support::erase_core_origins(
        &eml_test_support::core_until(eml_test_support::with_modules(entry, modules), last),
    ));
    read_back(&shown, last);
    shown
}

/// 文と終端の出どころも表示する。
pub fn core_text_with_origins(text: &str) -> String {
    core_text_with_origins_until(text, &[], Pass::Translate)
}

/// `last`のパスの直後のCore IRを、出どころも付けて表示する。`modules`は`core_text_files`と同じである。
pub fn core_text_with_origins_until(entry: &str, modules: &[(&str, &str)], last: Pass) -> String {
    let shown = write(&eml_test_support::core_until(
        eml_test_support::with_modules(entry, modules),
        last,
    ));
    read_back(&shown, last);
    shown
}

/// 書いたIRを読み直し、同じテキストに戻ることと、読み直したIRが同じ段のverifierを通ることを確かめる。書き手と
/// 読み手が同じ誤りをして、違うプログラムでテキストだけがそろうことを見つけるためである。
pub fn read_back(shown: &str, last: Pass) {
    let parsed = read(shown).unwrap_or_else(|error| panic!("{error}\n{shown}"));
    assert_eq!(write(&parsed), shown, "the printed Core IR must read back");
    let verified = match last {
        Pass::Translate | Pass::Optimize => eml_core_ir::verify_translated(&parsed),
        Pass::Evidence => eml_core_ir::verify_evidence(&parsed),
    };
    if let Err(error) = verified {
        panic!("the Core IR read back must verify: {error}\n{shown}");
    }
}

/// 誤りのないプログラムを、`last` のパスの直後の LIR にして表示する。
pub fn lir_text(text: &str, last: eml_lir::Pass) -> String {
    lir_text_files(text, &[], last)
}

/// `modules`はライブラリのディレクトリからの相対パスと本文の組である (`eml_test_support::with_modules`)。
pub fn lir_text_files(entry: &str, modules: &[(&str, &str)], last: eml_lir::Pass) -> String {
    let shown = eml_lir::text::write(&eml_test_support::erase_origins(
        &eml_test_support::lir_until(eml_test_support::with_modules(entry, modules), last),
    ));
    lir_read_back(&shown, last);
    shown
}

/// `last`のパスの直後のLIRを、出どころも付けて表示する。
pub fn lir_text_with_origins_until(text: &str, last: eml_lir::Pass) -> String {
    let shown = eml_lir::text::write(&eml_test_support::lir_until(
        eml_test_support::with_modules(text, &[]),
        last,
    ));
    lir_read_back(&shown, last);
    shown
}

/// `read_back` の LIR の側。
fn lir_read_back(shown: &str, last: eml_lir::Pass) {
    let parsed = eml_lir::text::read(shown).unwrap_or_else(|error| panic!("{error}\n{shown}"));
    assert_eq!(
        eml_lir::text::write(&parsed),
        shown,
        "the printed LIR must read back"
    );
    let verified = match last {
        eml_lir::Pass::Boxing => eml_lir::verify_scopes(&parsed),
        eml_lir::Pass::Flatten => eml_lir::verify_flattened(&parsed),
        eml_lir::Pass::Contract => eml_lir::verify_flattened(&parsed),
        eml_lir::Pass::Borrow | eml_lir::Pass::Dispatch => eml_lir::verify_borrowed(&parsed),
        eml_lir::Pass::Perceus | eml_lir::Pass::Reuse => eml_lir::verify(&parsed),
    };
    if let Err(error) = verified {
        panic!("the LIR read back must verify: {error}\n{shown}");
    }
}

/// 名前で選んだ関数の表示。ほかの関数 (`entry$main` など) を期待値から外すため。内部の関数は `internal fn` の行から
/// 始まる。
pub fn function(shown: &str, name: &str) -> String {
    let header = shown
        .find(&format!("fn {name}("))
        .or_else(|| shown.find(&format!("fn {name:?}(")))
        .unwrap_or_else(|| panic!("no `{name}` in\n{shown}"));
    let start = shown[..header].rfind('\n').map_or(0, |newline| newline + 1);
    let end = shown[start..]
        .find("\n}\n")
        .expect("a function ends with `}`")
        + start
        + 3;
    shown[start..end].to_string()
}

/// REPL のセッションの入力を入力 1, 2, … として読み、最後の入力をエントリにして、`last` のパスの直後の Core IR にして
/// 表示する。
pub fn session_core_text(inputs: &[&str], last: Pass) -> String {
    let checked = session(inputs);
    let shown = write(&eml_test_support::erase_core_origins(
        &eml_core_ir::core_until(input(&checked), last),
    ));
    read_back(&shown, last);
    shown
}

/// 入力の列の、最後の入力をエントリにしたLIR。
pub fn session_lir(inputs: &[&str]) -> eml_lir::Program {
    eml_core_ir::lower(input(&session(inputs)))
}

/// `session_core_text` の、Perceus の後の LIR の形。
pub fn session_lir_text(inputs: &[&str]) -> String {
    let shown = eml_lir::text::write(&eml_test_support::erase_origins(&session_lir(inputs)));
    lir_read_back(&shown, eml_lir::Pass::Reuse);
    shown
}

fn session(inputs: &[&str]) -> eml_test_support::Checked {
    let inputs: Vec<eml_hir::SessionInput> = inputs
        .iter()
        .zip(1..)
        .map(|(&text, number)| eml_hir::SessionInput {
            number,
            text,
            form: eml_hir::InputForm::Typed,
        })
        .collect();
    let checked = eml_test_support::check_inputs(&inputs);
    let errors: Vec<String> = checked
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| format!("{} {}", d.code, d.message))
        .collect();
    assert!(errors.is_empty(), "the session has errors: {errors:?}");
    checked
}

/// 最後の入力の関数をエントリにする。
fn input(checked: &eml_test_support::Checked) -> eml_core_ir::Input<'_> {
    let entry = checked
        .program
        .input()
        .expect("the last input is an input function");
    checked.input(entry)
}

/// 関数の `switch` のうち、EP が yield の地点の後に置く確認 (`prim yielding()` の結果での `switch`) を除いた数。
/// IO の extern も yield の地点なので、文の `if` が作る `switch` だけを数えるときに使う
/// (docs/spec/core-ir.md の「IO の extern」)。
pub fn if_switches(function: &eml_lir::LirFn) -> usize {
    let checks: rustc_hash::FxHashSet<eml_lir::VarId> = function
        .blocks
        .iter()
        .flat_map(|block| &block.stmts)
        .filter_map(|stmt| match &stmt.kind {
            eml_lir::StmtKind::Let {
                var,
                rhs: eml_lir::Rhs::Prim(eml_lir::Prim::Yielding, _),
            } => Some(*var),
            _ => None,
        })
        .collect();
    function
        .blocks
        .iter()
        .filter(|block| match &block.term.kind {
            eml_lir::TermKind::Switch {
                scrutinee: eml_lir::Atom::Var(var),
                ..
            } => !checks.contains(var),
            term => matches!(term, eml_lir::TermKind::Switch { .. }),
        })
        .count()
}
