use eml_hir::ValueItem;
use eml_test_support::{check, short_text};
use eml_types::{Lin, TypeKind};

use crate::common::{check_short, check_text};

#[test]
fn applied_types_are_displayed_with_their_arguments() {
    let text = "data Option a =\n  | None\n  | Some a\n\ndata List a =\n  | Nil\n  | Cons a (List a)\n\nwrap : Int -> Option Int\nwrap n = Some n\n\nkeep : List (Option a) -> List (Option a)\nkeep xs = xs\n\nfuns : Option (Int -> Int) -> Option (Int -> Int)\nfuns f = f";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    wrap : Int -> Main.Option Int
      n@10:6 : Int
    keep : Main.List (Main.Option a) -> Main.List (Main.Option a)
      xs@13:6 : Main.List (Main.Option a)
    funs : Main.Option (poly0 Int -> Int) -> Main.Option (poly1 Int -> Int)
      f@16:6 : Main.Option (poly0 Int -> Int)
    ");
}

#[test]
fn the_kind_of_a_data_type_is_the_kind_of_its_effective_arguments() {
    // `Option a` と再帰する `List a` は `a` の Kind を持つ。関数型のフィールドの矢印は `Unr` なので `Fun a` は `a` に
    // よらず、フィールドのない `Tag a` も `a` によらない
    let text = "data Option a =\n  | None\n  | Some a\n\ndata List a =\n  | Nil\n  | Cons a (List a)\n\ndata Fun a =\n  | Fun (a -> a)\n\ndata Tag a =\n  | Tag\n\nopt : Option a -> (Option a -> Option a -> b) -> b\nopt x g = g x x\n\nlist : List a -> (List a -> List a -> b) -> b\nlist x g = g x x\n\nfun : Fun a -> (Fun a -> Fun a -> b) -> b\nfun x g = g x x\n\ntag : Tag a -> (Tag a -> Tag a -> b) -> b\ntag x g = g x x";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    opt : Main.Option a -> poly1 (poly2 Main.Option a -> poly3 Main.Option a -> b) -> b
      kinds: a <= Unr
      x@16:5 : Main.Option a
      g@16:7 : poly2 Main.Option a -> poly3 Main.Option a -> b
    list : Main.List a -> poly1 (poly2 Main.List a -> poly3 Main.List a -> b) -> b
      kinds: a <= Unr
      x@19:6 : Main.List a
      g@19:8 : poly2 Main.List a -> poly3 Main.List a -> b
    fun : Fun a -> poly1 (poly2 Fun a -> poly3 Fun a -> b) -> b
      x@22:5 : Fun a
      g@22:7 : poly2 Fun a -> poly3 Fun a -> b
    tag : Tag a -> poly1 (poly2 Tag a -> poly3 Tag a -> b) -> b
      x@25:5 : Tag a
      g@25:7 : poly2 Tag a -> poly3 Tag a -> b
    ");
}

#[test]
fn a_constructor_pattern_of_another_type_is_a_mismatch() {
    let text = "data Option a =\n  | None\n  | Some a\n\ndata List a =\n  | Nil\n  | Cons a (List a)\n\nfirst : Option Int -> Int\nfirst o = match o with\n  | Cons x _ -> x\n  | _ -> 0";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    first : Main.Option Int -> Int
      o@10:7 : Main.Option Int
      x@11:10 : {error}
    ---
    E2001 11:5 mismatched types
      11:5 expected `Main.Option Int`, found `Main.List _`
      note: `Cons` is a constructor of `Main.List`
    ");
}

#[test]
fn match_arms_have_one_type() {
    let text = "data Color =\n  | Red\n  | Green\n\nname : Color -> String\nname c = match c with\n  | Red -> \"red\"\n  | Green -> 2\n\nsize : Color -> Int\nsize c =\n  let n = match c with\n    | Red -> 1\n    | Green -> \"two\"\n  n";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    name : Color -> String
      c@6:6 : Color
    size : Color -> Int
      c@11:6 : Color
      n@12:7 : Int
    ---
    E2001 8:14 mismatched types
      8:14 expected `String`, found `Int`
      5:8 expected because of the signature of `name`
    E2001 14:16 mismatched types
      14:16 expected `Int`, found `String`
      13:14 the first arm has this type
    ");
}

