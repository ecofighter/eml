use crate::common::{
    diagnostics, fixes, lower_files_text, lower_text, module_codes, module_report,
};

#[test]
fn a_signature_and_an_equation_become_a_function() {
    insta::assert_snapshot!(lower_text("f : Int -> <IO> Unit\nf x = println (show x)"), @"
    f : Int -> <IO> Unit
    f x#0 = (println (@core.Prelude.show x#0))
    ");
}

#[test]
fn later_lets_shadow_earlier_names() {
    let text = "f : Int -> Int\nf x =\n  let y = x\n  let x = y\n  x";
    insta::assert_snapshot!(lower_text(text), @r"
    f : Int -> Int
    f x#0 = {
      let y#1 = x#0
      let x#2 = y#1
      x#2
    }
    ");
}

#[test]
fn functions_resolve_in_any_order_and_shadow_builtins() {
    let text =
        "a : Int -> Int\na n = b n\n\nb : Int -> Int\nb n = not n\n\nnot : Int -> Int\nnot n = n";
    insta::assert_snapshot!(lower_text(text), @r"
    a : Int -> Int
    a n#0 = (@b n#0)
    b : Int -> Int
    b n#0 = (@not n#0)
    not : Int -> Int
    not n#0 = n#0
    ");
}

#[test]
fn if_without_else_and_annotations() {
    let text = "f : Bool -> Unit\nf b =\n  if b then println \"yes\"\n  (() : Unit)";
    insta::assert_snapshot!(lower_text(text), @r#"
    f : Bool -> Unit
    f b#0 = {
      (if b#0 (println "yes"))
      (() : Unit)
    }
    "#);
}

#[test]
fn unit_and_wildcard_parameters_and_literals() {
    let text = "g : Unit -> Bool -> String\ng () _ = if True then \"a\\n\" else \"b\"";
    insta::assert_snapshot!(lower_text(text), @r#"
    g : Unit -> Bool -> String
    g () _ = (if core.Prelude.True "a\n" "b")
    "#);
}

#[test]
fn undefined_names_are_reported() {
    insta::assert_snapshot!(lower_text("f : Int -> Strin\nf x = g y Foo"), @r"
    f : Int -> <error>
    f x#0 = (<missing> <missing> <missing>)
    ---
    E1002 1:12 cannot find type `Strin`
    E1001 2:7 cannot find value `g`
    E1001 2:9 cannot find value `y`
    E1001 2:11 cannot find constructor `Foo`
    ");
}

#[test]
fn signatures_and_equations_are_paired_by_name() {
    let text = "a : Int\nb = 1\nc : Int\nc = 2\nc : Int\nd : Int\nd = 3\nd = 4";
    insta::assert_snapshot!(lower_text(text), @r"
    a : Int
    a = <no equation>
    b : <no signature>
    b = 1
    c : Int
    c = 2
    d : Int
    d = (match () with | () -> 3 | () -> 4)
    ---
    E1005 1:1 `a` has a signature but no equation
    E1004 2:1 `b` has no type signature
    E1003 5:1 `c` is defined more than once
    ");
}

#[test]
fn a_let_binds_a_command_literal_and_an_annotated_operator() {
    let text = "f : Int -> Int\nf x =\n  let first = `ls`\n  let plus : Int -> Int -> <Panic> Int = (+)\n  let y = x in y";
    insta::assert_snapshot!(lower_text(text), @r#"
    f : Int -> Int
    f x#0 = {
      let first#1 = (@std.Prelude.cmd_new "ls" (@std.Prelude.cmd_args []))
      let plus#4 : Int -> Int -> <Panic> Int = (fn $a#2 $b#3 -> (@core.Prelude.+ $a#2 $b#3))
      {
        let y#5 = x#0
        y#5
      }
    }
    "#);
}

#[test]
fn record_update_lowers_with_its_fields_by_name() {
    let text = "data P =\n  | P { a : Int }\nf : P -> P\nf p =\n  let P { a } = p\n  let q = { p | a = 1 }\n  P { a = a }";
    insta::assert_snapshot!(lower_text(text), @"
    data P
      | P { a : Int }
    f : P -> P
    f p#0 = {
      let P { a = a#1 } = p#0
      let q#2 = { p#0 | a = 1 }
      P { a = a#1 }
    }
    ");
}

#[test]
fn row_variables_type_variables_and_unknown_effects() {
    let text = "f : Int -> <e> Int\nf x = x\ng : a -> <State> Int\ng x = 1";
    insta::assert_snapshot!(lower_text(text), @r"
    f : Int -> <e> Int
    f x#0 = x#0
    g : a -> <error> Int
    g x#0 = 1
    ---
    E1002 3:11 cannot find effect `State`
    ");
}

#[test]
fn signature_variables_scope_over_the_body() {
    let text = "f : a -> <e> a\nf x =\n  let y : a = x\n  let g = fn (h : b -> <e> b) -> h\n  y";
    insta::assert_snapshot!(lower_text(text), @r"
    f : a -> <e> a
    f x#0 = {
      let y#1 : a = x#0
      let g#3 = (fn (h#2 : <error> -> <e> <error>) -> h#2)
      y#1
    }
    ---
    E1002 4:19 cannot find type variable `b`
    E1002 4:28 cannot find type variable `b`
    ");
}

#[test]
fn type_variables_and_row_variables_have_separate_names() {
    let text =
        "f : a -> <IO | a> a\nf x = x\n\ng : Int -> <IO | e> Int\ng x = (x : Int -> <f> Int)";
    insta::assert_snapshot!(lower_text(text), @r"
    f : a -> <IO | a> a
    f x#0 = x#0
    g : Int -> <IO | e> Int
    g x#0 = (x#0 : Int -> <error> Int)
    ---
    E1002 5:20 cannot find row variable `f`
    ");
}

#[test]
fn operator_definitions_and_qualified_names() {
    let text = "(<+>) : Int\na <+> b = a\nf : Int -> Int\nf (x) = Report.length x";
    insta::assert_snapshot!(lower_text(text), @r"
    <+> : Int
    <+> a#0 b#1 = a#0
    f : Int -> Int
    f x#0 = (<missing> x#0)
    ---
    E1031 4:9 unknown module qualifier `Report`
    ");
}

#[test]
fn lambdas_bind_their_parameters_only_in_the_body() {
    let text = "f : Int -> Int\nf x =\n  let g = fn y (z : Int) _ -> x + y\n  y";
    insta::assert_snapshot!(lower_text(text), @"
    f : Int -> Int
    f x#0 = {
      let g#3 = (fn y#1 (z#2 : Int) _ -> (@core.Prelude.+ x#0 y#1))
      <missing>
    }
    ---
    E1001 4:3 cannot find value `y`
    ");
}

#[test]
fn a_lambda_can_be_an_argument() {
    let text = "call : Int -> (Int -> Int) -> Int\ncall n f = f n\n\ng : Int -> Int\ng n = call n (fn x -> x + 1)";
    insta::assert_snapshot!(lower_text(text), @"
    call : Int -> (Int -> Int) -> Int
    call n#0 f#1 = (f#1 n#0)
    g : Int -> Int
    g n#0 = (@call n#0 (fn x#1 -> (@core.Prelude.+ x#1 1)))
    ");
}

#[test]
fn several_equations_become_a_match_on_the_arguments() {
    let text = "f : Int -> Int -> Int\nf 0 y = y\nf x y = x + y";
    insta::assert_snapshot!(lower_text(text), @"
    f : Int -> Int -> Int
    f $0#0 $1#1 = (match ($0#0, $1#1) with | (0, y#2) -> y#2 | (x#3, y#4) -> (@core.Prelude.+ x#3 y#4))
    ");
}

#[test]
fn equations_of_one_argument_match_on_it_directly() {
    let text = "g : Int -> Int\ng 0 = 1\ng n = n";
    insta::assert_snapshot!(lower_text(text), @r"
    g : Int -> Int
    g $0#0 = (match $0#0 with | 0 -> 1 | n#1 -> n#1)
    ");
}

#[test]
fn equations_must_be_consecutive_and_follow_their_signature() {
    let text = "f : Int -> Int\n\ng : Int\ng = 1\n\nf 0 = 1\n\nh : Int\nh = 2\n\nf n = n";
    assert_eq!(
        diagnostics(text),
        vec![
            "E1019 6:1 the signature of `f` is not followed by its equations",
            "E1018 11:1 the equations of `f` are not consecutive",
        ]
    );
}

#[test]
fn equations_must_take_the_same_number_of_arguments() {
    let text = "f : Int -> Int -> Int\nf 0 y = y\nf x = x\nf x y = undefined_name";
    assert_eq!(
        diagnostics(text),
        vec![
            "E1020 3:1 the equations of `f` take different numbers of arguments",
            "E1001 4:9 cannot find value `undefined_name`",
        ]
    );
}

#[test]
fn use_passes_the_rest_of_the_block_as_the_last_argument() {
    let text = "wrap : Int -> (Unit -> Int) -> Int\nwrap n k = k ()\n\nbind : (Int -> Int) -> Int\nbind k = k 1\n\nf : Unit -> Int\nf () =\n  use wrap 1\n  use x <- bind\n  x + 2";
    insta::assert_snapshot!(lower_text(text), @"
    wrap : Int -> (Unit -> Int) -> Int
    wrap n#0 k#1 = (k#1 ())
    bind : (Int -> Int) -> Int
    bind k#0 = (k#0 1)
    f : Unit -> Int
    f () = {
      (@wrap 1 (fn () -> {
        (@bind (fn x#0 -> {
          (@core.Prelude.+ x#0 2)
        }))
      }))
    }
    ");
}

#[test]
fn use_at_the_end_of_a_block_has_nothing_to_wrap() {
    let text = "wrap : (Unit -> Int) -> Int\nwrap k = k ()\n\nf : Unit -> Int\nf () =\n  let a = 1\n  use wrap";
    assert_eq!(
        diagnostics(text),
        vec!["E1024 7:3 a `use` must be followed by the rest of its block"]
    );
}

#[test]
fn let_in_is_a_block_with_one_let() {
    let text = "f : Int -> Int\nf x = let y : Int = x + 1 in y * 2";
    insta::assert_snapshot!(lower_text(text), @"
    f : Int -> Int
    f x#0 = {
      let y#1 : Int = (@core.Prelude.+ x#0 1)
      (@core.Prelude.* y#1 2)
    }
    ");
}

#[test]
fn lambda_and_clause_parameters_are_one_group() {
    let text = "effect Ask where\n  ask : Int -> Int\n\nf : Unit -> Int\nf () =\n  let g = fn x x -> x\n  handle 1 with\n    | ctl ask n n -> 0\n    | return r -> r";
    assert_eq!(
        diagnostics(text),
        vec![
            "E1017 6:16 `x` is bound more than once",
            "E1017 8:17 `n` is bound more than once",
        ]
    );
}

#[test]
fn unknown_qualifiers_in_rows_are_reported_once_each() {
    // 不具合1: `ast::Effect::name()` が最初の `UIDENT` を取り、`M` を探して E1002 にしていた。修飾子だけを指す E1031 に
    // なり、E1002 は出ない
    let text = "f : Unit -> <M.E> Unit\nf () = ()\ng : Unit -> <M.State Int> Unit\ng () = ()";
    assert_eq!(
        diagnostics(text),
        [
            "E1031 1:14 unknown module qualifier `M`",
            "E1031 3:14 unknown module qualifier `M`",
        ]
    );
}

#[test]
fn minus_is_defined_by_its_name_token() {
    let text = "(-) : Int -> Int -> Int\na - b = a\nf : Int\nf = 3 - 1";
    insta::assert_snapshot!(lower_text(text), @"
    - : Int -> Int -> Int
    - a#0 b#1 = a#0
    f : Int
    f = (@- 3 1)
    ");
}

#[test]
fn imports_of_missing_modules_are_reported() {
    assert_eq!(
        diagnostics("import Report.Csv (parse)\nimport M\nf : Int\nf = 1"),
        [
            "E1026 1:8 cannot find module `Report.Csv`",
            "E1026 2:8 cannot find module `M`",
        ]
    );
}

#[test]
fn an_unfinished_import_reports_only_the_syntax_error() {
    // 並びが閉じていない import は壊れた import で、モジュールを探さない
    // (docs/implementation/architecture.md の「名前解決の回復」)
    assert_eq!(
        diagnostics("import M (a,\nf : Int\nf = 1"),
        ["E0011 1:13 expected `)`"]
    );
}

#[test]
fn type_declarations_are_not_supported_yet() {
    assert_eq!(
        diagnostics("pub type Person = (String, Int)\npub f : Int\nf = 1"),
        ["E0004 1:5 `type` declarations are not supported yet"]
    );
}

#[test]
fn a_parenthesized_command_literal_lowers_to_cmd_new() {
    insta::assert_snapshot!(lower_text("x : Cmd\nx = (`ls`)"), @r#"
    x : Cmd
    x = (@std.Prelude.cmd_new "ls" (@std.Prelude.cmd_args []))
    "#);
}

#[test]
fn character_literals_print_with_the_escapes_of_show() {
    let text = "f : Unit -> Unit\nf () =\n  let a = '\\''\n  let b = '\\u{1}'\n  let c = '\\u{301}'\n  let d = '\"'\n  let e = '\\0'\n  ()";
    let printed = lower_text(text);
    for expected in [r"'\''", r"'\u{1}'", "'\u{301}'", "'\"'", r"'\0'"] {
        assert!(printed.contains(expected), "{expected} in {printed}");
    }
}

#[test]
fn character_literals_lower() {
    let text = "f : Char -> Int\nf c =\n  let newline = '\\n'\n  match c with\n    | 'c' -> 1\n    | _ -> 0";
    insta::assert_snapshot!(lower_text(text), @r"
    f : Char -> Int
    f c#0 = {
      let newline#1 = '\n'
      (match c#0 with | 'c' -> 1 | _ -> 0)
    }
    ");
}

#[test]
fn a_reserved_cons_constructor_is_still_matched() {
    // `::` の宣言は E1044 になるが、コンストラクタとしては置くので、使う側に誤りを重ねない (docs/spec/declarations.md の「`data` と `type`」)
    let text = "data L = | Nil | Int :: L\nf : L -> Int\nf l = match l with\n  | y :: ys -> y\n  | Nil -> 0";
    assert_eq!(
        diagnostics(text),
        ["E1044 1:22 the constructor `::` is reserved for lists"]
    );
}

#[test]
fn modules_other_than_the_prelude_are_printed_in_order() {
    let entry = "import Report.Csv\n\nf : Bool -> Bool\nf b = not b";
    let csv = "import Report.Format\n\npub data Row =\n  | Row Int\n\npub effect Parse where\n  next : Unit -> Int\n\npub parse : Unit -> <Parse> Row\nparse () = Row (next ())\n\npub first : Row -> String\nfirst r = match r with\n  | Row n -> show n\n\npub run : Unit -> Row\nrun () = handle parse () with\n  | ctl next () k -> k 1";
    let format = "pub width : Int\nwidth = 8";
    insta::assert_snapshot!(
        lower_files_text(entry, &[("Report/Csv.em", csv), ("Report/Format.em", format)]),
        @"
    -- Main
    f : Bool -> Bool
    f b#0 = (@core.Prelude.not b#0)
    -- Report.Csv
    data Row
      | Row Int
    effect Parse
      next : Unit -> Int
    parse : Unit -> <Parse> Row
    parse () = (Report.Csv.Row (@Report.Csv.Parse.next ()))
    first : Row -> String
    first r#0 = (match r#0 with | Report.Csv.Row n#1 -> (@core.Prelude.show n#1))
    run : Unit -> Row
    run () = (handle (@Report.Csv.parse ()) with | Report.Csv.next () k#0 -> (k#0 1) | return $r#1 -> $r#1)
    -- Report.Format
    width : Int
    width = 8
    "
    );
}

#[test]
fn an_import_cycle_in_one_directory_is_allowed() {
    // トップレベルのモジュールも、`Lay`の下のモジュールも、それぞれ1つのディレクトリにある
    // (docs/spec/modules.mdの「import の循環」)
    let modules = [
        ("A.em", "import B\n\npub a : Int\na = B.b"),
        ("B.em", "import A\n\npub b : Int\nb = 2"),
        ("Lay/C.em", "import Lay.D\n\npub c : Int\nc = D.d"),
        ("Lay/D.em", "import Lay.C\n\npub d : Int\nd = 3"),
    ];
    insta::assert_snapshot!(module_report("import A\nimport Lay.C\n\nmain : Unit -> Unit\nmain () = nope", &modules), @"
    E1001 test.em 5:11 cannot find value `nope`
      test.em 5:11 not found in this scope
    ");
}

#[test]
fn an_import_cycle_across_directories_is_reported_once() {
    // 1つの強連結成分が3つのディレクトリにまたがっても、報告は1つで、プログラムの順で最初にまたぐimportを指す。
    // 報告した後も名前解決を続ける
    let modules = [
        ("X/A.em", "import X.B\nimport Z.C\n\npub a : Int\na = nope"),
        ("X/B.em", "import Y.D\n\npub b : Int\nb = 1"),
        ("Y/D.em", "import X.A\n\npub d : Int\nd = 1"),
        ("Z/C.em", "import X.A\n\npub c : Int\nc = oops"),
    ];
    insta::assert_snapshot!(module_report("import X.A\n\nf : Int\nf = 1", &modules), @"
    E1027 X/A.em 2:1 importing `Z.C` makes an import cycle across directories
      X/A.em 2:1 this import goes from directory `X` to directory `Z`
      note: the cycle is `X.A` -> `Z.C` -> `X.A`
      help: modules that import each other must lie in one directory; move them into one directory, or move what both use out of the cycle
    E1001 X/A.em 5:5 cannot find value `nope`
      X/A.em 5:5 not found in this scope
    E1001 Z/C.em 4:5 cannot find value `oops`
      Z/C.em 4:5 not found in this scope
    ");
}

#[test]
fn a_parent_and_its_child_lie_in_different_directories() {
    let modules = [
        ("Format.em", "import Format.Json\n\npub a : Int\na = 1"),
        ("Format/Json.em", "import Format\n\npub b : Int\nb = 2"),
    ];
    insta::assert_snapshot!(module_report("import Format\n\nf : Int\nf = 1", &modules), @"
    E1027 Format.em 1:1 importing `Format.Json` makes an import cycle across directories
      Format.em 1:1 this import goes from the top level to directory `Format`
      note: the cycle is `Format` -> `Format.Json` -> `Format`
      help: move what `Format.Json` uses from `Format` into a new module under `Format`, or make `Format` stop importing `Format.Json` and let callers import `Format.Json` directly
    ");
}

#[test]
fn a_child_importing_its_parent_gets_the_same_help() {
    // 子のほうが番号が小さいと、主なimportは子から親へのimportになる
    let modules = [
        ("Format.em", "import Format.Json\n\npub a : Int\na = 1"),
        ("Format/Json.em", "import Format\n\npub b : Int\nb = 2"),
    ];
    insta::assert_snapshot!(module_report("import Format.Json\n\nf : Int\nf = 1", &modules), @"
    E1027 Format/Json.em 1:1 importing `Format` makes an import cycle across directories
      Format/Json.em 1:1 this import goes from directory `Format` to the top level
      note: the cycle is `Format.Json` -> `Format` -> `Format.Json`
      help: move what `Format.Json` uses from `Format` into a new module under `Format`, or make `Format` stop importing `Format.Json` and let callers import `Format.Json` directly
    ");
}

#[test]
fn a_parent_and_its_child_away_from_the_reported_import_get_the_general_help() {
    // helpは主なimportの2つのモジュールだけで決める
    let modules = [
        ("X/A.em", "import Format\n\npub a : Int\na = 1"),
        ("Format.em", "import Format.Json\n\npub f : Int\nf = 1"),
        ("Format/Json.em", "import X.A\n\npub j : Int\nj = 1"),
    ];
    insta::assert_snapshot!(module_report("import X.A\n\nf : Int\nf = 1", &modules), @"
    E1027 X/A.em 1:1 importing `Format` makes an import cycle across directories
      X/A.em 1:1 this import goes from directory `X` to the top level
      note: the cycle is `X.A` -> `Format` -> `Format.Json` -> `X.A`
      help: modules that import each other must lie in one directory; move them into one directory, or move what both use out of the cycle
    ");
}

#[test]
fn a_child_and_its_parent_in_a_longer_cycle_get_the_general_help() {
    // 親と子に向けたhelpは2つのimportを名指すので、循環がその2つのモジュールだけのときに限る。ここで`Format`は
    // `Format.Json`をimportしない
    let modules = [
        ("Format/Json.em", "import Format\n\npub j : Int\nj = 1"),
        ("Format.em", "import Lexer\n\npub f : Int\nf = 1"),
        ("Lexer.em", "import Format.Json\n\npub l : Int\nl = 1"),
    ];
    insta::assert_snapshot!(module_report("import Format.Json\n\nf : Int\nf = 1", &modules), @"
    E1027 Format/Json.em 1:1 importing `Format` makes an import cycle across directories
      Format/Json.em 1:1 this import goes from directory `Format` to the top level
      note: the cycle is `Format.Json` -> `Format` -> `Lexer` -> `Format.Json`
      help: modules that import each other must lie in one directory; move them into one directory, or move what both use out of the cycle
    ");
}

#[test]
fn two_cycles_across_directories_are_reported_separately() {
    let modules = [
        ("X/A.em", "import Y.B\n\npub a : Int\na = 1"),
        ("Y/B.em", "import X.A\n\npub b : Int\nb = 1"),
        ("P/C.em", "import Q.D\n\npub c : Int\nc = 1"),
        ("Q/D.em", "import P.C\n\npub d : Int\nd = 1"),
    ];
    insta::assert_snapshot!(module_report("import X.A\nimport P.C\n\nf : Int\nf = 1", &modules), @"
    E1027 X/A.em 1:1 importing `Y.B` makes an import cycle across directories
      X/A.em 1:1 this import goes from directory `X` to directory `Y`
      note: the cycle is `X.A` -> `Y.B` -> `X.A`
      help: modules that import each other must lie in one directory; move them into one directory, or move what both use out of the cycle
    E1027 P/C.em 1:1 importing `Q.D` makes an import cycle across directories
      P/C.em 1:1 this import goes from directory `P` to directory `Q`
      note: the cycle is `P.C` -> `Q.D` -> `P.C`
      help: modules that import each other must lie in one directory; move them into one directory, or move what both use out of the cycle
    ");
}

#[test]
fn leaving_a_directory_and_coming_back_is_not_a_cycle() {
    let modules = [
        ("X/A.em", "import Y.B\n\npub a : Int\na = 1"),
        ("Y/B.em", "import X.C\n\npub b : Int\nb = 1"),
        ("X/C.em", "pub c : Int\nc = 1"),
    ];
    insta::assert_snapshot!(module_report("import X.A\n\nf : Int\nf = 1", &modules), @"");
}

#[test]
fn a_module_importing_itself_is_an_error() {
    let modules = [("A.em", "import A\n\npub a : Int\na = 1")];
    insta::assert_snapshot!(module_report("import A\n\nf : Int\nf = 1", &modules), @"
    E1063 A.em 1:1 module `A` imports itself
      A.em 1:1 this import names its own module
      help: remove this import, and refer to the module's own names unqualified
    ");
}

#[test]
fn shared_dependencies_are_not_a_cycle() {
    // A と B が同じ D を読む菱形の依存は、D を1回だけ読み、循環にしない
    let modules = [
        ("A.em", "import D (d)\n\npub a : Int\na = d"),
        ("B.em", "import D (d)\n\npub b : Int\nb = d"),
        ("D.em", "pub d : Int\nd = 1"),
    ];
    assert_eq!(
        module_codes("import A (a)\nimport B (b)\n\nf : Int\nf = a", &modules),
        Vec::<String>::new()
    );
}

#[test]
fn an_ambiguous_name_is_reported_where_it_is_used() {
    // 節の先頭は操作だけを見るので、同じ `get` でも曖昧にならない
    let modules = [
        ("A.em", "pub get : Unit -> Int\nget () = 1"),
        ("B.em", "pub effect E where\n  get : Unit -> Int"),
    ];
    let entry = "import A (get)\nimport B (E(..))\n\nf : Unit -> Int\nf () = get ()\n\ng : Unit -> Int\ng () =\n  handle 1 with\n    | ctl get () k -> k 2\n    | return x -> x";
    insta::assert_snapshot!(module_report(entry, &modules), @r"
    E1028 test.em 5:8 `get` is ambiguous
      test.em 5:8 this name refers to more than one definition
      test.em 1:1 one of the definitions is imported here
      test.em 2:1 one of the definitions is imported here
    ");
}

#[test]
fn a_name_from_a_broken_import_is_a_silent_error() {
    // `import Missing (show)` は Prelude の `show` を隠し、使った位置は診断を出さずに誤りの式になる
    assert_eq!(
        module_codes(
            "import Missing (show)\n\nf : Int -> String\nf n = show n",
            &[]
        ),
        ["E1026 test.em 1:8"]
    );
}

#[test]
fn an_import_after_a_declaration_is_still_resolved() {
    // E0011 だけを出し、import そのものは読み込んでスコープに登録する
    let modules = [("A.em", "pub x : Int\nx = 1")];
    assert_eq!(
        module_codes("f : Int\nf = x\n\nimport A (x)", &modules),
        ["E0011 test.em 4:1"]
    );
}

#[test]
fn parts_of_a_broken_import_are_silent_errors() {
    // `T(..)` と `E(..)` の部品は分からないので、コンストラクタと節の先頭の操作を使った位置も診断を出さない
    let entry = "import Missing (T(..), E(..))\n\nf : Int -> Int\nf x = match x with\n  | Mk n -> n\n\ng : Unit -> Int\ng () =\n  handle 1 with\n    | ctl get () k -> k 2\n    | return x -> x";
    assert_eq!(module_codes(entry, &[]), ["E1026 test.em 1:8"]);
}

#[test]
fn parts_of_a_type_missing_from_the_import_list_are_silent_errors() {
    let modules = [("A.em", "pub x : Int\nx = 1")];
    let entry = "import A (T(..), E(..))\n\nf : Int -> Int\nf x = match x with\n  | Mk n -> Mk n\n\ng : Unit -> Int\ng () =\n  handle 1 with\n    | ctl get () k -> k 2\n    | return x -> x";
    assert_eq!(
        module_codes(entry, &modules),
        ["E1002 test.em 1:11", "E1002 test.em 1:18"]
    );
}

#[test]
fn qualified_names_resolve_in_every_position() {
    // 式、型、パターン、row のエフェクト、handler の節の先頭。自分の `unbox` があっても `State.unbox` は `State` の定義を指す
    let modules = [(
        "State.em",
        "pub effect State where\n  get : Unit -> Int\n\npub data Box = | Box Int\n\npub unbox : Box -> Int\nunbox (Box n) = n",
    )];
    let entry = "import State\n\ncounter : Unit -> <State.State> Int\ncounter () = State.get () + 1\n\nunbox : State.Box -> Int\nunbox (State.Box n) = State.unbox (State.Box n)\n\nrun : Int -> Int\nrun n =\n  handle counter () with\n    | ctl State.get () k -> k n\n    | return x -> x";
    assert_eq!(module_report(entry, &modules), "");
    let shown = lower_files_text(entry, &modules);
    assert!(
        shown.contains("counter () = (@core.Prelude.+ (@State.State.get ()) 1)"),
        "{shown}"
    );
    assert!(
        shown.contains("= (@State.unbox (State.Box n#0))"),
        "{shown}"
    );
}

#[test]
fn a_path_as_a_qualifier_is_unknown_and_the_help_shows_the_usable_one() {
    let modules = [
        ("Report/Csv.em", "pub parse : Int\nparse = 1"),
        ("Util.em", "pub size : Int\nsize = 2"),
    ];
    let entry = "import Report.Csv\nimport Report.Csv as C\nimport Util as U\n\nf : Int\nf = Report.Csv.parse\n\ng : Int\ng = Nope.parse\n\nh : Int\nh = Util.size";
    insta::assert_snapshot!(module_report(entry, &modules), @r"
    E1031 test.em 6:5 unknown module qualifier `Report.Csv`
      test.em 6:5 no import gives this qualifier
      help: the import of `Report.Csv` gives the qualifier `Csv`; write `Csv.parse`
    E1031 test.em 9:5 unknown module qualifier `Nope`
      test.em 9:5 no import gives this qualifier
    E1031 test.em 12:5 unknown module qualifier `Util`
      test.em 12:5 no import gives this qualifier
      help: the import of `Util` gives the qualifier `U`; write `U.size`
    ");
}

#[test]
fn names_missing_from_a_module_say_which_module() {
    let modules = [("A.em", "pub x : Int\nx = 1")];
    let entry = "import A\n\nf : A.Nope -> Int\nf x = A.nope\n\ng : Unit -> <A.E> Unit\ng () = ()\n\nh : Int -> Int\nh (A.Mk n) = n";
    insta::assert_snapshot!(module_report(entry, &modules), @r"
    E1002 test.em 3:5 cannot find type `Nope` in module `A`
      test.em 3:5 not found in this module
    E1001 test.em 4:7 cannot find value `nope` in module `A`
      test.em 4:7 not found in this module
    E1002 test.em 6:14 cannot find effect `E` in module `A`
      test.em 6:14 not found in this module
    E1001 test.em 10:4 cannot find constructor `Mk` in module `A`
      test.em 10:4 not found in this module
    ");
}

#[test]
fn the_prelude_qualifier_reaches_hidden_and_public_names_only() {
    // `pub` でない Prelude の `show_rest` は、定義がないものとして E1001 にし、Prelude の中の位置を出さない
    let entry = "not : Bool -> Bool\nnot b = b\n\nf : Bool -> Bool\nf b = Prelude.not b\n\ng : String\ng = Prelude.show_rest \"\" [1]";
    insta::assert_snapshot!(module_report(entry, &[]), @"
    E1001 test.em 8:5 cannot find value `show_rest` in modules `core.Prelude`, `std.Prelude`
      test.em 8:5 not found in these modules
    ");
    let shown = lower_files_text(entry, &[]);
    assert!(shown.contains("f b#0 = (@core.Prelude.not b#0)"), "{shown}");
}

/// 暗黙のPreludeはパッケージで決まる。`core`のモジュールは`core.Prelude`だけを見るので、`std.Prelude`の`println`は
/// 修飾しても修飾しなくても届かない (docs/spec/modules.mdの「Prelude」)。`core`のPreludeでないモジュールは、
/// 差し替えた`core.Prelude`のimportで読む。
#[test]
fn a_core_module_sees_only_the_core_prelude() {
    let prelude = format!("import Extra\n{}", eml_hir::PRELUDE_SOURCE);
    let extra = "f : Unit -> Unit\nf () = println \"x\"\n\ng : Unit -> Unit\ng () = Prelude.println \"x\"\n\nh : Bool -> Bool\nh b = Prelude.not b\n";
    let lowered = eml_test_support::lower(eml_test_support::with_std(
        &[("Prelude.em", &prelude), ("Extra.em", extra)],
        eml_hir::STD,
        "",
    ));
    insta::assert_snapshot!(eml_test_support::short_text(lowered.files(), &lowered.diagnostics), @"
    E1001 2:8 cannot find value `println`
    E1001 5:8 cannot find value `println` in module `Prelude`
    ");
}

#[test]
fn private_names_through_a_qualifier() {
    let modules = [("A.em", "secret : Int\nsecret = 1\n\ndata Hidden = | H")];
    let entry = "import A\n\nf : Int\nf = A.secret\n\ng : A.Hidden -> Int\ng h = 1";
    insta::assert_snapshot!(module_report(entry, &modules), @r"
    E1029 test.em 4:5 `secret` is not public
      test.em 4:5 private to its module
      A.em 1:1 defined here without `pub`
    E1029 test.em 6:5 `Hidden` is not public
      test.em 6:5 private to its module
      A.em 4:6 defined here without `pub`
    ");
}

#[test]
fn merged_qualifiers_look_in_every_module() {
    let modules = [
        ("A.em", "pub x : Int\nx = 1\n\npub z : Int\nz = 1"),
        ("B.em", "pub y : Int\ny = 2\n\npub z : Int\nz = 2"),
    ];
    let entry = "import A as Q\nimport B as Q\n\nf : Int\nf = Q.x + Q.y\n\ng : Int\ng = Q.nope\n\nh : Int\nh = Q.z";
    insta::assert_snapshot!(module_report(entry, &modules), @r"
    E1001 test.em 8:5 cannot find value `nope` in modules `A`, `B`
      test.em 8:5 not found in these modules
    E1028 test.em 11:5 `Q.z` is ambiguous
      test.em 11:5 this name refers to more than one definition
      test.em 1:1 one of the definitions is imported here
      test.em 2:1 one of the definitions is imported here
    ");
    let shown = lower_files_text(entry, &modules);
    assert!(shown.contains("f = (@core.Prelude.+ @A.x @B.y)"), "{shown}");
}

#[test]
fn operator_sequences_with_ambiguous_or_broken_operators_are_silent_errors() {
    // fixity が決まらない演算子を含む列は組み直さないので、`==` の並びの E1006 も出ない
    let operator = "pub (<+>) : Int -> Int -> Int\na <+> b = a";
    let modules = [("A.em", operator), ("B.em", operator)];
    let entry = "import A ((<+>))\nimport B ((<+>))\nimport Missing ((<*>))\n\nf : Bool\nf = 1 <+> 2 == 3 == 4\n\ng : Bool\ng = 1 <*> 2 == 3 == 4";
    assert_eq!(
        module_codes(entry, &modules),
        ["E1026 test.em 3:8", "E1028 test.em 6:7"]
    );
    let shown = lower_files_text(entry, &modules);
    assert!(shown.contains("f = <missing>"), "{shown}");
    assert!(shown.contains("g = <missing>"), "{shown}");
}

#[test]
fn an_undecided_sequence_reports_no_other_operator() {
    // 組み直しの決まらない列は `binary` を呼ばないので、定義のない `<?>` の E1001 を出さない
    let operator = "pub (<+>) : Int -> Int -> Int\na <+> b = a";
    let modules = [("A.em", operator), ("B.em", operator)];
    let entry = "import A ((<+>))\nimport B ((<+>))\n\nf : Int -> Int\nf x = x <+> 1 <?> 2";
    assert_eq!(module_codes(entry, &modules), ["E1028 test.em 5:9"]);
}

#[test]
fn sections_of_ambiguous_or_broken_operators_are_silent_errors() {
    // セクションの演算子か、被演算子の中の演算子の fixity が決まらないときは、既定の fixity で推測した E1023 を出さない
    let operator = "pub (<+>) : Int -> Int -> Int\na <+> b = a";
    let modules = [("A.em", operator), ("B.em", operator)];
    let entry = "import A ((<+>))\nimport B ((<+>))\nimport Missing ((<*>))\n\ninfixr 9 <.>\n(<.>) : Int -> Int -> Int\na <.> b = a\n\nf : Int -> Int\nf = (<+> 1 + 2)\n\ng : Int -> Int\ng = (<*> 1 + 2)\n\nh : Int -> Int\nh = (<.> 1 <+> 2)";
    assert_eq!(
        module_codes(entry, &modules),
        [
            "E1026 test.em 3:8",
            "E1028 test.em 10:6",
            "E1028 test.em 16:12"
        ]
    );
    let shown = lower_files_text(entry, &modules);
    assert!(shown.contains("f = <missing>"), "{shown}");
    assert!(shown.contains("g = <missing>"), "{shown}");
}

#[test]
fn infix_patterns_with_ambiguous_or_broken_constructors_are_silent_errors() {
    // 既定の `infixl 9` で組むと、`infixr 9` の `:*` と並べたときに E1006 が連鎖する。`:-` は、部品の分からない `T(..)`
    // から来たかもしれないコンストラクタである
    let data = "pub data P = | E | Int :+ Int";
    let modules = [("A.em", data), ("B.em", data)];
    let entry = "import A (P(..))\nimport B (P(..))\nimport Missing (T(..))\n\ninfixr 9 :*\ndata Q = | Q | Int :* Int\n\nf : Int -> Int\nf x = match x with\n  | a :+ b :* c -> a\n  | a :- b :* c -> b";
    assert_eq!(
        module_codes(entry, &modules),
        ["E1026 test.em 3:8", "E1028 test.em 10:7"]
    );
}

#[test]
fn private_in_public_signature() {
    let lowered =
        eml_test_support::lower("data Secret = | S\n\npub reveal : Unit -> Secret\nreveal () = S");
    insta::assert_snapshot!(eml_test_support::full(lowered.files(), &lowered.diagnostics), @r"
    E1032 3:22 the public `reveal` uses the private type `Secret`
      3:22 `Secret` is not `pub`
      1:6 `Secret` is defined here
      help: add `pub` to the declaration of `Secret`
    ");
}

#[test]
fn private_in_public_constructor_fields_and_operations() {
    let text = "data Secret = | S\n\npub data Box = | Box Secret\n\ndata Token = | Token\n\npub effect Auth where\n  login : Unit -> Token";
    assert_eq!(
        diagnostics(text),
        [
            "E1032 3:22 the public `Box` uses the private type `Secret`",
            "E1032 8:19 the public `login` uses the private type `Token`",
        ]
    );
}

#[test]
fn private_in_public_rows_and_type_arguments() {
    let text = "effect Log where\n  log : String -> Unit\n\npub run : Unit -> <Log> Unit\nrun () = log \"x\"\n\ndata Secret = | S\n\npub data Box a = | Box a\n\npub wrap : Unit -> Box Secret\nwrap () = Box S";
    assert_eq!(
        diagnostics(text),
        [
            "E1032 4:20 the public `run` uses the private effect `Log`",
            "E1032 11:24 the public `wrap` uses the private type `Secret`",
        ]
    );
}

#[test]
fn private_in_public_ignores_private_items_and_bodies() {
    // `pub` でない item の型と、`pub` の関数の本体の注釈は検査しない
    let text = "data Secret = | S\n\nhidden : Unit -> Secret\nhidden () = S\n\npub f : Unit -> Unit\nf () =\n  let x = (S : Secret)\n  ()";
    assert_eq!(diagnostics(text), Vec::<String>::new());
}

#[test]
fn private_in_public_in_a_dependency_points_into_its_file() {
    let lowered = eml_test_support::lower(eml_test_support::with_modules(
        "import Report",
        &[(
            "Report.em",
            "data Row = | Row Int\n\npub parse : String -> Row\nparse s = Row 1",
        )],
    ));
    assert_eq!(
        eml_test_support::short(lowered.files(), &lowered.diagnostics),
        ["E1032 3:23 the public `parse` uses the private type `Row`"]
    );
    let diagnostic = &lowered.diagnostics[0];
    assert_eq!(lowered.files().path(diagnostic.primary.file), "Report.em");
    assert_eq!(
        lowered.files().path(diagnostic.secondary[0].file),
        "Report.em"
    );
}

#[test]
fn mixed_effects_are_named_by_their_display_names() {
    let entry = "import Report\n\neffect Log where\n  log : String -> Unit\n\nf : Unit -> Unit\nf () =\n  handle () with\n    | ctl log s k -> k ()\n    | ctl Report.note s k -> k ()";
    let lowered = eml_test_support::lower(eml_test_support::with_modules(
        entry,
        &[("Report.em", "pub effect Log where\n  note : String -> Unit")],
    ));
    let full = eml_test_support::full(lowered.files(), &lowered.diagnostics);
    assert!(full.starts_with("E1012 10:"), "{full}");
    assert!(full.contains("is an operation of `Report.Log`"), "{full}");
    assert!(
        full.contains("this handler handles `Main.Log` because of this clause"),
        "{full}"
    );
}

#[test]
fn a_missing_clause_is_suggested_with_the_qualifier_of_the_existing_clause() {
    let entry = "import Report as R\nimport Report (State(..))\n\neffect State where\n  tick : Unit -> Unit\n\nf : Unit -> Int\nf () =\n  handle 0 with\n    | ctl R.get () k -> k 1\n\ng : Unit -> Int\ng () =\n  handle 0 with\n    | ctl get () k -> k 1";
    let lowered = eml_test_support::lower(eml_test_support::with_modules(
        entry,
        &[(
            "Report.em",
            "pub effect State where\n  get : Unit -> Int\n  put : Int -> Unit",
        )],
    ));
    insta::assert_snapshot!(eml_test_support::full(lowered.files(), &lowered.diagnostics), @"
    E1013 9:3 this handler has no clause for `put` of `Report.State`
      9:3 this handler
      help: add `| ctl R.put _ k -> ...`
    E1013 14:3 this handler has no clause for `put` of `Report.State`
      14:3 this handler
      help: add `| ctl put _ k -> ...`
    ");
}

#[test]
fn an_ambiguous_clause_head_does_not_report_missing_clauses() {
    // 曖昧な節の先頭や壊れた import から来た節の先頭は、扱うエフェクトのどの操作を指すか分からない。書いてある節を
    // 「節がない」と E1013 で重ねて報告しない
    let modules = [
        (
            "A.em",
            "pub effect State where\n  get : Unit -> Int\n  put : Int -> Unit",
        ),
        ("B.em", "pub effect Other where\n  get : Unit -> Int"),
    ];
    let entry = "import A (State(..))\nimport B (Other(..))\nimport Missing (Gone(..))\n\nf : Unit -> Int\nf () =\n  handle 0 with\n    | ctl get () k -> k 1\n    | ctl put _ k -> k ()\n\ng : Unit -> Int\ng () =\n  handle 0 with\n    | ctl gone () k -> k 1\n    | ctl put _ k -> k ()";
    insta::assert_snapshot!(module_report(entry, &modules), @"
    E1026 test.em 3:8 cannot find module `Missing`
      test.em 3:8 there is no file `Missing.em`
    E1028 test.em 8:11 `get` is ambiguous
      test.em 8:11 this name refers to more than one definition
      test.em 1:1 one of the definitions is imported here
      test.em 2:1 one of the definitions is imported here
    ");
}

#[test]
fn import_lists_explain_constructors_and_name_operators() {
    // 並びの大文字の名前は型かエフェクトだけを指すので、コンストラクタは E1002 にして、型と一緒に取り込む形を help で示す。
    // 見つからない `(op)` は、本体で使ったときと同じく演算子と呼ぶ
    let modules = [(
        "A.em",
        "pub data Shape = | Circle Int | Square Int\n\npub (<+>) : Int -> Int -> Int\na <+> b = a",
    )];
    insta::assert_snapshot!(module_report("import A (Circle, (<->), (<+>))", &modules), @r"
    E1002 test.em 1:11 cannot find type or effect `Circle` in module `A`
      test.em 1:11 not found in this module
      help: import the constructor with `Shape(..)`
    E1001 test.em 1:20 cannot find operator `<->` in module `A`
      test.em 1:20 not found in this module
    ");
}

#[test]
fn a_constructor_operator_brings_its_public_fixity_through_type_imports() {
    // `T(..)` で取り込んだ中置のコンストラクタも、`pub` の fixity を連れてくる。既定の `infixl 9` なら
    // `(x :+ y) :+ E` に組むところを、`infixr 5` で右に組む
    let modules = [("A.em", "pub infixr 5 :+\npub data P = | E | Int :+ P")];
    let entry = "import A (P(..))\n\nf : P -> Int\nf p = match p with | x :+ y :+ E -> x | _ -> 0";
    insta::assert_snapshot!(lower_files_text(entry, &modules), @r"
    -- Main
    f : P -> Int
    f p#0 = (match p#0 with | x#1 A.:+ (y#2 A.:+ A.E) -> x#1 | _ -> 0)
    -- A
    data P
      | E
      | Int :+ P
    ");
}

#[test]
fn a_std_module_spells_the_import_help_without_the_prefix() {
    // `std`のモジュールの中では、同じパッケージのモジュールを前置きなしで綴り、fixも前置きのないimportを挿す。助けは
    // 読み込んでいないモジュールにも付く (docs/spec/modules.mdの「名前の解決」)
    let std = [
        ("Prelude.em", eml_hir::STD_PRELUDE_SOURCE),
        ("Q.em", "pub f : Int\nf = String.byte_length \"a\"\n"),
        ("String.em", ""),
    ];
    let lowered = eml_test_support::lower(eml_test_support::with_std(
        eml_hir::CORE,
        &std,
        "import std.Q",
    ));
    insta::assert_snapshot!(
        eml_test_support::full_with_paths(lowered.files(), &lowered.diagnostics),
        @"
    E1031 <std>/Q.em 2:5 unknown module qualifier `String`
      <std>/Q.em 2:5 no import gives this qualifier
      help: add `import String` to use the standard module `String`
    "
    );
    insta::assert_snapshot!(
        eml_test_support::fixes(lowered.files(), &lowered.diagnostics),
        @r#"
    E1031 2:5 add `import String`
      1:1..1:1 "import String\n"
    "#
    );
}

#[test]
fn a_core_module_gets_the_import_help_only_for_core_modules() {
    // `core`のモジュールは`std`をimportできないので、`std`のモジュールの修飾子に助けを付けない。`core`のモジュールは
    // 前置きなしで、利用者のモジュールからは`core.`を付けて綴る (docs/spec/modules.mdの「名前の解決」)
    let core = [
        ("Prelude.em", eml_hir::PRELUDE_SOURCE),
        ("A.em", "pub a : Int\na = Q.x\n\npub b : Int\nb = C.x\n"),
        ("C.em", "pub x : Int\nx = 1\n"),
    ];
    let std = [
        ("Prelude.em", eml_hir::STD_PRELUDE_SOURCE),
        ("Q.em", "pub x : Int\nx = 1\n"),
    ];
    let lowered = eml_test_support::lower(eml_test_support::with_std(
        &core,
        &std,
        "import core.A\n\ny : Int\ny = C.x",
    ));
    insta::assert_snapshot!(
        eml_test_support::full_with_paths(lowered.files(), &lowered.diagnostics),
        @"
    E1031 test.em 4:5 unknown module qualifier `C`
      test.em 4:5 no import gives this qualifier
      help: add `import core.C` to use the standard module `core.C`
    E1031 <core>/A.em 2:5 unknown module qualifier `Q`
      <core>/A.em 2:5 no import gives this qualifier
    E1031 <core>/A.em 5:5 unknown module qualifier `C`
      <core>/A.em 5:5 no import gives this qualifier
      help: add `import C` to use the standard module `C`
    "
    );
}

#[test]
fn a_short_std_qualifier_imported_under_an_alias_points_to_the_alias() {
    // 別名で import したモジュールには import を足させず、使える修飾子を示す (docs/spec/modules.md の「名前の解決」)
    let entry = "import std.String as S\n\nf : Int\nf = String.byte_length \"a\"";
    insta::assert_snapshot!(module_report(entry, &[]), @"
    E1031 test.em 4:5 unknown module qualifier `String`
      test.em 4:5 no import gives this qualifier
      help: the import of `std.String` gives the qualifier `S`; write `S.byte_length`
    ");
    assert_eq!(fixes(entry), Vec::<String>::new());
}

#[test]
fn a_local_function_sees_itself() {
    let text = "f : Int -> Int\nf n =\n  let go k = if k == 0 then 0 else go (k - 1)\n  go n";
    insta::assert_snapshot!(lower_text(text), @"
    f : Int -> Int
    f n#0 = {
      let go#1 k#2 = (if (@core.Prelude.== k#2 0) 0 (go#1 (@core.Prelude.- k#2 1)))
      (go#1 n#0)
    }
    ");
}

#[test]
fn a_parameter_hides_the_local_function() {
    let text = "f : Int -> Int\nf n =\n  let go go = go + 1\n  go n";
    insta::assert_snapshot!(lower_text(text), @"
    f : Int -> Int
    f n#0 = {
      let go#1 go#2 = (@core.Prelude.+ go#2 1)
      (go#1 n#0)
    }
    ");
}

#[test]
fn a_pattern_let_after_a_local_function_sees_the_function() {
    let text = "f : Int -> Int\nf n =\n  let go k = k + n\n  let go = go 1\n  go";
    insta::assert_snapshot!(lower_text(text), @"
    f : Int -> Int
    f n#0 = {
      let go#1 k#2 = (@core.Prelude.+ k#2 n#0)
      let go#3 = (go#1 1)
      go#3
    }
    ");
}

#[test]
fn a_pattern_let_does_not_see_itself() {
    let text = "f : Int -> Int\nf x =\n  let x = x + 1\n  x";
    insta::assert_snapshot!(lower_text(text), @"
    f : Int -> Int
    f x#0 = {
      let x#1 = (@core.Prelude.+ x#0 1)
      x#1
    }
    ");
}

#[test]
fn a_let_expression_can_define_a_local_function() {
    let text = "f : Int -> Int\nf n = let go k = go k in go n";
    insta::assert_snapshot!(lower_text(text), @"
    f : Int -> Int
    f n#0 = {
      let go#1 k#2 = (go#1 k#2)
      (go#1 n#0)
    }
    ");
}

#[test]
fn local_function_parameters_are_one_group() {
    let text = "f : Int -> Int\nf n =\n  let go a a = a\n  go n n";
    assert_eq!(
        diagnostics(text),
        vec!["E1017 3:12 `a` is bound more than once"]
    );
}

#[test]
fn once_arrows_are_lowered_and_printed() {
    let text = "data Task =\n  | Task (once Unit -> <IO> Unit)\n\nrun : (once Unit -> <IO> Unit) -> <IO> Unit\nrun f = f ()";
    insta::assert_snapshot!(lower_text(text), @"
    data Task
      | Task (once Unit -> <IO> Unit)
    run : (once Unit -> <IO> Unit) -> <IO> Unit
    run f#0 = (f#0 ())
    ");
}

#[test]
fn the_outermost_arrow_of_a_declaration_cannot_be_once() {
    let text = "f : once Int -> Int\nf x = x\n\neffect E where\n  op : once Unit -> Unit";
    assert_eq!(
        diagnostics(text),
        [
            "E1050 1:5 the outermost arrow of `f` cannot be `once`",
            "E1050 5:8 the outermost arrow of `op` cannot be `once`",
        ]
    );
}

fn local_groups(text: &str) -> Vec<String> {
    let lowered = eml_test_support::lower(text);
    let program = &lowered.program;
    let module = &program.modules[program.entry.unwrap()];
    let (_, body) = module.bodies.iter().next().expect("one function body");
    body.local_groups
        .iter()
        .map(|group| {
            let names: Vec<&str> = group
                .members
                .iter()
                .map(|&local| body.locals[local].name.as_str())
                .collect();
            let recursive = if group.recursive {
                "recursive"
            } else {
                "plain"
            };
            format!("{} {recursive}", names.join(","))
        })
        .collect()
}

#[test]
fn an_and_binding_sees_the_later_function() {
    let text = "main : Unit -> Int\nmain () =\n  let f x = g x\n  and g y = y\n  f 1";
    insta::assert_snapshot!(lower_text(text), @"
    main : Unit -> Int
    main () = {
      let f#0 x#2 = (g#1 x#2)
      let g#1 y#3 = y#3
      (f#0 1)
    }
    ");
    let text = "main : Unit -> Int\nmain () = let f x = g x and g y = y in f 1";
    assert_eq!(diagnostics(text), Vec::<String>::new());
}

#[test]
fn a_let_without_and_keeps_sequential_scope() {
    let text = "main : Unit -> Int\nmain () =\n  let f x = g x\n  let g y = y\n  f 1";
    assert_eq!(
        diagnostics(text),
        vec!["E1001 3:13 cannot find value `g`".to_string()]
    );
    let text = "main : Unit -> Int\nmain () =\n  let f x = 1\n  let f x = f x\n  f 1";
    assert_eq!(diagnostics(text), Vec::<String>::new());
}

#[test]
fn a_duplicate_name_in_an_and_group_is_e1017() {
    let text = "main : Unit -> Int\nmain () =\n  let f x = 1\n  and f y = 2\n  f 1";
    assert_eq!(
        diagnostics(text),
        vec!["E1017 4:7 `f` is bound more than once".to_string()]
    );
}

#[test]
fn local_groups_record_recursion() {
    let rec = |body: &str| local_groups(&format!("main : Unit -> Int\nmain () =\n{body}\n  1"));
    assert_eq!(
        rec("  let f x = g x\n  and g y = f y"),
        vec!["f,g recursive"]
    );
    assert_eq!(rec("  let f x = 1\n  and g y = 2"), vec!["f,g plain"]);
    assert_eq!(rec("  let go n = go n"), vec!["go recursive"]);
    assert_eq!(rec("  let h x = x"), vec!["h plain"]);
    assert_eq!(
        rec("  let f x =\n    let g y = y\n    g x\n  and h z = z"),
        vec!["f,h plain", "g plain"]
    );
}

const ABSTRACT_LIB: &str = "pub abstract data Handle a = | Handle Int\n\npub make : Int -> Handle a\nmake n = Handle n\n\npub get : Handle a -> Int\nget (Handle n) = n";

#[test]
fn an_abstract_constructor_is_hidden_outside_its_module() {
    // 作る式とパターンの2か所。宣言したモジュールの中の `Handle` は誤りにならない
    let entry = "import Lib\n\nf : Unit -> Int\nf () =\n  let Lib.Handle n = Lib.make 1\n  Lib.get (Lib.Handle n)";
    insta::assert_snapshot!(module_report(entry, &[("Lib.em", ABSTRACT_LIB)]), @"
    E1058 test.em 5:7 constructor `Handle` of the abstract type `Handle` is not visible outside `Lib`
      test.em 5:7 hidden by `abstract`
      Lib.em 1:32 declared here
    E1058 test.em 6:12 constructor `Handle` of the abstract type `Handle` is not visible outside `Lib`
      test.em 6:12 hidden by `abstract`
      Lib.em 1:32 declared here
    ");
}

#[test]
fn an_abstract_import_takes_only_the_type() {
    // `(..)` に1つだけ出し、型の名前は取り込む
    let entry = "import Lib (Handle(..))\n\nf : Handle Int -> Int\nf h = Lib.get h";
    insta::assert_snapshot!(module_report(entry, &[("Lib.em", ABSTRACT_LIB)]), @"
    E1058 test.em 1:19 `Handle(..)` imports no constructor: `Handle` is abstract
      test.em 1:19 hidden by `abstract`
      help: write `Handle`
    ");
}

#[test]
fn an_abstract_operation_is_hidden_outside_its_module() {
    let lib = "pub abstract effect Ping where\n  ping : Unit -> Int\n\npub twice : Unit -> <Ping> Int\ntwice () = ping () + ping ()\n\npub answer : (Unit -> <Ping> Int) -> Int\nanswer f =\n  handle f () with\n    | ctl ping () k -> k 21\n    | return x -> x";
    let entry = "import Lib\n\nf : Unit -> Int\nf () =\n  let n = handle Lib.twice () with\n    | ctl Lib.ping () k -> k 0\n    | return x -> x\n  n + Lib.answer (fn () -> Lib.ping ())";
    insta::assert_snapshot!(module_report(entry, &[("Lib.em", lib)]), @"
    E1058 test.em 6:11 operation `ping` of the abstract effect `Ping` is not visible outside `Lib`
      test.em 6:11 hidden by `abstract`
      Lib.em 2:3 declared here
    E1058 test.em 8:28 operation `ping` of the abstract effect `Ping` is not visible outside `Lib`
      test.em 8:28 hidden by `abstract`
      Lib.em 2:3 declared here
    ");
    // 同じモジュールでは誤りにならない
    assert_eq!(
        module_codes("import Lib\n\nf : Int\nf = 1", &[("Lib.em", lib)]),
        Vec::<String>::new()
    );
}

#[test]
fn an_abstract_constructor_field_may_use_a_private_type() {
    let text = "data Secret = | S\n\npub abstract data Sealed = | Sealed Secret\n\npub abstract data Pair = | Pair { left : Secret, right : Int }";
    assert_eq!(diagnostics(text), Vec::<String>::new());
}

#[test]
fn an_abstract_operation_named_in_an_import_list_is_hidden() {
    let lib = "pub abstract effect Ping where\n  ping : Unit -> Int";
    let entry = "import Lib (ping)\n\nf : Unit -> <Lib.Ping> Int\nf () = ping ()";
    // 並びの位置に1つだけ出し、本体の `ping` には重ねない
    insta::assert_snapshot!(module_report(entry, &[("Lib.em", lib)]), @"
    E1058 test.em 1:13 operation `ping` of the abstract effect `Ping` is not visible outside `Lib`
      test.em 1:13 hidden by `abstract`
      Lib.em 2:3 declared here
    ");
    // 標準ライブラリの抽象エフェクトの操作も、「定義がない」とせず E1058 にする
    let std = [
        ("Prelude.em", eml_hir::STD_PRELUDE_SOURCE),
        eml_test_support::std_module("Fs.em"),
        eml_test_support::std_module("FileIn.em"),
        eml_test_support::std_module("FileOut.em"),
        eml_test_support::std_module("String.em"),
        eml_test_support::std_module("Bytes.em"),
        eml_test_support::std_module("List.em"),
        eml_test_support::std_module("Char.em"),
        eml_test_support::std_module("Byte.em"),
        eml_test_support::std_module("Iter.em"),
        eml_test_support::std_module("Yield.em"),
        ("Ping.em", lib),
    ];
    let lowered = eml_test_support::lower(eml_test_support::with_std(
        eml_hir::CORE,
        &std,
        "import std.Ping (ping)",
    ));
    insta::assert_snapshot!(
        eml_test_support::full_with_paths(lowered.files(), &lowered.diagnostics),
        @"
    E1058 test.em 1:18 operation `ping` of the abstract effect `Ping` is not visible outside `std.Ping`
      test.em 1:18 hidden by `abstract`
      <std>/Ping.em 2:3 declared here
    "
    );
}
