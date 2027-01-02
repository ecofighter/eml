use crate::common::{check_full, check_short, check_text};
use eml_hir::ValueItem;

#[test]
fn signatures_and_local_types() {
    let text = "add : Int -> Int -> <Panic> Int\nadd a b =\n  let sum = a + b\n  sum\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let message = \"sum: \" ++ show (add 1 2)\n  println message";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    add : Int -> poly0 Int -> <Panic> Int
      a@2:5 : Int
      b@2:7 : Int
      sum@3:7 : Int
    main : Unit -> <IO, Panic> Unit
      message@8:7 : String
    ");
}

#[test]
fn argument_mismatch_points_at_the_callee() {
    let text = "f : Int -> Int\nf x = x\n\ng : Unit -> Int\ng () = f \"one\"";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    f : Int -> Int
      x@2:3 : Int
    g : Unit -> Int
    ---
    E2001 5:10 mismatched types
      5:10 expected `Int`, found `String`
      5:8 argument 1 of `f`
    ");
}

#[test]
fn statements_annotations_conditions_and_signatures() {
    let text = "h : Bool -> Int\nh b =\n  1\n  let n : Int = \"x\"\n  if n then 1 else \"two\"";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    h : Bool -> Int
      b@2:3 : Bool
      n@4:7 : Int
    ---
    E2001 3:3 mismatched types
      3:3 expected `Unit`, found `Int`
      note: a statement that is not the last one in a block must have type `Unit`
    E2001 4:17 mismatched types
      4:17 expected `Int`, found `String`
      4:11 expected because of this annotation
    E2001 5:6 mismatched types
      5:6 expected `Bool`, found `Int`
      note: the condition of `if` must have type `Bool`
    E2001 5:20 mismatched types
      5:20 expected `Int`, found `String`
      1:5 expected because of the signature of `h`
    ");
}

