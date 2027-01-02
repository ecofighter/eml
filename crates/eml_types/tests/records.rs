//! レコードの作る式とパターンの型検査 (docs/spec/types.md の「フィールドの解決」)。

use eml_test_support::{check, full};

fn diagnostics(text: &str) -> String {
    let checked = check(text);
    full(checked.files(), &checked.diagnostics)
}

#[test]
fn a_field_mismatch_names_the_field() {
    let text = "data P = | P { name : String, age : Int }\n\nf : Unit -> P\nf () = P { name = 3, age = 1 }";
    insta::assert_snapshot!(diagnostics(text), @"
    E2001 4:19 mismatched types
      4:19 expected `String`, found `Int`
      1:16 field `name` of `P`
    ");
}

#[test]
fn an_omitted_linear_field_is_discarded() {
    let text = "import std.FileIn\ndata Job = | Job { name : String, log : FileIn.FileIn }\n\nf : Job -> String\nf j = match j with\n  | Job { name } -> name";
    insta::assert_snapshot!(diagnostics(text), @"
    E3004 6:5 the field `log` is discarded, but it holds a linear value
      6:5 this pattern leaves out `log`
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: bind `log` in the pattern and pass it to `drop`
    ");
}

#[test]
fn construction_instantiates_type_arguments() {
    let text = "data Box a = | Box { item : a, count : Int }\n\nf : Unit -> Box String\nf () = Box { count = 1, item = \"a\" }\n\ng : Box String -> String\ng b = match b with\n  | Box { item } -> item";
    assert_eq!(diagnostics(text), "");
}

const PERSON: &str = "data Person = | Person { name : String, age : Int }\n\n";

#[test]
fn projection_and_update_resolve_by_type() {
    let text = format!(
        "{PERSON}f : Person -> <Panic> (String, Person)\nf p = (p.name, {{ p | age = p.age + 1 }})"
    );
    assert_eq!(diagnostics(&text), "");
}

#[test]
fn projection_needs_a_known_type() {
    let text = format!("{PERSON}f : Unit -> Int\nf () =\n  let g = fn p -> p.age\n  0");
    insta::assert_snapshot!(diagnostics(&text), @"
    E2013 5:19 the type of this value must be known to access its field `age`
      5:19 the type of this value is not known here
      help: annotate the type of the parameter, as in `fn (p : T) -> …`
    ");
}

#[test]
fn no_such_field() {
    let text = "data S = | A { x : Int } | B { x : Int }\n\nf : S -> Int\nf s = s.x\n\ng : (Int, Int) -> Int\ng t = t.2\n\nh : Int -> Int\nh n = n.x";
    insta::assert_snapshot!(diagnostics(text), @"
    E2014 4:9 no field `x` on type `S`
      4:9 unknown field
      note: `S` has more than one constructor
      help: take the value apart with `match`
    E2014 7:9 no field `2` on type `(Int, Int)`
      7:9 unknown field
      help: the elements of this tuple are numbered from `0` to `1`
    E2014 10:9 no field `x` on type `Int`
      10:9 unknown field
    ");
}

/// 名前は10個まで並べる (docs/implementation/diagnostics.mdの「表示」)。
#[test]
fn the_fields_of_a_wide_record_are_listed_up_to_the_limit() {
    let fields: Vec<String> = (0..12).map(|i| format!("a{i} : Int")).collect();
    let text = format!(
        "data R = | R {{ {} }}\n\nf : R -> Int\nf r = r.x",
        fields.join(", ")
    );
    insta::assert_snapshot!(diagnostics(&text), @"
    E2014 4:9 no field `x` on type `R`
      4:9 unknown field
      help: the fields are `a0`, `a1`, `a2`, `a3`, `a4`, `a5`, `a6`, `a7`, `a8`, `a9`, and 2 more
    ");
}

#[test]
fn same_field_name_in_two_records() {
    let text = "data A = | A { id : Int }\ndata B = | B { id : String }\n\nf : A -> B -> (Int, String)\nf a b = (a.id, b.id)";
    assert_eq!(diagnostics(text), "");
}

#[test]
fn projection_and_update_discard_linear_fields() {
    let text = "import std.FileIn\ndata Job = | Job { name : String, log : FileIn.FileIn }\n\nf : Job -> String\nf j = j.name\n\ng : Job -> FileIn.FileIn -> Job\ng j f = { j | log = f }";
    insta::assert_snapshot!(diagnostics(text), @"
    E3004 5:7 the field `log` is discarded, but it holds a linear value
      5:7 this projection leaves the field `log` behind
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: take the value apart with a record pattern and pass `log` to `drop`
    E3004 8:9 the old value of the field `log` is discarded, but it holds a linear value
      8:9 this update overwrites `log`
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: take the old `log` out with a record pattern and pass it to `drop`
    ");
}

#[test]
fn a_generic_projection_constrains_the_other_fields() {
    let text = "data Box a = | Box { x : a, y : a }\n\nf : Box a -> a\nf b = b.x";
    insta::assert_snapshot!(crate::common::kinds(text, "f"), @"  kinds: a <= Unr");
}

#[test]
fn a_generic_projection_refuses_a_linear_field_at_the_caller() {
    // 射影が捨てる型変数のフィールドは`Unr`なので、線形な値で具体化する呼び出しが断られる。Core IRの射影は読む
    // フィールドだけを束縛し、ほかのフィールドが`Unr`であることをこの検査に頼る(docs/spec/core-ir.mdの「変換の規則」)
    let text = "import std.FileIn\ndata Box a = | Box { x : a, y : String }\n\nsecond : Box a -> String\nsecond b = b.y\n\nmain : Unit -> <IO> Unit\nmain () = println (second (Box { x = FileIn.open \"a.txt\", y = \"s\" }))";
    insta::assert_snapshot!(diagnostics(text), @"
    E3001 8:20 a linear value is passed to `second`, which may use it more than once or not at all
      8:20 `second` is used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn a_generic_tuple_projection_refuses_a_linear_element_at_the_caller() {
    // タプルの射影が捨てる型変数の要素も`Unr`である
    let text = "import std.FileIn\n\npick : (a, b, String) -> b\npick t = t.1\n\nmain : Unit -> <IO> Unit\nmain () = println (pick (FileIn.open \"a.txt\", \"s\", \"t\"))";
    insta::assert_snapshot!(diagnostics(text), @"
    E3001 7:20 a linear value is passed to `pick`, which may use it more than once or not at all
      7:20 `pick` is used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn projections_instantiate_type_arguments_and_index_tuples() {
    let text = "data Box a = | Box { item : a, count : Int }\n\nf : Box String -> String\nf b = b.item\n\ng : (Int, String) -> String\ng t = t.1\n\nh : ((Int, Bool), Int) -> Bool\nh t = t.0.1";
    assert_eq!(diagnostics(text), "");
}

#[test]
fn an_unknown_type_that_is_not_a_lambda_parameter_asks_for_an_annotation() {
    let text = format!(
        "{PERSON}f : Unit -> Int\nf () =\n  let g = fn p ->\n    let q = p\n    q.age\n  0"
    );
    insta::assert_snapshot!(diagnostics(&text), @"
    E2013 7:5 the type of this value must be known to access its field `age`
      7:5 the type of this value is not known here
      help: annotate the type of the value, as in `(q : T)`
    ");
}

#[test]
fn fields_that_the_type_does_not_have() {
    let text = format!(
        "{PERSON}f : (Int, Int) -> Int\nf t = t.name\n\ng : Person -> Int\ng p = p.0\n\nh : a -> Int\nh x = x.y\n\nk : (Int -> Int) -> Int\nk f = f.y"
    );
    insta::assert_snapshot!(diagnostics(&text), @"
    E2014 4:9 no field `name` on type `(Int, Int)`
      4:9 unknown field
      help: the elements of this tuple are numbered from `0` to `1`
    E2014 7:9 no field `0` on type `Person`
      7:9 unknown field
      help: the fields are `name` and `age`
    E2014 10:9 no field `y` on type `a`
      10:9 unknown field
    E2014 13:9 no field `y` on type `Int -> Int`
      13:9 unknown field
    ");
}

#[test]
fn unit_has_no_fields() {
    // `Unit` は要素のないタプルなので、番号の範囲を示す help を作れない
    let text = "f : Unit -> Int\nf u = u.0\n\ng : Unit -> Int\ng u = u.name\n\nh : Unit -> Unit\nh u = { u | x = 1 }";
    insta::assert_snapshot!(diagnostics(text), @"
    E2014 2:9 no field `0` on type `Unit`
      2:9 unknown field
      help: `Unit` has no fields
    E2014 5:9 no field `name` on type `Unit`
      5:9 unknown field
      help: `Unit` has no fields
    E2014 8:13 no field `x` on type `Unit`
      8:13 unknown field
      help: `Unit` has no fields
    ");
}

#[test]
fn update_errors() {
    let text = format!(
        "{PERSON}f : (Int, Int) -> (Int, Int)\nf t = {{ t | x = 1 }}\n\ng : Person -> Person\ng p = {{ p | nick = \"a\" }}\n\nh : Person -> Person\nh p = {{ p | age = \"old\" }}"
    );
    insta::assert_snapshot!(diagnostics(&text), @"
    E2014 4:13 no field `x` on type `(Int, Int)`
      4:13 unknown field
      help: a tuple cannot be updated; build a new tuple instead
    E2014 7:13 no field `nick` on type `Person`
      7:13 unknown field
      help: the fields are `name` and `age`
    E2001 10:19 mismatched types
      10:19 expected `Int`, found `String`
      1:41 field `age` of `Person`
    ");
}

#[test]
fn a_projection_in_a_section_discards_without_help() {
    let text = "import std.FileIn\ndata Job = | Job { name : String, log : FileIn.FileIn }\n\napply : (Job -> String) -> Job -> String\napply f j = f j\n\nf : Job -> String\nf j = apply (.name) j";
    insta::assert_snapshot!(diagnostics(text), @"
    E3004 8:13 the field `log` is discarded, but it holds a linear value
      8:13 this projection leaves the field `log` behind
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    ");
}

#[test]
fn a_projection_uses_its_base_once() {
    let text = "import std.FileIn\ndata Job = | Job { name : String, log : FileIn.FileIn }\n\nf : Job -> (String, String)\nf j = (j.name, j.name)";
    insta::assert_snapshot!(diagnostics(text), @"
    E3004 5:8 the field `log` is discarded, but it holds a linear value
      5:8 this projection leaves the field `log` behind
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: take the value apart with a record pattern and pass `log` to `drop`
    E3002 5:16 `j` must be used exactly once, but it is used more than once
      5:16 used again here
      5:8 first used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    E3004 5:16 the field `log` is discarded, but it holds a linear value
      5:16 this projection leaves the field `log` behind
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: take the value apart with a record pattern and pass `log` to `drop`
    ");
}

const PEOPLE: &str = "data Person = | Person { name : String, age : Int }\n\nmap : (a -> <e> b) -> List a -> <e> List b\nmap f xs = match xs with\n  | [] -> []\n  | x :: rest -> f x :: map f rest\n\n";

#[test]
fn lambda_arguments_are_checked_after_the_others() {
    for body in [
        "map (.name) people",
        "map (fn p -> p.name) people",
        "people |> map (.name)",
        "map (fn p -> p.name ++ \"!\") people",
    ] {
        let text = format!("{PEOPLE}f : List Person -> List String\nf people = {body}");
        assert_eq!(diagnostics(&text), "", "{body}");
    }
    let text = format!("{PEOPLE}f : List Int -> <Panic> List Int\nf xs = map (+ 1) xs");
    assert_eq!(diagnostics(&text), "");
}

#[test]
fn diagnostics_without_record_lambdas_do_not_change() {
    let konst = "konst : a -> b -> a\nkonst x _ = x\n\nf : Unit -> Int\nf () = konst 1 2 3";
    assert!(
        diagnostics(konst).contains("takes 2 arguments but 3 were given"),
        "{}",
        diagnostics(konst)
    );
    let apply = "apply : (a -> b) -> a -> b\napply f x = f x\n\nf : Unit -> Int\nf () = apply (fn x -> x) 1 2";
    assert!(
        diagnostics(apply).contains("takes 2 arguments but 3 were given"),
        "{}",
        diagnostics(apply)
    );
    let nested = "konst : a -> b -> a\nkonst x _ = x\n\nsame : a -> a -> a -> Int\nsame _ _ _ = 0\n\nf : Unit -> Int\nf () = same (konst 1 2 3) \"x\" 1";
    insta::assert_snapshot!(diagnostics(nested), @"
    E2001 8:24 `konst` takes 2 arguments but 3 were given
      8:24 unexpected argument
    ");
}

#[test]
fn an_arity_error_keeps_the_errors_inside_a_postponed_lambda() {
    let text =
        "g : (Int -> Int) -> Int\ng h = h 1\n\nf : Unit -> Int\nf () = g (fn x -> x ++ \"\") 2";
    insta::assert_snapshot!(diagnostics(text), @"
    E2001 5:19 mismatched types
      5:19 expected `String`, found `Int`
      5:21 argument 1 of `++`
    E2001 5:19 mismatched types
      5:19 expected `Int`, found `String`
      note: the body of a lambda must have the return type the lambda is expected to have
    E2001 5:28 `g` takes 1 argument but 2 were given
      5:28 unexpected argument
    ");
}

#[test]
fn a_typo_in_the_callee_does_not_cascade_into_the_lambda() {
    let text =
        format!("{PEOPLE}f : List Person -> List String\nf people = mapp (fn p -> p.name) people");
    let shown = diagnostics(&text);
    assert!(shown.starts_with("E1001"), "{shown}");
    assert!(!shown.contains("E2013"), "{shown}");
}

#[test]
fn use_blocks_keep_their_diagnostics() {
    let text = "with_x : (Int -> String) -> String\nwith_x k = k 1\n\nf : Unit -> String\nf () =\n  use x <- with_x\n  x";
    insta::assert_snapshot!(diagnostics(text), @"
    E2001 7:3 mismatched types
      7:3 expected `String`, found `Int`
      note: the body of a lambda must have the return type the lambda is expected to have
    ");
    let generic = "with_x : (Int -> a) -> a\nwith_x k = k 1\n\nf : Unit -> String\nf () =\n  use x <- with_x\n  x";
    insta::assert_snapshot!(diagnostics(generic), @"
    E2001 6:3 mismatched types
      6:3 expected `String`, found `Int`
      4:5 expected because of the signature of `f`
    ");
}

#[test]
fn a_type_without_constructors_adds_no_field_error() {
    // `=` のない `data` は E1025 を報告済みなので、射影と更新に E2014 を重ねない
    let text = "data V\n\nf : V -> Int\nf v = v.x\n\ng : V -> V\ng v = { v | x = 1 }";
    insta::assert_snapshot!(diagnostics(text), @"
    E1025 1:6 `V` has no constructors
      1:6 add constructors after `=`, as in `= | A | B`
    ");
}

#[test]
fn an_update_of_a_type_without_fields_is_reported_once() {
    let text = format!(
        "{PERSON}data Shape = | Circle {{ r : Int }} | Square {{ r : Int }}\n\nf : (Int, Int) -> (Int, Int)\nf t = {{ t | x = 1, y = 2 }}\n\ng : Shape -> Shape\ng s = {{ s | r = 1, q = 2 }}\n\nh : Unit -> Unit\nh u = {{ u | a = 1, b = 2 }}\n\nk : Person -> Person\nk p = {{ p | nick = \"a\", age = 1, alias = \"b\" }}"
    );
    insta::assert_snapshot!(diagnostics(&text), @"
    E2014 6:13 no field `x` on type `(Int, Int)`
      6:13 unknown field
      help: a tuple cannot be updated; build a new tuple instead
    E2014 9:13 no field `r` on type `Shape`
      9:13 unknown field
      note: `Shape` has more than one constructor
      help: take the value apart with `match`
    E2014 12:13 no field `a` on type `Unit`
      12:13 unknown field
      help: `Unit` has no fields
    E2014 15:13 no field `nick` on type `Person`
      15:13 unknown field
      help: the fields are `name` and `age`
    E2014 15:34 no field `alias` on type `Person`
      15:34 unknown field
      help: the fields are `name` and `age`
    ");
}

#[test]
fn a_pattern_field_without_its_pattern_binds_nothing() {
    let text = "import std.FileIn\ndata Job = | Job { name : String, log : FileIn.FileIn }\n\nf : Job -> String\nf j = match j with\n  | Job { log = , name } -> name";
    insta::assert_snapshot!(diagnostics(text), @"
    E0011 6:17 expected a pattern
      6:17 found `,`
    ");
}

#[test]
fn an_abstract_field_is_hidden_outside_its_module() {
    // 射影に1つ、2つのフィールドの更新に1つ。help に宣言したフィールドの名前を出さない
    let lib = "pub abstract data Config = | Config { name : String, size : Int }\n\npub config : String -> Config\nconfig n = Config { name = n, size = 1 }\n\npub name_of : Config -> String\nname_of c = c.name";
    let entry = "import Lib\n\nf : Unit -> String\nf () =\n  let c = Lib.config \"a\"\n  let s = c.name\n  let d = { c | name = \"x\", size = 2 }\n  s ++ Lib.name_of d";
    let checked = check(eml_test_support::with_modules(entry, &[("Lib.em", lib)]));
    let report = eml_test_support::full_with_paths(checked.files(), &checked.diagnostics);
    assert!(!report.contains("help"), "{report}");
    insta::assert_snapshot!(report, @"
    E2021 test.em 6:13 field `name` of the abstract type `Config` is not visible outside `Lib`
      test.em 6:13 hidden by `abstract`
    E2021 test.em 7:17 the fields of the abstract type `Config` cannot be updated outside `Lib`
      test.em 7:17 hidden by `abstract`
    ");
}

#[test]
fn every_projection_of_a_tuple_discards_its_linear_elements() {
    // 同じタプルの型の2つの射影が、それぞれ線形な要素を報告する。`Unr`の要素は報告しない
    let text = "import std.FileIn\nf : (String, FileIn.FileIn, String) -> (String, String)\nf t = (t.0, t.2)";
    insta::assert_snapshot!(diagnostics(text), @"
    E3004 3:8 the element `1` is discarded, but it holds a linear value
      3:8 this projection leaves the element `1` behind
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: take the tuple apart with a pattern and pass element `1` to `drop`
    E3002 3:13 `t` must be used exactly once, but it is used more than once
      3:13 used again here
      3:8 first used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    E3004 3:13 the element `1` is discarded, but it holds a linear value
      3:13 this projection leaves the element `1` behind
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: take the tuple apart with a pattern and pass element `1` to `drop`
    ");
}

#[test]
fn a_tuple_projection_whose_value_type_is_cut_reports_only_the_cycle() {
    // `Box`の鎖が出現の検査の予算より深いので、束縛は本体の終わりまで先送りになり、閉路の切りが`if`の型を`Error`に
    // する。射影は読んだタプルの型から要素を列挙するので、値の型が`Error`になっても止まらない
    let mut text = "data Box a = | Box a\n\nmain : Unit -> <IO> Unit\nmain () =\n  let h = fn x ->\n    let t0 = Box x\n".to_string();
    for k in 1..=40 {
        text.push_str(&format!("    let t{k} = Box t{}\n", k - 1));
    }
    text.push_str("    let p = (if True then x else (0, t40)).0\n    0\n  println \"ok\"");
    insta::assert_snapshot!(diagnostics(&text), @"
    E2005 47:34 this expression would have an infinite type
      47:34 infinite type
    ");
}

#[test]
fn every_projection_of_a_record_discards_its_linear_fields() {
    // 同じレコードの型の2つの射影が、それぞれ線形なフィールドを報告する。`Unr`のフィールドは報告しない
    let text = "import std.FileOut\ndata Job = | Job { name : String, log : FileOut.FileOut, id : Int }\n\nf : Job -> (String, Int)\nf j = (j.name, j.id)";
    insta::assert_snapshot!(diagnostics(text), @"
    E3004 5:8 the field `log` is discarded, but it holds a linear value
      5:8 this projection leaves the field `log` behind
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: take the value apart with a record pattern and pass `log` to `drop`
    E3002 5:16 `j` must be used exactly once, but it is used more than once
      5:16 used again here
      5:8 first used here
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
    E3004 5:16 the field `log` is discarded, but it holds a linear value
      5:16 this projection leaves the field `log` behind
      note: linear values, such as files, the continuation of a `once` operation and closures that capture one, must be used exactly once
      help: take the value apart with a record pattern and pass `log` to `drop`
    ");
}

#[test]
fn an_update_after_a_projection_of_the_same_value_checks_against_its_field_type() {
    // 更新は、前の射影が具体化したフィールドの型を読む
    let text = "data Box a = | Box { x : a, y : List a }\n\nf : Box a -> Box a\nf b =\n  let n = b.y\n  { b | x = n }";
    insta::assert_snapshot!(diagnostics(text), @"
    E2001 6:13 mismatched types
      6:13 expected `a`, found `List a`
      1:22 field `x` of `Box`
    ");
}

#[test]
fn a_record_projection_whose_value_type_is_cut_reports_only_the_cycle() {
    // 射影と更新の値の型が閉路の切りで`Error`になっても、使用回数のパスは覚えたフィールドの型を読む
    let mut text = "data Box a = | Box a\ndata P a = | P { a : Int, b : a }\n\nmain : Unit -> <IO> Unit\nmain () =\n  let h = fn x ->\n    let t0 = Box x\n".to_string();
    for k in 1..=40 {
        text.push_str(&format!("    let t{k} = Box t{}\n", k - 1));
    }
    for tail in [".a", ".b"] {
        text.push_str(&format!(
            "    let p{} = (if True then x else P {{ a = 0, b = t40 }}){tail}\n",
            &tail[1..]
        ));
    }
    text.push_str("    let r = { (if True then x else P { a = 0, b = t40 }) | a = 1 }\n    0\n  println \"ok\"");
    insta::assert_snapshot!(diagnostics(&text), @"
    E2005 48:35 this expression would have an infinite type
      48:35 infinite type
    ");
}

#[test]
fn projections_and_updates_of_one_record_type_constrain_the_fields_they_discard() {
    let text = "data Box a b = | Box { x : a, y : b, z : List a, w : (a, b) }\n\nfx : Box a b -> a\nfx p = p.x\n\nfy : Box a b -> b\nfy p = p.y\n\nfz : Box a b -> List a\nfz p = p.z\n\nup : Box a b -> a -> Box a b\nup p v = { p | x = v }\n\nup2 : Box a b -> b -> Box a b\nup2 p v = { p | y = v, w = (p.x, v) }\n\npick : Box a b -> Bool -> a\npick p c = if c then p.x else p.x";
    let kinds: Vec<String> = ["fx", "fy", "fz", "up", "up2", "pick"]
        .iter()
        .map(|function| {
            format!(
                "{function}: {}",
                crate::common::kinds(text, function).trim_start()
            )
        })
        .collect();
    insta::assert_snapshot!(kinds.join("\n"), @"
    fx: kinds: a <= Unr, b <= Unr
    fy: kinds: a <= Unr, b <= Unr
    fz: kinds: a <= Unr, b <= Unr
    up: kinds: a <= Unr
    up2: kinds: a <= Unr, b <= Unr
    pick: kinds: a <= Unr, b <= Unr
    ");
}

// 型の検査は、レコードの型の節点ごとにフィールドの型を一度だけ具体化して使い回す。次の5つは、その型が範囲の外へ
// 出る道にならないことを確かめる。どれも、範囲をまたいで同じ節点の射影か更新がある(docs/spec/types.mdの
// 「範囲の外へ出る閉包」)

#[test]
fn a_record_projected_inside_finish_and_again_outside_keeps_its_region_inside() {
    let text = "import std.Arena (NewArena (..), finish, ref, get)\ndata Box a = | Box { v : Option a, w : Int }\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let b = Box { v = None, w = 1 }\n  let n = (let New own = Arena.new () in finish own (fn rg ->\n    let r = ref rg 1\n    let x = if True then b.v else Some r\n    let y = match x with\n      | Some q -> get q\n      | None -> 0\n    y + b.w))\n  let z = b.v\n  println (show n)";
    insta::assert_snapshot!(diagnostics(text), @"
    E2024 9:35 a value of the region `h1` can escape the pattern that opened it
      9:35 here the type of `b` comes to mention `h1`
      6:7 `b` is bound outside the scope of this pattern
      7:16 the region `h1` is opened here
      note: `New` hides its region, and each pattern that opens it gives the region a new name; a type that mentions `h1` must not outlive the variables of the pattern
      help: return it together with its `Arena`, in a `data` that hides the region
    ");
}

#[test]
fn a_record_projected_outside_finish_and_updated_inside_keeps_its_region_inside() {
    let text = "import std.Arena (NewArena (..), finish, ref, get)\ndata Box a = | Box { v : Option a, w : Int }\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let b = Box { v = None, w = 1 }\n  let z = b.w\n  let n = (let New own = Arena.new () in finish own (fn rg ->\n    let r = ref rg 1\n    let y = match b.v with\n      | Some q -> get q\n      | None -> 0\n    let c = { b | v = Some r }\n    y + b.w))\n  let z2 = b.v\n  println (show n)";
    insta::assert_snapshot!(diagnostics(text), @"
    E2024 13:23 a value of the region `h1` can escape the pattern that opened it
      13:23 here the type of `b` comes to mention `h1`
      6:7 `b` is bound outside the scope of this pattern
      8:16 the region `h1` is opened here
      note: `New` hides its region, and each pattern that opens it gives the region a new name; a type that mentions `h1` must not outlive the variables of the pattern
      help: return it together with its `Arena`, in a `data` that hides the region
    ");
}

#[test]
fn a_record_updated_in_an_operation_clause_keeps_the_clause_type_variable_inside() {
    let text = "effect Put where\n  put : a -> Unit\ndata Box a = | Box { v : Option a, w : Int }\n\nbody : Unit -> <Put> Unit\nbody () =\n  put 1\n  put \"s\"\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let b = Box { v = None, w = 1 }\n  handle body () with\n    | fn put x ->\n      let t = b.v\n      let c = { b | v = Some x }\n      let q = if True then b else c\n      ()\n  let z = b.v\n  println \"done\"";
    insta::assert_snapshot!(diagnostics(text), @"
    E2026 16:25 the type variable `a` of the operation `put` can escape its clause
      16:25 here the type of `b` comes to mention `a`
      12:7 `b` is bound outside the clause
      14:5 `a` belongs to this clause of `put`
      note: each `perform` of `put` chooses its own `a`, so a value whose type mentions `a` must stay in the clause that receives it
      help: if every `perform` of `put` uses one type, make `a` a parameter of the effect `Put`
    ");
}

#[test]
fn a_record_updated_in_the_scope_of_a_var_keeps_the_var_inside() {
    let text = "data Box a = | Box { v : a, w : Int }\n\nmain : Unit -> <IO> Unit\nmain () =\n  let b = Box { v = fn () -> 0, w = 1 }\n  let g0 = b.w\n  var x = 1\n  let g = b.v\n  let c = { b | v = fn () -> x }\n  let q = if True then b else c\n  let k = q.v\n  println \"done\"";
    insta::assert_snapshot!(diagnostics(text), @"
    E2019 9:30 a function that uses the variable `x` can escape its scope
      9:30 here an effect row in the type of `b` can hold a function that uses `x`
      5:7 `b` is bound outside the scope
      7:3 the scope of `x` starts here
      note: each run of a `var` statement makes a new variable, so a function that uses one must not outlive its scope
    ");
}

#[test]
fn records_projected_on_both_sides_of_finish_are_accepted() {
    // devビルドでは、誤りのない本体のどの式の型も`check_contained`が範囲の外の定数を探す
    let text = "import std.Arena (NewArena (..), finish, ref, get)\ndata Box a = | Box { v : Option a, w : Int }\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let b = Box { v = Some 1, w = 1 }\n  let n = (let New own = Arena.new () in finish own (fn rg ->\n    let r = ref rg 1\n    let c = Box { v = Some (get r), w = 2 }\n    let d = Box { v = Some r, w = 3 }\n    let t = match d.v with\n      | Some q -> get q + d.w\n      | None -> 0\n    get r + b.w + c.w + t))\n  let c2 = (let New own = Arena.new () in finish own (fn rg ->\n    let r = ref rg 5\n    let c = Box { v = Some (get r), w = 2 }\n    let t = c.w\n    { c | w = t + b.w }))\n  let z = match b.v with\n    | Some k -> k\n    | None -> 0\n  let z2 = match c2.v with\n    | Some k -> k + c2.w\n    | None -> 0\n  println (show (n + z + z2))";
    assert_eq!(diagnostics(text), "");
}
