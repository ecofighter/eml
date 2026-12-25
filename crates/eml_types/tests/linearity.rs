//! 線形性の診断 (docs/implementation/diagnostics.md の「線形性の診断」)。番号、文言、指す場所を確かめる。

use eml_test_support::{check, fixes, full, short_text};

use crate::common::{check_full, check_short};

/// `once` の操作と、純粋な条件。どのテストも7行目から関数を書く。
const HEADER: &str = "import std.FileIn\n\neffect Ask where\n  ask : Unit -> Int\n\nflag : Unit -> Bool\nflag () = True\n\n";

fn diagnostics(rest: &str) -> String {
    let checked = check(&format!("{HEADER}{rest}"));
    full(checked.files(), &checked.diagnostics)
}

#[test]
fn a_value_used_twice_points_at_both_uses() {
    let rest = "twice : Unit -> <Panic> Int\ntwice () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        j 1 + j 2";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3002 14:15 `j` must be used exactly once, but it is used more than once
      14:15 used again here
      14:9 first used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn a_branch_that_does_not_use_a_value() {
    let rest = "branch : Unit -> Int\nbranch () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        if flag () then j 1 else 0";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3003 13:13 `j` must be used exactly once, but some paths do not use it
      13:13 `j` is bound here
      14:34 this branch does not use `j`
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `j` to `drop`
    ");
}

#[test]
fn an_omitted_else_does_not_use_a_value() {
    let rest = "omitted : Unit -> Int\nomitted () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        if flag () then drop j\n        0";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3003 13:13 `j` must be used exactly once, but some paths do not use it
      13:13 `j` is bound here
      14:9 the omitted `else` does not use `j`
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `j` to `drop`
    ");
}

#[test]
fn a_match_arm_that_does_not_use_a_value() {
    let rest = "arm : Bool -> Int\narm b =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        match b with\n          | True -> j 1\n          | False -> 0";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3003 13:13 `j` must be used exactly once, but some paths do not use it
      13:13 `j` is bound here
      16:22 this branch does not use `j`
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `j` to `drop`
    ");
}

#[test]
fn a_value_never_used_points_at_the_end_of_its_scope() {
    let rest = "unused : Unit -> Int\nunused () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        0";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3003 13:13 `j` must be used exactly once, but it is not used
      13:13 `j` is bound here
      14:10 `j` is not used before the end of this scope
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `j` to `drop`
    ");
}

#[test]
fn a_shadowed_value_is_not_consumed() {
    let rest = "shadowed : Unit -> Int\nshadowed () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        let j = 1\n        j";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3003 13:13 `j` must be used exactly once, but it is not used
      13:13 `j` is bound here
      14:13 `j` is shadowed here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `j` to `drop` before it is shadowed
    ");
}

#[test]
fn a_continuation_unused_on_some_paths_points_at_the_clause() {
    let rest = "partial : Unit -> Int\npartial () =\n  handle ask () with\n    | ctl ask () k -> if flag () then k 1 else 0";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3005 12:5 the continuation `k` of a `once` operation must be called or dropped
      12:5 this clause
      12:18 `k` is bound here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: call `k` or `drop k` on every path
    ");
}

#[test]
fn a_body_with_a_type_error_reports_no_linearity_errors() {
    let rest = "broken : Unit -> <Panic> Int\nbroken () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        j \"no\" + j 2";
    let checked = check(&format!("{HEADER}{rest}"));
    let codes: Vec<String> = checked
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert_eq!(codes, ["E2001"]);
}

fn fix_text(rest: &str) -> String {
    let checked = check(&format!("{HEADER}{rest}"));
    fixes(checked.files(), &checked.diagnostics)
}

#[test]
fn the_fix_inserts_drop_before_the_last_statement_of_the_scope() {
    let rest = "unused : Unit -> Int\nunused () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        0";
    insta::assert_snapshot!(fix_text(rest), @r#"
    E3003 13:13 insert `drop j`
      14:9..14:9 "drop j\n        "
    "#);
}

#[test]
fn the_fix_inserts_drop_into_a_branch_that_is_a_block() {
    let rest = "arm : Bool -> Int\narm b =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        match b with\n          | True -> j 1\n          | False ->\n              let n = 0\n              n";
    insta::assert_snapshot!(fix_text(rest), @r#"
    E3003 13:13 insert `drop j`
      18:15..18:15 "drop j\n              "
    "#);
}

#[test]
fn no_fix_for_a_branch_on_one_line() {
    let rest = "branch : Unit -> Int\nbranch () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        if flag () then j 1 else 0";
    assert_eq!(fix_text(rest), "");
}

#[test]
fn no_fix_when_a_shadowing_binding_comes_first() {
    let rest = "shadowed : Unit -> Int\nshadowed () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        let j = 1\n        j";
    assert_eq!(fix_text(rest), "");
}

#[test]
fn no_fix_when_the_binding_is_the_last_statement() {
    let rest = "last : Unit -> Unit\nlast () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n    | return x -> ()";
    assert_eq!(fix_text(rest), "");
    assert!(diagnostics(rest).starts_with("E3003 13:13"));
}

#[test]
fn no_fix_when_a_comment_comes_first_on_the_line() {
    // `0` はブロックの列にあるので文の始まりだが、行の先頭から `0` までにコメントがあり、前に行を入れられない
    let rest = "unused : Unit -> Int\nunused () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n{- c -} 0";
    assert_eq!(fix_text(rest), "");
    assert!(diagnostics(rest).starts_with("E3003 13:13"));
}

#[test]
fn the_fix_in_a_crlf_source_points_after_the_line_break() {
    // 字下げは `\r\n` の後から数え、`\r` を含めない。入れる行の改行は `\n` のままである
    let rest = "unused : Unit -> Int\nunused () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        0";
    let checked = check(&format!("{HEADER}{rest}").replace('\n', "\r\n"));
    insta::assert_snapshot!(fixes(checked.files(), &checked.diagnostics), @r#"
    E3003 13:13 insert `drop j`
      14:9..14:9 "drop j\n        "
    "#);
}

#[test]
fn the_fix_copies_a_tab_indent() {
    // タブの字下げは E0006 の誤りだが、型検査は続く。fix は行の字下げをそのまま写す
    let rest = "unused : Unit -> Int\nunused () =\n\thandle ask () with\n\t\t| ctl ask () k ->\n\t\t\tlet j = k\n\t\t\t0";
    insta::assert_snapshot!(fix_text(rest), @r#"
    E3003 13:8 insert `drop j`
      14:4..14:4 "drop j\n\t\t\t"
    "#);
}

/// HEADER を付けずに検査する。
fn plain(text: &str) -> String {
    let checked = check(text);
    full(checked.files(), &checked.diagnostics)
}

#[test]
fn a_file_read_and_closed_is_clean() {
    let text = "import std.FileIn\nmain : Unit -> <IO> Unit\nmain () =\n  let f = FileIn.open \"a.txt\"\n  let (text, f) = FileIn.read_all f\n  FileIn.close f\n  println text";
    assert_eq!(plain(text), "");
}

#[test]
fn a_file_closed_twice() {
    let text = "import std.FileIn\nmain : Unit -> <IO> Unit\nmain () =\n  let f = FileIn.open \"a.txt\"\n  FileIn.close f\n  FileIn.close f";
    insta::assert_snapshot!(plain(text), @"
    E3002 6:16 `f` must be used exactly once, but it is used more than once
      6:16 used again here
      5:16 first used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn data_with_a_file_field_is_linear() {
    let text = "import std.FileIn\ndata Handle = | Handle FileIn.FileIn\n\nmain : Unit -> <IO> Unit\nmain () =\n  let h = Handle (FileIn.open \"a.txt\")\n  drop h\n  drop h";
    insta::assert_snapshot!(plain(text), @"
    E3002 8:8 `h` must be used exactly once, but it is used more than once
      8:8 used again here
      7:8 first used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn recursive_and_mutually_recursive_data_with_a_file_are_linear() {
    let text = "import std.FileIn\ndata Files =\n  | Nil\n  | More FileIn.FileIn Files\n\ndata A =\n  | NoA\n  | SomeA B\n\ndata B = | B FileIn.FileIn\n\nmain : Unit -> <IO> Unit\nmain () =\n  let fs = More (FileIn.open \"a.txt\") Nil\n  let a = SomeA (B (FileIn.open \"b.txt\"))\n  ()";
    let codes: Vec<String> = check(text)
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert_eq!(codes, ["E3003", "E3003"]);
}

#[test]
fn a_file_cannot_be_discarded_from_a_tuple() {
    let text = "import std.FileIn\nmain : Unit -> <IO> Unit\nmain () =\n  let (text, _) = FileIn.read_all (FileIn.open \"a.txt\")\n  println text";
    insta::assert_snapshot!(plain(text), @"
    E3004 4:14 a linear value cannot be discarded with `_`
      4:14 this pattern discards it
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: bind it to a name and pass the name to `drop`
    ");
}

#[test]
fn a_file_cannot_go_where_a_value_is_used_twice() {
    let text = "import std.FileIn\npair : a -> (a, a)\npair x = (x, x)\n\nmain : Unit -> <IO> Unit\nmain () =\n  let (f, g) = pair (FileIn.open \"a.txt\")\n  FileIn.close f\n  FileIn.close g";
    insta::assert_snapshot!(plain(text), @"
    E3001 7:16 a linear value is passed to `pair`, which may use it more than once or not at all
      7:16 `pair` is used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn no_fix_for_a_function_body_on_one_line() {
    let text = "import std.FileIn\nconsume : FileIn.FileIn -> Int\nconsume f = 0";
    insta::assert_snapshot!(plain(text), @"
    E3003 3:9 `f` must be used exactly once, but it is not used
      3:9 `f` is bound here
      3:14 `f` is not used before the end of this scope
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `f` to `drop`
    ");
    let checked = check(text);
    assert_eq!(fixes(checked.files(), &checked.diagnostics), "");
}

const TWO_OPS: &str = "effect Two where\n  one : Unit -> Unit\n  two : Unit -> Unit\n\n";

#[test]
fn two_operation_clauses_capturing_one_file_report_once() {
    let text = format!(
        "import std.FileIn\n{TWO_OPS}main : Unit -> <IO> Unit\nmain () =\n  let f = FileIn.open \"a.txt\"\n  handle one () with\n    | ctl one () k -> k (FileIn.close f)\n    | ctl two () k -> k (FileIn.close f)"
    );
    let checked = check(&text);
    let codes: Vec<String> = checked
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert_eq!(
        codes,
        ["E3001"],
        "{}",
        full(checked.files(), &checked.diagnostics)
    );
}

#[test]
fn a_file_captured_by_the_body_and_the_return_clause() {
    let text = format!(
        "import std.FileIn\n{TWO_OPS}main : Unit -> <IO> Unit\nmain () =\n  let f = FileIn.open \"a.txt\"\n  handle FileIn.close f with\n    | ctl one () k -> k ()\n    | ctl two () k -> k ()\n    | return x -> FileIn.close f"
    );
    insta::assert_snapshot!(plain(&text), @"
    E3002 12:19 `f` must be used exactly once, but it is used more than once
      12:19 used again here
      9:10 first used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn a_type_error_in_one_body_does_not_hide_linearity_errors_in_another() {
    let text = "import std.FileIn\nbad : Unit -> <IO> Unit\nbad () = println 1\n\nmain : Unit -> <IO> Unit\nmain () =\n  let f = FileIn.open \"a.txt\"\n  FileIn.close f\n  FileIn.close f";
    let checked = check(text);
    let codes: Vec<String> = checked
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert_eq!(
        codes,
        ["E2001", "E3002"],
        "{}",
        full(checked.files(), &checked.diagnostics)
    );
}

#[test]
fn the_fix_for_a_shadowed_value_goes_before_the_shadowing_let() {
    let rest = "last : Unit -> Unit\nlast () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        let j = 1\n    | return x -> ()";
    insta::assert_snapshot!(fix_text(rest), @r#"
    E3003 13:13 insert `drop j`
      14:9..14:9 "drop j\n        "
    "#);
}

#[test]
fn a_same_name_in_an_unrelated_lambda_keeps_the_fix() {
    // ラムダの引数の `j` は、`drop j` を入れる位置では見えないので、外側の `j` を隠さない
    let rest = "lambda_name : Unit -> <Panic> Int\nlambda_name () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        let f = fn j -> j + 1\n        f 0";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3003 13:13 `j` must be used exactly once, but it is not used
      13:13 `j` is bound here
      15:12 `j` is not used before the end of this scope
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `j` to `drop`
    ");
    insta::assert_snapshot!(fix_text(rest), @r#"
    E3003 13:13 insert `drop j`
      15:9..15:9 "drop j\n        "
    "#);
}

#[test]
fn a_shadowing_let_after_a_lambda_with_the_same_name() {
    // ラムダの引数の `j` を飛ばして、同じブロックの後の `let` を隠した束縛として指す。最後の文の位置ではその `let` が
    // 見えているので、fix は付けない
    let rest = "skip : Unit -> <Panic> Int\nskip () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        let f = fn j -> j + 1\n        let j = 1\n        f j";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3003 13:13 `j` must be used exactly once, but it is not used
      13:13 `j` is bound here
      15:13 `j` is shadowed here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `j` to `drop` before it is shadowed
    ");
    assert_eq!(fix_text(rest), "");
}

#[test]
fn a_value_used_twice_inside_one_branch() {
    let rest = "inbranch : Unit -> <Panic> Int\ninbranch () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        if flag () then j 1 + j 2 else j 0";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3002 14:31 `j` must be used exactly once, but it is used more than once
      14:31 used again here
      14:25 first used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn an_unused_lambda_parameter_points_at_the_end_of_the_lambda_body() {
    let rest = "lambda_param : Unit -> Int\nlambda_param () =\n  handle ask () with\n    | ctl ask () k ->\n        let f = fn j -> 0\n        f k";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3003 13:20 `j` must be used exactly once, but it is not used
      13:20 `j` is bound here
      13:26 `j` is not used before the end of this scope
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `j` to `drop`
    ");
}

#[test]
fn an_unused_arm_pattern_variable_points_at_the_end_of_the_arm() {
    let rest = "arm_var : Unit -> Int\narm_var () =\n  handle ask () with\n    | ctl ask () k ->\n        match (k, 1) with\n          | (j, n) -> n";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3003 14:14 `j` must be used exactly once, but it is not used
      14:14 `j` is bound here
      14:24 `j` is not used before the end of this scope
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `j` to `drop`
    ");
}

#[test]
fn a_continuation_used_twice_on_one_path_is_a_double_use() {
    // 2回使う経路があれば、使わない経路があっても E3005 ではなく E3002 にする
    let rest = "twice_or_none : Unit -> <Panic> Int\ntwice_or_none () =\n  handle ask () with\n    | ctl ask () k -> if flag () then k 1 + k 2 else 0";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3002 12:45 `k` must be used exactly once, but it is used more than once
      12:45 used again here
      12:39 first used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn no_fix_for_an_omitted_else() {
    let rest = "omitted : Unit -> Int\nomitted () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        if flag () then drop j\n        0";
    assert_eq!(fix_text(rest), "");
}

#[test]
fn no_fix_when_the_last_statement_does_not_start_a_line() {
    let rest = "same_line : Unit -> Int\nsame_line () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k; 0";
    assert!(diagnostics(rest).starts_with("E3003 13:13"));
    assert_eq!(fix_text(rest), "");
}

/// 持ち越し規則のテストの宣言 (docs/spec/effects.md の「継続の多重度と持ち越し規則」)。どのテストも20行目から関数を書く。
const CARRY: &str = "import std.FileIn\n\neffect Choice where\n  multi choose : Unit -> Bool\n\neffect Ask where\n  ask : Unit -> Int\n\neffect Fail where\n  never fail : Unit -> a\n\neffect Mixed where\n  single : Unit -> Int\n  multi many : Unit -> Int\n\neffect Use where\n  use_file : FileIn.FileIn -> Unit\n\nconsume : FileIn.FileIn -> Bool -> <IO> Unit\nconsume f b = FileIn.close f\n\n";

fn carried(rest: &str) -> String {
    let checked = check(&format!("{CARRY}{rest}"));
    full(checked.files(), &checked.diagnostics)
}

#[test]
fn a_file_kept_across_a_multi_operation() {
    let rest = "held : Unit -> <Choice, IO> Unit\nheld () =\n  let f = FileIn.open \"a.txt\"\n  let b = choose ()\n  FileIn.close f";
    insta::assert_snapshot!(carried(rest), @"
    E3006 25:11 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      25:11 this call may perform `choose`, a `multi` operation
      24:7 `f` is bound here
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `f` before this call
    ");
}

#[test]
fn an_evaluated_argument_is_kept_across_a_later_argument() {
    let rest = "temporary : Unit -> <Choice, IO> Unit\ntemporary () =\n  let f = FileIn.open \"a.txt\"\n  consume f (choose ())";
    insta::assert_snapshot!(carried(rest), @"
    E3006 25:14 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      25:14 this call may perform `choose`, a `multi` operation
      24:7 `f` is bound here
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `f` before this call
    ");
}

#[test]
fn an_evaluated_tuple_element_is_kept_across_a_later_element() {
    let rest = "paired : Unit -> <Choice, IO> Unit\npaired () =\n  let f = FileIn.open \"a.txt\"\n  let (g, b) = (f, choose ())\n  FileIn.close g";
    insta::assert_snapshot!(carried(rest), @"
    E3006 25:20 a linear value must be used exactly once, but it is kept alive across a call that may resume more than once
      25:20 this call may perform `choose`, a `multi` operation
      25:17 this value is kept alive across the call
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using the value before this call
    ");
}

#[test]
fn a_call_of_a_function_that_performs_a_multi_operation() {
    let rest = "pick : Unit -> <Choice> Bool\npick () = choose ()\n\nthrough : Unit -> <Choice, IO> Unit\nthrough () =\n  let f = FileIn.open \"a.txt\"\n  let b = pick ()\n  FileIn.close f";
    insta::assert_snapshot!(carried(rest), @"
    E3006 28:11 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      28:11 this call may perform `choose`, a `multi` operation
      27:7 `f` is bound here
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `f` before this call
    ");
}

#[test]
fn a_value_kept_across_two_calls_is_reported_once() {
    let rest = "twice : Unit -> <Choice, IO> Unit\ntwice () =\n  let f = FileIn.open \"a.txt\"\n  let a = choose ()\n  let b = choose ()\n  FileIn.close f";
    insta::assert_snapshot!(carried(rest), @"
    E3006 25:11 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      25:11 this call may perform `choose`, a `multi` operation
      24:7 `f` is bound here
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `f` before this call
    ");
}

/// 精度の限界 (spec の「精度の限界」)。`log` の row は呼び出しで今の row と単一化されるので、`println` しか起こさない
/// のに `choose` を起こしうると判定される。
#[test]
fn a_pure_local_lambda_call_keeps_a_file_across_it() {
    // `log` の row は今の row を受けずに `<IO>` だけになるので、`log ()` は `multi` の操作を起こさない
    let rest = "logged : Unit -> <Choice, IO> Unit\nlogged () =\n  let f = FileIn.open \"a.txt\"\n  let log = fn () -> println \"x\"\n  log ()\n  FileIn.close f";
    assert_eq!(carried(rest), "");
}

#[test]
fn a_multi_operation_of_an_effect_with_once_operations() {
    let rest = "many_held : Unit -> <Mixed, IO> Unit\nmany_held () =\n  let f = FileIn.open \"a.txt\"\n  let n = many ()\n  FileIn.close f";
    insta::assert_snapshot!(carried(rest), @"
    E3006 25:11 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      25:11 this call may perform `many`, a `multi` operation
      24:7 `f` is bound here
      14:9 `many` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `f` before this call
    ");
}

#[test]
fn a_once_continuation_kept_across_a_multi_operation_in_a_clause() {
    let rest = "inner : Unit -> <Choice> Int\ninner () =\n  handle ask () with\n    | ctl ask () k ->\n        let b = choose ()\n        k (if b then 1 else 2)";
    insta::assert_snapshot!(carried(rest), @"
    E3006 26:17 `k` must be used exactly once, but it is kept alive across a call that may resume more than once
      26:17 this call may perform `choose`, a `multi` operation
      25:18 `k` is bound here
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `k` before this call
    ");
}

#[test]
fn a_piped_value_is_kept_across_the_call() {
    let rest = "consume_after : Bool -> FileIn.FileIn -> <IO> Unit\nconsume_after b f = FileIn.close f\n\npiped : Unit -> <Choice, IO> Unit\npiped () =\n  let f = FileIn.open \"a.txt\"\n  f |> consume_after (choose ())";
    insta::assert_snapshot!(carried(rest), @"
    E3006 28:23 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      28:23 this call may perform `choose`, a `multi` operation
      27:7 `f` is bound here
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `f` before this call
    ");
}

#[test]
fn an_argument_for_a_later_arrow_is_kept_across_the_call() {
    let rest = "choose_then : Unit -> <Choice> (FileIn.FileIn -> <IO> Unit)\nchoose_then () =\n  let b = choose ()\n  fn f -> FileIn.close f\n\napplied : Unit -> <Choice, IO> Unit\napplied () =\n  let f = FileIn.open \"a.txt\"\n  choose_then () f";
    insta::assert_snapshot!(carried(rest), @"
    E3006 30:3 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      30:3 this call may perform `choose`, a `multi` operation
      29:7 `f` is bound here
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `f` before this call
    ");
}

#[test]
fn an_argument_beyond_the_arity_is_kept_while_a_later_argument_is_evaluated() {
    let rest = "make : FileIn.FileIn -> <IO> (Unit -> <IO> Unit)\nmake f = fn () -> FileIn.close f\n\napplied : Unit -> <Choice, IO> Unit\napplied () =\n  let f = FileIn.open \"a.txt\"\n  make f (if choose () then () else ())";
    insta::assert_snapshot!(carried(rest), @"
    E3006 28:14 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      28:14 this call may perform `choose`, a `multi` operation
      27:7 `f` is bound here
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `f` before this call
    ");
}

/// 引数はすべて評価してから矢印を適用するので、`FileIn.close f` は `h 1` が `choose` を起こす前に `f` を使い切る
/// (docs/spec/expressions.md の「関数適用」)。
#[test]
fn an_argument_is_evaluated_before_the_first_arrow_performs() {
    let rest = "choose_then : Int -> <Choice> (Unit -> <IO> Unit)\nchoose_then n =\n  let b = choose ()\n  fn u -> ()\n\napplied_first : Unit -> <Choice, IO> Unit\napplied_first () =\n  let f = FileIn.open \"a.txt\"\n  let h = choose_then\n  h 1 (FileIn.close f)";
    assert_eq!(carried(rest), "");
}

/// パイプは Prelude の `|>` の呼び出しで、`multi` の操作を起こす呼び出しは2番目の引数 `k 1 (yes ())` である。そのため primary は
/// 32:8 のこの呼び出しを指し、評価済みの1番目の引数 `f` は局所変数なので、その束縛を指して名指しする。
#[test]
fn a_piped_value_is_kept_across_the_arrow_applied_before_a_later_argument() {
    let rest = "choose_then : Int -> <Choice> (Bool -> FileIn.FileIn -> <IO> Unit)\nchoose_then n =\n  let b = choose ()\n  fn c -> fn g -> FileIn.close g\n\nyes : Unit -> Bool\nyes () = True\n\npiped_first : Unit -> <Choice, IO> Unit\npiped_first () =\n  let f = FileIn.open \"a.txt\"\n  let k = choose_then\n  f |> k 1 (yes ())";
    insta::assert_snapshot!(carried(rest), @"
    E3006 34:8 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      34:8 this call may perform `choose`, a `multi` operation
      32:7 `f` is bound here
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `f` before this call
    ");
}

#[test]
fn a_lambda_body_is_checked_on_its_own() {
    let rest = "in_lambda : Unit -> <Choice, IO> Unit\nin_lambda () =\n  let f = FileIn.open \"a.txt\"\n  let later = fn () ->\n    let b = choose ()\n    FileIn.close f\n  later ()";
    insta::assert_snapshot!(carried(rest), @"
    E3006 26:13 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      26:13 this call may perform `choose`, a `multi` operation
      24:7 `f` is bound here
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `f` before this call
    ");
}

#[test]
fn a_value_kept_on_one_branch() {
    let rest = "branch : Bool -> <Choice, IO> Unit\nbranch c =\n  let f = FileIn.open \"a.txt\"\n  if c then\n    let b = choose ()\n    FileIn.close f\n  else FileIn.close f";
    insta::assert_snapshot!(carried(rest), @"
    E3006 26:13 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      26:13 this call may perform `choose`, a `multi` operation
      24:7 `f` is bound here
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `f` before this call
    ");
}

/// 型の誤りを報告済みの本体では、持ち越しのパスも由来を記録しないので、E3006 を重ねない (docs/spec/diagnostics.md)。
#[test]
fn a_body_with_a_type_error_reports_no_carry_over() {
    let rest = "broken : Unit -> <Choice, IO> Unit\nbroken () =\n  let f = FileIn.open \"a.txt\"\n  let b = choose ()\n  FileIn.close f\n  1";
    let text = carried(rest);
    assert!(text.contains("E2001"), "{text}");
    assert!(!text.contains("E3006"), "{text}");
}

#[test]
fn a_file_may_be_kept_across_once_and_never_operations() {
    let rest = "across_once : Unit -> <Ask, IO> Unit\nacross_once () =\n  let f = FileIn.open \"a.txt\"\n  let n = ask ()\n  FileIn.close f\n\nacross_never : Bool -> <Fail, IO> Unit\nacross_never b =\n  let f = FileIn.open \"a.txt\"\n  if b then fail () else ()\n  FileIn.close f";
    assert_eq!(carried(rest), "");
}

/// トップレベルの値の呼び出しは、開く前の宣言の row で判定する。`println` の row は `<IO>` なので、今の row に
/// `Choice` があっても `multi` を起こさない (spec の「型検査が記録するもの」)。
#[test]
fn a_file_may_be_kept_across_a_call_whose_declared_row_has_no_multi() {
    let rest = "across_io : Unit -> <Choice, IO> Unit\nacross_io () =\n  let f = FileIn.open \"a.txt\"\n  println \"x\"\n  FileIn.close f\n  let b = choose ()\n  ()";
    assert_eq!(carried(rest), "");
}

/// 操作を直接呼ぶときは、その操作の多重度だけを見る (docs/spec/effects.md)。
#[test]
fn a_file_may_be_kept_across_a_once_operation_of_an_effect_with_multi_operations() {
    let rest = "across_single : Unit -> <Mixed, IO> Unit\nacross_single () =\n  let f = FileIn.open \"a.txt\"\n  let n = single ()\n  FileIn.close f";
    assert_eq!(carried(rest), "");
}

#[test]
fn a_file_passed_to_the_call_is_not_kept_across_it() {
    let rest = "chooser_closes : FileIn.FileIn -> <Choice, IO> Unit\nchooser_closes f =\n  FileIn.close f\n  let b = choose ()\n  ()\n\npassed : Unit -> <Choice, IO> Unit\npassed () =\n  let f = FileIn.open \"a.txt\"\n  chooser_closes f";
    assert_eq!(carried(rest), "");
}

#[test]
fn unrestricted_values_may_be_kept_across_a_multi_operation() {
    let rest = "counted : Unit -> <Choice> Int\ncounted () =\n  let n = 1\n  let b = choose ()\n  n\n\nnested : Unit -> <Choice> Int\nnested () =\n  handle (if choose () then 1 else 2) with\n    | ctl choose () k ->\n        let b = choose ()\n        k b";
    assert_eq!(carried(rest), "");
}

#[test]
fn a_clause_argument_kept_across_a_continuation_call() {
    let rest = "use_then_choose : FileIn.FileIn -> <Use, Choice> Unit\nuse_then_choose f =\n  use_file f\n  let b = choose ()\n  ()\n\nresumed : Unit -> <Choice, IO> Unit\nresumed () =\n  let f = FileIn.open \"a.txt\"\n  handle use_then_choose f with\n    | ctl use_file g k ->\n        let r = k ()\n        FileIn.close g\n        r";
    insta::assert_snapshot!(carried(rest), @"
    E3006 33:17 `g` must be used exactly once, but it is kept alive across a call that may resume more than once
      33:17 this call may perform `choose`, a `multi` operation
      32:20 `g` is bound here
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `g` before this call
    ");
}

#[test]
fn a_file_kept_across_a_handle_whose_body_performs_a_multi_operation() {
    let rest = "across_handle : Unit -> <Choice, IO> Unit\nacross_handle () =\n  let f = FileIn.open \"a.txt\"\n  let n =\n    handle (if choose () then ask () else 0) with\n      | ctl ask () k -> k 1\n  FileIn.close f";
    insta::assert_snapshot!(carried(rest), @"
    E3006 26:5 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      26:5 this handle may perform `choose`, a `multi` operation
      24:7 `f` is bound here
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `f` before this handle
    ");
}

/// 外側の `multi` の操作の継続を写すと、内側の handle の実行が持つ `return` の節のクロージャも写される
/// (docs/spec/effects.md の「handler の意味」)。
#[test]
fn a_return_clause_capture_under_an_outer_multi_operation() {
    let rest = "returned : Unit -> <Choice, IO> Unit\nreturned () =\n  let f = FileIn.open \"a.txt\"\n  handle (if choose () then ask () else 0) with\n    | ctl ask () k -> k 1\n    | return n -> FileIn.close f";
    insta::assert_snapshot!(carried(rest), @"
    E3006 25:3 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      25:3 this handle may perform `choose`, a `multi` operation
      27:5 the `return` clause captures `f`
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: do not capture `f` in the `return` clause
    ");
}

#[test]
fn a_file_may_be_kept_across_a_handle_and_a_continuation_call_without_multi() {
    let rest = "fine_return : Unit -> <IO> Unit\nfine_return () =\n  let f = FileIn.open \"a.txt\"\n  handle ask () with\n    | ctl ask () k -> k 1\n    | return n -> FileIn.close f\n\nfine_resume : Unit -> <IO> Unit\nfine_resume () =\n  let f = FileIn.open \"a.txt\"\n  handle use_file f with\n    | ctl use_file g k ->\n        let r = k ()\n        FileIn.close g\n        r";
    assert_eq!(carried(rest), "");
}

/// 多相な関数のテストの宣言。`CARRY` の後に置くので、どのテストも30行目から関数を書く。
const POLY: &str = "keep : a -> (Unit -> <e> Unit) -> <e> a\nkeep x action =\n  action ()\n  x\n\nchooser : Unit -> <Choice> Unit\nchooser () =\n  let b = choose ()\n  ()\n\n";

fn polymorphic(rest: &str) -> String {
    carried(&format!("{POLY}{rest}"))
}

fn kinds(rest: &str, function: &str) -> String {
    crate::common::kinds(&format!("{CARRY}{POLY}{rest}"), function)
}

#[test]
fn a_scheme_keeps_the_carry_over_of_a_polymorphic_value() {
    assert_eq!(kinds("", "keep"), "  kinds: carry(a, <e>)");
}

#[test]
fn a_scheme_keeps_the_carry_over_of_a_file() {
    let rest = "with_file : (Unit -> <e> Unit) -> <IO | e> Unit\nwith_file action =\n  let f = FileIn.open \"a.txt\"\n  action ()\n  FileIn.close f";
    assert_eq!(kinds(rest, "with_file"), "  kinds: carry(Lin, <e>)");
}

#[test]
fn a_scheme_keeps_the_carry_over_across_a_multi_operation() {
    let rest = "keep_choose : a -> <Choice> a\nkeep_choose x =\n  let b = choose ()\n  x";
    assert_eq!(kinds(rest, "keep_choose"), "  kinds: carry(a, Multi)");
}

/// 部分適用した自分をrowの呼び出しをまたいで持つ関数。`g`の型の下にある`a`と`k`の型にも持ち越しが残る。3つの関数の輪に
/// 置いたときと同じ組である(docs/spec/types.mdの「推論」)。
#[test]
fn a_self_recursive_function_keeps_every_carry_below_the_kept_value() {
    let text = "f0 : a -> (Int -> <e> Unit) -> Int -> <Panic | e> Int\nf0 x k n =\n  if n < 1 then 0\n  else\n    let g = f0 x k\n    let _ = k n\n    g (n - 1) + g (n - 2)\n";
    insta::assert_snapshot!(crate::common::kinds(text, "f0"), @"  kinds: a <= Unr, (Int -> <e> Unit) <= Unr, (Int -> <Panic | e> Int) <= Unr, carry(a, <e>), carry((Int -> <e> Unit), <e>), carry((Int -> <Panic | e> Int), <e>)");
}

/// 部分適用した次の関数を`k`の呼び出しをまたいで持つ、3つの関数の輪。`f2`の`f0`への参照で、どのメンバーの持ち越しも
/// 輪のすべてのメンバーの組の上にある。
const RING: &str = "f0 : a -> (Int -> <e> Unit) -> Int -> <Panic | e> a\nf0 x k n =\n  let g = f1 x k\n  let _ = k n\n  g n\n\nf1 : a -> (Int -> <e> Unit) -> Int -> <Panic | e> a\nf1 x k n =\n  let g = f2 x k\n  let _ = k n\n  g n\n\nf2 : a -> (Int -> <e> Unit) -> Int -> <Panic | e> a\nf2 x k n =\n  let g = f0 x k\n  let _ = k n\n  g n\n\nchooser : Int -> <Choice> Unit\nchooser n =\n  let b = choose ()\n  ()\n\nused : Unit -> <Choice, IO, Panic> Unit\nused () =\n  let f = FileIn.open \"a.txt\"\n  let g = f1 f chooser 3\n  FileIn.close g";

/// 輪の2つ目のメンバーの組の由来は、輪の中で最も早い持ち越し、`f0`の`k n`である(docs/spec/types.mdの「推論」)。
#[test]
fn a_ring_member_carries_the_earliest_carry_of_the_ring() {
    insta::assert_snapshot!(carried(RING), @"
    E3006 48:11 `f1` keeps a linear value alive across a call that may resume more than once
      48:11 `f1` is used here
      25:11 `g` is kept alive across this call
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
    ");
}

/// `f1`の呼び出しは、`a`の組と`g`の型の組の両方を破る。2つの組は由来が同じなので、報告は1つである
/// (docs/implementation/diagnostics.mdのE3006)。
#[test]
fn a_caller_of_a_ring_member_is_reported_once() {
    let checked = check(&format!("{CARRY}{RING}"));
    let codes: Vec<String> = checked
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code.to_string())
        .collect();
    assert_eq!(codes, ["E3006"]);
}

/// k個の値を持ち、m個の違うrow変数の呼び出しをまたぐ宣言は、スキームにk × m個の持ち越しの組を持つ
/// (docs/implementation/status.md)。512個ずつで262,144個である。
#[test]
fn every_kept_value_pairs_with_every_row_it_is_kept_across() {
    const N: usize = 512;
    let names = |prefix: &str| -> Vec<String> { (1..=N).map(|i| format!("{prefix}{i}")).collect() };
    let rows: Vec<String> = (1..=N).map(|i| format!("(Unit -> <e{i}> Unit)")).collect();
    let mut text = format!(
        "keep : a -> Int\nkeep x = keep x\n\nf : ({}) -> ({}) -> Int\nf xs gs =\n  let ({}) = gs\n  let c = fn u -> xs\n",
        names("a").join(", "),
        rows.join(", "),
        names("g").join(", "),
    );
    for i in 1..=N {
        text.push_str(&format!(
            "  let h{i} = fn u ->\n    g{i} ()\n    c\n  let r{i} = keep h{i}\n"
        ));
    }
    text.push_str("  0\n");
    let line = crate::common::kinds(&text, "f");
    assert_eq!(line.matches("carry(").count(), N * N);
}

#[test]
fn a_file_kept_by_a_polymorphic_function_across_a_multi_operation() {
    let rest = "kept : Unit -> <Choice, IO> Unit\nkept () =\n  let f = FileIn.open \"a.txt\"\n  let g = keep f chooser\n  FileIn.close g";
    insta::assert_snapshot!(polymorphic(rest), @"
    E3006 35:11 `keep` keeps a linear value alive across a call that may resume more than once
      35:11 `keep` is used here
      24:3 `x` is kept alive across this call
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
    ");
}

#[test]
fn a_carry_over_passes_through_two_functions() {
    let rest = "keep2 : a -> (Unit -> <e> Unit) -> <e> a\nkeep2 x action = keep x action\n\nkept2 : Unit -> <Choice, IO> Unit\nkept2 () =\n  let f = FileIn.open \"a.txt\"\n  let g = keep2 f chooser\n  FileIn.close g";
    insta::assert_snapshot!(polymorphic(rest), @"
    E3006 38:11 `keep2` keeps a linear value alive across a call that may resume more than once
      38:11 `keep2` is used here
      33:18 through this use of `keep`
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
    ");
}

#[test]
fn a_carry_over_through_three_functions_is_reported_once() {
    let rest = "keep2 : a -> (Unit -> <e> Unit) -> <e> a\nkeep2 x action =\n  action ()\n  keep x action\n\nkeep3 : a -> (Unit -> <e> Unit) -> <e> a\nkeep3 x action =\n  action ()\n  keep2 x action\n\nkept3 : Unit -> <Choice, IO> Unit\nkept3 () =\n  let f = FileIn.open \"a.txt\"\n  let g = keep3 f chooser\n  FileIn.close g";
    insta::assert_snapshot!(polymorphic(rest), @"
    E3006 45:11 `keep3` keeps a linear value alive across a call that may resume more than once
      45:11 `keep3` is used here
      39:3 `x` is kept alive across this call
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
    ");
}

#[test]
fn a_file_given_to_a_function_that_keeps_it_across_a_multi_operation() {
    let rest = "keep_choose : a -> <Choice> a\nkeep_choose x =\n  let b = choose ()\n  x\n\nchosen : Unit -> <Choice, IO> Unit\nchosen () =\n  let f = FileIn.open \"a.txt\"\n  let g = keep_choose f\n  FileIn.close g";
    insta::assert_snapshot!(polymorphic(rest), @"
    E3006 40:11 `keep_choose` keeps a linear value alive across a call that may resume more than once
      40:11 `keep_choose` is used here
      34:11 `x` is kept alive across this call
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
    ");
}

#[test]
fn a_multi_action_given_to_a_function_that_keeps_a_file() {
    let rest = "with_file : (Unit -> <e> Unit) -> <IO | e> Unit\nwith_file action =\n  let f = FileIn.open \"a.txt\"\n  action ()\n  FileIn.close f\n\nfiled : Unit -> <Choice, IO> Unit\nfiled () = with_file chooser";
    insta::assert_snapshot!(polymorphic(rest), @"
    E3006 39:12 `with_file` keeps a linear value alive across a call that may resume more than once
      39:12 `with_file` is used here
      35:3 `f` is kept alive across this call
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
    ");
}

#[test]
fn a_polymorphic_function_may_keep_unrestricted_values_or_avoid_multi() {
    let rest = "unrestricted : Unit -> <Choice> Int\nunrestricted () = keep 1 chooser\n\npure_action : Unit -> <IO> Unit\npure_action () =\n  let f = FileIn.open \"a.txt\"\n  let g = keep f (fn () -> ())\n  FileIn.close g";
    assert_eq!(polymorphic(rest), "");
}

#[test]
fn a_pure_function_passed_to_an_effect_polymorphic_function_keeps_a_file() {
    // `keep` の row は純粋なラムダからしかエフェクトを受けないので、`<>` に閉じて `Choice` を受けない
    let rest = "kept_pure : Unit -> <Choice, IO> Unit\nkept_pure () =\n  let f = FileIn.open \"a.txt\"\n  let g = keep f (fn () -> ())\n  FileIn.close g";
    assert_eq!(polymorphic(rest), "");
}

#[test]
fn a_carry_over_whose_row_has_no_known_multi_operation() {
    let rest = "ping : (Unit -> <e> Unit) -> Int -> <IO | e> Unit\nping action n =\n  let f = FileIn.open \"a.txt\"\n  action ()\n  FileIn.close f\n  pong n\n\npong : Int -> <IO | e> Unit\npong n =\n  handle ping chooser n with\n    | ctl choose () k -> k True\n\nchooser : Unit -> <Choice> Unit\nchooser () =\n  let b = choose ()\n  ()";
    insta::assert_snapshot!(carried(rest), @"
    E3006 25:3 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      25:3 this call may perform `multi` operations
      24:7 `f` is bound here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `f` before this call
    ");
}

#[test]
fn an_omitted_return_clause_discards_a_linear_state() {
    let rest = "omitted : Unit -> <IO> Int\nomitted () =\n  handle ask () from FileIn.open \"a.txt\" with\n    | ctl ask () k f -> k 1 f";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3004 11:22 the state of this handler is discarded by the omitted `return` clause
      11:22 this state has a linear type `FileIn`
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: write a `return` clause that takes the state, such as `| return x st -> ...`, and consume the state there
    ");
}

/// 書いた `return` の節を HIR が拒否すると、本体に誤りの跡が残り、使用回数のパスは由来を記録しない。E3004 を連鎖させない。
#[test]
fn a_rejected_return_clause_does_not_report_the_state_again() {
    let rest = "rejected : Unit -> <IO> Int\nrejected () =\n  handle ask () from FileIn.open \"a.txt\" with\n    | ctl ask () k f -> k 1 f\n    | return x -> x";
    let checked = check(&format!("{HEADER}{rest}"));
    let codes: Vec<String> = checked
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert_eq!(codes, ["E1010"]);
}

#[test]
fn a_clause_that_drops_k_must_still_consume_a_linear_state() {
    let rest = "dropped : Unit -> <IO> Int\ndropped () =\n  handle ask () from FileIn.open \"a.txt\" with\n    | ctl ask () k f ->\n        drop k\n        0\n    | return x f ->\n        FileIn.close f\n        x";
    let checked = check(&format!("{HEADER}{rest}"));
    let codes: Vec<String> = checked
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert_eq!(codes, ["E3003"]);
}

#[test]
fn a_linear_state_is_kept_across_a_multi_operation_of_the_outer_row() {
    let rest = "kept : Unit -> <Choose, IO> Int\nkept () =\n  handle ask () from FileIn.open \"a.txt\" with\n    | ctl ask () k f -> k 1 f\n    | return x f ->\n        FileIn.close f\n        x";
    let text = format!("{HEADER}effect Choose where\n  multi choose : Unit -> Bool\n\n{rest}");
    let checked = check(&text);
    insta::assert_snapshot!(full(checked.files(), &checked.diagnostics), @"
    E3006 14:3 the state of this handler must be used exactly once, but it is kept alive across a call that may resume more than once
      14:3 this handle may perform `choose`, a `multi` operation
      14:22 the state of this handler
      10:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using the state before this handle, or give the handler a state that is not linear
    ");
}

#[test]
fn values_held_while_the_initial_state_is_evaluated_are_carried() {
    let rest = "early : Unit -> <Choose, IO> Int\nearly () =\n  let f = FileIn.open \"a.txt\"\n  let n =\n    handle ask () from (if choose () then 1 else 2) with\n      | ctl ask () k st -> k st st\n      | return x _ -> x\n  FileIn.close f\n  n";
    let text = format!("{HEADER}effect Choose where\n  multi choose : Unit -> Bool\n\n{rest}");
    let checked = check(&text);
    let codes: Vec<String> = checked
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    // `f` は初期値の `choose ()` をまたぐ。報告は最も前の呼び出しの1件だけである
    // (docs/implementation/diagnostics.md の E3006)
    assert_eq!(codes, ["E3006"]);
}

/// `f` を使うのは handle の本体だけで、handle の後では使わない。それでも初期値は本体より先に評価するので、`f` は
/// 初期値の `choose ()` をまたぐ (docs/spec/expressions.md の「パラメータ付き handler」)。
#[test]
fn a_value_used_only_by_the_handled_body_is_carried_across_the_initial_state() {
    let rest = "use_file : FileIn.FileIn -> <Ask, IO> Int\nuse_file f =\n  FileIn.close f\n  ask ()\n\nearly : Unit -> <Choose, IO> Int\nearly () =\n  let f = FileIn.open \"a.txt\"\n  handle use_file f from (if choose () then 1 else 2) with\n    | ctl ask () k st -> k st st\n    | return x _ -> x";
    let text = format!("{HEADER}effect Choose where\n  multi choose : Unit -> Bool\n\n{rest}");
    let checked = check(&text);
    insta::assert_snapshot!(full(checked.files(), &checked.diagnostics), @"
    E3006 20:30 `f` must be used exactly once, but it is kept alive across a call that may resume more than once
      20:30 this call may perform `choose`, a `multi` operation
      19:7 `f` is bound here
      10:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using `f` before this call
    ");
}

/// 状態は handle の外側の row だけをまたぐ。本体の row に、扱う `multi` の操作があっても E3006 にしない
/// (docs/spec/linearity.md)。
#[test]
fn a_linear_state_does_not_cross_the_multi_operation_the_handler_handles() {
    let rest = "main : Unit -> <IO> Unit\nmain () =\n  let n =\n    handle (if choose () then 1 else 2) from FileIn.open \"a.txt\" with\n      | ctl choose () k f -> k True f\n      | return x f ->\n          FileIn.close f\n          x\n  println (show n)";
    let text = format!("{HEADER}effect Choose where\n  multi choose : Unit -> Bool\n\n{rest}");
    let checked = check(&text);
    insta::assert_snapshot!(full(checked.files(), &checked.diagnostics), @"");
}

#[test]
fn a_partial_application_of_a_prelude_function_keeps_a_captured_linear_value() {
    // 部分適用した `>>` は、それまでの引数を捕まえる (docs/spec/types.md の「関数型」)。`>>` は本体を持つので、
    // 部分適用のクロージャの Kind は本体の検査から決まる
    let text = "import std.FileIn\ntwice : FileIn.FileIn -> <IO> Unit\ntwice h =\n  let g = (fn u -> FileIn.close h) >> (fn u -> u)\n  g ()\n  g ()";
    let checked = eml_test_support::check(text);
    assert_eq!(
        eml_test_support::short(checked.files(), &checked.diagnostics),
        ["E3002 6:3 `g` must be used exactly once, but it is used more than once"]
    );
}

#[test]
fn a_std_file_is_linear() {
    let text = "import std.FileIn\nkeep : FileIn.FileIn -> Unit\nkeep f = ()";
    insta::assert_snapshot!(plain(text), @"
    E3003 3:6 `f` must be used exactly once, but it is not used
      3:6 `f` is bound here
      3:12 `f` is not used before the end of this scope
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `f` to `drop`
    ");
}

#[test]
fn a_user_file_type_and_the_std_file_are_told_apart_by_canonical_names() {
    let text =
        "import std.FileIn\ndata FileIn = | FileIn\n\nmix : FileIn.FileIn -> FileIn\nmix f = f";
    insta::assert_snapshot!(plain(text), @"
    E2001 5:9 mismatched types
      5:9 expected `Main.FileIn`, found `std.FileIn.FileIn`
      4:7 expected because of the signature of `mix`
    ");
}

#[test]
fn a_recursive_local_function_cannot_capture_a_file() {
    let text = "import std.FileIn\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let f = FileIn.open \"a\"\n  let go n = if n == 0 then FileIn.close f else go (n - 1)\n  go 3";
    insta::assert_snapshot!(check_full(text), @"
    E3003 4:7 `f` must be used exactly once, but some paths do not use it
      4:7 `f` is bound here
      5:49 this branch does not use `f`
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `f` to `drop`
    E3001 5:49 a recursive local function cannot capture a linear value
      5:49 `go` refers to `go` here, so it may be called any number of times
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      note: pass linear values to a recursive local function as arguments
    ");
}

#[test]
fn a_recursive_local_function_passes_a_file_as_an_argument() {
    let text = "import std.FileIn\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let go f n = if n == 0 then FileIn.close f else go f (n - 1)\n  go (FileIn.open \"a\") 3";
    assert_eq!(check_short(text), Vec::<String>::new());
}

#[test]
fn a_non_recursive_local_function_is_like_a_lambda() {
    let ok = "import std.FileIn\nmain : Unit -> <IO> Unit\nmain () =\n  let f = FileIn.open \"a\"\n  let close () = FileIn.close f\n  close ()";
    assert_eq!(check_short(ok), Vec::<String>::new());
    let twice = "import std.FileIn\nmain : Unit -> <IO> Unit\nmain () =\n  let f = FileIn.open \"a\"\n  let close () = FileIn.close f\n  close ()\n  close ()";
    insta::assert_snapshot!(check_full(twice), @"
    E3002 7:3 `close` must be used exactly once, but it is used more than once
      7:3 used again here
      6:3 first used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
    let never = "import std.FileIn\nmain : Unit -> <IO> Unit\nmain () =\n  let f = FileIn.open \"a\"\n  let close () = FileIn.close f\n  ()";
    insta::assert_snapshot!(check_full(never), @"
    E3003 5:7 `close` must be used exactly once, but it is not used
      5:7 `close` is bound here
      6:5 `close` is not used before the end of this scope
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `close` to `drop`
    ");
}

#[test]
fn a_captured_type_variable_becomes_unr() {
    // 再帰するローカル関数が型変数の値を捕まえると、外側のスキームに `Unr` が残る
    let text = "rep : a -> Int -> <Panic> List a\nrep x n =\n  let go k acc = if k == 0 then acc else go (k - 1) (x :: acc)\n  go n []";
    insta::assert_snapshot!(crate::common::kinds(text, "rep"), @"  kinds: a <= Unr");
}

#[test]
fn a_once_continuation_fits_a_once_field() {
    let text = "data Paused =\n  | Paused (once Int -> <IO> Paused)\n  | Finished\n\neffect Ask where\n  ask : Unit -> Int\n\npause : (Unit -> <Ask, IO> Unit) -> <IO> Paused\npause body =\n  handle body () with\n    | ctl ask () k -> Paused k\n    | return () -> Finished";
    assert_eq!(check_short(text), Vec::<String>::new());
}

#[test]
fn a_once_parameter_cannot_be_called_twice() {
    let text = "run : (once Unit -> Unit) -> Unit\nrun f =\n  f ()\n  f ()";
    assert_eq!(
        check_short(text)
            .iter()
            .map(|d| &d[..5])
            .collect::<Vec<_>>(),
        ["E3002"]
    );
}

#[test]
fn top_level_functions_fit_once_positions() {
    let text = "data Task =\n  | Task (once Unit -> <IO> Unit)\n\nwork : Unit -> <IO> Unit\nwork () = println \"work\"\n\ndata Box =\n  | Box Int\n\nwrap : (once Int -> Box) -> Box\nwrap f = f 1\n\nboth : Unit -> <IO> (Task, Unit -> <IO> Unit, Box)\nboth () = (Task work, work, wrap Box)";
    assert_eq!(check_short(text), Vec::<String>::new());
}

/// `once` の操作の `fn` の節の本体が `multi` の操作を起こすと、隠れた `k` が区間をまたぐ。`$k` ではなく節の継続として
/// 報告する (docs/spec/effects.md の「継続の多重度と持ち越し規則」)。
#[test]
fn a_fn_clause_continuation_held_across_multi_is_e3006() {
    let rest = "nested : Unit -> Int\nnested () =\n  let run () =\n    handle ask () with\n      | fn ask () -> if choose () then 1 else 2\n  handle run () with\n    | ctl choose () k -> k True";
    insta::assert_snapshot!(carried(rest), @"
    E3006 26:25 the continuation of this `fn` clause must be used exactly once, but it is kept alive across a call that may resume more than once
      26:25 this call may perform `choose`, a `multi` operation
      26:7 the continuation of this `fn` clause
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: perform this call outside the `fn` clause
    ");
}

#[test]
fn a_mutually_recursive_function_cannot_capture_a_file() {
    let text = "import std.FileIn\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let f = FileIn.open \"a\"\n  let even n = if n == 0 then FileIn.close f else odd (n - 1)\n  and odd n = if n == 0 then () else even (n - 1)\n  even 3";
    insta::assert_snapshot!(check_full(text), @"
    E3003 4:7 `f` must be used exactly once, but some paths do not use it
      4:7 `f` is bound here
      5:51 this branch does not use `f`
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `f` to `drop`
    E3001 5:51 a recursive local function cannot capture a linear value
      5:51 `even` refers to `odd` here, so it may be called any number of times
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      note: pass linear values to a recursive local function as arguments
    ");
}

#[test]
fn a_non_recursive_and_group_member_can_capture_a_file() {
    let text = "import std.FileIn\nmain : Unit -> <IO> Unit\nmain () =\n  let file = FileIn.open \"a\"\n  let f () = FileIn.close file\n  and g x = x\n  f ()\n  println (show (g 1))";
    assert_eq!(check_short(text), Vec::<String>::new());
}

/// `close_at` は組の関数を参照しないが、`go` から何度も呼ばれうる。由来は組の中で最初に見つけた参照で、`close_at`
/// の束縛を secondary で示す。`close_at` を組の外で使わないことは報告しない。再帰する組の関数の使用回数が誤りになるのは
/// 型が `Lin` のときだけで、そのときは E3001 がすでに出ているためである。
#[test]
fn a_member_without_a_reference_points_at_the_first_one_in_the_group() {
    let text = "import std.FileIn\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let f = FileIn.open \"a\"\n  let close_at () = FileIn.close f\n  and go n = if n == 0 then close_at () else go (n - 1)\n  go 3";
    insta::assert_snapshot!(check_full(text), @"
    E3001 6:29 a recursive local function cannot capture a linear value
      6:29 `go` refers to `close_at` here, so it may be called any number of times
      5:7 `close_at` is in this recursive group and captures a linear value
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      note: pass linear values to a recursive local function as arguments
    ");
}

/// 一方だけが他方を呼ぶ組も再帰する組である。呼ばれる側を組の外で使わなくても、E3003 は連鎖させない。
#[test]
fn a_member_called_only_by_its_partner_is_not_reported_unused() {
    let text = "import std.FileIn\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let f = FileIn.open \"a\"\n  let close_it () = FileIn.close f\n  and run () = close_it ()\n  run ()";
    insta::assert_snapshot!(check_full(text), @"
    E3001 6:16 a recursive local function cannot capture a linear value
      6:16 `run` refers to `close_it` here, so it may be called any number of times
      5:7 `close_it` is in this recursive group and captures a linear value
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      note: pass linear values to a recursive local function as arguments
    ");
}

/// 組の中の参照が自分を呼ぶ `loop` だけでも、同じ組の `close_it` は `Unr` に限られる。報告は、値を捕まえた
/// `close_it` を secondary で名指しする。
#[test]
fn a_member_beside_a_self_recursive_one_is_named() {
    let text = "import std.FileIn\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let f = FileIn.open \"a\"\n  let close_it () = FileIn.close f\n  and loop n = if n == 0 then 0 else loop (n - 1)\n  println (show (loop 3))\n  close_it ()";
    insta::assert_snapshot!(check_full(text), @"
    E3001 6:38 a recursive local function cannot capture a linear value
      6:38 `loop` refers to `loop` here, so it may be called any number of times
      5:7 `close_it` is in this recursive group and captures a linear value
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      note: pass linear values to a recursive local function as arguments
    ");
}

/// 戻らない呼び出しの前で暗黙に手放す変数の副表 (`BodyTypes::implicit_drops`) を、エントリのモジュールのすべての本体から
/// 集め、`行:列 [名前, …]` の行に呼び出しの位置の順で並べる。診断のないプログラムだけを受ける。
fn implicit_drops(text: &str) -> String {
    let checked = check(text);
    assert_eq!(short_text(checked.files(), &checked.diagnostics), "");
    let program = &checked.program;
    let mut rows = Vec::new();
    for (id, _) in program.functions() {
        if program.modules[id.module].name != "Main" {
            continue;
        }
        let (Some(body), Some(types)) = (program.body(id), checked.typed.bodies.get(id)) else {
            continue;
        };
        let file = program.file(id.module);
        #[expect(clippy::iter_over_hash_type, reason = "行は位置で整列してから返す")]
        for (&call, locals) in &types.implicit_drops {
            let start = body.exprs[call].range.start();
            let names: Vec<&str> = locals
                .iter()
                .map(|&local| body.locals[local].name.as_str())
                .collect();
            let at = checked.files().line_col(file, start);
            rows.push((start, format!("{at} [{}]\n", names.join(", "))));
        }
    }
    rows.sort();
    rows.into_iter().map(|(_, row)| row).collect()
}

const FAIL: &str = "effect Fail where\n  never fail : String -> a\n\n";

#[test]
fn a_file_left_open_before_exit_is_dropped_at_exit() {
    let text = "import std.FileIn\nmain : Unit -> <IO> Unit\nmain () =\n  let f = FileIn.open \"a\"\n  exit 1";
    insta::assert_snapshot!(implicit_drops(text), @"5:3 [f]");
}

#[test]
fn a_diverging_branch_matches_a_consuming_branch() {
    let text = format!(
        "import std.FileIn\n{FAIL}close_or_fail : Bool -> FileIn.FileIn -> <Fail, IO> Unit\nclose_or_fail c f = if c then FileIn.close f else fail \"x\""
    );
    insta::assert_snapshot!(implicit_drops(&text), @"6:51 [f]");
}

/// 「消費しない」は評価の順を区別しない。戻らない呼び出しの後ろで消費する `f` は、呼び出しをまたいで生きているので
/// 巻き戻しが解放する。
#[test]
fn a_variable_consumed_after_the_call_is_not_dropped() {
    let text = format!(
        "import std.FileIn\n{FAIL}pair : FileIn.FileIn -> <Fail, IO> (Unit, Unit)\npair f = (fail \"x\", FileIn.close f)"
    );
    insta::assert_snapshot!(implicit_drops(&text), @"");
}

/// Kindが定数の`Unr`だと分かる型(`String`、`(String, Int)`、`Option String`)の変数は記録しない。translateが
/// 手放さないためである。`Lin`の`f`、`Lin`の値を持つ`Option FileIn.FileIn`の`w`、Kindが変数の`x`は記録する
/// (docs/spec/linearity.mdの「線形性の検査パス」)。
#[test]
fn a_known_unr_variable_is_not_recorded() {
    let text = format!(
        "import std.FileIn\n{FAIL}pick : Bool -> a -> FileIn.FileIn -> FileIn.FileIn -> <Fail, IO, Panic> (a, Int)\npick c x f g =\n  let s = \"a\"\n  let t = (s, 1)\n  let o = Some s\n  let w = Some g\n  if c then\n    FileIn.close f\n    match w with\n      | Some h -> FileIn.close h\n      | None -> ()\n    let n = match t with\n      | (_, k) -> k\n    let m = match o with\n      | Some _ -> 1\n      | None -> 0\n    let l = if s == \"\" then 0 else 1\n    (x, n + m + l)\n  else fail \"x\""
    );
    insta::assert_snapshot!(implicit_drops(&text), @"23:8 [x, f, w]");
}

#[test]
fn only_the_first_diverging_call_is_recorded() {
    let text = format!(
        "import std.FileIn\n{FAIL}g : Int -> Int -> <Panic> Int\ng a b = a + b\n\ntwo : FileIn.FileIn -> <Fail, Panic> Int\ntwo f = g (fail \"a\") (fail \"b\")"
    );
    insta::assert_snapshot!(implicit_drops(&text), @"9:12 [f]");
}

#[test]
fn a_user_die_is_non_returning() {
    let text = "import std.FileIn\ndie : String -> <IO> a\ndie message =\n  eprintln message\n  exit 2\n\nmain : Unit -> <IO> Unit\nmain () =\n  let f = FileIn.open \"a\"\n  die \"no\"";
    insta::assert_snapshot!(implicit_drops(text), @"10:3 [f]");
}

#[test]
fn a_clause_continuation_need_not_be_dropped_before_fail() {
    let text = format!(
        "{HEADER}{FAIL}run : Unit -> <Fail> Int\nrun () =\n  handle ask () with\n    | ctl ask () k -> fail \"x\""
    );
    insta::assert_snapshot!(implicit_drops(&text), @"15:23 [k]");
}

/// 操作の節が捕まえる値は `Unr` に限られる (E3001) ので、1回だけ動く `return` の節で確かめる。節の本体が捕まえた
/// 変数は、その本体の変数として数える。
#[test]
fn a_captured_file_in_a_clause_is_dropped_on_the_diverging_branch() {
    let text = format!(
        "import std.FileIn\n{HEADER}{FAIL}close_later : Bool -> FileIn.FileIn -> <Ask, Fail, IO> Unit\nclose_later c f =\n  handle ask () with\n    | ctl ask () k -> k 1\n    | return x -> if c then FileIn.close f else fail \"x\""
    );
    insta::assert_snapshot!(implicit_drops(&text), @"17:49 [f]");
}

/// 暗黙に手放す `f` は、戻らない呼び出しの時点で死んでいる。`multi` の操作を row に持つ呼び出しでも持ち越さない。
#[test]
fn a_diverging_call_with_a_multi_row_drops_before_carrying() {
    let text = "import std.FileIn\neffect Choose where\n  multi choose : Unit -> Bool\n\ndie2 : String -> <Choose, IO> a\ndie2 message =\n  eprintln message\n  exit 2\n\nrun : Unit -> <Choose, IO> Unit\nrun () =\n  let f = FileIn.open \"a\"\n  die2 \"no\"";
    insta::assert_snapshot!(implicit_drops(text), @"13:3 [f]");
}

/// コールバックの最後の結果はexternが受け取る値で、`par`は組に1回だけ入れるか、落とす。そのため、結果に
/// `Lin`の値を返す子も受け付ける (docs/spec/internal.mdの「`extern`」)。
#[test]
fn a_par_child_may_return_a_lin_value() {
    let text = "import std.Par\nimport std.MutArray\nimport std.Array\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let (m, n) = Par.par (fn () -> MutArray.make 3 4) (fn () -> 3)\n  let (x, m) = MutArray.read m 0\n  println (show (x + n + Array.length (MutArray.freeze m)))";
    assert_eq!(check_short(text), Vec::<String>::new());
}

/// 受け取った関数の呼び出しをまたいでファイルを持つ関数。推論が持ち越しの制約をスキームに残すので、`once`の
/// エフェクト (`IO`、`var`) だけのコールバックは通り、`multi`の操作を含むコールバックは通らない
/// (docs/spec/types.mdの「推論」)。
const EACH_LINE: &str = "import std.FileIn\n\neffect Choice where\n  multi choose : Unit -> Bool\n\neach_line : FileIn.FileIn -> (String -> <e> Unit) -> <IO, Panic | e> FileIn.FileIn\neach_line file f =\n  match FileIn.read_line file with\n    | (None, file) -> file\n    | (Some line, file) ->\n      f line\n      each_line file f\n\n";

#[test]
fn a_function_that_keeps_a_file_across_its_callback_takes_once_effects() {
    let text = format!(
        "{EACH_LINE}main : Unit -> <IO, Panic> Unit\nmain () =\n  var count = 0\n  FileIn.close (each_line (FileIn.open \"a.txt\") (fn line ->\n    count <- count + 1\n    println line))"
    );
    assert_eq!(check_short(&text), Vec::<String>::new());
}

#[test]
fn a_function_that_keeps_a_file_across_its_callback_refuses_a_multi_callback() {
    let text = format!(
        "{EACH_LINE}main : Unit -> <IO, Panic> Unit\nmain () =\n  handle FileIn.close (each_line (FileIn.open \"a.txt\") (fn line -> if choose () then println line else ())) with\n    | ctl choose () k ->\n      k True\n      k False"
    );
    insta::assert_snapshot!(check_full(&text), @"
    E3006 16:24 `each_line` keeps a linear value alive across a call that may resume more than once
      16:24 `each_line` is used here
      11:7 `file` is kept alive across this call
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
    ");
}

/// コールバックをまたいでファイルを持つ関数は、操作を1回だけ再開するハンドラの下で動かせる。
#[test]
fn a_function_that_keeps_a_file_across_its_callback_runs_under_a_once_handler() {
    let text = "import std.State (State(..))\nimport std.FileIn\n\nlocked : (Unit -> <e> a) -> <IO | e> a\nlocked action =\n  let lock = FileIn.open \"lock\"\n  let r = action ()\n  FileIn.close lock\n  r\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let (n, s) = State.run 0 (fn () -> locked (fn () ->\n    put (get () + 1)\n    get ()))\n  println (show (n + s))";
    assert_eq!(check_short(text), Vec::<String>::new());
}

/// 受け取った関数の呼び出しをまたいでファイルを持つ関数を値として使っても、呼び出しと同じく持ち越しの制約が伝わる。
/// `each_line`を`multi`のコールバックと一緒に`apply`に渡すと、`each_line`の参照を指してE3006になる。
#[test]
fn a_value_use_of_a_function_that_keeps_a_file_refuses_a_multi_callback() {
    let text = format!(
        "{EACH_LINE}apply : (FileIn.FileIn -> (String -> <e> Unit) -> <IO, Panic | e> FileIn.FileIn) -> FileIn.FileIn -> (String -> <e> Unit) -> <IO, Panic | e> FileIn.FileIn\napply p file f = p file f\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  handle FileIn.close (apply each_line (FileIn.open \"a.txt\") (fn line -> if choose () then println line else ())) with\n    | ctl choose () k ->\n      k True\n      k False"
    );
    insta::assert_snapshot!(check_full(&text), @"
    E3006 19:30 `each_line` keeps a linear value alive across a call that may resume more than once
      19:30 `each_line` is used here
      11:7 `file` is kept alive across this call
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
    ");
}

/// 再帰する組の持ち越しの制約を受け継ぐだけの関数。`pong`自身は何も持たないが、`action`の呼び出しをまたいでファイルを
/// 持つ`ping`を呼ぶ。組の外から`multi`の操作を含むrowを渡して呼ぶとE3006になり、報告は`ping`の中の`lock`を指す。
#[test]
fn a_call_of_a_member_that_inherits_the_carry_of_its_group_refuses_a_multi_callback() {
    let text = "import std.FileIn\n\neffect Choice where\n  multi choose : Unit -> Bool\n\nping : Int -> (Unit -> <e> Unit) -> <IO, Panic | e> Unit\nping n action =\n  if n == 0 then ()\n  else\n    let lock = FileIn.open \"lock\"\n    action ()\n    FileIn.close lock\n    pong (n - 1) action\n\npong : Int -> (Unit -> <e> Unit) -> <IO, Panic | e> Unit\npong n action = if n == 0 then () else ping (n - 1) action\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  handle pong 2 (fn () -> if choose () then () else ()) with\n    | ctl choose () k ->\n      k True\n      k False";
    insta::assert_snapshot!(check_full(text), @"
    E3006 20:10 `pong` keeps a linear value alive across a call that may resume more than once
      20:10 `pong` is used here
      11:5 `lock` is kept alive across this call
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
    ");
}

#[test]
fn a_value_kept_across_two_arrows_of_one_call_is_reported_once() {
    let rest = "three : Int -> <Choice> Int -> <Choice> FileIn.FileIn -> <IO, Panic> Int\nthree a b f =\n  FileIn.close f\n  a + b\n\nkept : Unit -> <Choice, IO, Panic> Int\nkept () = three 1 2 (FileIn.open \"a.txt\")";
    insta::assert_snapshot!(carried(rest), @"
    E3006 28:11 a linear value must be used exactly once, but it is kept alive across a call that may resume more than once
      28:11 this call may perform `choose`, a `multi` operation
      28:22 this value is kept alive across the call
      4:9 `choose` is declared `multi` here
      note: a continuation of a `multi` operation can be resumed more than once, and each resumption would use the value again
      help: finish using the value before this call
    ");
}

#[test]
fn as_inner_linear_is_e3010() {
    // `o`も`h`も同じファイルを持つので、`h`は`Unr`でなければならない (docs/spec/linearity.mdの「パターンの規則」)
    let text = "import std.FileIn\ndata Box = | Box FileIn.FileIn\n\nmain : Unit -> <IO> Unit\nmain () =\n  let b = Box (FileIn.open \"a.txt\")\n  match b with\n    | Box h as o ->\n        FileIn.close h\n        drop o";
    insta::assert_snapshot!(plain(text), @"
    E3010 8:11 `h` is bound inside the `as` pattern of `o`, but it is not `Unr`
      8:11 `h` is bound here
      8:16 `o` holds the whole value, including `h`
      help: write `_` for `h`, or bind the parts without `as`
    ");
}

#[test]
fn as_inner_linear_unused_is_e3010_only() {
    // `as`の中の変数は制約を受けるだけで、使用回数には入らない。使わない`h`もE3010だけになる
    // (docs/spec/linearity.mdの「`as`パターン」)
    let text = "import std.FileIn\ndata Box = | Box FileIn.FileIn\n\nmain : Unit -> <IO> Unit\nmain () =\n  let b = Box (FileIn.open \"a.txt\")\n  match b with\n    | Box h as o -> drop o";
    insta::assert_snapshot!(plain(text), @"
    E3010 8:11 `h` is bound inside the `as` pattern of `o`, but it is not `Unr`
      8:11 `h` is bound here
      8:16 `o` holds the whole value, including `h`
      help: write `_` for `h`, or bind the parts without `as`
    ");
}

#[test]
fn as_inner_linear_used_twice_is_e3010_only() {
    // 2度使う`h`にも、E3010だけを出す (docs/spec/linearity.mdの「`as`パターン」)
    let text = "import std.FileIn\ndata Box = | Box FileIn.FileIn\n\nmain : Unit -> <IO> Unit\nmain () =\n  let b = Box (FileIn.open \"a.txt\")\n  match b with\n    | Box h as o ->\n        FileIn.close h\n        FileIn.close h\n        drop o";
    insta::assert_snapshot!(plain(text), @"
    E3010 8:11 `h` is bound inside the `as` pattern of `o`, but it is not `Unr`
      8:11 `h` is bound here
      8:16 `o` holds the whole value, including `h`
      help: write `_` for `h`, or bind the parts without `as`
    ");
}

#[test]
fn as_in_a_later_alternative_is_e3010() {
    // 選択肢1以降の`as`の中の変数も、最初の選択肢と同じ制約を受ける (docs/spec/linearity.mdの「orパターン」)
    let text = "import std.FileIn\ndata T = | A FileIn.FileIn T | B FileIn.FileIn | C\n\ntake : T -> <IO> Unit\ntake t = match t with\n  | A f rest ->\n      FileIn.close f\n      take rest\n  | B f -> FileIn.close f\n  | C -> ()\n\nf : T -> <IO> Unit\nf t = match t with\n  | A x y | (B x as y) ->\n      FileIn.close x\n      take y\n  | C -> ()\n\ng : T -> <IO> Unit\ng t = match t with\n  | (B x as y) | A x y ->\n      FileIn.close x\n      take y\n  | C -> ()\n\nh : T -> <IO> Unit\nh t = match t with\n  | (A x _ as y) | (B x as y) ->\n      FileIn.close x\n      take y\n  | C -> ()";
    insta::assert_snapshot!(plain(text), @"
    E3010 14:16 `x` is bound inside the `as` pattern of `y`, but it is not `Unr`
      14:16 `x` is bound here
      14:21 `y` holds the whole value, including `x`
      help: write `_` for `x`, or bind the parts without `as`
    E3010 21:8 `x` is bound inside the `as` pattern of `y`, but it is not `Unr`
      21:8 `x` is bound here
      21:13 `y` holds the whole value, including `x`
      help: write `_` for `x`, or bind the parts without `as`
    E3010 28:8 `x` is bound inside the `as` pattern of `y`, but it is not `Unr`
      28:8 `x` is bound here
      28:15 `y` holds the whole value, including `x`
      help: write `_` for `x`, or bind the parts without `as`
    E3010 28:23 `x` is bound inside the `as` pattern of `y`, but it is not `Unr`
      28:23 `x` is bound here
      28:28 `y` holds the whole value, including `x`
      help: write `_` for `x`, or bind the parts without `as`
    ");
}

#[test]
fn wildcard_under_as_is_not_discarded() {
    // `as`の名前が値全体を持つので、中の`_`と書かないフィールドは何も捨てない
    let text = "import std.FileIn\ndata Box = | Box FileIn.FileIn\ndata Log = | Log { file : FileIn.FileIn, size : Int }\n\nmain : Unit -> <IO> Unit\nmain () =\n  let Box _ as b = Box (FileIn.open \"a.txt\")\n  drop b\n  let Log { size } as l = Log { file = FileIn.open \"b.txt\", size = 1 }\n  drop l\n  println (show size)";
    insta::assert_snapshot!(plain(text), @"");
}

#[test]
fn wildcard_in_a_later_alternative_is_e3004() {
    // 変数は最初の選択肢で1度数え、`_`はどの選択肢でも値を捨てる (docs/spec/linearity.mdの「パターンの規則」)
    let text = "import std.FileIn\ndata Files = | One FileIn.FileIn | Two FileIn.FileIn FileIn.FileIn\n\nmain : Unit -> <IO> Unit\nmain () =\n  match Two (FileIn.open \"a.txt\") (FileIn.open \"b.txt\") with\n    | One a | Two a _ -> FileIn.close a\n  match (FileIn.open \"a.txt\", FileIn.open \"b.txt\", 0) with\n    | (a, b, 0) | (b, a, _) ->\n        FileIn.close a\n        FileIn.close b";
    insta::assert_snapshot!(plain(text), @"
    E3004 7:21 a linear value cannot be discarded with `_`
      7:21 this pattern discards it
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: bind it to a name and pass the name to `drop`
    ");
}

/// ガードの例が使う、ファイルを読むだけの条件と、`Lin`の値を持つ`Option`。
const GUARD: &str = "import std.FileIn\n\ndata Opt a = | No | Has a\n\nready : Int -> Bool\nready n = n > 0\n\nopen_ok : FileIn.FileIn -> <IO> Bool\nopen_ok f =\n  FileIn.close f\n  True\n\n";

fn guarded(rest: &str) -> String {
    plain(&format!("{GUARD}{rest}"))
}

#[test]
fn guard_using_a_linear_pattern_variable_is_e3009() {
    // ガードが使う外の局所の値は`Unr`でなければならない (docs/spec/linearity.mdの「ガード」)
    let rest = "go : Unit -> <IO> Unit\ngo () =\n  match Has (FileIn.open \"a\") with\n    | Has f when open_ok f -> FileIn.close f\n    | Has f -> FileIn.close f\n    | No -> ()";
    insta::assert_snapshot!(guarded(rest), @"
    E3009 16:26 `f` is used in a guard, but it is not `Unr`
      16:26 `f` is used here
      16:18 this guard may be false
      note: when a guard is false, the next arms still need the values it used, so a guard can only use values that may be used any number of times
      help: use `f` in the body of the arm instead
    ");
}

#[test]
fn guard_using_an_outer_linear_is_e3009() {
    // ガードが使う値は使用回数の制約を受けないので、腕の本体が`f`を使わなくてもE3003を重ねない
    let rest = "go : Int -> <IO, Panic> Unit\ngo n =\n  let f = FileIn.open \"a\"\n  match n with\n    | 0 when open_ok f -> ()\n    | _ -> FileIn.close f";
    insta::assert_snapshot!(guarded(rest), @"
    E3009 17:22 `f` is used in a guard, but it is not `Unr`
      17:22 `f` is used here
      17:14 this guard may be false
      note: when a guard is false, the next arms still need the values it used, so a guard can only use values that may be used any number of times
      help: use `f` in the body of the arm instead
    ");
}

#[test]
fn a_lin_local_used_in_a_guard_and_the_body_is_e3009_only() {
    // ガードが使う値は使用回数の制約を受けないので、E3002を重ねない
    let rest = "go : Int -> <IO, Panic> Unit\ngo n =\n  let f = FileIn.open \"a\"\n  match n with\n    | 0 when open_ok f -> FileIn.close f\n    | _ -> FileIn.close f";
    insta::assert_snapshot!(guarded(rest), @"
    E3009 17:22 `f` is used in a guard, but it is not `Unr`
      17:22 `f` is used here
      17:14 this guard may be false
      note: when a guard is false, the next arms still need the values it used, so a guard can only use values that may be used any number of times
      help: use `f` in the body of the arm instead
    ");
}

#[test]
fn pattern_variables_count_in_the_body_only() {
    // 腕のパターンの変数は本体の中だけで数える。`g`は2つ目の腕の本体で使わないのでE3003になる
    let rest = "go : Int -> <IO, Panic> Unit\ngo n =\n  match Has (FileIn.open \"a\") with\n    | Has f when ready n -> FileIn.close f\n    | Has g when ready (n + 1) -> ()\n    | Has h -> FileIn.close h\n    | No -> ()";
    insta::assert_snapshot!(guarded(rest), @"
    E3003 17:11 `g` must be used exactly once, but it is not used
      17:11 `g` is bound here
      17:37 `g` is not used before the end of this scope
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `g` to `drop`
    ");
}

#[test]
fn guard_taking_an_array_variable_is_e3009() {
    let rest = "import std.MutArray\nimport std.Array\n\nempty : MutArray Int -> Bool\nempty a = Array.length (MutArray.freeze a) == 0\n\npick : Int -> <Panic> Int\npick n =\n  var a = MutArray.make 2 0\n  match n with\n    | 0 when empty a -> 0\n    | _ -> Array.length (MutArray.freeze a)";
    insta::assert_snapshot!(plain(rest), @"
    E3009 11:20 the array variable `a` cannot be taken in a guard
      11:20 `a` is taken here
      11:14 this guard may be false
      note: when a guard is false, the next arms still need the values it used, so a guard can only use values that may be used any number of times
      help: read `a` with indexing in the guard, or take it in the body of the arm
    ");
}

#[test]
fn guard_indexing_an_array_variable_is_fine() {
    // `var`の上の添字は取り出しでないので、ガードの中でも書ける
    let rest = "import std.MutArray\nimport std.Array\n\npick : Int -> <Panic> Int\npick n =\n  var a = MutArray.make 2 0\n  let m = match n with\n    | i when a[i] > 0 -> 1\n    | _ -> 0\n  m + Array.length (MutArray.freeze a)";
    insta::assert_snapshot!(plain(rest), @"");
}

#[test]
fn guard_using_a_once_continuation_is_e3009() {
    let rest = "twice : Unit -> Int\ntwice () =\n  handle ask () with\n    | ctl ask () k -> match 0 with\n      | _ when k 1 > 0 -> k 0\n      | _ -> k 2";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3009 13:16 `k` is used in a guard, but it is not `Unr`
      13:16 `k` is used here
      13:16 this guard may be false
      note: when a guard is false, the next arms still need the values it used, so a guard can only use values that may be used any number of times
      help: use `k` in the body of the arm instead
    ");
}

#[test]
fn guard_using_a_local_function_that_captures_a_lin_is_e3009() {
    let rest = "go : Int -> <IO, Panic> Unit\ngo n =\n  let f = FileIn.open \"a\"\n  let ok m =\n    FileIn.close f\n    m > 0\n  match n with\n    | 0 when ok n -> drop ok\n    | _ -> drop ok";
    insta::assert_snapshot!(guarded(rest), @"
    E3009 20:14 `ok` is used in a guard, but it is not `Unr`
      20:14 `ok` is used here
      20:14 this guard may be false
      note: when a guard is false, the next arms still need the values it used, so a guard can only use values that may be used any number of times
      help: use `ok` in the body of the arm instead
    ");
}

#[test]
fn a_diverging_guard_drops_no_outer_locals() {
    // ガードの中の戻らない呼び出しは、ガードの中で結んだ局所だけを手放す。外の`n`は、`$guardN`の引数で、外の
    // フレームが持つ (docs/spec/linearity.mdの「ガード」)
    let text = format!(
        "import std.FileIn\n{FAIL}pick : Int -> <Fail, IO> Int\npick n = match n with\n  | 0 when (if n > 1 then n > 2 else fail \"x\") -> 1\n  | 1 when (let h = FileIn.open \"a\" in fail \"y\") -> 2\n  | _ -> 0"
    );
    insta::assert_snapshot!(implicit_drops(&text), @"8:40 [h]");
}

#[test]
fn an_or_pattern_under_one_as_reports_each_variable_once() {
    // `as`の中のorパターンでは、変数ごとに最初の選択肢で1度だけE3010を出す。原因は書いた`as`の1つである
    // (docs/spec/linearity.mdの「orパターン」)
    let text = "import std.FileIn\ndata T = | A FileIn.FileIn T | B FileIn.FileIn | C\n\ntake : T -> <IO> Unit\ntake t = match t with\n  | A f rest ->\n      FileIn.close f\n      take rest\n  | B f -> FileIn.close f\n  | C -> ()\n\nf : T -> <IO> Unit\nf t = match t with\n  | A x y | ((B x | B x) as y) ->\n      FileIn.close x\n      take y\n  | C -> ()";
    insta::assert_snapshot!(plain(text), @"
    E3010 14:17 `x` is bound inside the `as` pattern of `y`, but it is not `Unr`
      14:17 `x` is bound here
      14:29 `y` holds the whole value, including `x`
      help: write `_` for `x`, or bind the parts without `as`
    E4004 14:21 unreachable alternative of an or-pattern
      14:21 this alternative is never reached
    ");
}

#[test]
fn a_continuation_under_as_and_or_is_reported_once() {
    let rest = "twice : Unit -> Int\ntwice () =\n  handle ask () with\n    | ctl ask () ((k | k) as j) -> j 1";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3010 12:20 `k` is bound inside the `as` pattern of `j`, but it is not `Unr`
      12:20 `k` is bound here
      12:30 `j` holds the whole value, including `k`
      help: write `_` for `k`, or bind the parts without `as`
    E4004 12:24 unreachable alternative of an or-pattern
      12:24 this alternative is never reached
    ");
}

/// ガードが使う外の局所の値は、ガードを囲むラムダ、handleの本体、ローカル関数、ガードが捕まえる値でもある。使用回数の
/// パスの捕まえる値は、HIRの`closure_captures`と`scope_captures`に合う (debugビルドの`debug_assert_eq!`)。
#[test]
fn a_guard_in_a_lambda_reads_a_capture() {
    let text = "f : Int -> Int -> Int\nf m n = (fn x -> match x with\n  | 0 when m > 0 -> 1\n  | _ -> 2) n";
    insta::assert_snapshot!(plain(text), @"");
}

#[test]
fn a_guard_in_a_handle_body_reads_a_capture() {
    let rest = "g : Int -> Int\ng m =\n  handle (match ask () with\n    | 0 when m > 0 -> 1\n    | _ -> 2) with\n    | ctl ask () k -> k m";
    insta::assert_snapshot!(diagnostics(rest), @"");
}

#[test]
fn a_guard_in_a_local_function_reads_a_capture() {
    let text = "f : Int -> Int -> Int\nf m n =\n  let pick x = match x with\n    | 0 when m > 0 -> 1\n    | _ -> 2\n  pick n";
    insta::assert_snapshot!(plain(text), @"");
}

#[test]
fn a_guard_in_a_guard_reads_an_outer_local() {
    let text = "f : Int -> Int -> Int\nf m n = match n with\n  | 0 when (match n with | 1 when m > 0 -> True | _ -> False) -> 1\n  | _ -> 2";
    insta::assert_snapshot!(plain(text), @"");
}

/// ガードは持ち上げた関数の本体なので、ガードの中の組の関数への参照も、再帰する組の参照である。組はどれも`Unr`に
/// なり、debugビルドの`debug_assert_eq!`がHIRの`recursive`と合う。
#[test]
fn a_local_function_calling_itself_only_from_a_guard() {
    let text = "f : Int -> Int\nf n =\n  let go x = match x with\n    | 0 -> 0\n    | _ when go 0 > 0 -> 1\n    | _ -> 2\n  go n";
    insta::assert_snapshot!(plain(text), @"");
}

#[test]
fn local_functions_calling_each_other_only_from_guards() {
    let text = "f : Int -> Int\nf n =\n  let even x = match x with\n    | 0 -> 1\n    | _ when odd 0 > 0 -> 1\n    | _ -> 0\n  and odd x = match x with\n    | 0 -> 0\n    | _ when even 0 > 0 -> 1\n    | _ -> 2\n  even n";
    insta::assert_snapshot!(plain(text), @"");
}

#[test]
fn a_lin_value_used_only_in_a_guard_of_a_clause_is_e3009_only() {
    // 節が捕まえる値の`Unr`の制約 (E3001) を、ガードのE3009に重ねない
    let rest = "ok : FileIn.FileIn -> Bool\nok h =\n  drop h\n  True\n\ng : FileIn.FileIn -> <IO> Int\ng h =\n  let r = handle ask () with\n    | ctl ask () k -> match 1 with\n      | 0 when ok h -> k 1\n      | _ -> k 2\n  FileIn.close h\n  r";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3009 18:19 `h` is used in a guard, but it is not `Unr`
      18:19 `h` is used here
      18:16 this guard may be false
      note: when a guard is false, the next arms still need the values it used, so a guard can only use values that may be used any number of times
      help: use `h` in the body of the arm instead
    ");
}

#[test]
fn a_recursive_local_function_capturing_a_lin_called_from_a_guard_is_e3001() {
    // 再帰する組の関数はE3009でなく組の制約を受けるので、報告は`Lin`の値を捕まえたことを原因として示す
    let rest = "f : Int -> <IO> Int\nf n =\n  let h = FileIn.open \"a\"\n  let go x = match (x, open_ok h) with\n    | (0, _) -> 0\n    | _ when go 0 > 0 -> 1\n    | _ -> 2\n  go n";
    insta::assert_snapshot!(guarded(rest), @"
    E3001 18:14 a recursive local function cannot capture a linear value
      18:14 `go` refers to `go` here, so it may be called any number of times
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      note: pass linear values to a recursive local function as arguments
    ");
}

#[test]
fn sibling_guards_using_one_lin_local_give_one_e3009() {
    let rest = "go : Int -> <IO, Panic> Unit\ngo n =\n  let f = FileIn.open \"a\"\n  match n with\n    | 0 when open_ok f -> FileIn.close f\n    | 1 when open_ok f -> FileIn.close f\n    | _ -> FileIn.close f";
    insta::assert_snapshot!(guarded(rest), @"
    E3009 17:22 `f` is used in a guard, but it is not `Unr`
      17:22 `f` is used here
      17:14 this guard may be false
      note: when a guard is false, the next arms still need the values it used, so a guard can only use values that may be used any number of times
      help: use `f` in the body of the arm instead
    ");
}

#[test]
fn a_namesake_in_a_nested_lambda_is_skipped_for_the_shadowing_let() {
    // 入れ子のラムダの引数の`j`はそのラムダの中だけのスコープなので、外の`j`を隠すのは同じブロックの後の`let`である
    let rest = "nested : Unit -> <Panic> Int\nnested () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        let f = fn x ->\n          let g = fn j -> j + x\n          g 1\n        let j = 2\n        f j";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3003 13:13 `j` must be used exactly once, but it is not used
      13:13 `j` is bound here
      17:13 `j` is shadowed here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `j` to `drop` before it is shadowed
    ");
    insta::assert_snapshot!(fix_text(rest), @"");
}

#[test]
fn a_namesake_in_an_inner_block_keeps_the_fix() {
    // 内側のブロックの`j`は、`drop j`を入れる位置では見えない
    let rest = "inner : Unit -> <Panic> Int\ninner () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        let n =\n          let j = 1\n          j + 1\n        n";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3003 13:13 `j` must be used exactly once, but it is not used
      13:13 `j` is bound here
      17:10 `j` is not used before the end of this scope
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `j` to `drop`
    ");
    insta::assert_snapshot!(fix_text(rest), @r#"
    E3003 13:13 insert `drop j`
      17:9..17:9 "drop j\n        "
    "#);
}

#[test]
fn a_namesake_let_in_the_arm_that_drops_hides_the_fix() {
    // 使わない腕の本体の後の`let j`は、`drop j`を入れる最後の文の位置で見えている
    let rest = "arm_let : Unit -> <Panic> Int\narm_let () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        match flag () with\n          | True -> j 1\n          | False ->\n              let j = 0\n              j";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3003 13:13 `j` must be used exactly once, but some paths do not use it
      13:13 `j` is bound here
      17:15 this branch does not use `j`
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `j` to `drop`
    ");
    insta::assert_snapshot!(fix_text(rest), @"");
}

#[test]
fn a_namesake_bound_by_the_arm_pattern_hides_the_fix() {
    // 腕のパターンが結ぶ`j`は、その腕の本体のどこでも見えている
    let rest = "arm_pat : Unit -> <Panic> Int\narm_pat () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        match Some 1 with\n          | None -> j 2\n          | Some j ->\n              let a = j\n              a";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3003 13:13 `j` must be used exactly once, but some paths do not use it
      13:13 `j` is bound here
      17:15 this branch does not use `j`
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `j` to `drop`
    ");
    insta::assert_snapshot!(fix_text(rest), @"");
}

#[test]
fn a_namesake_whose_scope_encloses_the_branch_hides_the_fix() {
    // 後の`let j`のスコープは、使わない腕を含む外のブロックである。腕から先祖へたどって見つける
    let rest = "outer : Unit -> <Panic> Int\nouter () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        let j =\n          match flag () with\n            | True -> j 1\n            | False ->\n                let a = 0\n                a\n        j";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3003 13:13 `j` must be used exactly once, but some paths do not use it
      13:13 `j` is bound here
      18:17 this branch does not use `j`
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `j` to `drop`
    ");
    insta::assert_snapshot!(fix_text(rest), @"");
}

#[test]
fn a_namesake_in_a_sibling_arm_keeps_the_fix() {
    // 別の腕のパターンの`j`は、使わない腕の中では見えない
    let rest = "sibling : Unit -> <Panic> Int\nsibling () =\n  handle ask () with\n    | ctl ask () k ->\n        let j = k\n        match Some 1 with\n          | Some j -> j\n          | None ->\n              let a = 0\n              a";
    insta::assert_snapshot!(diagnostics(rest), @"
    E3003 13:13 `j` must be used exactly once, but it is not used
      13:13 `j` is bound here
      18:16 `j` is not used before the end of this scope
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: pass `j` to `drop`
    ");
    insta::assert_snapshot!(fix_text(rest), @r#"
    E3003 13:13 insert `drop j`
      14:9..14:9 "drop j\n        "
    "#);
}