#[test]
fn constructors_are_values_and_can_be_partially_applied() {
    let text = "data Option a =\n  | None\n  | Some a\n\ndata Pair a b =\n  | Pair a b\n\napply : (a -> b) -> a -> b\napply f x = f x\n\nboxed : Int -> Option Int\nboxed n = apply Some n\n\npairs : Unit -> Pair Int String\npairs () =\n  let make = Pair 1\n  make \"one\"";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    apply : (poly0 a -> b) -> poly3 a -> b
      f@9:7 : poly0 a -> b
      x@9:9 : a
    boxed : Int -> Main.Option Int
      n@12:7 : Int
    pairs : Unit -> Pair Int String
      make@16:7 : String -> Pair Int String
    ");
}

#[test]
fn match_arms_are_paths_and_discarded_fields_are_unrestricted() {
    // `_` で捨てたフィールドと使わない変数の型は `Unr` になる。`match` の枝は別の経路なので、片方の枝だけで使う `d`
    // も `Unr` になる。各枝で1回ずつ使う `x` は制約を作らない
    let text = "data Option a =\n  | None\n  | Some a\n\ndata Box a =\n  | Box a\n\nskip : Box a -> Int\nskip b = match b with\n  | Box _ -> 1\n\nunused : Box a -> Int\nunused b = match b with\n  | Box x -> 1\n\npick : Option a -> a -> a\npick o d = match o with\n  | Some x -> x\n  | None -> d\n\nsame : Option a -> Option a\nsame o = match o with\n  | Some x -> Some x\n  | None -> None";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    skip : Box a -> Int
      kinds: a <= Unr
      b@9:6 : Box a
    unused : Box a -> Int
      kinds: a <= Unr
      b@13:8 : Box a
      x@14:9 : a
    pick : Main.Option a -> poly1 a -> a
      kinds: a <= Unr
      o@17:6 : Main.Option a
      d@17:8 : a
      x@18:10 : a
    same : Main.Option a -> Main.Option a
      o@22:6 : Main.Option a
      x@23:10 : a
    ");
}

#[test]
fn user_constructors_shadow_the_prelude() {
    // `True` はユーザーの `Answer` のコンストラクタを指す。`||` の脱糖は Prelude の `True` を使うので、条件は `Bool` のまま。名前で引くと `Answer` になり、lang item で引くと `Bool` になる
    let text = "data Answer =\n  | True\n  | No\n\nreply : Bool -> Answer\nreply b = if b || b then True else No";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    reply : Bool -> Answer
      b@6:7 : Bool
    ");
}

#[test]
fn constructors_of_a_duplicate_data_type_do_not_cascade() {
    let text = "data T = | A\n\ndata T = | B\n\nf : T\nf = B";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    f : T
    ---
    E1003 3:6 `T` is defined more than once
      3:6 defined again here
      1:6 first defined here
    ");
}

#[test]
fn a_user_bool_hides_the_prelude_bool() {
    // 同じ名前の別の型は、定義したモジュールの名前で修飾して表示する。条件は lang item の `Bool` を期待し、`True` は
    // ユーザーの `Bool` のコンストラクタを指す
    let text = "data Bool = | False | True\nf : Int -> Int\nf x = if True then x else 0";
    let checked = eml_test_support::check(text);
    assert_eq!(
        eml_test_support::short(checked.files(), &checked.diagnostics),
        ["E2001 3:10 mismatched types"]
    );
    let full = eml_test_support::full(checked.files(), &checked.diagnostics);
    assert!(
        full.contains("expected `core.Prelude.Bool`, found `Main.Bool`"),
        "{full}"
    );
}

#[test]
fn a_user_int_hides_the_prelude_int() {
    // 整数のリテラルは lang item の `Int` の型を持つ。ユーザーの `Int` は名前だけを隠す
    let text = "data Int = | I\nf : Int\nf = 1";
    let checked = eml_test_support::check(text);
    let full = eml_test_support::full(checked.files(), &checked.diagnostics);
    assert!(
        full.contains("expected `Main.Int`, found `core.Prelude.Int`"),
        "{full}"
    );
}

