//! `std.Async` の預かる行を、`Lin` と `Int` の結果の instance で LIR まで下ろす。下ろした後の verifier が、預かる引数の
//! 印とPerceusの規則を確かめる (docs/spec/internal.mdの「`extern`」)。出力は長いので、スナップショットにせず、
//! 預かる行の呼び出しと結果の束縛だけを見る。

use crate::common::{core_text, function};
use eml_core_ir::Pass;

fn program(result: &str, import: &str) -> String {
    format!(
        "import std.Async\n{import}\nmain : Unit -> <IO, Panic, Async.Async> Unit\nmain () =\n  let t = Async.start (fn () -> {result})\n  let x = Async.await t\n  let y = Async.scope (fn _ -> {result})\n  drop x\n  drop y\n"
    )
}

fn assert_held_calls(text: &str) {
    for call in [
        "extern std.Async.finish_ok(",
        "extern std.Async.task_cell(",
        "extern std.Async.take_result(",
    ] {
        assert!(text.contains(call), "no `{call}` in\n{text}");
    }
}

#[test]
fn held_rows_lower_for_a_lin_instance() {
    let lir = eml_test_support::lir(&program("MutArray.empty ()", "import std.MutArray"));
    let text = eml_lir::text::write(&eml_test_support::erase_origins(&lir));
    assert_held_calls(&text);
    assert!(
        text.contains(": obj lin = extern std.Async.take_result("),
        "{text}"
    );
}

/// rowに`Async`を持つ`main`のエントリの関数は、始めの関数が返した根の`Task`を受けて結果を取る。rowに`Async`を持たない
/// `main`のプログラムには、`std.Async`を読み込んでいても`root`のinstanceがない (docs/spec/core-ir.mdの「変換の規則」)。
#[test]
fn the_entry_of_an_async_main_takes_the_root_task() {
    let text = "import std.Async (Async)\nimport std.Async\n\nmain : Unit -> <IO, Async> Unit\nmain () = Async.spawn (fn () -> println \"child\")\n";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "entry$main"), @r#"
    fn entry$main(t.0: obj lin) -> unit {
      let t.1: unit = extern std.Async.root_result(t.0)
      return t.1
    }
    "#);
    let plain = core_text(
        "import std.Async\n\nmain : Unit -> <IO> Unit\nmain () = println \"plain\"\n",
        Pass::Translate,
    );
    assert!(!plain.contains("fn \"std.Async.root@"), "{plain}");
}

#[test]
fn held_rows_lower_for_an_int_instance() {
    let lir = eml_test_support::lir(&program("1", ""));
    let text = eml_lir::text::write(&eml_test_support::erase_origins(&lir));
    assert_held_calls(&text);
    assert!(
        text.contains(": tobj = extern std.Async.take_result("),
        "{text}"
    );
}
