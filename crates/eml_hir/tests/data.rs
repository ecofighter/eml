//! `data` の宣言、コンストラクタ、型の適用、パターン、`match` の変換。

use crate::common::{diagnostics, fixes, lower_text, module_report};
use eml_hir::{Body, ExprKind, Program, TypeDefKind};

#[test]
fn data_declarations_become_items() {
    let text = "data Option a =\n  | None\n  | Some a\n\ndata List a = | Nil | a :+ List a\n\nf : Option Int -> List (Option Int)\nf o = Some 1 :+ Nil";
    insta::assert_snapshot!(lower_text(text), @"
    data Option a
      | None
      | Some a
    data List a
      | Nil
      | a :+ Main.List a
    f : Main.Option Int -> Main.List (Main.Option Int)
    f o#0 = (:+ (Some 1) Nil)
    ");
}

#[test]
fn match_arms_and_constructor_patterns() {
    let text = "data Option a = | None | Some a\n\nf : Option (Option Int) -> Int\nf o = match o with\n  | Some (Some n) -> n\n  | Some None -> 1\n  | None -> 0\n\ng : Option Int -> Int\ng (Some x) =\n  let Some y = Some x\n  (fn (Some z) -> z) (Some y)";
    insta::assert_snapshot!(lower_text(text), @"
    data Option a
      | None
      | Some a
    f : Main.Option (Main.Option Int) -> Int
    f o#0 = (match o#0 with | Some (Some n#1) -> n#1 | Some None -> 1 | None -> 0)
    g : Main.Option Int -> Int
    g (Some x#0) = {
      let Some y#1 = (Some x#0)
      ((fn (Some z#2) -> z#2) (Some y#1))
    }
    ");
}

#[test]
fn infix_constructors_and_a_declared_cons() {
    // ユーザーの `::` は予約されていて E1044 になるが、宣言したコンストラクタはそのまま置く。そのため、後の段階に誤りが連鎖しない。
    // fixity は、宣言どおり `infixr 5` で組む (docs/spec/declarations.md の「`data` と `type`」)
    let text = "infixr 5 ::\ndata L = | E | Int :: L\n\nf : Int -> L\nf x = x :: x :: E\n\ng : L -> Int\ng l = match l with | h :: _ -> h | E -> 0";
    insta::assert_snapshot!(lower_text(text), @"
    data L
      | E
      | Int :: L
    f : Int -> L
    f x#0 = (:: x#0 (:: x#0 E))
    g : L -> Int
    g l#0 = (match l#0 with | h#1 :: _ -> h#1 | E -> 0)
    ---
    E1044 2:20 the constructor `::` is reserved for lists
    ");
}

fn body<'m>(program: &'m Program, name: &str) -> &'m Body {
    program
        .functions()
        .find(|(_, function)| function.name == name)
        .and_then(|(id, _)| program.body(id))
        .expect("the body")
}

#[test]
fn match_arms_bind_their_pattern_variables_only_in_the_arm() {
    let text = "data Option a = | None | Some a\n\nf : Option Int -> Int -> Int\nf o k = (fn u -> match o with | Some x -> x + k | None -> u) 0";
    let module = eml_test_support::lower_clean(text).into_stage().program;
    let body = body(&module, "f");
    let names = |locals: Vec<eml_hir::LocalId>| -> Vec<String> {
        locals
            .iter()
            .map(|&local| body.locals[local].name.clone())
            .collect()
    };
    let (_, expr) = body
        .exprs
        .iter()
        .find(|(_, expr)| matches!(expr.kind, ExprKind::Lambda(_)))
        .expect("the lambda");
    let ExprKind::Lambda(closure) = &expr.kind else {
        unreachable!();
    };
    // 枝のパターンの `x` は捕まえる変数に入らない
    assert_eq!(names(body.closure_captures(closure)), ["o", "k"]);
    let (id, arms) = body
        .exprs
        .iter()
        .find_map(|(id, expr)| match &expr.kind {
            ExprKind::Match { arms, .. } => Some((id, arms)),
            _ => None,
        })
        .expect("the match");
    assert_eq!(names(body.pat_bindings(arms[0].pat)), ["x"]);
    let mut children = Vec::new();
    body.walk_child_exprs(id, |child| children.push(child));
    assert_eq!(children.len(), 3, "the scrutinee and the two arm bodies");
}

#[test]
fn infix_constructor_patterns_group_like_expressions() {
    // fixity の宣言がない `:+` は `infixl 9` なので、パターンも式も左に組む (docs/spec/declarations.md)
    let text = "data T = | L | T :+ Int\n\nf : T -> T\nf t = match t with | a :+ b :+ c -> a :+ b :+ c | L -> L";
    insta::assert_snapshot!(lower_text(text), @r"
    data T
      | L
      | T :+ Int
    f : T -> T
    f t#0 = (match t#0 with | (a#1 :+ b#2) :+ c#3 -> (:+ (:+ a#1 b#2) c#3) | L -> L)
    ");
}

#[test]
fn type_names_and_constructors_must_be_unique() {
    let text = "data A = | X | X\n\ndata B a a = | Y\n\ndata C = | X\n\ndata A = | Z\n\neffect C where\n  op : Unit -> Unit";
    assert_eq!(
        diagnostics(text),
        [
            "E1003 1:16 `X` is defined more than once",
            "E1003 3:10 `a` is defined more than once",
            "E1003 5:12 `X` is defined more than once",
            "E1003 7:6 `A` is defined more than once",
            "E1003 9:8 `C` is defined more than once",
        ]
    );
}

#[test]
fn field_types_and_type_arguments_are_checked() {
    let text = "data P a = | P a b (Int -> <e> Int)\n\ndata Q = | Q (P Int Int) P (Int Int)\n\nf : P -> Int\nf x = 1";
    assert_eq!(
        diagnostics(text),
        [
            "E1002 1:18 cannot find type variable `b`",
            "E1002 1:29 cannot find row variable `e`",
            "E1015 3:15 `P` takes 1 type argument, but 2 were given",
            "E1015 3:26 `P` takes 1 type argument, but 0 were given",
            "E1015 3:29 `Int` takes 0 type arguments, but 1 was given",
            "E1015 5:5 `P` takes 1 type argument, but 0 were given",
        ]
    );
}

#[test]
fn constructor_patterns_are_resolved_and_counted() {
    // 名前の引けないパターンの中の変数 (`a`) も束縛するので、枝の本体で E1001 を連鎖させない
    let text = "data Option a = | None | Some a\n\nf : Option Int -> Int\nf o = match o with\n  | Some x y -> x\n  | None z -> 0\n  | Nothing -> 0\n  | Some (Pair a b) -> a";
    assert_eq!(
        diagnostics(text),
        [
            "E1016 5:5 `Some` takes 1 argument, but 2 were given",
            "E1016 6:5 `None` takes 0 arguments, but 1 was given",
            "E1001 7:5 cannot find constructor `Nothing`",
            "E1001 8:11 cannot find constructor `Pair`",
        ]
    );
}

#[test]
fn a_name_is_bound_once_per_pattern_and_per_equation() {
    // 別の `let` の束縛は別の組なので、引数の `p` を隠してよい
    let text = "data Pair a b = | Pair a b\n\nf : Int -> Int -> Int\nf x x = x\n\ng : Pair Int Int -> Int\ng p =\n  let Pair y y = p\n  let p = y\n  p";
    assert_eq!(
        diagnostics(text),
        [
            "E1017 4:5 `x` is bound more than once",
            "E1017 8:14 `y` is bound more than once",
        ]
    );
}

#[test]
fn bool_is_a_data_type_of_the_prelude() {
    let lowered = eml_test_support::lower_clean("f : Bool -> Bool\nf b = b && True");
    let program = &lowered.program;
    let TypeDefKind::Data { constructors } = &program[program.lang.bool].kind else {
        panic!("`Bool` is a data type");
    };
    let tags: Vec<(&str, u32)> = constructors
        .iter()
        .map(|&id| (program[id].name.as_str(), program[id].tag))
        .collect();
    assert_eq!(tags, [("False", 0), ("True", 1)]);
    assert_eq!(program[program.lang.false_ctor].name, "False");
    assert_eq!(program[program.lang.true_ctor].name, "True");
}

#[test]
fn data_without_constructors_is_reported_in_a_user_module() {
    assert_eq!(
        diagnostics("data Empty\nf : Empty -> Int\nf e = 1"),
        ["E1025 1:6 `Empty` has no constructors"]
    );
}

#[test]
fn data_missing_its_equals_sign_is_not_reported_as_having_no_constructors() {
    assert_eq!(
        diagnostics("data T | A | B\nf : T\nf = A"),
        ["E0011 1:8 expected `=`"]
    );
}

#[test]
fn only_the_prelude_declares_the_cons_constructor() {
    assert_eq!(
        diagnostics("data Seq a =\n  | Empty\n  | a :: Seq a"),
        ["E1044 3:7 the constructor `::` is reserved for lists"]
    );
}

#[test]
fn data_kind_annotations_are_lowered() {
    insta::assert_snapshot!(lower_text("data Token : Lin =\n  | Token"), @"
    data Token : Lin
      | Token
    ");
    assert_eq!(
        diagnostics("data A : Unr =\n  | A"),
        ["E0004 1:10 declaring a type `Unr` is not supported yet"]
    );
    assert_eq!(
        diagnostics("data B : Row =\n  | B"),
        ["E1049 1:10 `Row` is not a kind"]
    );
}

#[test]
fn row_parameters_are_lowered() {
    let text = "data Iter <e> a =\n  | Done\n  | More a (once Unit -> <e> Iter <e> a)\n\nlines : Int -> Iter <IO> Int\nlines n = Done\n\ntake : Int -> Iter <e> a -> Iter <e> a\ntake n it = it\n\nempty : Iter <> a\nempty = Done";
    insta::assert_snapshot!(lower_text(text), @"
    data Iter <e> a
      | Done
      | More a (once Unit -> <e> Iter <e> a)
    lines : Int -> Iter <IO> Int
    lines n#0 = Done
    take : Int -> Iter <e> a -> Iter <e> a
    take n#0 it#1 = it#1
    empty : Iter <> a
    empty = Done
    ");
}

#[test]
fn argument_sorts_are_checked() {
    let text = "data Iter <e> a =\n  | Done\n\nf : Iter e Int -> Int\nf x = 0\n\ng : Iter Int Int -> Int\ng x = 0\n\nh : List <IO> -> Int\nh x = 0\n\nk : Iter Int -> Int\nk x = 0";
    assert_eq!(
        diagnostics(text),
        [
            "E1048 4:10 `Iter` takes a row here",
            "E1048 7:10 `Iter` takes a row here",
            "E1048 10:10 `List` takes a type here",
            "E1015 13:5 `Iter` takes 2 type arguments, but 1 was given",
        ]
    );
}

#[test]
fn a_bare_row_name_gets_a_fix() {
    let text = "data Iter <e> a =\n  | Done\n\nf : Iter e Int -> Int\nf x = 0";
    assert_eq!(
        fixes(text),
        ["E1048 4:10 write `<e>`", "  4:10..4:11 \"<e>\""]
    );
}

#[test]
fn parameter_names_are_shared_between_sorts() {
    assert_eq!(
        diagnostics("data T <e> e =\n  | T"),
        ["E1003 1:12 `e` is defined more than once"]
    );
}

#[test]
fn types_with_row_parameters_cannot_have_instances() {
    let text = "data H <e> =\n  | H (Unit -> <e> Unit)\n  deriving (Eq)\n\ndata G <e> =\n  | G Int\n\ninstance Show (G <e>) where\n  show _ = \"g\"";
    assert_eq!(
        diagnostics(text)
            .iter()
            .map(|d| &d[..5])
            .collect::<Vec<_>>(),
        ["E0004", "E0004"]
    );
}

#[test]
fn as_binds_after_its_pattern() {
    // `as`の名前は中のパターンの変数の後に束縛する (docs/spec/expressions.mdの「orパターンと`as`パターン」)
    let text = "f : List Int -> Int\nf xs = match xs with\n  | x :: (y :: _ as rest) as l -> x\n  | _ -> 0";
    insta::assert_snapshot!(lower_text(text), @"
    f : List Int -> Int
    f xs#0 = (match xs#0 with | x#1 :: (y#2 :: _ as rest#3) as l#4 -> x#1 | _ -> 0)
    ");
    let module = eml_test_support::lower_clean(text).into_stage().program;
    let body = body(&module, "f");
    let arms = body
        .exprs
        .iter()
        .find_map(|(_, expr)| match &expr.kind {
            ExprKind::Match { arms, .. } => Some(arms),
            _ => None,
        })
        .expect("the match");
    let names: Vec<&str> = body
        .pat_bindings(arms[0].pat)
        .into_iter()
        .map(|local| body.locals[local].name.as_str())
        .collect();
    assert_eq!(names, ["x", "y", "rest", "l"]);
}

#[test]
fn as_with_the_same_name_is_e1017() {
    assert_eq!(
        diagnostics("f : Int -> Int\nf (x as x) = x"),
        ["E1017 2:9 `x` is bound more than once"]
    );
}

#[test]
fn or_alternatives_share_locals() {
    // どの選択肢も同じ局所変数を結ぶ (docs/spec/expressions.mdの「orパターンと`as`パターン」)
    let text = "data T = | A Int | B Int Int | C\n\nf : T -> Int\nf t = match t with\n  | A x | B x _ | B _ x -> x\n  | C -> 0";
    insta::assert_snapshot!(lower_text(text), @"
    data T
      | A Int
      | B Int Int
      | C
    f : T -> Int
    f t#0 = (match t#0 with | A x#1 | B x#1 _ | B _ x#1 -> x#1 | C -> 0)
    ");
}

#[test]
fn or_alternative_missing_a_variable_is_e1062() {
    let text = "data T = | A Int | B Int Int\n\nf : T -> Int\nf t = match t with\n  | B x y | A x -> x + y";
    insta::assert_snapshot!(module_report(text, &[]), @"
    E1062 test.em 5:13 every alternative of an or-pattern must bind the same names
      test.em 5:13 this alternative does not bind `y`
    ");
}

#[test]
fn or_alternative_with_an_extra_variable_is_e1062() {
    let text =
        "data T = | A Int | B Int Int\n\nf : T -> Int\nf t = match t with\n  | A x | B x y -> x";
    insta::assert_snapshot!(module_report(text, &[]), @"
    E1062 test.em 5:11 every alternative of an or-pattern must bind the same names
      test.em 5:11 this alternative binds `y`, which the first alternative does not
    ");
}

#[test]
fn each_alternative_is_compared_with_the_first() {
    // 1つの誤りに1つの診断を出す。最初の選択肢は比べる元なので、診断を受けない
    // (docs/spec/expressions.mdの「orパターンと`as`パターン」)
    let text = "data T = | A Int | B Int Int | C Int\n\nf : T -> Int\nf t = match t with\n  | A x | B x y | C x -> x\n\ng : T -> Int\ng t = match t with\n  | A x | C y -> 0\n  | B _ _ -> 0";
    insta::assert_snapshot!(module_report(text, &[]), @"
    E1062 test.em 5:11 every alternative of an or-pattern must bind the same names
      test.em 5:11 this alternative binds `y`, which the first alternative does not
    E1062 test.em 9:11 every alternative of an or-pattern must bind the same names
      test.em 9:11 this alternative does not bind `x` and binds `y`, which the first alternative does not
    ");
}

#[test]
fn an_alternative_with_a_missing_pattern_skips_the_check() {
    // 誤りの跡のある選択肢の名前は分からないので、E1016から続くE1062を出さない
    let text = "data T = | A Int | B Int\n\nf : T -> Int\nf t = match t with\n  | A x y | B x -> x";
    insta::assert_snapshot!(module_report(text, &[]), @"
    E1016 test.em 5:5 `A` takes 1 argument, but 2 were given
      test.em 5:5 expected 1 argument
    ");
}

#[test]
fn duplicate_inside_one_alternative_is_e1017() {
    let text =
        "data T = | A Int | B Int Int\n\nf : T -> Int\nf t = match t with\n  | A x | B x x -> x";
    assert_eq!(
        diagnostics(text),
        ["E1017 5:15 `x` is bound more than once"]
    );
}

#[test]
fn as_in_one_alternative_is_e1062_with_help() {
    // `as`は左の選択肢だけに名前を付ける。`A x | B x as y`は`A x | (B x as y)`である
    let text =
        "data T = | A Int | B Int\n\nf : T -> Int\nf t = match t with\n  | A x | B x as y -> x";
    insta::assert_snapshot!(module_report(text, &[]), @"
    E1062 test.em 5:11 every alternative of an or-pattern must bind the same names
      test.em 5:11 this alternative binds `y`, which the first alternative does not
      help: to name the whole pattern, write `(… | …) as y`
    ");
}

#[test]
fn as_in_every_alternative_shares_the_local() {
    let text = "data T = | A Int | B Int\n\nf : T -> T\nf t = match t with\n  | (A _ as y) | (B _ as y) -> y\n\ng : T -> T\ng t = match t with\n  | (A _ | B _) as y -> y";
    insta::assert_snapshot!(lower_text(text), @"
    data T
      | A Int
      | B Int
    f : T -> T
    f t#0 = (match t#0 with | A _ as y#1 | B _ as y#1 -> y#1)
    g : T -> T
    g t#0 = (match t#0 with | (A _ | B _) as y#1 -> y#1)
    ");
}

#[test]
fn guard_sees_pattern_variables() {
    // ガードは腕のパターンが結んだ名前を見る (docs/spec/expressions.mdの「ガード」)
    let text = "data Option a = | None | Some a\n\nf : Option Int -> Int\nf o = match o with\n  | Some x when x > 0 -> x\n  | _ -> 0";
    insta::assert_snapshot!(lower_text(text), @"
    data Option a
      | None
      | Some a
    f : Main.Option Int -> Int
    f o#0 = (match o#0 with | Some x#1 when (@core.Prelude.> x#1 0) -> x#1 | _ -> 0)
    ");
}

#[test]
fn guard_is_lowered_in_the_arm_scope() {
    // ほかの腕のパターンの名前は見えない。2つ目の腕のガードの`x`は引数の`x`である
    let text = "data Option a = | None | Some a\n\nf : Int -> Option Int -> Int\nf x o = match o with\n  | Some x when x > 0 -> x\n  | _ when x > 1 -> x\n  | None when y > 0 -> 0\n  | _ -> 0";
    insta::assert_snapshot!(lower_text(text), @"
    data Option a
      | None
      | Some a
    f : Int -> Main.Option Int -> Int
    f x#0 o#1 = (match o#1 with | Some x#2 when (@core.Prelude.> x#2 0) -> x#2 | _ when (@core.Prelude.> x#0 1) -> x#0 | None when (@core.Prelude.> <missing> 0) -> 0 | _ -> 0)
    ---
    E1001 7:15 cannot find value `y`
    ");
}

#[test]
fn an_equation_guard_goes_on_its_arm() {
    // 等式のガードは腕のガードと同じで、引数のパターンの名前を見る (docs/spec/declarations.mdの「シグネチャと等式」)
    let text = "f : Int -> Int -> Int\nf x y when x > y = x\nf _ y = y";
    insta::assert_snapshot!(lower_text(text), @"
    f : Int -> Int -> Int
    f $0#0 $1#1 = (match ($0#0, $1#1) with | (x#2, y#3) when (@core.Prelude.> x#2 y#3) -> x#2 | (_, y#4) -> y#4)
    ");
}

#[test]
fn a_single_guarded_equation_is_a_match() {
    // 1つの等式でも、ガードがあれば偽の道が要るので`match`になる
    let text = "f : Int -> Int\nf x when x > 0 = x";
    insta::assert_snapshot!(lower_text(text), @"
    f : Int -> Int
    f $0#0 = (match $0#0 with | x#1 when (@core.Prelude.> x#1 0) -> x#1)
    ");
}

#[test]
fn a_nested_or_pattern_reports_its_mistake_once() {
    // 内のorパターンが外へ渡すのは最初の選択肢の名前だけなので、外の比べ方は`y`を挙げない
    let text = "data T = | A Int | B Int Int | C Int\n\nf : T -> Int\nf t = match t with\n  | (A x | B x y) | C x -> x";
    insta::assert_snapshot!(module_report(text, &[]), @"
    E1062 test.em 5:12 every alternative of an or-pattern must bind the same names
      test.em 5:12 this alternative binds `y`, which the first alternative does not
    ");
}

/// 隠した領域は宣言の表示に残り、フィールドでは名前で表示される (docs/spec/types.mdの「隠した領域」)。
#[test]
fn hidden_regions_belong_to_one_constructor() {
    let text = "import std.Arena (Ref)\n\ndata N a = | A a | forall h g. N (Ref h a) (Ref g Int) | forall h. M (Ref h Int)\n\nf : N Int -> Int\nf n = match n with\n  | N _ _ -> 1\n  | _ -> 0";
    insta::assert_snapshot!(lower_text(text), @"
    data N a
      | A a
      | forall h g. N (Ref h a) (Ref g Int)
      | forall h. M (Ref h Int)
    f : N Int -> Int
    f n#0 = (match n#0 with | N _ _ -> 1 | _ -> 0)
    ");
}

/// 領域かどうかは、相互に再帰する宣言を通した最小の不動点で決まる。使われない型引数は領域でない
/// (docs/spec/types.mdの「隠した領域」)。
#[test]
fn a_parameter_is_a_region_through_other_declarations() {
    let region = "import std.Arena (Heap, Ref)\n\ndata P h = | P (Q h) | E\ndata Q h = | Q (P h) (Ref h Int) (Unit -> <Heap h> Int)\ndata Box = | forall h. Box (List (P h))";
    insta::assert_debug_snapshot!(diagnostics(region), @"[]");
    let unused = "data P h = | P (Q h) | E\ndata Q h = | Q (P h)\ndata Box = | forall h. Box (P h)";
    insta::assert_debug_snapshot!(diagnostics(unused), @r#"
    [
        "E1067 3:21 `h` is hidden but is not a region",
    ]
    "#);
    let value = "import std.Arena (Ref)\n\ndata P h = | P (Q h) (Ref h Int)\ndata Q h = | Q (P h) (Unit -> h)\ndata Box = | forall h. Box (P h)";
    insta::assert_debug_snapshot!(diagnostics(value), @r#"
    [
        "E1069 3:19 `h` is used both as a region and as a type",
        "E1069 4:31 `h` is used both as a region and as a type",
        "E1067 5:21 `h` is hidden but is not a region",
    ]
    "#);
}

/// `Heap h`のラベルしか名指さない領域は、宣言する関数の型で断る。コンストラクタはフィールドから宣言した型への関数、操作は
/// エフェクトを起こす関数なので、`data`とエフェクトの型引数はいつも名指される (docs/spec/types.mdの「領域の型引数」)。
#[test]
fn each_declaration_names_its_regions() {
    const ENTRY: &str = "(Unit -> <Heap h> Int)";
    let accepted = [
        "data J h = J (Unit -> <Heap h> Int)",
        "data L h = L (Option (R h)) (Unit -> <Heap h> Int)\ndata R h = R (L h)",
        "data R h = R (L h)\ndata L h = L (Option (R h)) (Unit -> <Heap h> Int)",
        "data J h = J (Unit -> <Ask (Unit -> <Heap h> Int)> Int)",
        "data B = forall h. B (Option (Ref h Int)) (Unit -> <Heap h> Int)",
        "data B = forall h. B (J h) (Unit -> <Heap h> Int)\ndata J h = J (Unit -> <Heap h> Int)",
        "effect E h where\n  e : (Unit -> <Heap h> Int) -> Int",
        "f : (Unit -> <Heap h> Int) -> <Peek h> Int\nf g = 1",
        "class C t where\n  m : t -> Ref h Int -> (Unit -> <Heap h> Int) -> Int",
    ];
    let refused = [
        format!("f : {ENTRY} -> Int\nf g = 1"),
        "f : Unit -> <Heap h> Int\nf () = 1".to_string(),
        format!("class C t where\n  m : t -> {ENTRY} -> Int"),
        format!("effect E where\n  e : {ENTRY} -> Int"),
        format!("effect E k where\n  e : Ref k Int -> {ENTRY} -> Int"),
        format!("data B = forall h. B {ENTRY}"),
        format!("data B = forall h. B (Unit -> <Ask {ENTRY}> Int)"),
    ];
    let found = |text: &str| {
        diagnostics(&format!(
            "import std.Arena (Heap, Ref)\n\neffect Ask a where\n  ask : Unit -> a\n\neffect Peek h where\n  peek : Unit -> Ref h Int\n\n{text}\n"
        ))
    };
    for text in accepted {
        assert_eq!(found(text), Vec::<String>::new(), "{text}");
    }
    for text in refused {
        let found = found(&text);
        assert!(
            found.len() == 1 && found[0].starts_with("E1070 "),
            "{text}\n{found:?}"
        );
    }
}
