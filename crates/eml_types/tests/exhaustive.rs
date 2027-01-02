//! 網羅性と到達可能性の検査 (docs/spec/exhaustiveness.md)。

use eml_diagnostics::{Severity, has_errors};
use eml_test_support::{check, full};

/// 型検査までの診断を、ラベルと note まで表示する。
fn diagnostics(text: &str) -> String {
    let checked = check(text);
    full(checked.files(), &checked.diagnostics)
}

#[test]
fn a_match_that_misses_a_constructor() {
    let text = "data Option a = | None | Some a\n\nf : Option Int -> Int\nf o = match o with\n  | Some n -> n";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 4:7 `match` does not cover every value
      4:7 no arm matches some values
      note: not covered: `Main.None`
    ");
}

#[test]
fn a_bool_match_that_misses_true() {
    let text = "f : Bool -> Int\nf b = match b with\n  | False -> 0";
    insta::assert_snapshot!(diagnostics(text), @r"
    E4001 2:7 `match` does not cover every value
      2:7 no arm matches some values
      note: not covered: `True`
    ");
}

#[test]
fn a_nested_pattern_reports_the_missing_inner_constructor() {
    let text = "data Option a = | None | Some a\n\nf : Option (Option Int) -> Int\nf o = match o with\n  | Some (Some n) -> n\n  | None -> 0";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 4:7 `match` does not cover every value
      4:7 no arm matches some values
      note: not covered: `Main.Some Main.None`
    ");
}

#[test]
fn a_recursive_type_reports_a_nested_example() {
    let text = "data List a = | Nil | Cons a (List a)\n\nf : List Int -> Int\nf xs = match xs with\n  | Nil -> 0\n  | Cons x Nil -> x";
    insta::assert_snapshot!(diagnostics(text), @r"
    E4001 4:8 `match` does not cover every value
      4:8 no arm matches some values
      note: not covered: `Cons _ (Cons _ _)`
    ");
}

#[test]
fn more_than_three_examples_are_cut_short() {
    let text = "data Color = | Red | Green | Blue | Cyan | Magenta\n\nname : Color -> Int\nname c = match c with\n  | Red -> 0";
    insta::assert_snapshot!(diagnostics(text), @r"
    E4001 4:10 `match` does not cover every value
      4:10 no arm matches some values
      note: not covered: `Green`, `Blue`, `Cyan`, and more
    ");
}

#[test]
fn an_arm_after_a_wildcard_is_unreachable() {
    let text = "data Option a = | None | Some a\n\nf : Option Int -> Int\nf o = match o with\n  | _ -> 0\n  | Some n -> n";
    let checked = check(text);
    insta::assert_snapshot!(full(checked.files(), &checked.diagnostics), @r"
    E4004 6:5 unreachable `match` arm
      6:5 the arms above already match every value of this pattern
    ");
    assert_eq!(checked.diagnostics[0].severity, Severity::Warning);
    assert!(!has_errors(&checked.diagnostics));
}

#[test]
fn a_repeated_arm_is_unreachable() {
    let text = "data Option a = | None | Some a\n\nf : Option Int -> Int\nf o = match o with\n  | None -> 0\n  | Some n -> n\n  | None -> 1";
    insta::assert_snapshot!(diagnostics(text), @r"
    E4004 7:5 unreachable `match` arm
      7:5 the arms above already match every value of this pattern
    ");
}

#[test]
fn single_constructor_patterns_are_irrefutable() {
    let text = "data Box a = | Box a\n\nunbox : Box Int -> Int\nunbox (Box n) =\n  let Box m = Box n\n  let f = fn (Box k) -> k\n  f (Box m)";
    assert_eq!(diagnostics(text), "");
}

#[test]
fn refutable_let_and_lambda_patterns() {
    let text = "data Option a = | None | Some a\n\nf : Option Int -> Int\nf o =\n  let Some n = o\n  let g = fn (Some k) -> k\n  g (Some n)";
    insta::assert_snapshot!(diagnostics(text), @"
    E4003 5:7 this pattern does not match every value
      5:7 `let` needs a pattern that matches every value
      note: not covered: `Main.None`
    E4003 6:15 this pattern does not match every value
      6:15 a parameter needs a pattern that matches every value
      note: not covered: `Main.None`
    ");
}

#[test]
fn refutable_clause_parameters() {
    // 節は持ち上げる関数で、引数のパターンもラムダの引数と同じ経路で分解するので、同じ E4003 で調べる
    let text = "data Option a = | None | Some a\n\neffect Ask where\n  ask : Option Int -> Int\n\nf : Unit -> Int\nf () =\n  handle Some (ask (Some 1)) with\n    | ctl ask (Some q) k -> k q\n    | return (Some r) -> r";
    insta::assert_snapshot!(diagnostics(text), @"
    E4003 9:16 this pattern does not match every value
      9:16 a parameter needs a pattern that matches every value
      note: not covered: `Main.None`
    E4003 10:15 this pattern does not match every value
      10:15 a parameter needs a pattern that matches every value
      note: not covered: `Main.None`
    ");
}

#[test]
fn a_refutable_equation_points_at_the_signature() {
    let text = "data Option a = | None | Some a\n\nget : Option Int -> Int -> <Panic> Int\nget (Some n) m = n + m";
    insta::assert_snapshot!(diagnostics(text), @"
    E4002 3:1 the equation of `get` does not cover every argument
      3:1 `get` is not defined for some arguments
      4:1 this equation does not match every argument
      note: not covered: `get Main.None _`
    ");
}

#[test]
fn a_scrutinee_with_an_error_type_is_not_checked() {
    let text = "data Option a = | None | Some a\n\nf : Int -> Int\nf x = match missing with\n  | Some n -> n";
    insta::assert_snapshot!(diagnostics(text), @r"
    E1001 4:13 cannot find value `missing`
      4:13 not found in this scope
    ");
}

#[test]
fn constructors_of_two_types_in_one_column_add_no_exhaustiveness_errors() {
    // `Nil` の型の誤りは E2001 で報告済みなので、混ざった列から E4xxx を連鎖させない
    let text = "data Option a = | None | Some a\ndata List a = | Nil | Cons a (List a)\n\nf : Option Int -> Int\nf o = match o with\n  | Nil -> 0\n  | None -> 1";
    let checked = check(text);
    let codes: Vec<String> = checked
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert!(codes.contains(&"E2001".to_string()), "{codes:?}");
    assert!(
        codes.iter().all(|code| !code.starts_with("E4")),
        "{codes:?}"
    );
}

#[test]
fn a_match_without_arms_is_left_to_the_syntax_error() {
    let text = "f : Bool -> Int\nf b = match b with";
    insta::assert_snapshot!(diagnostics(text), @"
    E0009 2:15 expected an indented block after `with`
      2:15 the next line must be indented more than the enclosing block
      help: indent the `|` arms more than the line with `with`
    ");
}

#[test]
fn a_tuple_match_reports_a_missing_tuple() {
    let text = "data Option a = | None | Some a\n\nf : (Option Int, Bool) -> Int\nf p = match p with\n  | (Some n, True) -> n\n  | (None, _) -> 0";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 4:7 `match` does not cover every value
      4:7 no arm matches some values
      note: not covered: `(Main.Some _, False)`
    ");
}

#[test]
fn a_tuple_inside_a_constructor_reports_the_whole_example() {
    let text = "data Option a = | None | Some a\n\nf : Option (Int, Int) -> Int\nf o = match o with\n  | Some (0, y) -> y\n  | None -> 0";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 4:7 `match` does not cover every value
      4:7 no arm matches some values
      note: not covered: `Main.Some (_, _)`
    ");
}

#[test]
fn int_literals_alone_never_cover_every_value() {
    let text = "f : Int -> String\nf n = match n with\n  | 0 -> \"zero\"\n  | 1 -> \"one\"";
    insta::assert_snapshot!(diagnostics(text), @r"
    E4001 2:7 `match` does not cover every value
      2:7 no arm matches some values
      note: not covered: `_`
    ");
}

#[test]
fn string_literals_alone_never_cover_every_value() {
    let text = "f : String -> Int\nf s = match s with\n  | \"a\" -> 1\n  | \"b\" -> 2";
    insta::assert_snapshot!(diagnostics(text), @r"
    E4001 2:7 `match` does not cover every value
      2:7 no arm matches some values
      note: not covered: `_`
    ");
}

#[test]
fn a_repeated_literal_is_unreachable() {
    let text = "f : Int -> Int\nf n = match n with\n  | 0 -> 1\n  | 0 -> 2\n  | _ -> 3";
    insta::assert_snapshot!(diagnostics(text), @r"
    E4004 4:5 unreachable `match` arm
      4:5 the arms above already match every value of this pattern
    ");
}

#[test]
fn negative_and_positive_literals_are_different_values() {
    // `-1` と `1` は別の値なので、2つ目の `-1` だけが到達しない
    let text =
        "f : Int -> Int\nf n = match n with\n  | -1 -> 0\n  | 1 -> 1\n  | -1 -> 2\n  | _ -> 3";
    insta::assert_snapshot!(diagnostics(text), @r"
    E4004 5:5 unreachable `match` arm
      5:5 the arms above already match every value of this pattern
    ");
}

#[test]
fn literals_with_a_wildcard_cover_every_value() {
    let text = "f : String -> Int\nf s = match s with\n  | \"yes\" -> 1\n  | _ -> 0";
    assert_eq!(diagnostics(text), "");
}

#[test]
fn tuple_patterns_are_irrefutable() {
    let text = "swap : (Int, String) -> (String, Int)\nswap p =\n  let (a, b) = p\n  (b, a)\n\nfirst : (Int, Int) -> Int\nfirst (x, _) = x\n\npick : (Int, Int) -> <Panic> Int\npick p = (fn (a, b) -> a + b) p";
    assert_eq!(diagnostics(text), "");
}

#[test]
fn a_literal_inside_a_tuple_makes_the_let_refutable() {
    let text = "f : (Int, Int) -> Int\nf p =\n  let (0, y) = p\n  y";
    insta::assert_snapshot!(diagnostics(text), @r"
    E4003 3:7 this pattern does not match every value
      3:7 `let` needs a pattern that matches every value
      note: not covered: `(_, _)`
    ");
}

#[test]
fn a_literal_inside_a_tuple_parameter_makes_the_equation_refutable() {
    let text = "f : (Int, Bool) -> Int\nf (0, b) = 1";
    insta::assert_snapshot!(diagnostics(text), @r"
    E4002 1:1 the equation of `f` does not cover every argument
      1:1 `f` is not defined for some arguments
      2:1 this equation does not match every argument
      note: not covered: `f (_, _)`
    ");
}

#[test]
fn a_witness_spans_a_literal_column_and_a_data_column() {
    let text = "data Option a = | None | Some a\n\nf : (Int, Option Int) -> Int\nf p = match p with\n  | (0, Some _) -> 1\n  | (_, None) -> 2";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 4:7 `match` does not cover every value
      4:7 no arm matches some values
      note: not covered: `(_, Main.Some _)`
    ");
}

#[test]
fn several_equations_that_miss_an_argument() {
    let text = "data Option a = | None | Some a\n\nf : Option Int -> Option Int -> Int\nf (Some x) _ = x\nf None (Some y) = y";
    insta::assert_snapshot!(diagnostics(text), @"
    E4002 3:1 the equations of `f` do not cover every argument
      3:1 `f` is not defined for some arguments
      4:1 an equation of `f`
      5:1 an equation of `f`
      note: not covered: `f Main.None Main.None`
    ");
}

#[test]
fn an_equation_after_a_catch_all_is_unreachable() {
    let text = "g : Int -> Int\ng _ = 0\ng 1 = 1";
    let checked = check(text);
    assert!(!has_errors(&checked.diagnostics));
    insta::assert_snapshot!(full(checked.files(), &checked.diagnostics), @r"
    E4005 3:3 unreachable equation
      3:3 the equations above already match these arguments
    ");
    assert_eq!(checked.diagnostics[0].severity, Severity::Warning);
}

#[test]
fn a_value_defined_twice_has_an_unreachable_equation() {
    let text = "pi : Int\npi = 3\npi = 4";
    insta::assert_snapshot!(diagnostics(text), @r"
    E4005 3:1 unreachable equation
      3:1 the equations above already match these arguments
    ");
}

#[test]
fn equations_with_a_type_error_add_no_exhaustiveness_errors() {
    let text = "f : Int -> Int\nf \"a\" = 1\nf 2 = 2";
    let text_out = diagnostics(text);
    assert!(!text_out.contains("E4002"), "{text_out}");
}

#[test]
fn a_dropped_equation_adds_no_exhaustiveness_errors() {
    let text = "f : Int -> Int -> Int\nf 0 y = y\nf x = x";
    let text_out = diagnostics(text);
    assert!(text_out.contains("E1020"), "{text_out}");
    assert!(
        !text_out.contains("E4001") && !text_out.contains("E4002"),
        "{text_out}"
    );
    assert!(!text_out.contains("E4005"), "{text_out}");
}

#[test]
fn a_missing_constructor_of_the_same_name_is_qualified() {
    let entry = "import Report\n\ndata Answer = | Yes | No\n\nf : Report.Answer -> Int\nf a = match a with\n  | Report.Yes -> 1";
    let checked = eml_test_support::check(eml_test_support::with_modules(
        entry,
        &[("Report.em", "pub data Answer = | Yes | No")],
    ));
    insta::assert_snapshot!(full(checked.files(), &checked.diagnostics), @r"
    E4001 6:7 `match` does not cover every value
      6:7 no arm matches some values
      note: not covered: `Report.No`
    ");
}

#[test]
fn missing_list_shapes_are_written_as_lists() {
    let text = "f : List Int -> Int\nf xs = match xs with\n  | [a] -> a";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 2:8 `match` does not cover every value
      2:8 no arm matches some values
      note: not covered: `[]`
    ");
}

#[test]
fn a_missing_empty_list_is_written_as_brackets() {
    let text = "f : List Int -> Int\nf xs = match xs with\n  | a :: rest -> a";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 2:8 `match` does not cover every value
      2:8 no arm matches some values
      note: not covered: `[]`
    ");
}

#[test]
fn an_open_list_is_written_with_right_associative_cons() {
    let text =
        "f : List Int -> Int\nf xs = match xs with\n  | [] -> 0\n  | [a] -> a\n  | [a, b] -> a";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 2:8 `match` does not cover every value
      2:8 no arm matches some values
      note: not covered: `_ :: _ :: _ :: _`
    ");
}

#[test]
fn lists_inside_other_patterns_need_no_parentheses() {
    let text = "f : Option (List (List Int)) -> Int\nf o = match o with\n  | None -> 0\n  | Some [] -> 0\n  | Some ([] :: _) -> 0\n  | Some ([_ , _] :: _) -> 0\n  | Some ((_ :: _ :: _ :: _) :: _) -> 0";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 2:7 `match` does not cover every value
      2:7 no arm matches some values
      note: not covered: `Some ([_] :: _)`
    ");
}

#[test]
fn a_literal_element_leaves_a_wildcard_in_the_example() {
    let text = "f : List Int -> Int\nf xs = match xs with\n  | [] -> 0\n  | [0] -> 0\n  | _ :: _ :: _ -> 0";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 2:8 `match` does not cover every value
      2:8 no arm matches some values
      note: not covered: `[_]`
    ");
}

#[test]
fn a_user_cons_like_constructor_keeps_its_own_spelling() {
    let text = "data Seq a =\n  | Empty\n  | a :+ Seq a\n\nf : Seq Int -> Int\nf s = match s with\n  | Empty -> 0";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 6:7 `match` does not cover every value
      6:7 no arm matches some values
      note: not covered: `_ :+ _`
    ");
}

#[test]
fn a_record_example_names_its_fields_and_leaves_out_wildcards() {
    let text = "data Shape =\n  | Rect { width : Int, high : Bool }\n  | Circle { radius : Int }\n  | Dot {}\n\nf : Option Shape -> Int\nf s = match s with\n  | Some Rect { high = True } -> 0\n  | None -> 1\n\ng : Shape -> Int\ng s = match s with\n  | Rect { high = True } -> 0\n  | Circle {} -> 1\n  | Dot {} -> 2";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 7:7 `match` does not cover every value
      7:7 no arm matches some values
      note: not covered: `Some Circle {}`, `Some Dot {}`
    E4001 12:7 `match` does not cover every value
      12:7 no arm matches some values
      note: not covered: `Rect { high = False }`
    ");
}

#[test]
fn a_refutable_local_function_parameter_is_e4003() {
    let text = "f : Option Int -> Int\nf o =\n  let go (Some x) = x\n  go o";
    insta::assert_snapshot!(diagnostics(text), @"
    E4003 3:11 this pattern does not match every value
      3:11 a parameter needs a pattern that matches every value
      note: not covered: `None`
    ");
}

/// `Bool`を`width`個取る`f`の式。`heads`の位置に`True`か`False`を置き、ほかは`_`にする。
fn bool_equation(width: usize, heads: &[(usize, &str)]) -> String {
    let mut text = String::from("f");
    for column in 0..width {
        let pat = heads
            .iter()
            .find(|(at, _)| *at == column)
            .map_or("_", |(_, head)| head);
        text.push(' ');
        text.push_str(pat);
    }
    text.push_str(" = 0\n");
    text
}

/// `Bool`を`width`個取って`Int`を返す`f`の型。
fn bool_signature(width: usize) -> String {
    format!("f : {}Int\n", "Bool -> ".repeat(width))
}

#[test]
fn a_catch_all_before_many_complete_columns_stops_at_the_catch_all() {
    // 最初の式がすべて`_`なので、後の式はどれも届かない。たどりはそこで止まらなければならず、列ごとに
    // 分けて進むと列の数の指数の時間がかかる
    let width = 24;
    let mut text = bool_signature(width);
    text.push_str(&bool_equation(width, &[]));
    for column in 0..width {
        text.push_str(&bool_equation(width, &[(column, "True")]));
        text.push_str(&bool_equation(width, &[(column, "False")]));
    }
    let checked = check(&text);
    let codes: Vec<String> = checked
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    assert_eq!(codes.len(), 2 * width, "{codes:?}");
    assert!(codes.iter().all(|code| code == "E4005"), "{codes:?}");
}

#[test]
fn a_pair_diagonal_is_checked_without_exploring_every_column() {
    // 式jは列jと列j+1が`True`の値だけに合い、最後の式がすべてを受ける。到達を決めないワイルドカードの行だけが
    // 残る部分行列を飛ばさなければ、列の数の指数の時間がかかる
    let width = 40;
    let mut text = bool_signature(width);
    for column in 0..width - 1 {
        text.push_str(&bool_equation(
            width,
            &[(column, "True"), (column + 1, "True")],
        ));
    }
    text.push_str(&bool_equation(width, &[]));
    let checked = check(&text);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
}

/// `as`は網羅性を変えない。中のパターンとして数える (docs/spec/exhaustiveness.md)。
#[test]
fn as_is_its_inner_pattern() {
    let text = "data Option a = | None | Some a\n\nf : Option Int -> Int\nf o = match o with\n  | Some n as s -> n\n\ng : Option Int -> Int\ng o = match o with\n  | _ as x -> 0\n  | None -> 1";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 4:7 `match` does not cover every value
      4:7 no arm matches some values
      note: not covered: `Main.None`
    E4004 10:5 unreachable `match` arm
      10:5 the arms above already match every value of this pattern
    ");
}

/// orパターンは選択肢のどれかに当たる値を覆う (docs/spec/exhaustiveness.md)。
#[test]
fn or_patterns_cover_their_alternatives() {
    let text = "data T = | A | B | C\n\nf : T -> Int\nf t = match t with\n  | A | B -> 0\n  | C -> 1\n\ng : T -> Int\ng t = match t with\n  | A | C -> 0\n\nh : T -> T -> Int\nh A B = 0\nh (B | C) _ = 1\nh _ (A | C) = 2";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 9:7 `match` does not cover every value
      9:7 no arm matches some values
      note: not covered: `B`
    ");
}

#[test]
fn nested_or_pattern() {
    let text = "data T = | A | B | C\ndata Option a = | None | Some a\n\nf : Option T -> Int\nf o = match o with\n  | Some (A | (B | C)) -> 0\n  | None -> 1\n\ng : Option T -> Int\ng o = match o with\n  | Some (A | B) | None -> 0";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 10:7 `match` does not cover every value
      10:7 no arm matches some values
      note: not covered: `Main.Some C`
    ");
}

#[test]
fn or_arm_unreachable_when_every_alternative_is_covered() {
    let text = "data T = | A | B | C\n\nf : T -> Int\nf t = match t with\n  | A -> 0\n  | B -> 1\n  | A | B -> 2\n  | C -> 3";
    insta::assert_snapshot!(diagnostics(text), @"
    E4004 7:5 unreachable `match` arm
      7:5 the arms above already match every value of this pattern
    ");
}

#[test]
fn refutable_or_pattern_in_let_is_e4003() {
    let text = "data T = | A Int | B Int | C\n\nf : T -> Int\nf t =\n  let (A n | B n) = t\n  n";
    insta::assert_snapshot!(diagnostics(text), @"
    E4003 5:8 this pattern does not match every value
      5:8 `let` needs a pattern that matches every value
      note: not covered: `C`
    ");
}

#[test]
fn or_literals() {
    let text = "f : Int -> Int\nf n = match n with\n  | 0 | 1 -> 0\n  | 2 | 1 -> 1\n  | _ -> 2\n\ng : String -> Int\ng s = match s with\n  | \"a\" | \"b\" -> 0";
    insta::assert_snapshot!(diagnostics(text), @"
    E4004 4:9 unreachable alternative of an or-pattern
      4:9 this alternative is never reached
    E4001 8:7 `match` does not cover every value
      8:7 no arm matches some values
      note: not covered: `_`
    ");
}

#[test]
fn an_unreachable_alternative_is_e4004() {
    // 腕は届くが、選択肢`A`は上の腕が覆う。等式ではE4005になる
    let text = "data T = | A | B | C\n\nf : T -> Int\nf t = match t with\n  | A -> 0\n  | A | B -> 1\n  | C -> 2\n\ng : T -> Int\ng A = 0\ng (A | B) = 1\ng C = 2";
    insta::assert_snapshot!(diagnostics(text), @"
    E4004 6:5 unreachable alternative of an or-pattern
      6:5 this alternative is never reached
    E4005 11:4 unreachable alternative of an or-pattern
      11:4 this alternative is never reached
    ");
}

#[test]
fn unreachable_alternatives_of_binding_patterns_are_e4004() {
    // `let`、ラムダ、節の引数のパターンでも、届かない選択肢を報告する (docs/spec/exhaustiveness.mdの「検査パス」)
    let text = "data P = | P Int Int\n\neffect Ask where\n  ask : Int -> Int\n\nf : P -> <Panic> Int\nf p =\n  let (P x _ | P _ x) = p\n  let g = fn (P y _ | P _ y) -> y\n  let h = handle ask 1 with\n    | ctl ask (n | n) k -> k n\n  x + g p + h";
    insta::assert_snapshot!(diagnostics(text), @"
    E4004 8:16 unreachable alternative of an or-pattern
      8:16 this alternative is never reached
    E4004 9:23 unreachable alternative of an or-pattern
      9:23 this alternative is never reached
    E4004 11:20 unreachable alternative of an or-pattern
      11:20 this alternative is never reached
    ");
}

#[test]
fn an_alternative_under_an_unreachable_alternative_is_reported_once() {
    // `Some (A | B)`が届かないので、その中の`A`と`B`は報告しない
    let text = "data T = | A | B\ndata Option a = | None | Some a\n\nf : Option T -> Int\nf o = match o with\n  | Some _ -> 0\n  | None | Some (A | B) -> 1";
    insta::assert_snapshot!(diagnostics(text), @"
    E4004 7:12 unreachable alternative of an or-pattern
      7:12 this alternative is never reached
    ");
}

#[test]
fn a_wildcard_alternative_makes_the_later_ones_unreachable() {
    let text = "data T = | A | B\n\nf : T -> Int\nf t = match t with\n  | _ | A -> 0";
    insta::assert_snapshot!(diagnostics(text), @"
    E4004 5:9 unreachable alternative of an or-pattern
      5:9 this alternative is never reached
    ");
}

#[test]
fn guarded_arms_cover_nothing() {
    // ガードのある腕は値を覆わない。漏れの例は、ガードのない腕だけから求める (docs/spec/exhaustiveness.mdの「検査パス」)
    let text = "f : Bool -> Int -> Int\nf b n = match b with\n  | True when n > 0 -> 1\n  | False -> 0\n\ng : Int -> Int\ng n = match n with\n  | m when m > 0 -> 1\n  | m when m <= 0 -> 0";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 2:9 `match` does not cover every value
      2:9 no arm matches some values
      note: not covered: `True`
      note: an arm with a guard does not count toward covering a value
    E4001 7:7 `match` does not cover every value
      7:7 no arm matches some values
      note: not covered: `_`
      note: an arm with a guard does not count toward covering a value
    ");
}

#[test]
fn guarded_catch_all_then_catch_all() {
    let text = "f : Int -> Int\nf n = match n with\n  | m when m > 0 -> 1\n  | _ when n < 0 -> 2\n  | _ -> 0";
    insta::assert_snapshot!(diagnostics(text), @"");
}

#[test]
fn guarded_arm_after_a_catch_all_is_unreachable() {
    let text = "data Option a = | None | Some a\n\nf : Option Int -> Int\nf o = match o with\n  | Some x when x > 0 -> x\n  | _ -> 0\n  | None when True -> 1";
    insta::assert_snapshot!(diagnostics(text), @"
    E4004 7:5 unreachable `match` arm
      7:5 the arms above already match every value of this pattern
    ");
}

#[test]
fn a_guarded_catch_all_alternative_hides_the_rest_of_its_arm() {
    // ガードが偽なら次の腕へ進むので、`_`の選択肢より後ろの選択肢は試されない (docs/spec/exhaustiveness.mdの「検査パス」)
    let text = "data T = | A | B\n\nf : T -> Bool -> Int\nf t c = match t with\n  | _ | A when c -> 1\n  | _ -> 0";
    insta::assert_snapshot!(diagnostics(text), @"
    E4004 5:9 unreachable alternative of an or-pattern
      5:9 this alternative is never reached
    ");
}

#[test]
fn many_guarded_constructor_arms() {
    // ガードのある腕だけを持つコンストラクタは、ガードのない腕で覆われていなければ漏れに挙がる
    let text = "data Shape = | Circle Int | Rect Int Int | Dot\n\nf : Shape -> Int\nf s = match s with\n  | Circle r when r > 10 -> 1\n  | Rect w h when w == h -> 2\n  | Circle r when r > 5 -> 3\n  | Rect w _ when w > 0 -> 4\n  | Circle _ -> 5\n  | Dot -> 6";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 4:7 `match` does not cover every value
      4:7 no arm matches some values
      note: not covered: `Rect _ _`
      note: an arm with a guard does not count toward covering a value
    ");
}

#[test]
fn guarded_equations_cover_nothing() {
    // 等式もガードを持つと値を覆わない。注記は腕と同じである
    let text = "f : Int -> Int\nf n when n > 0 = 1\nf n when n <= 0 = 0\n\ng : Int -> Int\ng n when n > 0 = 1";
    insta::assert_snapshot!(diagnostics(text), @"
    E4002 1:1 the equations of `f` do not cover every argument
      1:1 `f` is not defined for some arguments
      2:1 an equation of `f`
      3:1 an equation of `f`
      note: not covered: `f _`
      note: an arm with a guard does not count toward covering a value
    E4002 5:1 the equation of `g` does not cover every argument
      5:1 `g` is not defined for some arguments
      6:1 this equation does not match every argument
      note: not covered: `g _`
      note: an arm with a guard does not count toward covering a value
    ");
}

#[test]
fn a_guarded_equation_after_a_catch_all_is_e4005() {
    let text = "f : Int -> Int\nf n = n\nf n when n > 0 = 1";
    insta::assert_snapshot!(diagnostics(text), @"
    E4005 3:3 unreachable equation
      3:3 the equations above already match these arguments
    ");
}

#[test]
fn a_cut_short_arm_does_not_make_the_later_ones_unreachable() {
    // `if`のガードは構文の誤りで、腕は本体を持たない。その腕が全部を覆うものとして、後の腕を届かないと言わない
    let text = "f : Int -> Int\nf n = match n with\n  | _ if n > 1 -> 1\n  | 3 -> 4\n  | _ -> 2";
    insta::assert_snapshot!(diagnostics(text), @"
    E0011 3:7 expected `->`
      3:7 found `if`
      help: a guard is written `when c`; an `if` expression goes after `->`
    ");
}

#[test]
fn a_cut_short_equation_does_not_make_the_later_ones_unreachable() {
    let text = "f : Int -> Int\nf _ if True = 1\nf 3 = 4\nf _ = 2";
    insta::assert_snapshot!(diagnostics(text), @"
    E0011 2:5 expected `=`
      2:5 found `if`
      help: a guard is written `when c`; an `if` expression goes after `=`
    ");
}

#[test]
fn a_cut_short_arm_alone_does_not_report_a_missing_case() {
    let text = "f : Int -> Int\nf n = match n with\n  | _ if n > 1 -> 1";
    insta::assert_snapshot!(diagnostics(text), @"
    E0011 3:7 expected `->`
      3:7 found `if`
      help: a guard is written `when c`; an `if` expression goes after `->`
    ");
}

#[test]
fn an_arm_with_an_unrelated_body_error_still_reports_a_missing_case() {
    // 本体の誤り (E1006) は、腕のパターンの網羅性を隠さない。隠すのは読み残したガードだけである
    let text = "data T = | A | B | C\n\nf : T -> Int\nf x = match x with\n  | A -> 1 == 1 == 2\n  | B -> 2";
    insta::assert_snapshot!(diagnostics(text), @"
    E4001 4:7 `match` does not cover every value
      4:7 no arm matches some values
      note: not covered: `C`
    E1006 5:17 `==` and `==` cannot be combined without parentheses
      5:17 use parentheses to group the operators
    ");
}

#[test]
fn an_equation_with_an_unrelated_body_error_still_reports_a_missing_case() {
    let text = "data T = | A | B | C\n\nf : T -> Int\nf A = 1 == 1 == 2\nf B = 2";
    insta::assert_snapshot!(diagnostics(text), @"
    E4002 3:1 the equations of `f` do not cover every argument
      3:1 `f` is not defined for some arguments
      4:1 an equation of `f`
      5:1 an equation of `f`
      note: not covered: `f C`
    E1006 4:14 `==` and `==` cannot be combined without parentheses
      4:14 use parentheses to group the operators
    ");
}

/// 隠した領域は網羅の検査に影響しない (docs/spec/types.mdの「隠した領域」)。
#[test]
fn hidden_regions_do_not_change_exhaustiveness() {
    let text = "import std.Arena (Ref)\n\ndata T h = | T Int (Option (Ref h Int))\ndata B = | forall h. B (T h) (T h) | E\n\nf : B -> Int\nf b = match b with\n  | B (T 1 _) _ -> 1\n  | E -> 0\n\ng : B -> Int\ng b = match b with\n  | B _ _ -> 1\n  | E -> 0\n  | B (T 1 _) _ -> 2\n\nmain : Unit -> <IO> Unit\nmain () = ()\n";
    insta::assert_debug_snapshot!(crate::common::check_short(text), @r#"
    [
        "E4001 7:7 `match` does not cover every value",
        "E4004 15:5 unreachable `match` arm",
    ]
    "#);
}