#[test]
fn a_once_field_makes_the_data_linear() {
    let text = "data Task =\n  | Task (once Unit -> Unit)\n\ntwice : Task -> (Task, Task)\ntwice t = (t, t)";
    assert_eq!(
        check_short(text)
            .iter()
            .map(|d| &d[..5])
            .collect::<Vec<_>>(),
        ["E3002"]
    );
}

#[test]
fn a_once_arrow_inside_a_type_argument_makes_the_data_linear() {
    let text =
        "data Q =\n  | Q (Option (once Unit -> Unit))\n\ntwice : Q -> (Q, Q)\ntwice q = (q, q)";
    assert_eq!(
        check_short(text)
            .iter()
            .map(|d| &d[..5])
            .collect::<Vec<_>>(),
        ["E3002"]
    );
}

#[test]
fn a_once_arrow_inside_another_function_does_not_count() {
    let text =
        "data F =\n  | F (Unit -> once Unit -> Unit)\n\ntwice : F -> (F, F)\ntwice f = (f, f)";
    assert_eq!(check_short(text), Vec::<String>::new());
}

#[test]
fn a_lin_declaration_makes_the_type_linear() {
    let text = "data Token : Lin =\n  | Token\n\ndata Pair =\n  | Pair Token Int\n\ntwice : Token -> (Token, Token)\ntwice t = (t, t)\n\nlose : Pair -> Int\nlose _ = 0";
    assert_eq!(
        check_short(text)
            .iter()
            .map(|d| &d[..5])
            .collect::<Vec<_>>(),
        ["E3002", "E3004"]
    );
}

fn codes_of(text: &str) -> Vec<String> {
    check_short(text)
        .iter()
        .map(|d| d[..5].to_string())
        .collect()
}

#[test]
fn array_kind_follows_its_element() {
    let dup = |ty: &str| format!("import std.FileIn\n\nf : {ty} -> ({ty}, {ty})\nf a = (a, a)");
    assert_eq!(codes_of(&dup("Array FileIn.FileIn")), ["E3002"]);
    assert_eq!(codes_of(&dup("Array Int")), Vec::<String>::new());
    assert_eq!(codes_of(&dup("MutArray Int")), ["E3002"]);
}

#[test]
fn array_is_covariant() {
    let pass = |ty: &str| {
        format!(
            "g : {ty} (Unit -> Int) -> Int\ng _ = 0\n\nh : {ty} (once Unit -> Int) -> Int\nh a = g a"
        )
    };
    let list = codes_of(&pass("List"));
    assert_eq!(codes_of(&pass("Array")), list);
    assert_eq!(list, ["E3001"]);

    let accepted = |ty: &str| {
        format!(
            "g : {ty} (once Unit -> Int) -> {ty} (once Unit -> Int)\ng a = a\n\nh : {ty} (Unit -> Int) -> {ty} (once Unit -> Int)\nh a = g a"
        )
    };
    assert_eq!(codes_of(&accepted("Array")), Vec::<String>::new());
}

#[test]
fn a_containers_element_arrow_is_not_widened() {
    // フィールドの矢印は`Unr`に決まる。規則Wは型引数の中を広げないので、`once`の関数を持つ型としては渡せない
    let widen = |ty: &str| {
        format!(
            "import std.Chan\n\ndata Box =\n  | Box ({ty} (Unit -> Int))\n\ng : {ty} (once Unit -> Int) -> {ty} (once Unit -> Int)\ng a = a\n\nh : Box -> {ty} (once Unit -> Int)\nh b = match b with\n  | Box a -> g a"
        )
    };
    assert_eq!(codes_of(&widen("Array")), ["E2001"]);
    assert_eq!(codes_of(&widen("Chan.Chan")), ["E2001"]);
}