#[test]
fn if_without_else_must_be_unit() {
    insta::assert_snapshot!(check_text("k : Bool -> Int\nk b = if b then 1"), @"
    -- Main
    k : Bool -> Int
      b@2:3 : Bool
    ---
    E2001 2:7 mismatched types
      2:7 expected `Int`, found `Unit`
      1:5 expected because of the signature of `k`
    E2001 2:17 mismatched types
      2:17 expected `Unit`, found `Int`
      note: an `if` without `else` must have type `Unit`
    ");
}

#[test]
fn main_type_and_parameter_count() {
    let text = "main : Int -> Int\nmain n = n\n\ntwo : Int -> Int\ntwo a b = a";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    main : Int -> Int
      n@2:6 : Int
    two : Int -> Int
      a@5:5 : Int
      b@5:7 : {error}
    ---
    E2004 1:8 `main` must have type `Unit -> <IO, Panic> Unit`, with either label optional
      1:8 found `Int -> Int`
    E2001 5:7 `two` has 2 parameters but its signature has 1 arrow
      5:7 this parameter has no arrow in the signature
      4:7 the signature
    ");
}

#[test]
fn main_may_perform_nothing() {
    // `main` の row は、`IO` と `Panic` のどちらも省ける (docs/spec/modules.md の「モジュール」)
    assert_eq!(
        check_short("main : Unit -> Unit\nmain () = ()"),
        Vec::<String>::new()
    );
}

#[test]
fn main_may_perform_only_panic() {
    let text = "main : Unit -> <Panic> Unit\nmain () = panic \"stop\"";
    assert_eq!(check_short(text), Vec::<String>::new());
}

#[test]
fn main_may_perform_io_and_panic() {
    let text = "main : Unit -> <IO, Panic> Unit\nmain () = println (show (1 + 2))";
    assert_eq!(check_short(text), Vec::<String>::new());
}

#[test]
fn main_with_a_row_variable_is_rejected() {
    let text = "main : Unit -> <IO | e> Unit\nmain () = println \"x\"";
    assert_eq!(
        check_short(text),
        ["E2004 1:8 `main` must have type `Unit -> <IO, Panic> Unit`, with either label optional"]
    );
}

#[test]
fn main_may_perform_async() {
    // `std.Async`を読み込んだプログラムでは、`main`のrowに`Async`も書ける (docs/spec/modules.md の「モジュール」)
    for row in [
        "<Async>",
        "<IO, Async>",
        "<Panic, Async>",
        "<IO, Panic, Async>",
    ] {
        let text = format!("import std.Async (Async)\n\nmain : Unit -> {row} Unit\nmain () = ()");
        assert_eq!(check_short(&text), Vec::<String>::new(), "{row}");
    }
}

#[test]
fn main_with_async_and_another_effect_is_rejected() {
    let text = "import std.Async (Async)\n\neffect Ask where\n  ask : Unit -> Int\n\nmain : Unit -> <IO, Async, Ask> Unit\nmain () = ()";
    assert_eq!(
        check_short(text),
        [
            "E2004 6:8 `main` must have type `Unit -> <Async, IO, Panic> Unit`, with each label optional"
        ]
    );
}

#[test]
fn main_with_a_repeated_async_is_rejected() {
    // 根のタスクの底は`Async`のhandlerを1つだけかぶせるので、`Async`は1回だけ書ける。重ねた`IO`と`Panic`は
    // 1つにまとまるので、今までどおり書ける (docs/spec/modules.md の「モジュール」)
    let text = "import std.Async (Async)\n\nmain : Unit -> <IO, Async, Async> Unit\nmain () = ()";
    assert_eq!(
        check_short(text),
        [
            "E2004 3:8 `main` must have type `Unit -> <Async, IO, Panic> Unit`, with each label optional"
        ]
    );
    let merged =
        "import std.Async (Async)\n\nmain : Unit -> <IO, IO, Panic, Async> Unit\nmain () = ()";
    assert_eq!(check_short(merged), Vec::<String>::new());
}

#[test]
fn a_second_async_in_main_is_not_suggested() {
    let text = "import std.Async (Async)\n\ntwice : Unit -> <Async, Async> Unit\ntwice () = ()\n\nmain : Unit -> <IO, Async> Unit\nmain () = twice ()";
    insta::assert_snapshot!(check_full(text), @"
    E2002 7:11 `twice` performs `Async`, which the signature of `main` does not allow
      7:11 this call performs `Async`
      6:8 the row of this signature does not include it
    ");
    insta::assert_snapshot!(fix_text(text), @"");
}

#[test]
fn only_the_labels_other_than_a_second_async_are_suggested_for_main() {
    let text = "import std.Async (Async)\n\neffect Ask where\n  ask : Unit -> Int\n\ntwice : Unit -> <Async, Async, Ask> Unit\ntwice () = ()\n\nmain : Unit -> <IO, Async> Unit\nmain () = twice ()";
    insta::assert_snapshot!(check_full(text), @"
    E2002 10:11 `twice` performs `Ask`, `Async`, which the signature of `main` does not allow
      10:11 this call performs `Ask`, `Async`
      9:8 the row of this signature does not include it
      help: add `Ask` to the row of the signature of `main`, as in `-> <Ask> ...`
    ");
    insta::assert_snapshot!(fix_text(text), @r#"
    E2002 10:11 add `Ask` to the signature of `main`
      9:26..9:26 ", Ask"
    "#);
}

#[test]
fn a_main_without_async_is_told_to_add_it() {
    let text =
        "import std.Async (Async)\n\nmain : Unit -> <IO, Panic> Unit\nmain () = Async.yield_now ()";
    insta::assert_snapshot!(check_full(text), @"
    E2002 4:11 `yield_now` performs `Async`, which the signature of `main` does not allow
      4:11 this call performs `Async`
      3:8 the row of this signature does not include it
      help: add `Async` to the row of the signature of `main`, as in `-> <Async> ...`
    ");
    insta::assert_snapshot!(fix_text(text), @r#"
    E2002 4:11 add `Async` to the signature of `main`
      3:26..3:26 ", Async"
    "#);
}

fn fix_text(text: &str) -> String {
    let checked = eml_test_support::check(text);
    eml_test_support::fixes(checked.files(), &checked.diagnostics)
}

#[test]
fn the_e2002_fix_adds_a_row_after_the_arrow() {
    // 書いていない row は、矢印の後ろに足す
    insta::assert_snapshot!(fix_text("inc : Int -> Int\ninc n = n + 1"), @r#"
    E2002 2:9 add `Panic` to the signature of `inc`
      1:14..1:14 "<Panic> "
    "#);
}

#[test]
fn the_e2002_fix_adds_the_label_to_the_row_of_the_body_arrow() {
    // 本体の row は、引数の数だけたどった矢印の row である
    let text = "add : Int -> Int -> <IO> Int\nadd a b =\n  println \"add\"\n  a + b\n\nempty : Int -> <> Int\nempty n = n * 2";
    insta::assert_snapshot!(fix_text(text), @r#"
    E2002 4:3 add `Panic` to the signature of `add`
      1:24..1:24 ", Panic"
    E2002 7:11 add `Panic` to the signature of `empty`
      6:17..6:17 "Panic"
    "#);
}

#[test]
fn the_e2002_fix_puts_the_label_before_the_row_variable() {
    let text = "call : (Unit -> <e> Int) -> <e> Int\ncall f = f () + 1\n\nlog : (Unit -> <IO | e> Int) -> <IO | e> Int\nlog f = f () - 1";
    insta::assert_snapshot!(fix_text(text), @r#"
    E2002 2:10 add `Panic` to the signature of `call`
      1:30..1:30 "Panic | "
    E2002 5:9 add `Panic` to the signature of `log`
      4:36..4:36 ", Panic"
    "#);
}

#[test]
fn the_e2002_fix_is_missing_for_an_effect_with_type_arguments() {
    // 型引数を書けないので fix を付けない。`IO` のように型引数のないエフェクトには付ける
    let text = "effect State s where\n  get : Unit -> s\n\ncount : Unit -> Int\ncount () = get ()\n\nsay : String -> Unit\nsay s = println s";
    insta::assert_snapshot!(fix_text(text), @r#"
    E2002 8:9 add `IO` to the signature of `say`
      7:17..7:17 "<IO> "
    "#);
}

#[test]
fn the_e2002_fix_is_missing_without_an_arrow_of_its_own() {
    // 値は矢印を持たず、メソッドのシグネチャはクラスのものなので、どちらにも fix を付けない
    let text = "width : Int\nwidth = 80 * 2\n\ndata Ratio = | Ratio Int Int\n\ninstance Show Ratio where\n  show r = match r with\n    | Ratio n d -> show (n / d)";
    let checked = eml_test_support::check(text);
    assert_eq!(
        eml_test_support::short(checked.files(), &checked.diagnostics)
            .iter()
            .map(|line| &line[..5])
            .collect::<Vec<_>>(),
        ["E2002", "E2002"]
    );
    assert_eq!(fix_text(text), "");
}

#[test]
fn function_values_and_partial_application() {
    let text = "add : Int -> Int -> <Panic> Int\nadd a b = a + b\n\npartial : Unit -> Int\npartial () =\n  let f = add 1\n  let g = add\n  0\n\ncurried : Int -> Int -> Int\ncurried a = a";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    add : Int -> poly0 Int -> <Panic> Int
      a@2:5 : Int
      b@2:7 : Int
    partial : Unit -> Int
      f@6:7 : Int -> <Panic | _> Int
      g@7:7 : Int -> <_> Int -> <Panic | _> Int
    curried : Int -> poly0 Int -> Int
      a@11:9 : Int
    ---
    E2001 11:13 mismatched types
      11:13 expected `Int -> Int`, found `Int`
      10:11 expected because of the signature of `curried`
    ");
}

#[test]
fn name_errors_do_not_cascade() {
    let text = "f : Int -> <Panic> Int\nf x = g (x + undefined_thing) 1\nb : Bool\nb = 1 < 2 < 3";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    f : Int -> <Panic> Int
      x@2:3 : Int
    b : Bool
    ---
    E1001 2:7 cannot find value `g`
      2:7 not found in this scope
    E1001 2:14 cannot find value `undefined_thing`
      2:14 not found in this scope
    E1006 4:11 `<` and `<` cannot be combined without parentheses
      4:11 use parentheses to group the operators
    ");
}

/// `Error`を通して合った組は類にならないので、`Error`を持たない2つの型の後の違いを報告する。
#[test]
fn an_error_does_not_hide_a_later_mismatch() {
    let text = "f : Bool -> (Int, Int) -> (String, Int) -> Int\nf c b d =\n  let a = (oops, 1)\n  let x = if c then a else b\n  let y = if c then a else d\n  let z = if c then b else d\n  0";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    f : Bool -> poly0 (Int, Int) -> poly1 (String, Int) -> Int
      c@2:3 : Bool
      b@2:5 : (Int, Int)
      d@2:7 : (String, Int)
      a@3:7 : ({error}, Int)
      x@4:7 : ({error}, Int)
      y@5:7 : ({error}, Int)
      z@6:7 : (Int, Int)
    ---
    E1001 3:12 cannot find value `oops`
      3:12 not found in this scope
    E2001 6:28 mismatched types
      6:28 expected `(Int, Int)`, found `(String, Int)`
      6:21 the `then` branch has this type
    ");
}

#[test]
fn too_many_arguments_and_non_functions() {
    let text =
        "one : Int -> Int\none x = x\n\nbad : Unit -> <Panic> Int\nbad () = one 1 2 + True 3";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    one : Int -> Int
      x@2:5 : Int
    bad : Unit -> <Panic> Int
    ---
    E2001 5:16 `one` takes 1 argument but 2 were given
      5:16 unexpected argument
    E2001 5:25 `True` is not a function
      5:25 unexpected argument
    ");
}

#[test]
fn polymorphic_functions_are_instantiated_at_each_use() {
    let text = "id : a -> a\nid x = x\n\nuse_both : Unit -> String\nuse_both () =\n  let n = id 1\n  let s = id \"s\"\n  s";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    id : a -> a
      x@2:4 : a
    use_both : Unit -> String
      n@6:7 : Int
      s@7:7 : String
    ");
}

#[test]
fn rigid_type_variables_do_not_unify_with_other_types() {
    let text = "f : a -> b\nf x = x\n\ng : a -> Int\ng x = x";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    f : a -> b
      x@2:3 : a
    g : a -> Int
      x@5:3 : a
    ---
    E2001 2:7 mismatched types
      2:7 expected `b`, found `a`
      1:5 expected because of the signature of `f`
    E2001 5:7 mismatched types
      5:7 expected `Int`, found `a`
      4:5 expected because of the signature of `g`
    ");
}

#[test]
fn annotations_in_the_body_refer_to_the_signature() {
    let text = "f : a -> a\nf x =\n  let y : a = x\n  y\n\ng : a -> Int\ng x = (x : Int)";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    f : a -> a
      x@2:3 : a
      y@3:7 : a
    g : a -> Int
      x@7:3 : a
    ---
    E2001 7:8 mismatched types
      7:8 expected `Int`, found `a`
      7:12 expected because of this annotation
    ");
}

#[test]
fn equations_may_return_functions_and_calls_may_pass_more_arguments() {
    let text = "add : Int -> Int -> <Panic> Int\nadd a b = a + b\n\nadder : Int -> Int -> <Panic> Int\nadder x = add x\n\ninc : Int -> <Panic> Int\ninc = adder 1\n\nthree : Unit -> <Panic> Int\nthree () = adder 1 2 + inc 1";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    add : Int -> poly0 Int -> <Panic> Int
      a@2:5 : Int
      b@2:7 : Int
    adder : Int -> poly0 Int -> <Panic> Int
      x@5:7 : Int
    inc : Int -> <Panic> Int
    three : Unit -> <Panic> Int
    ");
}

#[test]
fn lambdas_are_checked_against_the_expected_type_or_inferred() {
    let text = "apply : (Int -> <Panic> Int) -> <Panic> Int\napply f = f 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let n = apply (fn x -> x + 1)\n  let id = fn y -> y\n  let s = id \"s\"\n  let k = fn (z : Int) _ -> z\n  println (show (k n s))";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    apply : (poly0 Int -> <Panic> Int) -> <Panic> Int
      f@2:7 : poly0 Int -> <Panic> Int
    main : Unit -> <IO, Panic> Unit
      n@6:7 : Int
      x@6:21 : Int
      id@7:7 : String -> String
      y@7:15 : String
      s@8:7 : String
      k@9:7 : Int -> String -> Int
      z@9:15 : Int
    ");
}

#[test]
fn annotated_lambda_parameters_must_match_and_arities_must_agree() {
    let text = "apply : (Int -> Int) -> Int\napply f = f 1\n\nbad : Unit -> <Panic> Int\nbad () = apply (fn (x : String) -> 1) + apply (fn a b -> a)";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    apply : (poly0 Int -> Int) -> Int
      f@2:7 : poly0 Int -> Int
    bad : Unit -> <Panic> Int
      x@5:21 : String
      a@5:51 : Int
      b@5:53 : {error}
    ---
    E2001 5:20 mismatched types
      5:20 expected `Int`, found `String`
      note: an annotated lambda parameter must have the parameter type the lambda is expected to have
    E2001 5:53 this lambda has 2 parameters but its expected type `Int -> Int` has 1 arrow
      5:53 this parameter has no arrow in the expected type
    ");
}

#[test]
fn an_arity_mismatch_in_a_lambda_does_not_cascade() {
    let text = "apply : (Int -> Int) -> Int\napply f = f 1\n\nmain : Unit -> <IO> Unit\nmain () =\n  let n = apply (fn a b -> println \"x\")\n  ()";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    apply : (poly0 Int -> Int) -> Int
      f@2:7 : poly0 Int -> Int
    main : Unit -> <IO> Unit
      n@6:7 : Int
      a@6:21 : Int
      b@6:23 : {error}
    ---
    E2001 6:23 this lambda has 2 parameters but its expected type `Int -> Int` has 1 arrow
      6:23 this parameter has no arrow in the expected type
    ");
}

#[test]
fn kinds_follow_from_how_values_are_used() {
    let text = "twice : (a -> a) -> a -> a\ntwice f x = f (f x)\n\nid : a -> a\nid x = x\n\nboth : a -> (a -> a -> b) -> b\nboth x g = g x x\n\npick : c -> c -> c\npick p q = p\n\ncall : d -> d\ncall y = both y pick";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    twice : (a -> a) -> poly2 a -> a
      kinds: (a -> a) <= Unr
      f@2:7 : a -> a
      x@2:9 : a
    id : a -> a
      x@5:4 : a
    both : a -> poly1 (poly2 a -> poly3 a -> b) -> b
      kinds: a <= Unr
      x@8:6 : a
      g@8:8 : poly2 a -> poly3 a -> b
    pick : c -> poly1 c -> c
      kinds: c <= Unr
      p@11:6 : c
      q@11:8 : c
    call : d -> d
      kinds: d <= Unr
      y@14:6 : d
    ");
}

#[test]
fn kinds_are_shared_within_a_strongly_connected_component() {
    let text = "ping : a -> Int -> <Panic> a\nping x n = if n == 0 then x else pong (first x x) (n - 1)\n\npong : b -> Int -> <Panic> b\npong y n = ping y n\n\nfirst : c -> c -> c\nfirst u v = u";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    ping : a -> poly1 Int -> <Panic> a
      kinds: a <= Unr
      x@2:6 : a
      n@2:8 : Int
    pong : b -> poly1 Int -> <Panic> b
      kinds: b <= Unr
      y@5:6 : b
      n@5:8 : Int
    first : c -> poly1 c -> c
      kinds: c <= Unr
      u@8:7 : c
      v@8:9 : c
    ");
}

#[test]
fn kinds_are_shared_around_a_ring_of_functions() {
    let text = "f0 : a -> Int -> <Panic> a\nf0 x n = if n == 0 then x else f1 x (n - 1)\n\nf1 : b -> Int -> <Panic> b\nf1 y n = if n == 0 then y else f2 y (n - 1)\n\nf2 : c -> Int -> <Panic> c\nf2 z n = if n == 0 then first z z else f0 z (n - 1)\n\nfirst : d -> d -> d\nfirst u v = u";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    f0 : a -> poly1 Int -> <Panic> a
      kinds: a <= Unr
      x@2:4 : a
      n@2:6 : Int
    f1 : b -> poly1 Int -> <Panic> b
      kinds: b <= Unr
      y@5:4 : b
      n@5:6 : Int
    f2 : c -> poly1 Int -> <Panic> c
      kinds: c <= Unr
      z@8:4 : c
      n@8:6 : Int
    first : d -> poly1 d -> d
      kinds: d <= Unr
      u@11:7 : d
      v@11:9 : d
    ");
}

#[test]
fn a_reference_to_a_function_without_equations_is_checked() {
    let text = "f : Int -> Int\n\ng : Int -> Int\ng x = f x";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    f : Int -> Int
    g : Int -> Int
      x@4:3 : Int
    ---
    E1005 1:1 `f` has a signature but no equation
      1:1 add an equation for `f` after this signature
    ");
}

#[test]
fn captured_values_count_inside_the_lambda_body() {
    let text = "dupper : a -> Unit -> (a -> a -> a) -> a\ndupper x = fn () g -> g x x\n\nkeeper : a -> Unit -> a\nkeeper x = fn () -> x";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    dupper : a -> poly1 Unit -> poly2 (poly3 a -> poly4 a -> a) -> a
      kinds: a <= Unr
      x@2:8 : a
      g@2:18 : poly3 a -> poly4 a -> a
    keeper : a -> poly1 Unit -> a
      x@5:8 : a
    ");
}

#[test]
fn a_callee_that_is_not_a_name_is_described_without_quotes() {
    let text = "inc : Int -> <Panic> Int\ninc n = n + 1\n\neach : (String -> Unit) -> Unit\neach f = f \"a\"\n\nbad : Bool -> <Panic> Int\nbad b = (if b then 1 else 2) 3 + (if b then inc else inc) \"x\" + (if b then inc else inc) 1 2\n\nloud : Bool -> Unit\nloud b =\n  (if b then println else println) \"x\"\n  (if b then each else each) (fn s -> println s)";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    inc : Int -> <Panic> Int
      n@2:5 : Int
    each : (poly0 String -> Unit) -> Unit
      f@5:6 : poly0 String -> Unit
    bad : Bool -> <Panic> Int
      b@8:5 : Bool
    loud : Bool -> Unit
      b@11:6 : Bool
      s@13:34 : String
    ---
    E2001 8:30 this expression is not a function
      8:30 unexpected argument
    E2001 8:59 mismatched types
      8:59 expected `Int`, found `String`
      8:35 argument 1 of this expression
    E2001 8:92 this expression takes 1 argument but 2 were given
      8:92 unexpected argument
    E2002 12:3 this expression performs `IO`, which the signature of `loud` does not allow
      12:3 this call performs `IO`
      10:8 the row of this signature does not include it
      help: add `IO` to the row of the signature of `loud`, as in `-> <IO> ...`
    E2002 13:39 `println` performs `IO`, which this lambda does not allow
      13:39 this call performs `IO`
      13:4 argument 1 of this expression does not allow it
    ");
}

#[test]
fn extern_schemes_are_exported() {
    let checked = eml_test_support::check("main : Unit -> <IO> Unit\nmain () = ()");
    let ty = |name: &str| {
        let (id, _) = checked
            .program
            .functions()
            .find(|(_, function)| function.name == name)
            .unwrap();
        checked
            .typed
            .types
            .display(
                checked.typed.decls[&ValueItem::Function(id)].ty,
                &checked.program.names.view(None),
            )
            .to_string()
    };
    assert_eq!(ty("println"), "String -> <IO> Unit");
    assert_eq!(ty("++"), "String -> String -> String");
    assert_eq!(ty(">>"), "(a -> <e> b) -> (b -> <e> c) -> a -> <e> c");
    // コンストラクタは extern ではなく、Prelude の `data Bool` のスキームとして書き出す
    assert_eq!(
        checked
            .typed
            .types
            .display(
                checked.typed.decls[&ValueItem::Constructor(checked.program.lang.true_ctor)].ty,
                &checked.program.names.view(None)
            )
            .to_string(),
        "Bool"
    );
}

#[test]
fn operation_types_are_exported() {
    let checked =
        eml_test_support::check("effect State where\n  get : Unit -> Int\n  put : Int -> Unit");
    let ty = |name: &str| {
        let (id, _) = checked
            .program
            .operations()
            .find(|(_, operation)| operation.name == name)
            .unwrap();
        checked
            .typed
            .types
            .display(
                checked.typed.decls[&ValueItem::Operation(id)].ty,
                &checked.program.names.view(None),
            )
            .to_string()
    };
    assert_eq!(ty("get"), "Unit -> <State> Int");
    assert_eq!(ty("put"), "Int -> <State> Unit");
}

#[test]
fn a_command_literal_has_the_type_cmd() {
    let text = "counter : Unit -> Int\ncounter () = 0\n\nf : Int -> <Panic> Int\nf n =\n  let first = `ls`\n  let plus : Int -> Int -> <Panic> Int = (+)\n  0";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    counter : Unit -> Int
    f : Int -> <Panic> Int
      n@5:3 : Int
      first@6:7 : Cmd
      plus@7:7 : Int -> Int -> <Panic> Int
      $a@7:42 : Int
      $b@7:42 : Int
    ");
}

#[test]
fn an_equality_section_compares_by_the_type_it_is_used_at() {
    let text = "ints : Int -> Bool\nints = (== 1)\n\nstrings : String -> Bool\nstrings = (== \"a\")\n\neq : Bool -> Bool -> Bool\neq = (==)";
    let checked = eml_test_support::check(text);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
}

#[test]
fn an_equality_reference_with_an_unknown_type_is_ambiguous() {
    let text = "f : Int -> Int\nf x =\n  let eq = (==)\n  x";
    let checked = eml_test_support::check(text);
    let lines = eml_test_support::short(checked.files(), &checked.diagnostics);
    assert!(
        lines.iter().any(|line| line.starts_with("E2009 3:13")),
        "{lines:?}"
    );
}

#[test]
fn a_broken_signature_adds_no_effect_errors_to_the_equation() {
    // 壊れたシグネチャや足りない矢印の後の本体は、ラムダと同じく末尾が `Error` の row で検査する
    let text =
        "f : Int -> Undefined\nf a b = println \"x\"\n\ng : Int -> Unit\ng a b = println \"x\"";
    let checked = eml_test_support::check(text);
    let lines = eml_test_support::short(checked.files(), &checked.diagnostics);
    assert!(
        lines.iter().any(|line| line.starts_with("E1002")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.starts_with("E2001")),
        "{lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.starts_with("E2002")),
        "{lines:?}"
    );
}

#[test]
fn an_annotated_pattern_must_have_the_type_of_its_value() {
    let text = "data Option a = | None | Some a\n\nf : Option Int -> Int\nf (Some (x : String)) = 1\nf None = 0";
    let checked = eml_test_support::check(text);
    insta::assert_snapshot!(eml_test_support::full(checked.files(), &checked.diagnostics), @"
    E2001 4:9 mismatched types
      4:9 expected `Int`, found `String`
      note: an annotated pattern must have the type of the value it matches
    ");
}

#[test]
fn a_user_extern_adds_no_type_error() {
    // ユーザーのモジュールの extern は E1033 の後も宣言として使え、型検査は誤りを重ねない
    let text = "extern f : Int -> Int\n\ng : Int -> Int\ng x = f x\n\nextern data T\n\nh : T -> T\nh x = x\n\nextern effect E\n\nk : Unit -> <E> Unit\nk () = ()";
    let checked = eml_test_support::check(text);
    let codes: Vec<String> = checked
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert_eq!(codes, ["E1033", "E1033", "E1033"]);
}

#[test]
fn an_extern_effect_with_a_parameter_is_only_reported() {
    // ユーザーのモジュールのexternは、型引数があればふつうのエフェクトとして扱うので、違う型引数の2つを並べてよい
    let text = "extern effect Foo a where\n  foo : a -> Unit\n\nf : Unit -> <Foo Int, Foo Bool> Unit\nf () = ()\n\ng : Unit -> <Foo Int, Foo Bool> Unit\ng () = f ()";
    let codes: Vec<String> = check_short(text)
        .iter()
        .map(|line| line.split(' ').next().unwrap().to_string())
        .collect();
    assert_eq!(codes, ["E1033"]);
}

/// ラベルは領域の集合にならず、ふつうのエフェクトの対になるので、領域の診断は出ない。
#[test]
fn a_user_extern_effect_with_a_parameter_is_matched_like_an_ordinary_one() {
    let only_a_label_names_it = "extern effect S a

one : (Unit -> <S x> Int) -> Int
one f = 1

g : (Unit -> <S Int> Int) -> Int
g f = one f";
    assert_eq!(codes(only_a_label_names_it), ["E1033"]);
    let no_value_decides_it = "extern effect S a

one : Option x -> (Unit -> <S x> Int) -> Int
one o f = 1

g : (Unit -> <S Int> Int) -> Int
g f = one None f";
    assert_eq!(codes(no_value_decides_it), ["E1033"]);
    let types_in_labels = "extern effect S a

one : (Unit -> <S (Option x)> Int) -> x -> Int
one f x = 1

g : (Unit -> <S (Option Int)> Int) -> Int
g f = one f 1

h : (Unit -> <S (Option Int)> Int) -> Int
h f = one f \"a\"

k : (Unit -> <S Int> Int) -> (Unit -> <S String> Int) -> List (Unit -> <S String> Int)
k f g = [f, g]";
    insta::assert_debug_snapshot!(check_short(types_in_labels), @r#"
    [
        "E1033 1:1 `extern` is only allowed in the standard library",
        "E2001 10:13 mismatched types",
        "E2001 13:10 mismatched types",
    ]
    "#);
}

fn codes(text: &str) -> Vec<String> {
    let checked = eml_test_support::check(text);
    checked
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect()
}

#[test]
fn a_missing_else_branch_reports_only_the_syntax_error() {
    let text = "f : Int -> Int\nf x = if x == 0 then 1 else\n\ng : Int -> Int\ng x = x";
    assert_eq!(codes(text), ["E0009"]);
}

#[test]
fn a_long_else_if_chain_reports_only_the_nesting_limit() {
    // 上限で読み飛ばした `else` の枝を、`else` のない `if` と読んで型の誤りを重ねない (docs/spec/grammar.md)
    let mut text = String::from("f : Int -> Int\nf x =\n  if x == 0 then 0\n");
    for i in 1..300 {
        text.push_str(&format!("  else if x == {i} then {i}\n"));
    }
    text.push_str("  else 7\n");
    assert_eq!(codes(&text), ["E0013"]);
}

#[test]
fn a_long_operator_chain_reports_the_nesting_limit_without_overflowing() {
    let chain = vec!["x == 0"; 30_000].join(" || ");
    assert_eq!(codes(&format!("f : Int -> Bool\nf x = {chain}")), ["E0013"]);
}

#[test]
fn stacked_parenthesized_chains_report_the_nesting_limit_without_overflowing() {
    let mut expr = String::from("x");
    for _ in 0..8 {
        expr = format!("({expr}){}", " + x".repeat(245));
    }
    assert_eq!(codes(&format!("f : Int -> Int\nf x = {expr}")), ["E0013"]);
}

#[test]
fn a_long_run_of_use_statements_reports_the_nesting_limit_without_overflowing() {
    let mut text =
        String::from("pass : (Int -> Int) -> Int\npass k = k 1\n\nf : Int -> Int\nf x =\n");
    for i in 0..1_000 {
        text.push_str(&format!("  use n{i} <- pass\n"));
    }
    text.push_str("  x");
    assert_eq!(codes(&text), ["E0013"]);
}

#[test]
fn a_too_deep_pattern_reports_only_the_nesting_limit() {
    let pat = format!("{}y{}", "(".repeat(300), ")".repeat(300));
    let text = format!("f : Int -> Int\nf x =\n  let {pat} = x\n  y");
    assert_eq!(codes(&text), ["E0013"]);
}

#[test]
fn a_command_literal_keeps_the_other_diagnostics_of_its_expression() {
    let text = "f : Int -> Int\nf x = if nosuch then 1 else g `ls \\{other}`";
    assert_eq!(codes(text), ["E1001", "E1001", "E1001"]);
}

#[test]
fn stacked_constructor_patterns_report_the_nesting_limit_without_overflowing() {
    let mut pat = String::from("Leaf");
    for _ in 0..20 {
        pat = format!("({pat}){}", " :+ 1".repeat(200));
    }
    let text = format!(
        "data T =\n  | Leaf\n  | T :+ Int\n\nf : T -> Int\nf t = match t with\n  | {pat} -> 1\n  | _ -> 0"
    );
    assert_eq!(codes(&text), ["E0013"]);
}

#[test]
fn a_local_function_is_monomorphic_and_recursive() {
    let text = "f : Int -> <Panic> Int\nf n =\n  let go k acc = if k == 0 then acc else go (k - 1) (acc + k)\n  go n 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 3))";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    f : Int -> <Panic> Int
      n@2:3 : Int
      go@3:7 : Int -> Int -> <Panic> Int
      k@3:10 : Int
      acc@3:12 : Int
    main : Unit -> <IO, Panic> Unit
    ");
}

#[test]
fn a_pure_local_function_is_called_inside_and_outside_a_handler() {
    // row を閉じるので、どちらを先に呼んでも通る
    let text = "effect Ask where\n  ask : Unit -> Int\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let inc x = x + 1\n  let n = handle inc (ask ()) with | ctl ask () k -> k 1\n  println (show (inc n))";
    assert_eq!(check_short(text), Vec::<String>::new());
}

#[test]
fn a_local_function_recurses_under_its_own_handler() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\ncount : Int -> <IO, Panic> Int\ncount n =\n  let go k =\n    if k == 0 then 0\n    else handle ask () + go (k - 1) with | ctl ask () r -> r 1\n  go n\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (count 3))";
    assert_eq!(check_short(text), Vec::<String>::new());
}

#[test]
fn a_local_function_value_is_opened() {
    let text = "import std.List\neffect Ask where\n  ask : Unit -> Int\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let inc x = x + 1\n  let ys = handle List.map inc [ask ()] with | ctl ask () k -> k 1\n  println (show ys)";
    assert_eq!(check_short(text), Vec::<String>::new());
}

#[test]
fn an_undetermined_projection_in_a_local_function_is_e2013() {
    let text = "data P = | P { name : String }\n\nmain : Unit -> <IO> Unit\nmain () =\n  let name_of p = p.name\n  println (name_of (P { name = \"a\" }))";
    insta::assert_snapshot!(check_full(text), @"
    E2013 5:19 the type of this value must be known to access its field `name`
      5:19 the type of this value is not known here
      help: annotate the type of the parameter, as in `fn (p : T) -> …`
    ");
}

#[test]
fn a_higher_order_local_function_takes_the_effect_of_its_argument() {
    // 引数のラムダの `Ask` は、本体の `f ()` の包含で `app` の row に入る
    let text = "effect Ask where\n  ask : Unit -> Int\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let app f = f ()\n  let n = handle app (fn () -> ask ()) with | ctl ask () k -> k 1\n  println (show n)";
    assert_eq!(check_short(text), Vec::<String>::new());
}

#[test]
fn a_nested_local_function_calling_the_outer_one_keeps_its_row_open() {
    // `walk` の `IO` は、`each` の中の `walk` の呼び出しの包含で `each` の row に入る。`each` の row を先に閉じると、
    // `walk` の `IO` が入らない
    let text = "main : Unit -> <IO, Panic> Unit\nmain () =\n  let walk n =\n    let each k = if k == 0 then () else walk (k - 1)\n    if n == 0 then println \"x\" else each n\n  walk 3";
    assert_eq!(check_short(text), Vec::<String>::new());
}

#[test]
fn mutually_recursive_local_functions_check() {
    let text = "parity : Int -> <Panic> Bool\nparity n =\n  let even k = if k == 0 then True else odd (k - 1)\n  and odd k = if k == 0 then False else even (k - 1)\n  even n";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    parity : Int -> <Panic> Bool
      n@2:8 : Int
      even@3:7 : Int -> <Panic> Bool
      k@3:12 : Int
      odd@4:7 : Int -> <Panic> Bool
      k@4:11 : Int
    ");
}

/// 局所の位置を外し、行を並べ替えた推論結果。束縛の順が違うだけの2つの本体を比べるため。
fn types_by_name(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = check_text(text)
        .lines()
        .map(|line| match line.split_once('@') {
            Some((name, rest)) => {
                let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit() || c == ':');
                format!("{name}{rest}")
            }
            None => line.to_string(),
        })
        .collect();
    lines.sort();
    lines
}

#[test]
fn a_one_way_and_group_types_like_sequential_lets() {
    let group = "run : Int -> <Panic> Int\nrun n =\n  let f x = g x\n  and g y = y + 1\n  f n";
    let sequential = "run : Int -> <Panic> Int\nrun n =\n  let g y = y + 1\n  let f x = g x\n  f n";
    insta::assert_snapshot!(check_text(group), @"
    -- Main
    run : Int -> <Panic> Int
      n@2:5 : Int
      f@3:7 : Int -> <Panic> Int
      x@3:9 : Int
      g@4:7 : Int -> <Panic> Int
      y@4:9 : Int
    ");
    assert_eq!(types_by_name(group), types_by_name(sequential));
}

/// `wrap` の外に出る `Ask` で、`g` の row は `f` の row よりラベルが1つ多い。`h` の row が `g` の row に届くまで
/// 見直しても止まり、順に書いた `let` と同じ型になる。
#[test]
fn a_group_through_a_higher_order_function_types_like_sequential_lets() {
    let prelude = "effect Ask where\n  ask : Unit -> Int\n\nwrap : (Unit -> <e> Int) -> <Ask, Panic | e> Int\nwrap action = ask () + action ()\n\nrun : Int -> <Ask, Panic> Int\nrun m =\n";
    let handled = "  handle h m with\n    | fn ask () -> 1";
    let group = format!(
        "{prelude}  let f n = ask () + n\n  and g n = wrap (fn () -> f n)\n  and h n = g n\n{handled}"
    );
    let sequential = format!(
        "{prelude}  let f n = ask () + n\n  let g n = wrap (fn () -> f n)\n  let h n = g n\n{handled}"
    );
    insta::assert_snapshot!(check_text(&group), @"
    -- Main
    ask : Unit -> <Ask> Int
    wrap : (poly0 Unit -> <e> Int) -> <Ask, Panic | e> Int
      action@5:6 : poly0 Unit -> <e> Int
    run : Int -> <Ask, Panic> Int
      m@8:5 : Int
      f@9:7 : Int -> <Ask, Panic> Int
      n@9:9 : Int
      g@10:7 : Int -> <Ask, Ask, Panic> Int
      n@10:9 : Int
      h@11:7 : Int -> <Ask, Ask, Panic> Int
      n@11:9 : Int
      $r@12:3 : Int
      $k@13:5 : once Int -> <Ask, Panic> Int
      $r@13:20 : Int
    ");
    assert_eq!(types_by_name(&group), types_by_name(&sequential));
}

#[test]
fn a_lambda_called_before_it_is_passed_as_a_pure_function() {
    // `g 1` は `g` の row を `<IO, Panic>` に単一化せず、包含として残す。`g` の row は `apply_pure` に渡すときに `<Panic>` に
    // 決まる
    let text = "apply_pure : (Int -> <Panic> Int) -> Int -> <Panic> Int\napply_pure f x = f x\n\npassed_after_call : Unit -> <IO, Panic> Int\npassed_after_call () =\n  let g = fn x -> x + 1\n  let a = g 1\n  apply_pure g a";
    assert_eq!(check_short(text), Vec::<String>::new());
}

#[test]
fn projecting_the_result_of_a_higher_order_local_function_needs_no_annotation() {
    // `run get`の`State s`は、`run`のrowに入ると、その場で今のrowの`State Person`と対になる。射影の時点で`get`の結果の
    // 型はもう決まっている
    let head = "effect State s where\n  get : Unit -> s\n\ndata Person = | Person { name : String }\n\nprojected : Unit -> <State Person> String\nprojected () =\n  let run h = h ()\n";
    insta::assert_snapshot!(check_text(&format!("{head}  (run get).name")), @"
    -- Main
    get : Unit -> <State s> s
    projected : Unit -> <State Person> String
      run@8:7 : (Unit -> <State Person> Person) -> <State Person> Person
      h@8:11 : Unit -> <State Person> Person
    ");
    assert_eq!(
        check_short(&format!("{head}  (run get : Person).name")),
        Vec::<String>::new()
    );
}

#[test]
fn a_label_arriving_through_an_argument_unifies_with_the_ambient() {
    // `State s` は解くときに `run` の row に入る。その型引数 `s` は、クラスの制約を解く前に今の row の `State Int` と
    // 単一化される
    let text = "effect State s where\n  get : Unit -> s\n\nf : Unit -> <State Int, Panic> Int\nf () =\n  let run h = h ()\n  run get + 1";
    assert_eq!(check_short(text), Vec::<String>::new());
}

#[test]
fn a_label_arriving_through_an_argument_decides_a_class_constraint() {
    // 包含はクラスの制約より前に解くので、`show` の `Show s` は、`run` の row に入った `State s` が今の row の
    // `State Int` と対になり、`s` が `Int` に決まってから解く (docs/spec/types.md の「呼び出しの包含を解く」)
    let text = "effect State s where\n  get : Unit -> s\n\nf : Unit -> <State Int> String\nf () =\n  let run h = h ()\n  show (run get)";
    assert_eq!(check_short(text), Vec::<String>::new());
}

#[test]
fn a_partially_applied_local_function_is_passed_to_map() {
    let text = "import std.List\n\nf : List Int -> <Panic> List Int\nf xs =\n  let add x y = x + y\n  List.map (add 1) xs";
    assert_eq!(check_short(text), Vec::<String>::new());
}

#[test]
fn a_local_function_performing_and_handling_its_effect_around_its_self_call() {
    // `go` の row はエフェクトの集まりなので、自分の handler の中の自分への呼び出しは、末尾を共有しても閉じて通る。呼ばない
    // `go` でも同じである
    let text = "effect Ask where\n  ask : Unit -> Int\n\ncalled : Int -> <Ask, Panic> Int\ncalled n =\n  let go k = if k == 0 then ask () else ask () + (handle go (k - 1) with | fn ask () -> 10)\n  go n\n\nuncalled : Int -> <Ask> Int\nuncalled n =\n  let go k = if k == 0 then ask () else ask () + (handle go (k - 1) with | fn ask () -> 10)\n  n";
    assert_eq!(check_short(text), Vec::<String>::new());
}

/// 型の違う広げは、外のリストの要素の誤りとして、広げの穴を指す(docs/spec/expressions.mdの「コマンドリテラル」)。
#[test]
fn a_mistyped_spread_points_at_its_hole() {
    let text = "f : List Int -> Cmd\nf xs = `echo a \\{..xs}`";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    f : List Int -> Cmd
      xs@2:3 : List Int
    ---
    E2001 2:20 mismatched types
      2:20 expected `List String`, found `List Int`
      2:16 a spread takes a `List String`
    ");
}

/// `x`を`n`個の`Box`で包んだ`t{n}`を`same x t{n}`で`x`と単一化する。`n`が束ね手の探索の予算より大きいと、
/// 束ねは先送りになり、本体の終わりの閉路のパスが報告する。
fn cyc_far(n: usize) -> String {
    let mut text = "data Box a = | Box a\n\nsame : a -> a -> Int\nsame x y = 0\n\nrun : Unit -> Int\nrun () =\n  let h = fn z x ->\n    let t0 = Box x\n".to_string();
    for k in 1..=n {
        text.push_str(&format!("    let t{k} = Box t{}\n", k - 1));
    }
    text.push_str(&format!("    let s = same z t{n}\n    same x t{n}\n  0\n"));
    text
}

/// 予算の中で断る束ねと先送りした束ねは、同じ式を指す。
#[test]
fn an_infinite_type_far_down_points_at_the_same_expression() {
    assert_eq!(
        check_short(&cyc_far(10)),
        ["E2005 21:12 this expression would have an infinite type"]
    );
    insta::assert_debug_snapshot!(check_short(&cyc_far(100)), @r#"
    [
        "E2005 111:12 this expression would have an infinite type",
    ]
    "#);
}

/// 並びを切ったら、一部だけを足す例もfixも書かない (docs/implementation/diagnostics.mdの「表示」)。
#[test]
fn many_missing_effects_are_listed_without_an_example_or_a_fix() {
    let source = |n: usize| {
        let effects: String = (0..n)
            .map(|i| format!("effect E{i} where\n  op{i} : Unit -> Unit\n\n"))
            .collect();
        let row: Vec<String> = (0..n).map(|i| format!("E{i}")).collect();
        format!(
            "{effects}g : Unit -> <{}> Unit\ng () = ()\n\nf : Unit -> Unit\nf () = g ()",
            row.join(", ")
        )
    };
    insta::assert_snapshot!(check_full(&source(11)), @"
    E2002 38:8 `g` performs `E0`, `E1`, `E10`, `E2`, `E3`, `E4`, `E5`, `E6`, `E7`, `E8`, and 1 more, which the signature of `f` does not allow
      38:8 this call performs `E0`, `E1`, `E10`, `E2`, `E3`, `E4`, `E5`, `E6`, `E7`, `E8`, and 1 more
      37:5 the row of this signature does not include it
      help: add `E0`, `E1`, `E10`, `E2`, `E3`, `E4`, `E5`, `E6`, `E7`, `E8`, and 1 more to the row of the signature of `f`
    ");
    let fixed = |n: usize| {
        let checked = eml_test_support::check(&source(n));
        checked.diagnostics[0].fix.is_some()
    };
    assert_eq!((fixed(10), fixed(11)), (true, false));
}

/// 呼び出しの包含を解いて初めて対になるラベルの型引数でも、矢印の線形性は等しくなる
/// (docs/spec/types.mdの「呼び出しの包含を解く」)。等しくならないと、線形な関数を2回呼ぶプログラムを受け入れる。
#[test]
fn a_linear_function_in_a_label_stays_linear_through_a_local_function() {
    let text = "\
effect Put a where
  put : a -> Int

make : Unit -> <> once Unit -> Int
make () = fn () -> 1

callTwice : (Unit -> <Put (Unit -> Int) | e> Int) -> <Panic | e> Int
callTwice g = handle g () with
  | fn put f -> f () + f ()

top : Unit -> <Panic> Int
top () =
  let b () =
    let c = make ()
    put (fn () -> c ())
  callTwice (fn () -> b ())";
    let codes: Vec<String> = check_short(text)
        .iter()
        .map(|d| d[..5].to_string())
        .collect();
    assert_eq!(codes, ["E3001"]);
}
