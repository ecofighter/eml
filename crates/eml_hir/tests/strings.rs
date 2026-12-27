//! 文字列の補間 (docs/spec/expressions.md の「補間」)。

use crate::common::lower_text;

#[test]
fn holes_call_the_prelude_display() {
    let text = "f : Int -> String\nf n = \"a\\\"\\{n}b\\{n + 1}\"";
    insta::assert_snapshot!(lower_text(text), @r#"
    f : Int -> String
    f n#0 = "a\"\{(@core.Prelude.display n#0)}b\{(@core.Prelude.display (@core.Prelude.+ n#0 1))}"
    "#);
}

#[test]
fn a_user_display_does_not_change_interpolation() {
    let text =
        "display : Int -> String\ndisplay _ = \"mine\"\n\nf : Int -> String\nf n = \"\\{n}\"";
    let shown = lower_text(text);
    assert!(
        shown.contains(r#"f n#0 = "\{(@core.Prelude.display n#0)}""#),
        "{shown}"
    );
}

#[test]
fn a_string_without_holes_is_a_literal() {
    insta::assert_snapshot!(lower_text("f : Unit -> String\nf () = \"a\\n\""), @r#"
    f : Unit -> String
    f () = "a\n"
    "#);
}

#[test]
fn a_command_literal_calls_the_prelude_cmd_new() {
    let text = "f : String -> List String -> Cmd\nf x xs = `ls -l\\{x} \\{..xs} ''`";
    insta::assert_snapshot!(lower_text(text), @r#"
    f : String -> List String -> Cmd
    f x#0 xs#1 = (@std.Prelude.cmd_new "ls" (@std.Prelude.cmd_args [["-l\{(x#0 : String)}"], xs#1, [""]]))
    "#);
}

/// 語の数はHIRの深さに現れない(docs/spec/expressions.mdの「コマンドリテラル」)。
#[test]
fn a_long_command_literal_lowers_flat() {
    // プログラムを含めて10,000語で、100語ごとに広げを置く。語の列が100個、広げが99個になる
    let words: Vec<String> = (0..10_000)
        .map(|i| match i {
            0 => "p".to_string(),
            i if i % 100 == 0 => "\\{..xs}".to_string(),
            i => format!("w{i}"),
        })
        .collect();
    let text = format!("f : List String -> Cmd\nf xs = `{}`\n", words.join(" "));
    let lowered = eml_test_support::lower(&text);
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let mut program = lowered.into_stage().program;
    let entry = program.entry.expect("an entry module");
    let module = &mut program.modules[entry];
    let (_, body) = module.bodies.iter().next().expect("one function body");

    // 番号は後順なので、表の順にたどれば子の深さが先に決まる
    let mut depths = std::collections::HashMap::new();
    let mut deepest_call = 0;
    let mut lists = Vec::new();
    for (id, expr) in body.exprs.iter() {
        let mut deepest = 0;
        body.walk_child_exprs(id, |child| deepest = deepest.max(depths[&child]));
        let is_call = matches!(expr.kind, eml_hir::ExprKind::Call { .. });
        let depth = deepest + usize::from(is_call);
        deepest_call = deepest_call.max(depth);
        depths.insert(id, depth);
        if let eml_hir::ExprKind::List(elements) = &expr.kind {
            lists.push(elements.len());
        }
    }
    // 語の列100個のリストに続いて、外のリストを作る
    assert_eq!(lists.len(), 101);
    assert_eq!(lists.last(), Some(&199));
    assert!(deepest_call <= 4, "calls nest too deeply");
}