/// 資源は、注記`: Lin`ではなくフィールドだけで決まる(docs/spec/types.mdの「資源」)。コンストラクタが1つの型では、フィールドの資源の
/// 結びに等しいので、型が`unr`でなければ`unr`でないフィールドがある。射影、更新、ローカル関数の環境が、元の値の後始末を足さない
/// ことは、これに依る(docs/spec/core-ir.mdの「変換の規則」)。フィールドの型は、フィールドをすべて受ける
/// パターンの変数の型から読む。
#[test]
fn the_resource_of_a_single_constructor_type_is_the_join_of_its_fields() {
    let decls = "data Ghost a =\n  | Ghost Int\n\ndata Under a =\n  | Under Int (a -> Int)\n\ndata Once a =\n  | Once a (once Int -> Int)\n\ndata Job a : Lin =\n  | Job { input : a, name : String }\n\ndata Outer a =\n  | Outer Int (Job (a, Int))\n\ndata Loop a =\n  | Loop a (List (Loop a))";
    let file = "MutArray Int";
    let array = "(MutArray Int)";
    let rows = [
        (
            format!("Ghost {array}"),
            "(Ghost n)",
            "n",
            "Int".to_string(),
            Lin::Unr,
        ),
        (
            format!("Under {array}"),
            "(Under n f)",
            "(n, f)",
            format!("(Int, {file} -> Int)"),
            Lin::Unr,
        ),
        (
            "Once Int".to_string(),
            "(Once x f)",
            "(x, f)",
            "(Int, once Int -> Int)".to_string(),
            Lin::Lin,
        ),
        (
            "Once a".to_string(),
            "(Once x f)",
            "(x, f)",
            "(a, once Int -> Int)".to_string(),
            Lin::Lin,
        ),
        (
            "Job Int".to_string(),
            "(Job { input, name })",
            "(input, name)",
            "(Int, String)".to_string(),
            Lin::Unr,
        ),
        (
            "Job a".to_string(),
            "(Job { input, name })",
            "(input, name)",
            "(a, String)".to_string(),
            Lin::Poly,
        ),
        (
            format!("Job {array}"),
            "(Job { input, name })",
            "(input, name)",
            format!("({file}, String)"),
            Lin::Lin,
        ),
        (
            "Outer Int".to_string(),
            "(Outer n job)",
            "(n, job)",
            "(Int, Job (Int, Int))".to_string(),
            Lin::Unr,
        ),
        (
            format!("Outer {array}"),
            "(Outer n job)",
            "(n, job)",
            format!("(Int, Job ({file}, Int))"),
            Lin::Lin,
        ),
        (
            "Loop a".to_string(),
            "(Loop x rest)",
            "(x, rest)",
            "(a, List (Loop a))".to_string(),
            Lin::Poly,
        ),
        (
            format!("Loop {array}"),
            "(Loop x rest)",
            "(x, rest)",
            format!("({file}, List (Loop {array}))"),
            Lin::Lin,
        ),
        (
            format!("(Int, ({file}, Int))"),
            "(n, (a, m))",
            "(n, a, m)",
            format!("(Int, {file}, Int)"),
            Lin::Lin,
        ),
        (
            "(Int, (String, Int))".to_string(),
            "(n, (a, m))",
            "(n, a, m)",
            "(Int, String, Int)".to_string(),
            Lin::Unr,
        ),
    ];
    for (ty, pattern, fields, result, expected) in rows {
        let checked = check(&format!(
            "{decls}\n\nopen : {ty} -> {result}\nopen {pattern} = {fields}"
        ));
        assert_eq!(
            short_text(checked.files(), &checked.diagnostics),
            "",
            "{ty}"
        );
        let open = checked
            .program
            .functions()
            .find(|(id, def)| {
                checked.program.modules[id.module].name == "Main" && def.name == "open"
            })
            .map(|(id, _)| id)
            .expect("the function `open`");
        let types = &checked.typed.types;
        let TypeKind::Fn { param, .. } =
            types.kind(checked.typed.decls[&ValueItem::Function(open)].ty)
        else {
            panic!("`open` is not a function");
        };
        assert_eq!(types.resource(*param), expected, "{ty}");
        let locals = &checked.typed.bodies[open].locals;
        assert_eq!(locals.iter().count(), fields.split(',').count(), "{ty}");
        let has = |lin| {
            locals
                .iter()
                .any(|(_, &field)| types.resource(field) == lin)
        };
        let join = [Lin::Lin, Lin::Poly]
            .into_iter()
            .find(|&lin| has(lin))
            .unwrap_or(Lin::Unr);
        assert_eq!(join, expected, "the fields of {ty}");
    }
}
