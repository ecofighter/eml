//! 型付き HIR からブロックの列への変換 (docs/spec/core-ir.md)。translate の直後の形を見る。

use crate::common::{
    core_text, core_text_files, core_text_with_origins, function, if_switches, lir_text,
};
use eml_core_ir::Pass;
use eml_core_ir::text::{read, write};
use eml_lir::{Mark, StmtKind, TermKind};

#[test]
fn hello_world() {
    insta::assert_snapshot!(core_text("main : Unit -> <IO> Unit\nmain () = println \"hi\"", Pass::Translate), @r#"
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    entry entry$main
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
    fn main(p.0: unit) -> unit {
      let s.1: obj = const "hi"
      let t.2: unit = extern std.Prelude.println(s.1)
      return t.2
    }
    "#);
}

#[test]
fn a_value_if_with_one_exit_continues_in_the_same_block() {
    // 条件が定数なので続きへ向かうのは then の枝だけで、続きのブロックを作らずに同じブロックで続ける
    let text =
        "main : Unit -> <IO> Unit\nmain () =\n  let n = if True then 1 else 2\n  println (show n)";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "main"), @r#"
    fn main(p.0: unit) -> unit {
      let t.1: obj = extern "core.Prelude.Show Int.show"(1)
      let t.2: unit = extern std.Prelude.println(t.1)
      return t.2
    }
    "#);
}

#[test]
fn a_continuation_entered_by_two_jumps_is_a_merge_block() {
    let text = "pick : Bool -> <Panic> Int\npick b =\n  let n = if b then 1 else 2\n  n + 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (pick True))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "pick"), @"
    fn pick(b.0: enum) -> int {
      switch b.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      jump b3(2)
    b2:
      jump b3(1)
    b3(t.1: int):
      let t.2: int = extern \"core.Prelude.Num Int.+\"(t.1, 1)
      return t.2
    }
    ");
}

#[test]
fn and_branches_without_building_a_bool() {
    // `a && b` は HIR で `if a then b else False` になる。`False` の枝は値を作らずに else へ向かい、else には2本が
    // 入るので、`switch` の行き先は `jump` だけを持つ辺のブロックになる
    let text = "inside : Int -> Int -> String\ninside a b = if a < b && b < 10 then \"in\" else \"out\"\n\nmain : Unit -> <IO> Unit\nmain () = println (inside 1 2)";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "inside"), @r#"
    fn inside(a.0: int, b.1: int) -> obj {
      let t.2: enum = extern "core.Prelude.Ord Int.<"(a.0, b.1)
      switch t.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      jump b5()
    b2:
      let t.3: enum = extern "core.Prelude.Ord Int.<"(b.1, 10)
      switch t.3 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b3:
      jump b5()
    b4:
      let s.4: obj = const "in"
      return s.4
    b5:
      let s.5: obj = const "out"
      return s.5
    }
    "#);
}

#[test]
fn or_branches_without_building_a_bool() {
    let text = "outside : Int -> Int -> String\noutside a b = if a < 0 || b < 0 then \"out\" else \"in\"\n\nmain : Unit -> <IO> Unit\nmain () = println (outside 1 2)";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "outside"), @r#"
    fn outside(a.0: int, b.1: int) -> obj {
      let t.2: enum = extern "core.Prelude.Ord Int.<"(a.0, 0)
      switch t.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.3: enum = extern "core.Prelude.Ord Int.<"(b.1, 0)
      switch t.3 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b2:
      jump b5()
    b3:
      let s.4: obj = const "in"
      return s.4
    b4:
      jump b5()
    b5:
      let s.5: obj = const "out"
      return s.5
    }
    "#);
}

#[test]
fn a_nested_if_in_a_condition_meets_at_one_switch() {
    // 内側の2つの枝は値が分からないので、どちらも未知の値のラベルへ向かう。2本が入るのでラベルを引数のある
    // ブロックとして置き、そこで1回だけ `switch` する
    let text = "choose : Bool -> Bool -> Bool -> String\nchoose a b c = if (if a then b else c) then \"yes\" else \"no\"\n\nmain : Unit -> <IO> Unit\nmain () = println (choose True False True)";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "choose"), @r#"
    fn choose(a.0: enum, b.1: enum, c.2: enum) -> obj {
      switch a.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      jump b3(c.2)
    b2:
      jump b3(b.1)
    b3(c.3: enum):
      switch c.3 core.Prelude.Bool { #0 -> b4, #1 -> b5 }
    b4:
      let s.4: obj = const "no"
      return s.4
    b5:
      let s.5: obj = const "yes"
      return s.5
    }
    "#);
}

#[test]
fn a_known_head_selects_its_arm_and_leaves_the_other_out() {
    // 定数の条件は `switch` を作らない。届かない枝は変換しないので、その文字列の定数も作らない
    let text = "main : Unit -> <IO> Unit\nmain () =\n  println (if False then \"never\" else \"else\")\n  println (if True && False then \"never\" else \"and\")";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "main"), @r#"
    fn main(p.0: unit) -> unit {
      let s.1: obj = const "else"
      let t.2: unit = extern std.Prelude.println(s.1)
      let s.3: obj = const "and"
      let t.4: unit = extern std.Prelude.println(s.3)
      return t.4
    }
    "#);
}

#[test]
fn an_if_statement_continues_after_a_merge_of_unit() {
    let text = "step : Bool -> <IO> Unit\nstep b =\n  if b then println \"a\"\n  if b then println \"b\"\n  println \"c\"\n\nmain : Unit -> <IO> Unit\nmain () = step True";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "step"), @r#"
    fn step(b.0: enum) -> unit {
      switch b.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      jump b3(())
    b2:
      let s.1: obj = const "a"
      let t.2: unit = extern std.Prelude.println(s.1)
      jump b3(t.2)
    b3(t.3: unit):
      switch b.0 core.Prelude.Bool { #0 -> b4, #1 -> b5 }
    b4:
      jump b6(())
    b5:
      let s.4: obj = const "b"
      let t.5: unit = extern std.Prelude.println(s.4)
      jump b6(t.5)
    b6(t.6: unit):
      let s.7: obj = const "c"
      let t.8: unit = extern std.Prelude.println(s.7)
      return t.8
    }
    "#);
}

#[test]
fn a_chain_of_returned_continuations_folds_in_one_pass() {
    // 内側の続き `z` は外側の続き `y` へ jump するだけで、外側の続きは `return y` だけである。番号の大きい外側を先に
    // たたむと、内側も `return` だけのブロックになり、同じループでたたまれる
    let text = "f : Int -> <Panic> Int\nf x = x + 1\n\ng : Int -> <Panic> Int\ng x = x - 1\n\nh : Bool -> Bool -> Int -> <Panic> Int\nh a b x =\n  let y =\n    if a then\n      let z = if b then f x else g x\n      z\n    else f (x + 2)\n  y\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (h True False 1))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "h"), @r#"
    fn h(a.0: enum, b.1: enum, x.2: int) -> int {
      switch a.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.3: int = extern "core.Prelude.Num Int.+"(x.2, 2)
      let t.4: int = call f(t.3)
      return t.4
    b2:
      switch b.1 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b3:
      let t.5: int = call g(x.2)
      return t.5
    b4:
      let t.6: int = call f(x.2)
      return t.6
    }
    "#);
}

#[test]
fn every_extern_call_carries_the_position_of_its_callee() {
    // 演算子の呼び出しは演算子のトークンの位置を、名前で呼ぶ extern は名前の位置を持つ
    let text = "main : Unit -> <IO, Panic> Unit\nmain () =\n  let n = 10 / 2\n  println (show n)";
    insta::assert_snapshot!(function(&core_text_with_origins(text), "main"), @r#"
    fn main(p.0: unit) -> unit {
      scope s0: function "main" @"test.em":2:6..4:19
      let t.1: int = extern "core.Prelude.Div Int./"(10, 2) @"test.em":3:14
      let t.2: obj = extern "core.Prelude.Show Int.show"(t.1) @"test.em":4:12
      let t.3: unit = extern std.Prelude.println(t.2) @"test.em":4:3
      return t.3 @"test.em":4:3
    }
    "#);
}

#[test]
fn each_reference_to_an_extern_as_a_value_gets_its_own_wrapper() {
    // 包む関数は参照の場所ごとに作り、その場所の位置を持つ。実行時エラーが参照した場所を指すようにするためである
    let text = "apply : (a -> <e> b) -> a -> <e> b\napply f x = f x\n\nmain : Unit -> <IO> Unit\nmain () =\n  apply println \"a\"\n  let say = println\n  say \"b\"";
    insta::assert_snapshot!(core_text_with_origins(text), @r#"
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    entry entry$main
    fn "apply@[String, Unit]"(f.0: tobj poly, x.1: obj) -> unit {
      scope s0: function "apply" @"test.em":2:7..2:16
      let t.2: unit = apply f.0(x.1) @"test.em":2:13
      return t.2 @"test.em":2:13
    }
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
    fn main(p.0: unit) -> unit {
      scope s0: function "main" @"test.em":5:6..8:10
      let s.1: obj = const "a" @"test.em":6:17
      let t.2: unit = call "apply@[String, Unit]"(&main$extern0, s.1) @"test.em":6:3
      let s.3: obj = const "b" @"test.em":8:7
      let t.4: unit = apply &main$extern1(s.3) @"test.em":8:3
      return t.4 @"test.em":8:3
    }
    internal uniform from 0 fn main$extern0(p.0: obj) -> unit {
      let t.1: unit = extern std.Prelude.println(p.0) @"test.em":6:9
      return t.1
    }
    internal uniform from 0 fn main$extern1(p.0: obj) -> unit {
      let t.1: unit = extern std.Prelude.println(p.0) @"test.em":7:13
      return t.1
    }
    "#);
}

#[test]
fn the_file_table_holds_only_the_paths_that_positions_use() {
    // 本体を持つ関数は、どの文も位置を持つ。そのため、`core.Prelude.not`と`main`のパスが表に入る。translateが作る
    // `entry$main`は位置を持たない。位置付きの表示を読み直すと、`@"…"`のパスから表を作り直す。translateは
    // 関数の順に本体のパスを表に入れ、表示も関数の順に並ぶので、同じ表に戻る
    let text =
        "main : Unit -> <IO> Unit\nmain () = if not True then println \"a\" else println \"b\"";
    let program = eml_test_support::core_until(text, Pass::Translate);
    assert_eq!(program.files, ["<core>/Prelude.em", "test.em"]);
    let read = read(&write(&program)).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(read.files, program.files);
}

#[test]
fn lambdas_and_handlers_are_numbered_in_expression_order() {
    // HIR は子の式を親より先に作るので、内側のラムダと内側の handle の番号が小さい。変換は外側から持ち上げるが、
    // 番号は変換の順に依らない
    let text = "effect A where\n  ask : Unit -> Int\n\neffect B where\n  tell : Int -> Unit\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let add = fn x -> fn y -> x + y\n  let n =\n    handle (handle ask () + add 1 2 with | ctl ask () k -> k 1) with\n      | ctl tell m k -> k ()\n  println (show n)";
    let shown = core_text(text, Pass::Translate);
    let names: Vec<&str> = shown
        .lines()
        .filter_map(|line| {
            let line = line.strip_prefix("internal ").unwrap_or(line);
            let line = line.strip_prefix("yields ").unwrap_or(line);
            let line = line
                .strip_prefix("uniform from ")
                .and_then(|rest| rest.split_once(' '))
                .map_or(line, |(_, rest)| rest);
            line.strip_prefix("fn ")
        })
        .map(|line| &line[..line.find('(').expect("a parameter list")])
        .collect();
    insta::assert_snapshot!(names.join("\n"), @"
    entry$main
    main
    main$handle0
    main$handle0$ask
    main$handle0$return
    main$handle1
    main$handle1$return
    main$handle1$tell
    main$lambda0
    main$lambda1
    ");
    insta::assert_snapshot!(function(&shown, "main$lambda1"), @"
    internal uniform from 0 fn main$lambda1(x.0: int) -> tobj {
      let c.1: tobj = closure main$lambda0(x.0)
      return c.1
    }
    ");
}

#[test]
fn reprs_follow_the_types() {
    // Int は int、Bool は enum、String とタプルは obj、引数のあるコンストラクタとないコンストラクタが混ざる data と関数は
    // tobj になる (docs/spec/core-ir.md)
    let text = "data Shape =\n  | Dot\n  | Circle Int\n\nmake : Int -> Bool -> String -> <Panic> Shape\nmake n b s =\n  let pair = (n, s)\n  let f = fn x -> x + n\n  let shape = Circle (f 1)\n  drop pair\n  shape\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let shape = make 1 True \"s\"\n  drop shape\n  println \"done\"";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "make"), @"
    fn make(n.0: int, b.1: enum, s.2: obj) -> tobj {
      let d.3: (,){int, obj} = con (,) #0(n.0, s.2)
      let c.4: tobj = closure make$lambda0(n.0)
      let t.5: int = apply c.4(1)
      let d.6: tobj = con Shape #1(t.5)
      let t.7: unit = drop d.3
      return d.6
    }
    ");
}

#[test]
fn the_entry_applies_a_point_free_main_to_unit() {
    let text = "main : Unit -> <IO> Unit\nmain = fn () -> println \"point-free\"";
    insta::assert_snapshot!(core_text(text, Pass::Translate), @r#"
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    entry entry$main
    fn entry$main() -> unit {
      let f.0: tobj = call main()
      let t.1: unit = apply f.0(())
      return t.1
    }
    fn main() -> tobj {
      return &main$lambda0
    }
    internal uniform from 0 fn main$lambda0(p.0: unit) -> unit {
      let s.1: obj = const "point-free"
      let t.2: unit = extern std.Prelude.println(s.1)
      return t.2
    }
    "#);
}

#[test]
fn handlers_are_lifted_with_their_return_reprs() {
    let text = "effect Ask where\n  ask : String -> Int\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let prefix = \"n = \"\n  let n =\n    handle ask \"x\" with\n      | ctl ask key k -> k 1\n      | return x -> x + 1\n  println (prefix ++ show n)";
    insta::assert_snapshot!(core_text(text, Pass::Translate), @r#"
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    effect Ask { ask(obj) -> int }
    entry entry$main
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
    fn main(p.0: unit) -> unit {
      let s.1: obj = const "n = "
      let t.2: int = handle Ask((), &main$handle0) { ask: &main$handle0$ask } return &main$handle0$return
      let t.3: obj = extern "core.Prelude.Show Int.show"(t.2)
      let t.4: obj = extern core.Prelude.++(s.1, t.3)
      let t.5: unit = extern std.Prelude.println(t.4)
      return t.5
    }
    internal yields uniform from 0 fn main$handle0(p.0: unit) -> int {
      let s.1: obj = const "x"
      let t.2: int = perform Ask.ask(s.1)
      return t.2
    }
    internal uniform from 0 fn main$handle0$ask(key.0: obj, k.1: tobj lin, p.2: unit) -> int {
      let t.3: int = resume k.1(1, ())
      return t.3
    }
    internal uniform from 0 fn main$handle0$return(x.0: int, p.1: unit) -> int {
      let t.2: int = extern "core.Prelude.Num Int.+"(x.0, 1)
      return t.2
    }
    "#);
}

#[test]
fn a_continuation_passed_to_a_function_is_wrapped() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\ntwice : (Int -> <e> Int) -> <e> Int\ntwice f = f 1\n\nmain : Unit -> <IO> Unit\nmain () =\n  let n =\n    handle ask () with\n      | ctl ask () k -> twice k\n  println (show n)";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "main$handle0$ask"), @r#"
    internal uniform from 0 fn main$handle0$ask(p.0: unit, k.1: tobj lin, p.2: unit) -> int {
      let c.3: tobj lin = closure "$cont$@[Int, Int]"(k.1)
      let t.4: int = call twice(c.3)
      return t.4
    }
    "#);
    insta::assert_snapshot!(function(&shown, "$cont$@[Int, Int]"), @r#"
    internal yields uniform from 0 fn "$cont$@[Int, Int]"(k.0: tobj poly, v.1: int) -> int {
      let t.2: int = resume k.0(v.1, ())
      return t.2
    }
    "#);
}

#[test]
fn lower_until_stops_after_the_named_pass() {
    // 使われない純粋な `let` は optimize の融合の段が消し (docs/spec/core-ir.md の「融合」)、Perceus は RC
    // の命令を足す。小さな `main` はエントリに展開される
    let text = "f : Int -> <Panic> Int\nf x = x + 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let unused = \"unused\"\n  let s = \"used\"\n  let n = f 1\n  println s\n  println (s ++ show n)";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "main"), @r#"
    fn main(p.0: unit) -> unit {
      let s.1: obj = const "unused"
      let s.2: obj = const "used"
      let t.3: int = call f(1)
      let t.4: unit = extern std.Prelude.println(s.2)
      let t.5: obj = extern "core.Prelude.Show Int.show"(t.3)
      let t.6: obj = extern core.Prelude.++(s.2, t.5)
      let t.7: unit = extern std.Prelude.println(t.6)
      return t.7
    }
    "#);
    insta::assert_snapshot!(function(&lir_text(text, eml_lir::Pass::Contract), "entry$main"), @r#"
    fn entry$main() -> unit {
      let s.0: obj = const "used"
      let t.1: int = extern "core.Prelude.Num Int.+"(1, 1)
      let t.2: unit = extern std.Prelude.println(s.0)
      let t.3: obj = extern "core.Prelude.Show Int.show"(t.1)
      let t.4: obj = extern core.Prelude.++(s.0, t.3)
      let t.5: unit = extern std.Prelude.println(t.4)
      return t.5
    }
    "#);
    insta::assert_snapshot!(function(&lir_text(text, eml_lir::Pass::Perceus), "entry$main"), @r#"
    fn entry$main() -> unit {
      let s.0: obj = const "used"
      let t.1: int = extern "core.Prelude.Num Int.+"(1, 1)
      dup s.0
      let t.2: unit = extern std.Prelude.println(s.0)
      let t.3: obj = extern "core.Prelude.Show Int.show"(t.1)
      let t.4: obj = extern core.Prelude.++(s.0, t.3)
      let t.5: unit = extern std.Prelude.println(t.4)
      return t.5
    }
    "#);
}

#[test]
fn a_long_run_of_if_statements_is_translated_without_deep_recursion() {
    // 文の `if` は続きのブロックで次の文を変換するので、文の数だけ Rust のスタックを使わない。どの `if` も条件が
    // 引数なので、`switch` が文の数だけ出る (docs/spec/core-ir.md)
    const COUNT: usize = 10_000;
    let mut text = String::from("step : Bool -> <IO> Unit\nstep b =\n");
    for _ in 0..COUNT {
        text.push_str("  if b then println \"x\"\n");
    }
    text.push_str("  ()\n\nmain : Unit -> <IO> Unit\nmain () = step True");
    let program = eml_test_support::lir(&text);
    let step = program
        .functions
        .iter()
        .find(|function| function.name == "step")
        .expect("step");
    assert_eq!(if_switches(step), COUNT);
}

const OPTION: &str = "data Option a =\n  | None\n  | Some a\n\n";

/// 調べる関数をデータに通して呼ぶ。取り出した関数の値への `apply` は直接の呼び出しでないので、optimize は関数を
/// 呼ぶ側に展開せず、関数は自分のコードのまま LIR まで残る
/// (docs/spec/core-ir.md の「インライン化」)。`hide` は自分を呼ぶので展開されず、取り出した値は呼ぶ側から見えない。
const HIDE: &str = "data Hide a = | Hide a\n\nhide : Int -> a -> <Panic> Hide a\nhide n x = if n <= 0 then Hide x else hide (n - 1) x\n\n";

#[test]
fn a_destructuring_let_of_an_if_builds_no_tuple() {
    // 両方の枝の値がタプルのリテラルなので、どちらも要素を続きのブロックの引数にして jump し、タプルを作らない
    let text = "order : Bool -> Int -> Int -> <Panic> Int\norder c a b =\n  let (lo, hi) = if c then (a, b) else (b, a)\n  hi - lo\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (order True 1 2))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "order"), @"
    fn order(c.0: enum, a.1: int, b.2: int) -> int {
      switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      jump b3(b.2, a.1)
    b2:
      jump b3(a.1, b.2)
    b3(lo.3: int, hi.4: int):
      let t.5: int = extern \"core.Prelude.Num Int.-\"(hi.4, lo.3)
      return t.5
    }
    ");
}

#[test]
fn a_value_matched_right_after_its_let_goes_straight_to_its_arm() {
    // `let found = S; match found` は `S` を `match` の文脈で変換する。どちらの枝も値が分かるので、`Some` も作らない
    let text = format!(
        "{OPTION}describe : Int -> String\ndescribe n =\n  let found = if n > 0 then Some n else None\n  match found with\n    | Some v -> show v\n    | None -> \"none\"\n\nmain : Unit -> <IO> Unit\nmain () = println (describe 1)"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "describe"), @r#"
    fn describe(n.0: int) -> obj {
      let t.1: enum = extern "core.Prelude.Ord Int.>"(n.0, 0)
      switch t.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let s.2: obj = const "none"
      return s.2
    b2:
      let t.3: obj = extern "core.Prelude.Show Int.show"(n.0)
      return t.3
    }
    "#);
}

#[test]
fn an_arm_that_uses_the_matched_variable_receives_it() {
    // 枝が `found` を使うので、枝のラベルは値全体も引数に取る。分かっている値は、その葉でだけ `con` を作って渡す
    let text = format!(
        "{OPTION}size : Option Int -> Int\nsize o = 1\n\nlookup : Int -> Option Int\nlookup n = Some n\n\npick : Bool -> Int -> Int\npick c k =\n  let found = if c then Some 1 else lookup k\n  match found with\n    | None -> 0\n    | Some _ -> size found\n\nmain : Unit -> <IO> Unit\nmain () = println (show (pick True 2))"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "pick"), @"
    fn pick(c.0: enum, k.1: int) -> int {
      switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.2: tobj = call lookup(k.1)
      switch t.2 Option { #0 -> b3, #1(x.3: int) -> b4 }
    b2:
      let d.4: tobj = con Option #1(1)
      jump b5(d.4)
    b3:
      return 0
    b4:
      jump b5(t.2)
    b5(found.5: tobj):
      let t.6: int = call size(found.5)
      return t.6
    }
    ");
}

#[test]
fn a_match_on_an_if_takes_each_known_arm() {
    let text = "data Result e a =\n  | Err e\n  | Ok a\n\ncheck : Int -> String\ncheck n = match (if n < 0 then Err \"negative\" else Ok n) with\n  | Err message -> message\n  | Ok v -> show v\n\nmain : Unit -> <IO> Unit\nmain () = println (check 1)";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "check"), @r#"
    fn check(n.0: int) -> obj {
      let t.1: enum = extern "core.Prelude.Ord Int.<"(n.0, 0)
      switch t.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.2: obj = extern "core.Prelude.Show Int.show"(n.0)
      return t.2
    b2:
      let s.3: obj = const "negative"
      return s.3
    }
    "#);
}

#[test]
fn two_unknown_values_meet_at_one_switch() {
    // どちらの枝も呼び出しの結果を渡すので、値は分からない。2本が入る未知の値のラベルを置き、そこで1回だけ
    // `switch` する。ラベルの引数の名前は `let` の変数の名前である
    let text = format!(
        "{OPTION}lookup : Int -> Option Int\nlookup n = Some n\n\npick : Bool -> <Panic> Int\npick c =\n  let found = if c then lookup 1 else lookup 2\n  match found with\n    | Some v -> v\n    | None -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (pick True))"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "pick"), @"
    fn pick(c.0: enum) -> int {
      switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.1: tobj = call lookup(2)
      jump b3(t.1)
    b2:
      let t.2: tobj = call lookup(1)
      jump b3(t.2)
    b3(found.3: tobj):
      switch found.3 Option { #0 -> b4, #1(v.4: int) -> b5 }
    b4:
      return 0
    b5:
      return v.4
    }
    ");
}

#[test]
fn an_arm_that_binds_the_whole_value_builds_it_only_at_its_leaf() {
    // 分かっている `Some 1` は `x` の枝へ直接向かい、その葉でだけ `con` を作る。分からない値は `switch` の `default`
    // からその値のまま同じ枝へ向かうので、枝は2本が入るブロックになる
    let text = format!(
        "{OPTION}size : Option Int -> Int\nsize o = 1\n\nlookup : Int -> Option Int\nlookup n = Some n\n\npick : Bool -> Int -> Int\npick c k = match (if c then Some 1 else lookup k) with\n  | None -> 0\n  | x -> size x\n\nmain : Unit -> <IO> Unit\nmain () = println (show (pick True 2))"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "pick"), @"
    fn pick(c.0: enum, k.1: int) -> int {
      switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.2: tobj = call lookup(k.1)
      switch t.2 Option { #0 -> b3, _ -> b4 }
    b2:
      let d.3: tobj = con Option #1(1)
      jump b5(d.3)
    b3:
      return 0
    b4:
      jump b5(t.2)
    b5(x.4: tobj):
      let t.5: int = call size(x.4)
      return t.5
    }
    ");
}

#[test]
fn nested_case_of_case_goes_straight_to_the_outer_arm() {
    // 内側の `match` の枝は外側の文脈に値を渡すので、`Bool` の値も `Color` の値も作らずに外側の枝へ向かう
    let text = "data Color =\n  | Red\n  | Green\n  | Blue\n\ncode : Bool -> Bool -> Int\ncode a b = match (match (if a then Red else if b then Green else Blue) with | Red -> True | _ -> False) with\n  | True -> 1\n  | False -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println (show (code True False))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "code"), @"
    fn code(a.0: enum, b.1: enum) -> int {
      switch a.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      switch b.1 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b2:
      return 1
    b3:
      jump b5()
    b4:
      jump b5()
    b5:
      return 0
    }
    ");
}

#[test]
fn a_match_in_a_condition_branches_without_a_bool() {
    let text = format!(
        "{OPTION}has : Option Int -> String\nhas o = if (match o with | Some _ -> True | None -> False) then \"yes\" else \"no\"\n\nmain : Unit -> <IO> Unit\nmain () = println (has None)"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "has"), @r#"
    fn has(o.0: tobj) -> obj {
      switch o.0 Option { #0 -> b1, #1(x.1: int) -> b2 }
    b1:
      let s.2: obj = const "no"
      return s.2
    b2:
      let s.3: obj = const "yes"
      return s.3
    }
    "#);
}

#[test]
fn a_constructor_bound_by_let_is_known_later() {
    // `o` は同じ関数で作った `Some x` なので、`match` は `switch` を出さずに枝を選び、フィールドを直接使う。使われなく
    // なった `con` は contract が消す
    let text = format!(
        "{OPTION}{HIDE}unwrap : Int -> <IO, Panic> Int\nunwrap x =\n  let o = Some x\n  println \"built\"\n  match o with\n    | Some y -> y + 1\n    | None -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Hide unwrap = hide 0 unwrap\n  println (show (unwrap 1))"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "unwrap"), @r#"
    fn unwrap(x.0: int) -> int {
      let d.1: tobj = con Option #1(x.0)
      let s.2: obj = const "built"
      let t.3: unit = extern std.Prelude.println(s.2)
      let t.4: int = extern "core.Prelude.Num Int.+"(x.0, 1)
      return t.4
    }
    "#);
    insta::assert_snapshot!(function(&lir_text(&text, eml_lir::Pass::Contract), "unwrap"), @r#"
    fn unwrap(x.0: int) -> int {
      let s.1: obj = const "built"
      let t.2: unit = extern std.Prelude.println(s.1)
      let t.3: int = extern "core.Prelude.Num Int.+"(x.0, 1)
      return t.3
    }
    "#);
}

#[test]
fn a_tuple_literal_is_taken_apart_without_building_it() {
    let text = "shift : Int -> Int -> <Panic> Int\nshift x y =\n  let (a, b) = (y, x + 1)\n  a - b\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (shift 1 2))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "shift"), @"
    fn shift(x.0: int, y.1: int) -> int {
      let t.2: int = extern \"core.Prelude.Num Int.+\"(x.0, 1)
      let t.3: int = extern \"core.Prelude.Num Int.-\"(y.1, t.2)
      return t.3
    }
    ");
}

#[test]
fn equations_take_their_parameters_as_columns() {
    // 複数の等式は引数のタプルへの `match` になる。タプルのリテラルの要素を決定木の列にするので、タプルを作らない。
    // 2つ目の等式には2つの葉が向かうので、引数のないブロックに置く
    let text = format!(
        "{OPTION}both : Option Int -> Option Int -> <Panic> Int\nboth (Some a) (Some b) = a + b\nboth _ _ = 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (both None None))"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "both"), @"
    fn both($0.0: tobj, $1.1: tobj) -> int {
      switch $0.0 Option { #1(a.2: int) -> b1, _ -> b2 }
    b1:
      switch $1.1 Option { #1(b.3: int) -> b3, _ -> b4 }
    b2:
      jump b5()
    b3:
      let t.4: int = extern \"core.Prelude.Num Int.+\"(a.2, b.3)
      return t.4
    b4:
      jump b5()
    b5:
      return 0
    }
    ");
}

#[test]
fn a_row_that_binds_the_whole_tuple_builds_it_at_its_leaf() {
    let text = "first : (Int, Int) -> Int\nfirst p =\n  let (a, _) = p\n  a\n\nclassify : Int -> Int -> Int\nclassify a b = match (a, b) with\n  | (0, _) -> 0\n  | pair -> first pair\n\nmain : Unit -> <IO> Unit\nmain () = println (show (classify 1 2))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "classify"), @"
    fn classify(a.0: int, b.1: int) -> int {
      switch a.0 { 0 -> b1, _ -> b2 }
    b1:
      return 0
    b2:
      let d.2: (,){int, int} = con (,) #0(a.0, b.1)
      let t.3: int = call first(d.2)
      return t.3
    }
    ");
    insta::assert_snapshot!(function(&shown, "first"), @"
    fn first(p.0: (,){int, int}) -> int {
      unpack p.0 (,) #0(a.1: int, x.2: int)
      return a.1
    }
    ");
}

#[test]
fn a_leaf_builds_a_known_value_once_however_often_it_passes_it() {
    // `q` は値全体を束縛し、`let p` と `match p` の融合で `p` も同じ値を枝へ渡す。葉は同じ `con` を1回だけ作る
    let text = "pair : Int -> (Int, Int) -> (Int, Int) -> Int\npair a b c = a\n\nf : Int -> <Panic> Int\nf n =\n  let p = (n, n)\n  match p with\n    | q -> pair n q p\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 1))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @"
    fn f(n.0: int) -> int {
      let d.1: (,){int, int} = con (,) #0(n.0, n.0)
      let t.2: int = call pair(n.0, d.1, d.1)
      return t.2
    }
    ");
}

#[test]
fn a_leaf_builds_one_value_for_the_same_constructor_at_two_types() {
    // `x` と `y` は型引数だけが違う値 `P 1` を受ける。コンストラクタとフィールドのアトムが同じなので作る `con` の
    // 命令も同じになり、葉は `con` を1回だけ作る
    let text = "data P a =\n  | P Int\n\npair : P Int -> P String -> Int\npair x y = 0\n\nf : Int -> <Panic> Int\nf n = match (P 1, P 1) with\n  | (x, y) -> pair x y\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 1))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @"
    fn f(n.0: int) -> int {
      let d.1: P{int} = con P #0(1)
      let t.2: int = call pair(d.1, d.1)
      return t.2
    }
    ");
}

#[test]
fn literal_equations_switch_once_with_a_default() {
    let text = "name : Int -> String\nname 0 = \"zero\"\nname 1 = \"one\"\nname _ = \"many\"\n\nmain : Unit -> <IO> Unit\nmain () = println (name 1)";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "name"), @r#"
    fn name($0.0: int) -> obj {
      switch $0.0 { 0 -> b1, 1 -> b2, _ -> b3 }
    b1:
      let s.1: obj = const "zero"
      return s.1
    b2:
      let s.2: obj = const "one"
      return s.2
    b3:
      let s.3: obj = const "many"
      return s.3
    }
    "#);
}

#[test]
fn an_arm_reached_from_two_leaves_is_placed_after_the_tree() {
    let text = "data Color =\n  | Red\n  | Green\n  | Blue\n\nsame : Color -> Color -> Int\nsame a b = match (a, b) with\n  | (Red, Red) -> 1\n  | (Green, Green) -> 2\n  | _ -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println (show (same Red Blue))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "same"), @"
    fn same(a.0: enum, b.1: enum) -> int {
      switch a.0 Color { #0 -> b1, #1 -> b2, _ -> b3 }
    b1:
      switch b.1 Color { #0 -> b4, _ -> b5 }
    b2:
      switch b.1 Color { #1 -> b6, _ -> b7 }
    b3:
      jump b8()
    b4:
      return 1
    b5:
      jump b8()
    b6:
      return 2
    b7:
      jump b8()
    b8:
      return 0
    }
    ");
}

#[test]
fn a_lone_constructor_with_fields_is_unpacked_without_a_switch() {
    let text = "data Box a =\n  | Box a\n\nunbox : Box String -> String\nunbox (Box s) = s\n\nmain : Unit -> <IO> Unit\nmain () = println (unbox (Box \"b\"))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "unbox"), @"
    fn unbox(p.0: Box{obj}) -> obj {
      unpack p.0 Box #0(s.1: obj)
      return s.1
    }
    ");
}

#[test]
fn a_lone_constructor_without_fields_is_a_wildcard() {
    // `Token` は値が1つしかないので、引数、`let`、`match` の枝のどこでも、`unpack` も `switch` も出さない
    let text = "data Token =\n  | Token\n\nspend : Token -> Int -> <Panic> Int\nspend Token n =\n  let Token = Token\n  match Token with\n    | Token -> n + 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (spend Token 1))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "spend"), @"
    fn spend(p.0: enum, n.1: int) -> int {
      let t.2: int = extern \"core.Prelude.Num Int.+\"(n.1, 1)
      return t.2
    }
    ");
}

#[test]
fn a_thousand_shared_arms_are_translated_without_deep_recursion() {
    // `(_, i)` の枝には、`A` の行き先と `default` の2つの葉が向かう。枝は枝の順に1つずつ変換するので、枝の数だけ
    // Rust のスタックを使わない (docs/spec/core-ir.md)
    const COUNT: usize = 1000;
    let mut text = String::from(
        "data AB =\n  | A\n  | B\n\npick : AB -> Int -> Int\npick t n = match (t, n) with\n  | (A, 0) -> 0\n",
    );
    for i in 1..=COUNT {
        text.push_str(&format!("  | (_, {i}) -> {i}\n"));
    }
    text.push_str("  | _ -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println (show (pick A 7))");
    let program = eml_test_support::lir(&text);
    let pick = program
        .functions
        .iter()
        .find(|function| function.name == "pick")
        .expect("pick");
    let jumps = pick
        .blocks
        .iter()
        .filter(|block| matches!(block.term.kind, TermKind::Jump { .. }))
        .count();
    // `(_, i)` の枝と最後の枝に、それぞれ2本ずつ
    assert_eq!(jumps, 2 * (COUNT + 1));
}

#[test]
fn an_extern_function_with_an_effect_used_as_a_value_is_wrapped_with_its_extern_call() {
    // `println` は extern の関数なので、ほかの extern の関数と同じく包む関数の中で `Rhs::Extern` にする
    let text = "each : (String -> <IO> Unit) -> <IO> Unit\neach f = f \"x\"\n\nmain : Unit -> <IO> Unit\nmain () = each println";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "main$extern0"), @"
    internal uniform from 0 fn main$extern0(p.0: obj) -> unit {
      let t.1: unit = extern std.Prelude.println(p.0)
      return t.1
    }
    ");
    assert!(!shown.contains("perform"), "{shown}");
}

/// `Panic`と`IO`は2つのPreludeのエフェクトで表の0番と1番にあるので、利用者のエフェクトは2番から始まる。番号を表と
/// 同じ順で数えないと、`mask`、`handle`、`perform`がエフェクトを1つずれて指す。
#[test]
fn user_effects_are_numbered_after_io() {
    let text = "effect A where\n  ask : Unit -> Int\n\neffect B where\n  tell : Int -> Unit\n\nneeds_a : (Unit -> <e> Int) -> <A, Panic | e> Int\nneeds_a f = ask () + f ()\n\ntold : Unit -> <B> Int\ntold () =\n  tell 1\n  2\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let n =\n    handle (handle needs_a told with | ctl ask () k -> k 1) with\n      | ctl tell m k -> k ()\n  println (show n)";
    insta::assert_snapshot!(core_text(text, Pass::Translate), @r#"
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    effect A { ask(unit) -> int }
    effect B { tell(int) -> unit }
    entry entry$main
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
    fn main(p.0: unit) -> unit {
      let t.1: int = handle B((), &main$handle1) { tell: &main$handle1$tell } return &main$handle1$return
      let t.2: obj = extern "core.Prelude.Show Int.show"(t.1)
      let t.3: unit = extern std.Prelude.println(t.2)
      return t.3
    }
    internal yields uniform from 0 fn main$handle0(p.0: unit) -> int {
      let t.1: int = call "needs_a<e>"(&told)
      return t.1
    }
    internal yields uniform from 0 fn main$handle0$ask(p.0: unit, k.1: tobj lin, p.2: unit) -> int {
      let t.3: int = resume k.1(1, ())
      return t.3
    }
    internal yields uniform from 0 fn main$handle0$return($r.0: int, p.1: unit) -> int {
      return $r.0
    }
    internal yields uniform from 0 fn main$handle1(p.0: unit) -> int {
      let t.1: int = handle A((), &main$handle0) { ask: &main$handle0$ask } return &main$handle0$return
      return t.1
    }
    internal uniform from 0 fn main$handle1$return($r.0: int, p.1: unit) -> int {
      return $r.0
    }
    internal uniform from 0 fn main$handle1$tell(m.0: int, k.1: tobj lin, p.2: unit) -> int {
      let t.3: int = resume k.1((), ())
      return t.3
    }
    yields fn "needs_a<e>"(f.0: tobj poly) -> int {
      mask #0 = [A]
      let t.1: int = perform A.ask(())
      let t.2: int = mask #0 yields apply f.0(())
      let t.3: int = extern "core.Prelude.Num Int.+"(t.1, t.2)
      return t.3
    }
    yields fn told(p.0: unit) -> int {
      let t.1: unit = perform B.tell(1)
      return 2
    }
    "#);
}

#[test]
fn the_entry_function_is_chosen_by_the_caller() {
    // REPL は、`main` の代わりにその回の式から作った関数をエントリにする
    // (docs/implementation/architecture.md の「`eml_core_ir`、`eml_lir` の内部」)
    let text = "main : Unit -> <IO> Unit\nmain () = println \"main\"\n\nalt : Unit -> <IO> Unit\nalt () = println \"alt\"";
    let checked = eml_test_support::check(text);
    let alt = checked
        .program
        .functions()
        .find(|(_, function)| function.name == "alt")
        .map(|(id, _)| id)
        .expect("alt");
    let program = eml_core_ir::core_until(checked.input(alt), Pass::Translate);
    insta::assert_snapshot!(eml_core_ir::text::write(&eml_test_support::erase_core_origins(&program)), @r#"
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    entry entry$alt
    fn alt(p.0: unit) -> unit {
      let s.1: obj = const "alt"
      let t.2: unit = extern std.Prelude.println(s.1)
      return t.2
    }
    fn entry$alt() -> unit {
      let t.0: unit = call alt(())
      return t.0
    }
    "#);
}

#[test]
fn names_outside_the_entry_are_qualified_with_their_module() {
    // テキストの形は関数とエフェクトを名前で引くので、エントリ以外のモジュールの名前には `モジュール名.` を付ける
    // (docs/spec/core-ir.md)。入れ子のモジュールのエフェクトの `perform` と `handle` も読み戻せることを確かめる
    let csv = "pub data Row = | Row Int\n\npub effect Parse where\n  next : Unit -> Int\n\npub parse : Unit -> <Parse> Row\nparse () =\n  let get = next\n  let make = Row\n  make (get ())";
    let main = "import Report.Csv\n\napply : (a -> <e> b) -> a -> <e> b\napply f x = f x\n\nmain : Unit -> <IO> Unit\nmain () =\n  let r =\n    handle Csv.parse () with\n      | ctl Csv.next () k -> k 1\n      | return r -> r\n  let Csv.Row n = r\n  apply println (show n)";
    insta::assert_snapshot!(core_text_files(main, &[("Report/Csv.em", csv)], Pass::Translate), @r#"
    layout Report.Csv.Row { Row(int) }
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    effect Report.Csv.Parse { next(unit) -> int }
    entry entry$main
    internal uniform from 0 fn $con$Report.Csv.Row(p.0: int) -> Report.Csv.Row{int} {
      let d.1: Report.Csv.Row{int} = con Report.Csv.Row #0(p.0)
      return d.1
    }
    internal yields uniform from 0 fn $op$Report.Csv.next(p.0: unit) -> int {
      let t.1: int = perform Report.Csv.Parse.next(p.0)
      return t.1
    }
    yields fn Report.Csv.parse(p.0: unit) -> Report.Csv.Row{int} {
      let t.1: int = yields apply &$op$Report.Csv.next(())
      let t.2: Report.Csv.Row{int} = apply &$con$Report.Csv.Row(t.1)
      return t.2
    }
    fn "apply@[String, Unit]"(f.0: tobj poly, x.1: obj) -> unit {
      let t.2: unit = apply f.0(x.1)
      return t.2
    }
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
    fn main(p.0: unit) -> unit {
      let t.1: Report.Csv.Row{int} = handle Report.Csv.Parse((), &main$handle0) { next: &main$handle0$next } return &main$handle0$return
      unpack t.1 Report.Csv.Row #0(n.2: int)
      let t.3: obj = extern "core.Prelude.Show Int.show"(n.2)
      let t.4: unit = call "apply@[String, Unit]"(&main$extern0, t.3)
      return t.4
    }
    internal uniform from 0 fn main$extern0(p.0: obj) -> unit {
      let t.1: unit = extern std.Prelude.println(p.0)
      return t.1
    }
    internal yields uniform from 0 fn main$handle0(p.0: unit) -> Report.Csv.Row{int} {
      let t.1: Report.Csv.Row{int} = call Report.Csv.parse(())
      return t.1
    }
    internal uniform from 0 fn main$handle0$next(p.0: unit, k.1: tobj lin, p.2: unit) -> Report.Csv.Row{int} {
      let t.3: Report.Csv.Row{int} = resume k.1(1, ())
      return t.3
    }
    internal uniform from 0 fn main$handle0$return(r.0: Report.Csv.Row{int}, p.1: unit) -> Report.Csv.Row{int} {
      return r.0
    }
    "#);
}

#[test]
fn an_entry_operation_does_not_collide_with_a_prelude_operation() {
    // エントリの `println` という操作を包む関数は `$op$println` で、Prelude の `println` を包む関数は参照する場所の名前を
    // 持つ `main$extern0` なので、名前が重ならない (docs/spec/core-ir.md)
    let text = "effect Log where\n  println : String -> Unit\n\neach : (String -> <e> Unit) -> <e> Unit\neach f = f \"x\"\n\nlogged : Unit -> <Log> Unit\nlogged () = each println\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle logged () with\n    | ctl println s k -> k ()\n  each Prelude.println";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "$op$println"), @"
    internal yields uniform from 0 fn $op$println(p.0: obj) -> unit {
      let t.1: unit = perform Log.println(p.0)
      return t.1
    }
    ");
    insta::assert_snapshot!(function(&shown, "main$extern0"), @"
    internal uniform from 0 fn main$extern0(p.0: obj) -> unit {
      let t.1: unit = extern std.Prelude.println(p.0)
      return t.1
    }
    ");
}

#[test]
fn only_functions_reachable_from_the_entry_are_lowered() {
    // 使わない Prelude の関数を Core IR に入れないため、エントリから届く関数だけを変換する (docs/spec/core-ir.md)
    let text = "used : Int -> Int\nused x = x\n\nunused : Int -> Int\nunused x = x\n\nmain : Unit -> <IO> Unit\nmain () = println (show (used 1))";
    let shown = core_text(text, Pass::Translate);
    assert!(shown.contains("fn used("), "{shown}");
    assert!(shown.contains("fn main("), "{shown}");
    assert!(!shown.contains("fn unused("), "{shown}");
}

#[test]
fn recursion_and_top_level_values() {
    let text = "answer : Int\nanswer = 42\n\ncount : Int -> <Panic> Int\ncount n = if n == 0 then answer else count (n - 1)\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (count 3))";
    insta::assert_snapshot!(core_text(text, Pass::Translate), @r#"
    layout core.Prelude.Bool { False, True }
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    entry entry$main
    fn answer() -> int {
      return 42
    }
    fn count(n.0: int) -> int {
      let t.1: enum = extern "core.Prelude.Eq Int.=="(n.0, 0)
      switch t.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.2: int = extern "core.Prelude.Num Int.-"(n.0, 1)
      let t.3: int = call count(t.2)
      return t.3
    b2:
      let answer.4: int = call answer()
      return answer.4
    }
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
    fn main(p.0: unit) -> unit {
      let t.1: int = call count(3)
      let t.2: obj = extern "core.Prelude.Show Int.show"(t.1)
      let t.3: unit = extern std.Prelude.println(t.2)
      return t.3
    }
    "#);
}

#[test]
fn partial_and_extra_arguments_use_closures() {
    let text = "add : Int -> Int -> <Panic> Int\nadd a b = a + b\n\nadder : Int -> Int -> <Panic> Int\nadder x = add x\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let f = add 1\n  let n = f 2 + adder 3 4\n  println (show n)";
    insta::assert_snapshot!(core_text(text, Pass::Translate), @r#"
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    entry entry$main
    fn add(a.0: int, b.1: int) -> int {
      let t.2: int = extern "core.Prelude.Num Int.+"(a.0, b.1)
      return t.2
    }
    fn adder(x.0: int) -> tobj poly {
      let c.1: tobj = closure add(x.0)
      return c.1
    }
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
    fn main(p.0: unit) -> unit {
      let c.1: tobj = closure add(1)
      let t.2: int = apply c.1(2)
      let t.3: tobj = call adder(3)
      let t.4: int = apply t.3(4)
      let t.5: int = extern "core.Prelude.Num Int.+"(t.2, t.4)
      let t.6: obj = extern "core.Prelude.Show Int.show"(t.5)
      let t.7: unit = extern std.Prelude.println(t.6)
      return t.7
    }
    "#);
}

#[test]
fn builtins_used_as_values_are_wrapped() {
    let text = "apply : (a -> <e> b) -> a -> <e> b\napply f x = f x\n\nmain : Unit -> <IO> Unit\nmain () =\n  let g = not >> not\n  apply println (show 1)";
    insta::assert_snapshot!(core_text(text, Pass::Translate), @r#"
    layout core.Prelude.Bool { False, True }
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    entry entry$main
    fn "apply@[String, Unit]"(f.0: tobj poly, x.1: obj) -> unit {
      let t.2: unit = apply f.0(x.1)
      return t.2
    }
    fn "core.Prelude.>>@[Bool, Bool, Bool]"(f.0: tobj poly, g.1: tobj poly) -> tobj poly {
      let c.2: tobj poly = closure "core.Prelude.>>@[Bool, Bool, Bool]$lambda0"(f.0, g.1)
      return c.2
    }
    internal uniform from 2 fn "core.Prelude.>>@[Bool, Bool, Bool]$lambda0"(f.0: tobj poly, g.1: tobj poly, x.2: enum) -> enum {
      let t.3: enum = apply f.0(x.2)
      let t.4: enum = apply g.1(t.3)
      return t.4
    }
    fn core.Prelude.not($0.0: enum) -> enum {
      switch $0.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      return #1
    b2:
      return #0
    }
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
    fn main(p.0: unit) -> unit {
      let t.1: tobj = call "core.Prelude.>>@[Bool, Bool, Bool]"(&core.Prelude.not, &core.Prelude.not)
      let t.2: obj = extern "core.Prelude.Show Int.show"(1)
      let t.3: unit = call "apply@[String, Unit]"(&main$extern0, t.2)
      return t.3
    }
    internal uniform from 0 fn main$extern0(p.0: obj) -> unit {
      let t.1: unit = extern std.Prelude.println(p.0)
      return t.1
    }
    "#);
}

#[test]
fn lambdas_are_lifted_with_their_captures_first() {
    let text = "apply : (a -> <e> b) -> a -> <e> b\napply f x = f x\n\nmain : Unit -> <IO> Unit\nmain () =\n  let s = \"!\"\n  let shout = fn t -> t ++ s\n  println (apply shout \"hi\")\n  println s";
    insta::assert_snapshot!(core_text(text, Pass::Translate), @r#"
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    entry entry$main
    fn "apply@[String, String]"(f.0: tobj poly, x.1: obj) -> obj {
      let t.2: obj = apply f.0(x.1)
      return t.2
    }
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
    fn main(p.0: unit) -> unit {
      let s.1: obj = const "!"
      let c.2: tobj = closure main$lambda0(s.1)
      let s.3: obj = const "hi"
      let t.4: obj = call "apply@[String, String]"(c.2, s.3)
      let t.5: unit = extern std.Prelude.println(t.4)
      let t.6: unit = extern std.Prelude.println(s.1)
      return t.6
    }
    internal uniform from 1 fn main$lambda0(s.0: obj, t.1: obj) -> obj {
      let t.2: obj = extern core.Prelude.++(t.1, s.0)
      return t.2
    }
    "#);
}

#[test]
fn a_zero_arity_callee_is_evaluated_before_its_arguments() {
    let text = "k : Int -> Int -> Int\nk a b = a\n\nfive : Int -> Int\nfive = k 5\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (five (1 + 2)))";
    insta::assert_snapshot!(core_text(text, Pass::Translate), @r#"
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    entry entry$main
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
    fn five() -> tobj {
      let c.0: tobj = closure k(5)
      return c.0
    }
    fn k(a.0: int, b.1: int) -> int {
      return a.0
    }
    fn main(p.0: unit) -> unit {
      let five.1: tobj = call five()
      let t.2: int = extern "core.Prelude.Num Int.+"(1, 2)
      let t.3: int = apply five.1(t.2)
      let t.4: obj = extern "core.Prelude.Show Int.show"(t.3)
      let t.5: unit = extern std.Prelude.println(t.4)
      return t.5
    }
    "#);
}

#[test]
fn a_tail_if_returns_from_each_arm() {
    let text = "sign : Int -> String\nsign n = if n < 0 then \"negative\" else \"non-negative\"\n\nmain : Unit -> <IO> Unit\nmain () = println (sign 1)";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "sign"), @r#"
    fn sign(n.0: int) -> obj {
      let t.1: enum = extern "core.Prelude.Ord Int.<"(n.0, 0)
      switch t.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let s.2: obj = const "non-negative"
      return s.2
    b2:
      let s.3: obj = const "negative"
      return s.3
    }
    "#);
}

#[test]
fn nested_value_ifs_meet_in_their_own_merge_blocks() {
    // 内側の `if` の続きのブロックは、外側の `if` の続きのブロックへ jump する。どちらの続きも、エントリで定義した `s` を
    // 引数で受け取らずにそのまま使う。エントリがすべての行き先を支配するためである
    let text = "label : Bool -> Bool -> String -> String\nlabel a b s =\n  let t =\n    if a then\n      let u = if b then s ++ \"!\" else \"plain\"\n      u ++ \"?\"\n    else s\n  t ++ s\n\nmain : Unit -> <IO> Unit\nmain () = println (label True False \"x\")";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "label"), @r#"
    fn label(a.0: enum, b.1: enum, s.2: obj) -> obj {
      switch a.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      jump b6(s.2)
    b2:
      switch b.1 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b3:
      let s.3: obj = const "plain"
      jump b5(s.3)
    b4:
      let s.4: obj = const "!"
      let t.5: obj = extern core.Prelude.++(s.2, s.4)
      jump b5(t.5)
    b5(t.6: obj):
      let s.7: obj = const "?"
      let t.8: obj = extern core.Prelude.++(t.6, s.7)
      jump b6(t.8)
    b6(t.9: obj):
      let t.10: obj = extern core.Prelude.++(t.9, s.2)
      return t.10
    }
    "#);
}

#[test]
fn operations_as_values_and_drop() {
    let text = "effect Log where\n  log : String -> String -> Unit\n\nrun : Unit -> <Log> Unit\nrun () =\n  let info = log \"info\"\n  info \"a\"\n\ndiscard : String -> Unit\ndiscard s = drop s\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle run () with\n    | ctl log _ _ k -> k ()\n  discard \"x\"";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "run"), @r#"
    yields fn run(p.0: unit) -> unit {
      let s.1: obj = const "info"
      let c.2: tobj = closure $op$log(s.1)
      let s.3: obj = const "a"
      let t.4: unit = yields apply c.2(s.3)
      return t.4
    }
    "#);
    insta::assert_snapshot!(function(&shown, "$op$log"), @"
    internal yields uniform from 0 fn $op$log(p.0: obj, p.1: obj) -> unit {
      let t.2: unit = perform Log.log(p.0, p.1)
      return t.2
    }
    ");
    insta::assert_snapshot!(function(&shown, "discard"), @"
    fn discard(s.0: obj) -> unit {
      let t.1: unit = drop s.0
      return t.1
    }
    ");
}

#[test]
fn constructors_with_fields_build_values() {
    let text = "data Option a =\n  | None\n  | Some a\n\nwrap : Int -> Option Int\nwrap n = Some n\n\nnest : Unit -> Option (Option Int)\nnest () = Some (Some 1)\n\nmain : Unit -> <IO> Unit\nmain () =\n  let _ = wrap 1\n  let _ = nest ()\n  ()";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "wrap"), @"
    fn wrap(n.0: int) -> tobj {
      let d.1: tobj = con Option #1(n.0)
      return d.1
    }
    ");
    insta::assert_snapshot!(function(&shown, "nest"), @"
    fn nest(p.0: unit) -> tobj {
      let d.1: tobj = con Option #1(1)
      let d.2: tobj = con Option #1(d.1)
      return d.2
    }
    ");
}

#[test]
fn a_constructor_used_as_a_function_value_is_wrapped() {
    let text = "data Pair a b =\n  | Pair a b\n\npairs : Int -> Pair Int Int\npairs n =\n  let make = Pair n\n  make 2\n\nmain : Unit -> <IO> Unit\nmain () =\n  let _ = pairs 1\n  ()";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "pairs"), @r#"
    fn pairs(n.0: int) -> Pair{int, int} {
      let c.1: tobj = closure "$con$Pair@[Int, Int]"(n.0)
      let t.2: Pair{int, int} = apply c.1(2)
      return t.2
    }
    "#);
    insta::assert_snapshot!(function(&shown, "$con$Pair@[Int, Int]"), @r#"
    internal uniform from 0 fn "$con$Pair@[Int, Int]"(p.0: int, p.1: int) -> Pair{int, int} {
      let d.2: Pair{int, int} = con Pair #0(p.0, p.1)
      return d.2
    }
    "#);
}

#[test]
fn a_match_compiles_to_a_decision_tree() {
    // 選んだ欄に現れないコンストラクタ (`None`) は `default` に進む。2つの葉から入る `_` の枝は、木の後のブロックになる
    let text = "data Option a = | None | Some a\n\nf : Option (Option Int) -> Int\nf o = match o with\n  | Some (Some n) -> n\n  | _ -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println (show (f None))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(o.0: tobj) -> int {
      switch o.0 Option { #1(x.1: tobj) -> b1, _ -> b2 }
    b1:
      switch x.1 Option { #1(n.2: int) -> b3, _ -> b4 }
    b2:
      jump b5()
    b3:
      return n.2
    b4:
      jump b5()
    b5:
      return 0
    }
    ");
}

#[test]
fn tail_and_non_tail_matches() {
    // 末尾にない `match` は、`if` と同じく枝から続きのブロックへ値を渡して jump する
    let text = "data Option a = | None | Some a\n\ng : Option Int -> <Panic> Int\ng o =\n  let n = match o with\n    | Some m -> m\n    | None -> 0\n  n + 1\n\nh : Option Int -> Int\nh o = match o with | Some m -> m | None -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (g None + h None))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "g"), @"
    fn g(o.0: tobj) -> int {
      switch o.0 Option { #0 -> b1, #1(m.1: int) -> b2 }
    b1:
      jump b3(0)
    b2:
      jump b3(m.1)
    b3(t.2: int):
      let t.3: int = extern \"core.Prelude.Num Int.+\"(t.2, 1)
      return t.3
    }
    ");
    insta::assert_snapshot!(function(&shown, "h"), @"
    fn h(o.0: tobj) -> int {
      switch o.0 Option { #0 -> b1, #1(m.1: int) -> b2 }
    b1:
      return 0
    b2:
      return m.1
    }
    ");
}

#[test]
fn constructor_patterns_in_let_lambda_and_equation_parameters() {
    // コンストラクタが1つの型のパターンは、`switch` を出さずに `unpack` で分解し、続きを同じブロックで変換する
    let text = "data Box a = | Box a\n\nby_equation : Box Int -> Int\nby_equation (Box n) = n\n\nby_let : Box Int -> <Panic> Int\nby_let b =\n  let Box m = b\n  m + 1\n\nby_lambda : Box Int -> Int\nby_lambda b = (fn (Box k) -> k) b\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (by_equation (Box 1) + by_let (Box 2) + by_lambda (Box 3)))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "by_equation"), @"
    fn by_equation(p.0: Box{int}) -> int {
      unpack p.0 Box #0(n.1: int)
      return n.1
    }
    ");
    insta::assert_snapshot!(function(&shown, "by_let"), @r#"
    fn by_let(b.0: Box{int}) -> int {
      unpack b.0 Box #0(m.1: int)
      let t.2: int = extern "core.Prelude.Num Int.+"(m.1, 1)
      return t.2
    }
    "#);
    insta::assert_snapshot!(function(&shown, "by_lambda"), @"
    fn by_lambda(b.0: Box{int}) -> int {
      let t.1: int = apply &by_lambda$lambda0(b.0)
      return t.1
    }
    ");
    insta::assert_snapshot!(function(&shown, "by_lambda$lambda0"), @"
    internal uniform from 0 fn by_lambda$lambda0(p.0: Box{int}) -> int {
      unpack p.0 Box #0(k.1: int)
      return k.1
    }
    ");
}

#[test]
fn a_variable_pattern_after_a_switch_binds_the_scrutinee() {
    // `ys` は `xs` の `switch` の後で、`xs` そのものを受ける。`ys` の枝には、2つの葉が `xs` を引数で渡す
    let text = "data List a = | Nil | Cons a (List a)\n\nsize : List Int -> Int\nsize xs = 2\n\ndescribe : List Int -> Int\ndescribe xs = match xs with\n  | Cons _ Nil -> 1\n  | ys -> size ys\n\nmain : Unit -> <IO> Unit\nmain () = println (show (describe Nil))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "describe"), @"
    fn describe(xs.0: tobj) -> int {
      switch xs.0 List { #1(x.1: int, x.2: tobj) -> b1, _ -> b2 }
    b1:
      switch x.2 List { #0 -> b3, _ -> b4 }
    b2:
      jump b5(xs.0)
    b3:
      return 1
    b4:
      jump b5(xs.0)
    b5(ys.3: tobj):
      let t.4: int = call size(ys.3)
      return t.4
    }
    ");
}

#[test]
fn constructor_patterns_in_handler_clause_parameters() {
    // 操作の節と `return` の節はラムダと同じく関数に持ち上げるので、引数のコンストラクタのパターンも同じ経路で分解する
    let text = "data Box a = | Box a\n\neffect Give where\n  give : Box Int -> Int\n\nrun : Unit -> Int\nrun () =\n  handle Box (give (Box 1)) with\n    | ctl give (Box n) k -> k n\n    | return (Box r) -> r\n\nmain : Unit -> <IO> Unit\nmain () = println (show (run ()))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "run$handle0$give"), @"
    internal uniform from 0 fn run$handle0$give(p.0: Box{int}, k.1: tobj lin, p.2: unit) -> int {
      unpack p.0 Box #0(n.3: int)
      let t.4: int = resume k.1(n.3, ())
      return t.4
    }
    ");
    insta::assert_snapshot!(function(&shown, "run$handle0$return"), @"
    internal uniform from 0 fn run$handle0$return(p.0: Box{int}, p.1: unit) -> int {
      unpack p.0 Box #0(r.2: int)
      return r.2
    }
    ");
}

#[test]
fn tuples_are_built_and_taken_apart_by_parameters_and_let() {
    // タプルの値はタグ 0 のコンストラクタの値で、タプルのパターンは `unpack` で分解する
    let text = "swap : (Int, String) -> (String, Int)\nswap (n, s) = (s, n)\n\nfirst : (Int, Int) -> Int\nfirst p =\n  let (a, _) = p\n  a\n\nmain : Unit -> <IO> Unit\nmain () =\n  let _ = swap (1, \"a\")\n  println (show (first (2, 3)))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "swap"), @"
    fn swap(p.0: (,){int, obj}) -> (,){obj, int} {
      unpack p.0 (,) #0(n.1: int, s.2: obj)
      let d.3: (,){obj, int} = con (,) #0(s.2, n.1)
      return d.3
    }
    ");
    insta::assert_snapshot!(function(&shown, "first"), @"
    fn first(p.0: (,){int, int}) -> int {
      unpack p.0 (,) #0(a.1: int, x.2: int)
      return a.1
    }
    ");
}

#[test]
fn a_tuple_column_is_a_single_constructor() {
    // タプルの欄を `unpack` で分解してから、その中の `Option` の欄で `switch` する
    let text = "data Option a = | None | Some a\n\npick : (Option Int, Int) -> Int\npick p = match p with\n  | (Some n, _) -> n\n  | (None, k) -> k\n\nmain : Unit -> <IO> Unit\nmain () = println (show (pick (None, 1)))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "pick"), @"
    fn pick(p.0: (,){tobj, int}) -> int {
      unpack p.0 (,) #0(x.1: tobj, k.2: int)
      switch x.1 Option { #0 -> b1, #1(n.3: int) -> b2 }
    b1:
      return k.2
    b2:
      return n.3
    }
    ");
}

#[test]
fn int_literals_compare_in_order_and_fall_back_to_the_rest() {
    // 異なるリテラルを上の行から順に比べ、最後の等しくない枝は残りの行列 (`_` の行) に進む
    let text = "describe : Int -> String\ndescribe n = match n with\n  | 0 -> \"zero\"\n  | 1 -> \"one\"\n  | -1 -> \"minus one\"\n  | _ -> \"many\"\n\nmain : Unit -> <IO> Unit\nmain () = println (describe 2)";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "describe"), @r#"
    fn describe(n.0: int) -> obj {
      switch n.0 { 0 -> b1, 1 -> b2, -1 -> b3, _ -> b4 }
    b1:
      let s.1: obj = const "zero"
      return s.1
    b2:
      let s.2: obj = const "one"
      return s.2
    b3:
      let s.3: obj = const "minus one"
      return s.3
    b4:
      let s.4: obj = const "many"
      return s.4
    }
    "#);
}

#[test]
fn string_literals_are_cases_of_one_switch() {
    // `String` のリテラルは、文字列定数の表を指す case として1つの `switch` に並べる。変数の枝は、比べた出現そのものを受ける
    let text = "greet : String -> String\ngreet name = match name with\n  | \"en\" -> \"hello\"\n  | \"ja\" -> \"konnichiwa\"\n  | other -> other\n\nmain : Unit -> <IO> Unit\nmain () = println (greet \"en\")";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "greet"), @r#"
    fn greet(name.0: obj) -> obj {
      switch name.0 { "en" -> b1, "ja" -> b2, _ -> b3 }
    b1:
      let s.1: obj = const "hello"
      return s.1
    b2:
      let s.2: obj = const "konnichiwa"
      return s.2
    b3:
      return name.0
    }
    "#);
}

#[test]
fn a_literal_column_inside_a_tuple() {
    // タプルを分解した後、最初の行でいちばん左の調べる欄 (リテラル) を選ぶ。`(_, False)` の枝には、リテラルが等しい
    // 枝と等しくない枝の2つの葉から入るので、木の後のブロックになる
    let text = "classify : (Int, Bool) -> Int\nclassify p = match p with\n  | (0, True) -> 1\n  | (_, False) -> 2\n  | (n, _) -> n\n\nmain : Unit -> <IO> Unit\nmain () = println (show (classify (0, True)))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "classify"), @"
    fn classify(p.0: (,){int, enum}) -> int {
      unpack p.0 (,) #0(n.1: int, x.2: enum)
      switch n.1 { 0 -> b1, _ -> b2 }
    b1:
      switch x.2 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b2:
      switch x.2 core.Prelude.Bool { #0 -> b5, _ -> b6 }
    b3:
      jump b7()
    b4:
      return 1
    b5:
      jump b7()
    b6:
      return n.1
    b7:
      return 2
    }
    ");
}

#[test]
fn file_operations_are_extern_calls() {
    let text = "import std.FileIn\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let f = FileIn.open \"a.txt\"\n  let (s, f) = FileIn.read_all f\n  FileIn.close f\n  println s";
    let ir = core_text(text, Pass::Translate);
    for op in [
        "extern std.FileIn.open(",
        "extern std.FileIn.read_all(",
        "con (,)",
        "extern std.FileIn.close(",
    ] {
        assert!(ir.contains(op), "{ir}");
    }
}

#[test]
fn functions_without_captures_are_values() {
    let text = "twice : (Int -> <Panic> Int) -> Int -> <Panic> Int\ntwice f x = f (f x)\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let n = 3\n  println (show (twice (fn x -> x + 1) 1 + twice (fn x -> x + n) 1))";
    let ir = core_text(text, Pass::Translate);
    // 捕獲のないラムダは関数の値で、捕獲のあるラムダはクロージャである
    assert!(ir.contains("&main$lambda0"), "{ir}");
    assert!(!ir.contains("closure main$lambda0"), "{ir}");
    assert!(ir.contains("closure main$lambda1(3)"), "{ir}");
}

#[test]
fn a_handler_with_a_state_passes_its_initial_value_and_takes_the_state_from_its_clauses() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let n =\n    handle ask () + ask () from 10 with\n      | ctl ask () k st -> k st (st + 1)\n      | return x st -> x * st\n  println (show n)";
    insta::assert_snapshot!(core_text(text, Pass::Translate), @r#"
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    effect Ask { ask(unit) -> int }
    entry entry$main
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
    fn main(p.0: unit) -> unit {
      let t.1: int = handle Ask(10, &main$handle0) { ask: &main$handle0$ask } return &main$handle0$return
      let t.2: obj = extern "core.Prelude.Show Int.show"(t.1)
      let t.3: unit = extern std.Prelude.println(t.2)
      return t.3
    }
    internal yields uniform from 0 fn main$handle0(p.0: unit) -> int {
      let t.1: int = perform Ask.ask(())
      let t.2: int = perform Ask.ask(())
      let t.3: int = extern "core.Prelude.Num Int.+"(t.1, t.2)
      return t.3
    }
    internal uniform from 0 fn main$handle0$ask(p.0: unit, k.1: tobj lin, st.2: int) -> int {
      let t.3: int = extern "core.Prelude.Num Int.+"(st.2, 1)
      let t.4: int = resume k.1(st.2, t.3)
      return t.4
    }
    internal uniform from 0 fn main$handle0$return(x.0: int, st.1: int) -> int {
      let t.2: int = extern "core.Prelude.Num Int.*"(x.0, st.1)
      return t.2
    }
    "#);
}

#[test]
fn a_polymorphic_never_operation_takes_tobj_and_never_returns() {
    // 引数の型はエフェクトの型変数なので一様な位置の `tobj` になり、`never` の操作の戻り値は `OpRet::Never` である
    let text = "effect Fail e where\n  never fail : e -> a\n\ncheck : Int -> <Fail String> Int\ncheck x = if x < 0 then fail \"negative\" else x\n\nmain : Unit -> <IO> Unit\nmain () =\n  let n = handle check 1 with\n    | ctl fail message -> 0\n  println (show n)";
    let ir = core_text(text, Pass::Translate);
    let table: Vec<&str> = ir
        .lines()
        .filter(|line| line.starts_with("effect "))
        .collect();
    insta::assert_debug_snapshot!(table, @r#"
    [
        "effect core.Prelude.Panic { never panicked(obj) -> never }",
        "effect std.Prelude.IO { never io_failed(enum, obj) -> never }",
        "effect Fail { never fail(tobj poly) -> never }",
    ]
    "#);
}

#[test]
fn effects_are_numbered_in_declaration_order() {
    let text = "effect A where\n  a : Unit -> Int\neffect B where\n  b : Unit -> Int\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let x = handle a () with\n    | ctl a () k -> k 1\n  let y = handle b () with\n    | ctl b () k -> k 2\n  println (show (x + y))";
    insta::assert_snapshot!(core_text(text, Pass::Translate), @r#"
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    effect A { a(unit) -> int }
    effect B { b(unit) -> int }
    entry entry$main
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
    fn main(p.0: unit) -> unit {
      let t.1: int = handle A((), &main$handle0) { a: &main$handle0$a } return &main$handle0$return
      let t.2: int = handle B((), &main$handle1) { b: &main$handle1$b } return &main$handle1$return
      let t.3: int = extern "core.Prelude.Num Int.+"(t.1, t.2)
      let t.4: obj = extern "core.Prelude.Show Int.show"(t.3)
      let t.5: unit = extern std.Prelude.println(t.4)
      return t.5
    }
    internal yields uniform from 0 fn main$handle0(p.0: unit) -> int {
      let t.1: int = perform A.a(())
      return t.1
    }
    internal uniform from 0 fn main$handle0$a(p.0: unit, k.1: tobj lin, p.2: unit) -> int {
      let t.3: int = resume k.1(1, ())
      return t.3
    }
    internal uniform from 0 fn main$handle0$return($r.0: int, p.1: unit) -> int {
      return $r.0
    }
    internal yields uniform from 0 fn main$handle1(p.0: unit) -> int {
      let t.1: int = perform B.b(())
      return t.1
    }
    internal uniform from 0 fn main$handle1$b(p.0: unit, k.1: tobj lin, p.2: unit) -> int {
      let t.3: int = resume k.1(2, ())
      return t.3
    }
    internal uniform from 0 fn main$handle1$return($r.0: int, p.1: unit) -> int {
      return $r.0
    }
    "#);
}

#[test]
fn a_prelude_function_is_lowered_under_the_prelude_name() {
    // Prelude の関数の Core IR の名前には `Prelude.` を付け、ユーザーの関数と名前が重ならないようにする
    // (docs/spec/core-ir.md)
    let text = "main : Unit -> <IO> Unit\nmain () = if not True && True then println \"a\" else println \"b\"";
    let shown = core_text(text, Pass::Translate);
    assert!(shown.contains("fn core.Prelude.not("), "{shown}");
    assert!(shown.contains("call core.Prelude.not("), "{shown}");
    assert!(!shown.contains("fn core.Prelude.&&("), "{shown}");
}

#[test]
fn a_user_function_hides_the_prelude_function_of_the_same_name() {
    let text = "not : Bool -> Bool\nnot b = b\n\nmain : Unit -> <IO> Unit\nmain () = if not True then println \"a\" else println \"b\"";
    let shown = core_text(text, Pass::Translate);
    assert!(shown.contains("fn not("), "{shown}");
    assert!(!shown.contains("core.Prelude.not"), "{shown}");
}

#[test]
fn the_prelude_bool_tags_match_the_core_ir_constants() {
    // Core IR は `Bool` を定数のタグで表す。タグは Prelude の宣言の順で決まる (docs/spec/core-ir.md)
    let program = eml_test_support::lower_clean("").into_stage().program;
    assert_eq!(program[program.lang.false_ctor].tag, eml_lir::FALSE);
    assert_eq!(program[program.lang.true_ctor].tag, eml_lir::TRUE);
}

#[test]
fn an_arm_reached_by_one_leaf_sits_at_the_leaf() {
    // 1つの葉からだけ届く枝の本体は、その葉のブロックで変換し、複数の葉から届く枝だけを木の後のブロックにする
    // (docs/spec/core-ir.md)。`pick` の `(n, _)` は、`0` の case の `default` と、外側の `default` の2つの葉から届く
    let text = "data Shape = | Dot | Box Int Int\n\narea : Shape -> <Panic> Int\narea s =\n  match s with\n    | Box w h -> w * h\n    | Dot -> 0\n\npick : Int -> Int -> <Panic> Int\npick a b =\n  match (a, b) with\n    | (0, 1) -> 0\n    | (n, _) -> n * 2\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (area (Box 2 3) + pick 0 1))";
    insta::assert_snapshot!(core_text(text, Pass::Translate), @r#"
    layout Shape { Dot, Box(int, int) }
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    entry entry$main
    fn area(s.0: tobj) -> int {
      switch s.0 Shape { #0 -> b1, #1(w.1: int, h.2: int) -> b2 }
    b1:
      return 0
    b2:
      let t.3: int = extern "core.Prelude.Num Int.*"(w.1, h.2)
      return t.3
    }
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
    fn main(p.0: unit) -> unit {
      let d.1: tobj = con Shape #1(2, 3)
      let t.2: int = call area(d.1)
      let t.3: int = call pick(0, 1)
      let t.4: int = extern "core.Prelude.Num Int.+"(t.2, t.3)
      let t.5: obj = extern "core.Prelude.Show Int.show"(t.4)
      let t.6: unit = extern std.Prelude.println(t.5)
      return t.6
    }
    fn pick(a.0: int, b.1: int) -> int {
      switch a.0 { 0 -> b1, _ -> b2 }
    b1:
      switch b.1 { 1 -> b3, _ -> b4 }
    b2:
      jump b5(a.0)
    b3:
      return 0
    b4:
      jump b5(a.0)
    b5(n.2: int):
      let t.3: int = extern "core.Prelude.Num Int.*"(n.2, 2)
      return t.3
    }
    "#);
}

#[test]
fn effects_of_the_same_name_in_two_modules_stay_apart() {
    // エフェクトの表は名前で引くので、エントリの `Log` と `Audit.Log` は別の名前になる (docs/spec/core-ir.md)
    let audit = "pub effect Log where\n  emit : Int -> Unit\n\npub audited : Unit -> <Log> Unit\naudited () = emit 1";
    let main = "import Audit\n\neffect Log where\n  emit : Int -> Unit\n\nlocal : Unit -> <Log> Unit\nlocal () = emit 2\n\nmain : Unit -> <IO> Unit\nmain () =\n  handle Audit.audited () with\n    | ctl Audit.emit n k -> k (println (show n))\n  handle local () with\n    | ctl emit n k -> k (println (show n))";
    let shown = core_text_files(main, &[("Audit.em", audit)], Pass::Translate);
    for expected in [
        "effect Log { emit(int) -> unit }",
        "effect Audit.Log { emit(int) -> unit }",
        "perform Log.emit(",
        "perform Audit.Log.emit(",
        "handle Log(",
        "handle Audit.Log(",
    ] {
        assert!(shown.contains(expected), "{expected}\n{shown}");
    }
}

#[test]
fn each_comparison_picks_the_instruction_of_its_operand_type() {
    // 比べる命令は、型検査が `==` と `!=` の参照に記録した型引数から選ぶ
    let text = "compare : Int -> String -> Bool -> (Bool, Bool, Bool, Bool, Bool, Bool)\ncompare n s b = (n == 1, n != 2, s == \"a\", s != \"b\", b == True, b != False)\n\nmain : Unit -> <IO> Unit\nmain () =\n  let _ = compare 1 \"a\" True\n  ()";
    insta::assert_snapshot!(core_text(text, Pass::Translate), @r#"
    layout (,,,,,) { (,,,,,)(tobj, tobj, tobj, tobj, tobj, tobj) }
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    entry entry$main
    fn compare(n.0: int, s.1: obj, b.2: enum) -> (,,,,,){enum, enum, enum, enum, enum, enum} {
      let t.3: enum = extern "core.Prelude.Eq Int.=="(n.0, 1)
      let t.4: enum = extern "core.Prelude.Eq Int.!="(n.0, 2)
      let s.5: obj = const "a"
      let t.6: enum = extern "core.Prelude.Eq String.=="(s.1, s.5)
      let s.7: obj = const "b"
      let t.8: enum = extern "core.Prelude.Eq String.!="(s.1, s.7)
      let t.9: enum = extern "core.Prelude.Eq Bool.=="(b.2, #1)
      let t.10: enum = extern "core.Prelude.Eq Bool.!="(b.2, #0)
      let d.11: (,,,,,){enum, enum, enum, enum, enum, enum} = con (,,,,,) #0(t.3, t.4, t.6, t.8, t.9, t.10)
      return d.11
    }
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
    fn main(p.0: unit) -> unit {
      let s.1: obj = const "a"
      let t.2: (,,,,,){enum, enum, enum, enum, enum, enum} = call compare(1, s.1, #1)
      return ()
    }
    "#);
}

const STATE: &str = "\
effect State s where
  get : Unit -> s
  put : s -> Unit

";

/// `body` を `State Int` の handler の中で動かす `main`。変換はエントリから届く関数だけを作るので、確かめる関数をここから呼ぶ。
fn state_main(body: &str) -> String {
    format!(
        "main : Unit -> <IO, Panic> Unit\nmain () =\n  let n =\n    handle {body} from 0 with\n      | ctl get () k st -> k st st\n      | ctl put s k _ -> k () s\n      | return x _ -> x\n  println (show n)\n"
    )
}

/// 型検査が記録した `mask` を、その呼び出しに付ける (docs/spec/core-ir.md)。
#[test]
fn a_masked_callback_call() {
    let text = format!(
        "{STATE}run : (Unit -> <e> a) -> <State Int | e> a\nrun cb =\n  let n = get ()\n  cb ()\n\n{}",
        state_main("run (fn () -> 1)")
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "run@[Int]"), @r#"
    yields fn "run@[Int]"(cb.0: tobj poly) -> int {
      mask #0 = [State]
      let t.1: int = perform State.get(())
      let t.2: int = mask #0 apply cb.0(())
      return t.2
    }
    "#);
}

/// `mask`の項目は、rowに書いた順でなく、エフェクトの番号の順に並ぶ。
#[test]
fn mask_items_follow_the_effect_table() {
    let text = "\
effect A where
  a : Unit -> Unit

effect B where
  b : Unit -> Unit

f : (Unit -> <e> Unit) -> <B, A | e> Unit
f g =
  g ()
  a ()
  b ()

main : Unit -> <IO> Unit
main () =
  handle (handle f (fn () -> println \"x\") with
    | fn b () -> ()) with
    | fn a () -> ()
";
    let shown = core_text(text, Pass::Translate);
    assert!(shown.contains("mask #0 = [A, B]"), "{shown}");
}

/// 呼び出し先が自分で起こすエフェクトのラベルを残す `mask`。`g` の `Yield Int` は `render` の handler に届き、`e` を
/// 通る `Yield` は `Yield String` の handler を飛ばす (docs/spec/types.md の「推論」)。
#[test]
fn a_masked_call_keeps_the_callees_own_labels() {
    let text = "\
effect Yield a where
  yield : a -> Unit

render : (Unit -> <Yield Int | e> Unit) -> <Yield String | e> Unit
render g =
  handle g () with
    | ctl yield n k ->
      yield (show n)
      k ()

main : Unit -> <IO> Unit
main () =
  handle render (fn () -> yield 1) with
    | ctl yield s k ->
      println s
      k ()
";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "render$handle0"), @"
    internal yields uniform from 1 fn render$handle0(g.0: tobj poly, p.1: unit) -> unit {
      mask #0 = [Yield@1]
      let t.2: unit = mask #0 yields apply g.0(())
      return t.2
    }
    ");
}

/// 引数がそろう既知の関数の呼び出しは、最後の矢印の `mask` を使う。前の矢印は部分適用で、エフェクトを起こさない。
#[test]
fn a_saturated_known_call_takes_the_mask_of_its_last_arrow() {
    let text = format!(
        "{STATE}twice : Int -> (Unit -> <e> a) -> <e> a\ntwice _ cb =\n  let _ = cb ()\n  cb ()\n\nrun : (Unit -> <e> a) -> <State Int | e> a\nrun cb = twice 1 cb\n\n{}",
        state_main("run (fn () -> 1)")
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "run@[Int]"), @r#"
    yields fn "run@[Int]"(cb.0: tobj) -> int {
      mask #0 = [State]
      let t.1: int = mask #0 call "twice@[Int]"(1, cb.0)
      return t.1
    }
    "#);
}

/// 矢印ごとの `mask` が変わる境目で `apply` を分ける。
#[test]
fn arrows_with_different_masks_are_applied_apart() {
    let text = format!(
        "{STATE}h : (Int -> <e> Int -> <State Int | e> Int) -> <State Int | e> Int\nh f = f 1 2\n\n{}",
        state_main("h (fn x y -> x + y)")
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "h"), @"
    yields fn h(f.0: tobj poly) -> int {
      mask #0 = [State]
      let t.1: tobj poly = mask #0 apply f.0(1)
      let t.2: int = yields apply t.1(2)
      return t.2
    }
    ");
}

/// 引数がそろう`Par.par`はexternの命令でなく`par`の呼び出しになる。結果は組の型の変数にそのまま束ねる
/// (docs/spec/core-ir.mdの「`par`の呼び出し」)。
#[test]
fn a_saturated_par_is_a_par_call() {
    let text = "import std.Par\n\npair : Unit -> <Panic> (Float, Int)\npair () = Par.par (fn () -> 0.25) (fn () -> 7)\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let (y, m) = pair ()\n  println (show (y, m))";
    insta::assert_snapshot!(function(&core_text_with_origins(text), "pair"), @r#"
    fn pair(p.0: unit) -> (,){float, int} {
      scope s0: function "pair" @"test.em":4:6..4:47
      let t.1: (,){float, int} = par (,) #0(&pair$lambda0, &pair$lambda1) @"test.em":4:11
      return t.1 @"test.em":4:11
    }
    "#);
}

/// 節の中の継続の呼び出しの `mask`。節は handle の外側の row で動くので、ふつうは `mask` が要らない。
#[test]
fn a_continuation_call_in_its_clause_has_no_mask() {
    let text = format!(
        "{STATE}run : (Unit -> <State Int | e> a) -> <e> a\nrun action =\n  handle action () from 0 with\n    | ctl get () k st -> k st st\n    | ctl put n k _ -> k () n\n    | return x _ -> x\n\nmain : Unit -> <IO> Unit\nmain () = println (show (run (fn () -> get ())))\n"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "run@[Int]$handle0$get"), @r#"
    internal uniform from 0 fn "run@[Int]$handle0$get"(p.0: unit, k.1: tobj lin, st.2: int) -> int {
      let t.3: int = resume k.1(st.2, st.2)
      return t.3
    }
    "#);
}

/// 節の中の handle の本体にある継続の呼び出しは、その handle が足したラベルを飛ばす。型検査が継続の呼び出しの矢印 0 に
/// 記録した `mask` を使う。
#[test]
fn a_continuation_call_inside_an_inner_handle_is_masked() {
    let text = "\
effect Ask where
  ask : Unit -> Int

effect Log where
  log : String -> Unit

f : (Unit -> <Ask | e> Int) -> <e> Int
f action =
  handle action () with
    | ctl ask () k ->
        handle k 1 with
          | ctl log m k2 ->
              k2 ()

act : Unit -> <Ask, Log, Panic> Int
act () =
  let n = ask ()
  log \"after\"
  n + 1

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle f act with
            | ctl log m k ->
                println (\"outer \" ++ m)
                k ()
  println (show r)
";
    // handle の番号は HIR の式の ID の順なので、内側の handle が `f<e>$handle0` になる
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f<e>$handle0"), @r#"
    internal yields uniform from 1 fn "f<e>$handle0"(k.0: tobj lin, p.1: unit) -> int {
      mask #0 = [Log]
      let t.2: int = mask #0 resume k.0(1, ())
      return t.2
    }
    "#);
}

/// 既知の関数に引数の数より多くの引数を渡す呼び出しは、引数の数までを `call` し、残りを `apply` する。`call` は関数を
/// 返すだけでエフェクトを起こさないので `mask` を付けず、残りの引数の矢印の `mask` は `apply` に付ける。
#[test]
fn extra_arguments_of_a_known_call_take_the_mask_of_their_arrow() {
    let text = format!(
        "{STATE}pick : Int -> (Unit -> <e> a) -> <e> a\npick _ = fn cb -> cb ()\n\nrun : (Unit -> <e> a) -> <State Int | e> a\nrun cb = pick 1 cb\n\n{}",
        state_main("run (fn () -> 1)")
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "run@[Int]"), @r#"
    yields fn "run@[Int]"(cb.0: tobj poly) -> int {
      mask #0 = [State]
      let t.1: tobj = call "pick@[Int]"(1)
      let t.2: int = mask #0 apply t.1(cb.0)
      return t.2
    }
    "#);
}

const ASK: &str = "effect Ask where\n  ask : Unit -> Int\n\n";

/// `ASK` と、handle の式 `handle` の結果の `Int` を表示する `main` の、translate 直後の Core IR。
fn handled(extra: &str, handle: &str) -> String {
    core_text(
        &format!(
            "{ASK}{extra}main : Unit -> <IO, Panic> Unit\nmain () =\n  let n =\n{handle}\n  println (show n)"
        ),
        Pass::Translate,
    )
}

/// `k` を直接呼ぶだけなら、生の継続への `resume` にする (docs/spec/core-ir.md)。
#[test]
fn a_continuation_called_directly_is_resumed() {
    let shown = handled("", "    handle ask () with\n      | ctl ask () k -> k 1");
    assert!(shown.contains("resume k.1(1, ())"), "{shown}");
    assert!(!shown.contains("$cont$"), "{shown}");
}

/// 状態のある handler の `k st (st + 1)` は、引数を評価してから1つの `resume` になる。
#[test]
fn a_continuation_with_an_expression_argument_is_resumed_once() {
    let shown = handled(
        "",
        "    handle ask () from 0 with\n      | ctl ask () k st -> k st (st + 1)\n      | return x _ -> x",
    );
    assert_eq!(shown.matches("resume ").count(), 1, "{shown}");
    assert!(
        shown.find("extern \"core.Prelude.Num Int.+\"(").unwrap() < shown.find("resume ").unwrap(),
        "{shown}"
    );
    assert!(!shown.contains("$cont$"), "{shown}");
}

/// 入れ子の handle の本体が `k` を捕まえて直接呼ぶ形も、生の継続のまま `resume` する。
#[test]
fn a_continuation_called_inside_an_inner_handle_is_resumed() {
    let shown = handled(
        "effect Log where\n  log : Int -> Unit\n\n",
        "    handle ask () with\n      | ctl ask () k ->\n          handle k 1 with\n            | ctl log _ j -> j ()",
    );
    assert!(shown.contains("resume k"), "{shown}");
    assert!(!shown.contains("$cont$"), "{shown}");
}

/// 入れ子のラムダが `k` を飽和で呼ぶだけなら、ラムダの関数の中でも生の継続を `resume` し、`$cont$` で包まない
/// (docs/spec/core-ir.md)。
#[test]
fn a_continuation_called_saturated_in_a_lambda_is_resumed_there() {
    let shown = handled(
        "",
        "    handle ask () with\n      | ctl ask () k ->\n          let f = fn x -> k x\n          f 1",
    );
    assert!(shown.contains("resume k"), "{shown}");
    assert!(!shown.contains("$cont$"), "{shown}");
}

/// 状態のある `k v st` の `mask` は、継続の呼び出しの矢印 1 に記録された row から付く。
#[test]
fn a_stateful_continuation_called_inside_an_inner_handle_carries_its_mask() {
    let text = "\
effect Ask where
  ask : Unit -> Int

effect Log where
  log : String -> Unit

f : (Unit -> <Ask | e> Int) -> <e> Int
f action =
  handle action () from 0 with
    | ctl ask () k st ->
        handle k 1 st with
          | ctl log m k2 ->
              k2 ()
    | return x _ -> x

act : Unit -> <Ask, Log, Panic> Int
act () =
  let n = ask ()
  log \"after\"
  n + 1

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle f act with
            | ctl log m k ->
                println (\"outer \" ++ m)
                k ()
  println (show r)
";
    let shown = core_text(text, Pass::Translate);
    assert!(
        shown.contains("mask #0 = [Log]") && shown.contains("mask #0 resume k"),
        "{shown}"
    );
}

/// 状態のある `k v` の部分適用は、`$cont$state` のクロージャに包む。
#[test]
fn a_partial_continuation_is_wrapped_with_the_state_wrapper() {
    let shown = handled(
        "later : (Int -> <e> Int) -> Int -> <e> Int\nlater f s = f s\n\n",
        "    handle ask () from 0 with\n      | ctl ask () k st -> later (k 1) st\n      | return x _ -> x",
    );
    assert!(
        shown.contains("closure \"$cont$state@[Int, Int, Int]\"(k"),
        "{shown}"
    );
    insta::assert_snapshot!(function(&shown, "$cont$state@[Int, Int, Int]"), @r#"
    internal yields uniform from 0 fn "$cont$state@[Int, Int, Int]"(k.0: tobj poly, v.1: int, s.2: int) -> int {
      let t.3: int = resume k.0(v.1, s.2)
      return t.3
    }
    "#);
}

/// `drop k` だけなら包まない。
#[test]
fn a_dropped_continuation_is_not_wrapped() {
    let shown = handled(
        "",
        "    handle ask () with\n      | ctl ask () k ->\n          drop k\n          0",
    );
    assert!(!shown.contains("$cont$"), "{shown}");
    assert!(!shown.contains("resume "), "{shown}");
}

/// handle の結果が関数のとき、`k v x` は `k v` の `resume` と、その結果への `apply` に分かれる。
#[test]
fn a_continuation_applied_to_extra_arguments_is_resumed_then_applied() {
    let text = format!(
        "{ASK}main : Unit -> <IO, Panic> Unit\nmain () =\n  let h = handle ask () with\n    | ctl ask () k ->\n        let r = k 1 2\n        fn y -> r + y\n    | return x -> fn y -> x + y\n  println (show (h 5))"
    );
    let shown = core_text(&text, Pass::Translate);
    assert!(
        shown.contains("let t.3: tobj = resume k.1(1, ())"),
        "{shown}"
    );
    assert!(shown.contains("let t.4: int = apply t.3(2)"), "{shown}");
    assert!(!shown.contains("$cont$"), "{shown}");
}

/// 値として包んだ `k` を、型検査が `mask` を記録した位置で呼ぶと、`apply` に `mask` が付く。
#[test]
fn a_wrapped_continuation_called_where_a_mask_is_recorded_carries_the_mask() {
    let text = "\
effect Ask where
  ask : Unit -> Int

effect Log where
  log : String -> Unit

f : (Unit -> <Ask | e> Int) -> <e> Int
f action =
  handle action () with
    | ctl ask () k ->
        let g = k
        handle g 1 with
          | ctl log m k2 ->
              k2 ()

act : Unit -> <Ask, Log, Panic> Int
act () =
  let n = ask ()
  log \"after\"
  n + 1

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle f act with
            | ctl log m k ->
                println (\"outer \" ++ m)
                k ()
  println (show r)
";
    let shown = core_text(text, Pass::Translate);
    assert!(
        shown.contains("mask #0 = [Log]") && shown.contains("mask #0 yields apply"),
        "{shown}"
    );
}

#[test]
fn externs_are_called_by_their_canonical_name() {
    // `==` と `!=` は、型検査が記録した型引数から比べ方の行を選ぶ。`(==)` は HIR がラムダに脱糖するので、包む関数を作らない
    let text = "apply : (a -> <e> b) -> a -> <e> b\napply f x = f x\n\neq : Int -> Int -> Bool\neq = (==)\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let _ = (1 + 2, \"a\" == \"b\", True != False, eq 1 2)\n  println (apply show 3)";
    let shown = core_text(text, Pass::Translate);
    for expected in [
        "extern \"core.Prelude.Num Int.+\"(1, 2)",
        "extern \"core.Prelude.Eq String.==\"(",
        "extern \"core.Prelude.Eq Bool.!=\"(#1, #0)",
        "extern \"core.Prelude.Eq Int.==\"(",
        "call \"apply@[Int, String]\"(&main$extern0, 3)",
        "fn main$extern0(p.0: int) -> obj {\n  let t.1: obj = extern \"core.Prelude.Show Int.show\"(p.0)\n  return t.1\n}",
    ] {
        assert!(shown.contains(expected), "{expected}\n{shown}");
    }
    assert!(!shown.contains("eq$extern"), "{shown}");
}

#[test]
fn a_condition_true_on_every_path_meets_at_one_block() {
    // `(a || True) && True` はどの道でも真なので、`else` の枝は変換せず、どの葉も `then` の枝の1つのブロックへ向かう
    let text = "noisy : String -> Bool -> <IO> Bool\nnoisy name b =\n  println name\n  b\n\nmain : Unit -> <IO> Unit\nmain () =\n  let other = \"other\"\n  let a = noisy \"a\" True\n  if (a || True) && True then println \"x\" else println other\n  println \"end\"";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "main"), @r#"
    fn main(p.0: unit) -> unit {
      let s.1: obj = const "other"
      let s.2: obj = const "a"
      let t.3: enum = call noisy(s.2, #1)
      switch t.3 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      jump b3()
    b2:
      jump b3()
    b3:
      let s.4: obj = const "x"
      let t.5: unit = extern std.Prelude.println(s.4)
      let s.6: obj = const "end"
      let t.7: unit = extern std.Prelude.println(s.6)
      return t.7
    }
    "#);
}

#[test]
fn a_match_on_a_constructed_value_takes_its_arm() {
    // scrutinee がコンストラクタの適用なので、値を作らずに枝を選び、フィールドを直接使う
    let text = format!(
        "{OPTION}unwrap : Int -> Int\nunwrap x = match Some x with\n  | Some y -> y\n  | None -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println (show (unwrap 1))"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "unwrap"), @"
    fn unwrap(x.0: int) -> int {
      return x.0
    }
    ");
}

#[test]
fn a_wildcard_arm_does_not_block_the_known_tags() {
    // 決定木は行列に現れないコンストラクタを `default` にまとめる。ワイルドカードの枝があっても、分かっているタグは
    // その場で枝を選び、`if` の結果で分岐し直さない
    let text = "data Color = | Red | Green | Blue\n\npick : Bool -> <Panic> Int\npick b =\n  let n = match (if b then Red else Green) with\n    | Red -> 1\n    | _ -> 2\n  n + 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (pick True))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "pick"), @"
    fn pick(b.0: enum) -> int {
      switch b.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      jump b3(2)
    b2:
      jump b3(1)
    b3(t.1: int):
      let t.2: int = extern \"core.Prelude.Num Int.+\"(t.1, 1)
      return t.2
    }
    ");
}

#[test]
fn known_values_take_their_arms_through_a_literal_column() {
    // `Yes 0` はフィールドのリテラルまで分かるので、`switch` を出さずに `Yes 0` の枝を選ぶ。`_` の枝には `No` と、
    // 中身が 0 でない `Yes` の2つの葉が向かうが、分かっている値はその場で選ぶ
    let text = "data Opt = | No | Yes Int\n\npick : Bool -> <Panic> Int\npick b =\n  match (if b then Yes 0 else No) with\n    | Yes 0 -> 1\n    | _ -> 2\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (pick True))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "pick"), @"
    fn pick(b.0: enum) -> int {
      switch b.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      return 2
    b2:
      return 1
    }
    ");
}

#[test]
fn a_known_and_an_unknown_value_share_an_arm() {
    // 分かっている `Some 1` はフィールドを引数に `Some v` の枝へ直接向かう。分からない呼び出しの結果は `switch` の
    // case から同じ枝へ向かうので、枝は2本が入るブロックになる
    let text = format!(
        "{OPTION}lookup : Int -> Option Int\nlookup n = Some n\n\npick : Bool -> <Panic> Int\npick c =\n  let n = match (if c then Some 1 else lookup 2) with\n    | Some v -> v\n    | None -> 0\n  n + 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (pick True))"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "pick"), @"
    fn pick(c.0: enum) -> int {
      switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.1: tobj = call lookup(2)
      switch t.1 Option { #0 -> b3, #1(v.2: int) -> b4 }
    b2:
      jump b5(1)
    b3:
      jump b6(0)
    b4:
      jump b5(v.2)
    b5(v.3: int):
      jump b6(v.3)
    b6(t.4: int):
      let t.5: int = extern \"core.Prelude.Num Int.+\"(t.4, 1)
      return t.5
    }
    ");
}

#[test]
fn a_known_tag_reaching_a_default_that_uses_the_scrutinee_passes_the_value() {
    // `Green` は `default` の枝 `x` に進み、その枝は値全体を使うので、タグの定数 `#1` をそのまま渡す。`Red` は枝の
    // 値を続きへ渡し、`if` の結果で分岐し直さない
    let text = "data Color = | Red | Green | Blue\n\ncode : Color -> Int\ncode c = 7\n\npick : Bool -> <Panic> Int\npick b =\n  let n = match (if b then Red else Green) with\n    | Red -> 1\n    | x -> code x\n  n + 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (pick True))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "pick"), @"
    fn pick(b.0: enum) -> int {
      switch b.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.1: int = call code(#1)
      jump b3(t.1)
    b2:
      jump b3(1)
    b3(t.2: int):
      let t.3: int = extern \"core.Prelude.Num Int.+\"(t.2, 1)
      return t.3
    }
    ");
}

#[test]
fn a_known_tag_without_a_case_takes_the_default() {
    // `c` は `let` で束縛したタグなので、`switch` を出さずに `default` の枝を選ぶ
    let text = "data Color = | Red | Green | Blue\n\nmain : Unit -> <IO> Unit\nmain () =\n  let c = Green\n  let n = match c with\n    | Red -> 1\n    | _ -> 2\n  println (show n)";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "main"), @r#"
    fn main(p.0: unit) -> unit {
      let t.1: obj = extern "core.Prelude.Show Int.show"(2)
      let t.2: unit = extern std.Prelude.println(t.1)
      return t.2
    }
    "#);
}

#[test]
fn known_tags_that_take_the_default_jump_straight_to_it() {
    // `Green` と `Blue` はどちらも `default` に進むので、`if` の結果で分岐し直さずに `_` の枝へ直接向かう
    let text = "data Color = | Red | Green | Blue\n\npick : Bool -> <Panic> Int\npick b =\n  match (if b then Green else Blue) with\n    | Red -> 1\n    | _ -> 2\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (pick True))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "pick"), @"
    fn pick(b.0: enum) -> int {
      switch b.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      jump b3()
    b2:
      jump b3()
    b3:
      return 2
    }
    ");
}

/// 表示の先頭の配置の行。
fn layouts(shown: &str) -> String {
    shown
        .lines()
        .filter(|line| line.starts_with("layout "))
        .map(|line| format!("{line}\n"))
        .collect()
}

#[test]
fn layouts_hold_the_declared_field_reprs_in_order_of_first_use() {
    // `Pair a Int` のフィールドは宣言の型で決まる。`Option` は2つの具体化で1つの配置を使う。使わない `Unused` は
    // 配置を持たない。タプルは要素の数ごとに1つの配置で、フィールドはどれも `tobj` である
    let text = "data Pair a =\n  | Pair a Int\n\ndata Unused =\n  | Unused Int\n\ndata Option a =\n  | None\n  | Some a\n\nfirst : Pair a -> a\nfirst (Pair x _) = x\n\npick : Option Int -> Option String -> Int\npick a b = match (a, b) with\n  | (Some n, _) -> n\n  | (None, Some _) -> 1\n  | (None, None) -> 0\n\nmain : Unit -> <IO> Unit\nmain () =\n  let t = ((1, 2), 3, 4)\n  drop t\n  println (show (first (Pair (pick (Some 1) None) 2)))";
    insta::assert_snapshot!(layouts(&core_text(text, Pass::Translate)), @"
    layout (,) { (,)(tobj, tobj) }
    layout (,,) { (,,)(tobj, tobj, tobj) }
    layout Option { None, Some(tobj) }
    layout Pair { Pair(tobj, int) }
    ");
}

#[test]
fn a_tuple_taken_apart_without_being_built_adds_no_layout() {
    // `match (a, b)` のタプルは決定木が分解するだけで作らないので、タプルの配置は表に入らない
    let text = "pick : Int -> Int -> <Panic> Int\npick a b = match (a, b) with\n  | (0, _) -> 1\n  | (_, 0) -> 2\n  | _ -> 3\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (pick 1 2))";
    insta::assert_snapshot!(layouts(&core_text(text, Pass::Translate)), @"");
}

#[test]
fn an_if_names_the_bool_of_the_prelude() {
    let text = "f : Bool -> Int\nf b = if b then 1 else 0\n\nmain : Unit -> <IO> Unit\nmain () = println (show (f True))";
    insta::assert_snapshot!(layouts(&core_text(text, Pass::Translate)), @"layout core.Prelude.Bool { False, True }");
}

#[test]
fn a_type_named_like_a_type_of_another_module_gets_its_own_layout() {
    // 配置は型の定義ごとに1つで、名前はモジュールで修飾するので、短い名前が同じ2つの型は別の配置になる
    // (docs/spec/core-ir.md の「translate の配置」)
    let csv = "pub data Row = | Row Int\n\npub row : Int -> Row\nrow n = Row n";
    let main = "import Report.Csv\n\ndata Row =\n  | Row String\n\nrow : String -> Row\nrow s = Row s\n\nmain : Unit -> <IO> Unit\nmain () =\n  let Row s = row \"a\"\n  let Csv.Row n = Csv.row 1\n  println s\n  println (show n)";
    insta::assert_snapshot!(layouts(&core_text_files(main, &[("Report/Csv.em", csv)], Pass::Translate)), @"
    layout Report.Csv.Row { Row(int) }
    layout Row { Row(obj) }
    ");
}

#[test]
fn instances_of_one_function_get_their_own_reprs() {
    // 型引数ごとの instance は、その型の Repr で別々に変換する (docs/spec/core-ir.md の「変換の規則」)
    let text = "id : a -> a\nid x = x\n\nmain : Unit -> <IO> Unit\nmain () =\n  let n = id 1\n  println (id \"s\")";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "id@[Int]"), @r#"
    fn "id@[Int]"(x.0: int) -> int {
      return x.0
    }
    "#);
    insta::assert_snapshot!(function(&shown, "id@[String]"), @r#"
    fn "id@[String]"(x.0: obj) -> obj {
      return x.0
    }
    "#);
}

#[test]
fn lifted_functions_are_named_after_their_instance() {
    let text = "effect Ask where\n  ask : Unit -> Int\n\ntwice : a -> (a -> <Panic> a) -> <Panic> a\ntwice x f =\n  let g = fn y -> f (f y)\n  handle g x with\n    | ctl ask () k -> k 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (twice 1 (fn n -> n + 1)))";
    let shown = core_text(text, Pass::Translate);
    for name in ["twice@[Int]$lambda0", "twice@[Int]$handle0"] {
        assert!(
            shown.contains(&format!("{name:?}")),
            "no `{name}` in\n{shown}"
        );
    }
}

const SAME: &str = "class Same a where\n  same : a -> a -> Bool\n  differ : a -> a -> Bool\n  differ x y = not (same x y)\n\ndata Color =\n  | Red\n  | Green\n\ninstance Same Color where\n  same Red Red = True\n  same Green Green = True\n  same _ _ = False\n\n";

#[test]
fn a_method_call_resolves_to_the_instance_function() {
    let text = format!(
        "{SAME}main : Unit -> <IO> Unit\nmain () = if same Red Green then println \"y\" else println \"n\""
    );
    let shown = core_text(&text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "main"), @r#"
    fn main(p.0: unit) -> unit {
      let t.1: enum = call "Same Color.same"(#0, #1)
      switch t.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let s.2: obj = const "n"
      let t.3: unit = extern std.Prelude.println(s.2)
      return t.3
    b2:
      let s.4: obj = const "y"
      let t.5: unit = extern std.Prelude.println(s.4)
      return t.5
    }
    "#);
    insta::assert_snapshot!(function(&shown, "Same Color.same"), @r#"
    fn "Same Color.same"($0.0: enum, $1.1: enum) -> enum {
      switch $0.0 Color { #0 -> b1, #1 -> b2 }
    b1:
      switch $1.1 Color { #0 -> b3, _ -> b4 }
    b2:
      switch $1.1 Color { #1 -> b5, _ -> b6 }
    b3:
      return #1
    b4:
      jump b7()
    b5:
      return #1
    b6:
      jump b7()
    b7:
      return #0
    }
    "#);
}

#[test]
fn a_default_method_is_an_instance_at_the_head_type() {
    let text = format!(
        "{SAME}main : Unit -> <IO> Unit\nmain () = if differ Red Green then println \"y\" else println \"n\""
    );
    let shown = core_text(&text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "differ@[Color]"), @r#"
    fn "differ@[Color]"(x.0: enum, y.1: enum) -> enum {
      let t.2: enum = call "Same Color.same"(x.0, y.1)
      let t.3: enum = call core.Prelude.not(t.2)
      return t.3
    }
    "#);
}

#[test]
fn a_constraint_passes_through_two_generic_functions() {
    let text = format!(
        "{SAME}twice : Same a => a -> Bool\ntwice x = same x x\n\nouter : Same a => a -> Bool\nouter x = twice x\n\nmain : Unit -> <IO> Unit\nmain () = if outer Red then println \"y\" else println \"n\""
    );
    let shown = core_text(&text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "outer@[Color]"), @r#"
    fn "outer@[Color]"(x.0: enum) -> enum {
      let t.1: enum = call "twice@[Color]"(x.0)
      return t.1
    }
    "#);
    insta::assert_snapshot!(function(&shown, "twice@[Color]"), @r#"
    fn "twice@[Color]"(x.0: enum) -> enum {
      let t.1: enum = call "Same Color.same"(x.0, x.0)
      return t.1
    }
    "#);
}

#[test]
fn an_instance_method_with_fewer_parameters_is_called_then_applied() {
    let text = "class Combine a where\n  combine : a -> a -> <Panic> Int\n\ninstance Combine Int where\n  combine = add\n\nadd : Int -> Int -> <Panic> Int\nadd a b = a + b\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (combine 1 2))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "main"), @r#"
    fn main(p.0: unit) -> unit {
      let t.1: tobj = call "Combine Int.combine"()
      let t.2: int = apply t.1(1, 2)
      let t.3: obj = extern "core.Prelude.Show Int.show"(t.2)
      let t.4: unit = extern std.Prelude.println(t.3)
      return t.4
    }
    "#);
}

#[test]
fn extern_methods_are_called_with_the_instruction_of_their_instance() {
    // extern で結んだメソッドは、instance の行の extern 命令を直接出す
    // (docs/spec/core-ir.md の「メソッドの解決」)
    let text = "same : String -> Bool -> Bool\nsame s b = \"a\" == s && b != True\n\norder : Int -> Ordering\norder n = compare n 0\n\nmain : Unit -> <IO> Unit\nmain () =\n  let _ = same \"b\" False\n  let _ = order 1\n  ()";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "same"), @r#"
    fn same(s.0: obj, b.1: enum) -> enum {
      let s.2: obj = const "a"
      let t.3: enum = extern "core.Prelude.Eq String.=="(s.2, s.0)
      switch t.3 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      return #0
    b2:
      let t.4: enum = extern "core.Prelude.Eq Bool.!="(b.1, #1)
      return t.4
    }
    "#);
    insta::assert_snapshot!(function(&shown, "order"), @r#"
    fn order(n.0: int) -> enum {
      let t.1: enum = extern "core.Prelude.Ord Int.compare"(n.0, 0)
      return t.1
    }
    "#);
}

#[test]
fn extern_methods_used_as_values_are_wrapped_per_instance() {
    // `$externN` の番号は instance ごとに振る。`shown@[Bool]` の `show` は関数の行き先なので、包む関数を作らない
    let text = "apply : (a -> <e> b) -> a -> <e> b\napply f x = f x\n\nshown : Show a => a -> String\nshown x = apply show x\n\nmain : Unit -> <IO> Unit\nmain () =\n  let first = compare 1\n  println (shown 1 ++ shown \"a\" ++ shown True)\n  println (show (first 2))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "shown@[Int]"), @r#"
    fn "shown@[Int]"(x.0: int) -> obj {
      let t.1: obj = call "apply@[Int, String]"(&"shown@[Int]$extern0", x.0)
      return t.1
    }
    "#);
    insta::assert_snapshot!(function(&shown, "shown@[Int]$extern0"), @r#"
    internal uniform from 0 fn "shown@[Int]$extern0"(p.0: int) -> obj {
      let t.1: obj = extern "core.Prelude.Show Int.show"(p.0)
      return t.1
    }
    "#);
    insta::assert_snapshot!(function(&shown, "shown@[String]$extern0"), @r#"
    internal uniform from 0 fn "shown@[String]$extern0"(p.0: obj) -> obj {
      let t.1: obj = extern "core.Prelude.Show String.show"(p.0)
      return t.1
    }
    "#);
    insta::assert_snapshot!(function(&shown, "shown@[Bool]"), @r#"
    fn "shown@[Bool]"(x.0: enum) -> obj {
      let t.1: obj = call "apply@[Bool, String]"(&"core.Prelude.Show Bool.show", x.0)
      return t.1
    }
    "#);
    insta::assert_snapshot!(function(&shown, "main$extern0"), @r#"
    internal uniform from 0 fn main$extern0(p.0: int, p.1: int) -> enum {
      let t.2: enum = extern "core.Prelude.Ord Int.compare"(p.0, p.1)
      return t.2
    }
    "#);
    assert!(!shown.contains("shown@[Bool]$extern"), "{shown}");
}

#[test]
fn derived_instances_generate_their_methods() {
    // 導出した instance の中心のメソッドは、translate が Core IR として作る
    // (docs/spec/core-ir.md の「導出とタプルの生成器」)
    let text = "data Color =\n  | Red\n  | Green\n  deriving (Eq, Ord, Show)\n\ndata Option a =\n  | None\n  | Some a\n  deriving (Eq, Ord, Show)\n\nmain : Unit -> <IO> Unit\nmain () =\n  println (show (Red == Green) ++ show (Some 1 < None))\n  println (show (Some 1))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "Eq Color.=="), @r#"
    fn "Eq Color.=="(x.0: enum, y.1: enum) -> enum {
      switch x.0 Color { #0 -> b1, #1 -> b2 }
    b1:
      switch y.1 Color { #0 -> b3, _ -> b4 }
    b2:
      switch y.1 Color { #1 -> b5, _ -> b6 }
    b3:
      return #1
    b4:
      return #0
    b5:
      return #1
    b6:
      return #0
    }
    "#);
    insta::assert_snapshot!(function(&shown, "Ord Main.Option.compare@[Int]"), @r#"
    fn "Ord Main.Option.compare@[Int]"(x.0: tobj, y.1: tobj) -> enum {
      switch x.0 Option { #0 -> b1, #1(a.2: int) -> b2 }
    b1:
      switch y.1 Option { #0 -> b3, _ -> b4 }
    b2:
      switch y.1 Option { #1(b.3: int) -> b5, _ -> b6 }
    b3:
      return #1
    b4:
      let t.4: int = call tag$Option(x.0)
      let t.5: int = call tag$Option(y.1)
      let t.6: enum = extern "core.Prelude.Ord Int.compare"(t.4, t.5)
      return t.6
    b5:
      let t.7: enum = extern "core.Prelude.Ord Int.compare"(a.2, b.3)
      return t.7
    b6:
      let t.8: int = call tag$Option(x.0)
      let t.9: int = call tag$Option(y.1)
      let t.10: enum = extern "core.Prelude.Ord Int.compare"(t.8, t.9)
      return t.10
    }
    "#);
    insta::assert_snapshot!(function(&shown, "tag$Option"), @"
    fn tag$Option(x.0: tobj) -> int {
      switch x.0 Option { #0 -> b1, #1(a.1: tobj) -> b2 }
    b1:
      return 0
    b2:
      return 1
    }
    ");
    insta::assert_snapshot!(function(&shown, "Show Main.Option.show_prec@[Int]"), @r#"
    fn "Show Main.Option.show_prec@[Int]"(d.0: int, x.1: tobj) -> obj {
      switch x.1 Option { #0 -> b1, #1(a.2: int) -> b2 }
    b1:
      let s.3: obj = const "None"
      return s.3
    b2:
      let s.4: obj = const "Some "
      let t.5: obj = call "core.Prelude.Show Int.show_prec"(11, a.2)
      let s.6: obj = extern core.Prelude.++(s.4, t.5)
      let c.7: enum = extern "core.Prelude.Ord Int.>"(d.0, 10)
      switch c.7 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b3:
      return s.6
    b4:
      let s.8: obj = const "("
      let s.9: obj = extern core.Prelude.++(s.8, s.6)
      let s.10: obj = const ")"
      let s.11: obj = extern core.Prelude.++(s.9, s.10)
      return s.11
    }
    "#);
}

#[test]
fn tuple_instances_are_generated_per_size() {
    let text = "main : Unit -> <IO> Unit\nmain () =\n  println (show ((1, \"a\") == (2, \"b\")))\n  println (show ())";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "core.Prelude.Eq (,).==@[Int, String]"), @r#"
    fn "core.Prelude.Eq (,).==@[Int, String]"(x.0: (,){int, obj}, y.1: (,){int, obj}) -> enum {
      unpack x.0 (,) #0(a.2: int, a.3: obj)
      unpack y.1 (,) #0(b.4: int, b.5: obj)
      let t.6: enum = extern "core.Prelude.Eq Int.=="(a.2, b.4)
      switch t.6 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      return #0
    b2:
      let t.7: enum = extern "core.Prelude.Eq String.=="(a.3, b.5)
      return t.7
    }
    "#);
    insta::assert_snapshot!(function(&shown, "core.Prelude.Show ().show"), @r#"
    fn "core.Prelude.Show ().show"(x.0: unit) -> obj {
      let t.1: obj = call "core.Prelude.Show ().show_prec"(0, x.0)
      return t.1
    }
    "#);
}

#[test]
fn a_list_literal_evaluates_left_to_right_and_builds_from_the_right() {
    let text = "f : Int -> <Panic> List Int\nf x = [x + 1, x]\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 1))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @"
    fn f(x.0: int) -> tobj {
      let t.1: int = extern \"core.Prelude.Num Int.+\"(x.0, 1)
      let d.2: tobj = con core.Prelude.List #1(x.0, #0)
      let d.3: tobj = con core.Prelude.List #1(t.1, d.2)
      return d.3
    }
    ");
}

/// 呼び出しを要素に持つリストのリテラルのプログラム。`g`は`f`の外にあり、translateの後も呼び出しのまま残る。
fn list_of_calls(elements: &str) -> String {
    format!(
        "g : Int -> <Panic> Int\ng x = x + 1\n\nf : Int -> <Panic> List Int\nf x = [{elements}]\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 1))"
    )
}

#[test]
fn a_long_list_literal_of_calls_accumulates_and_reverses() {
    let elements: Vec<String> = (0..9).map(|i| format!("g {i}")).collect();
    let ir = core_text(&list_of_calls(&elements.join(", ")), Pass::Translate);
    insta::assert_snapshot!(function(&ir, "f"), @r#"
    fn f(x.0: int) -> tobj {
      let t.1: int = call g(0)
      let t.2: int = call g(1)
      let t.3: int = call g(2)
      let t.4: int = call g(3)
      let t.5: int = call g(4)
      let t.6: int = call g(5)
      let t.7: int = call g(6)
      let t.8: int = call g(7)
      let t.9: int = call g(8)
      let d.10: tobj = con core.Prelude.List #1(t.1, #0)
      let d.11: tobj = con core.Prelude.List #1(t.2, d.10)
      let d.12: tobj = con core.Prelude.List #1(t.3, d.11)
      let d.13: tobj = con core.Prelude.List #1(t.4, d.12)
      let d.14: tobj = con core.Prelude.List #1(t.5, d.13)
      let d.15: tobj = con core.Prelude.List #1(t.6, d.14)
      let d.16: tobj = con core.Prelude.List #1(t.7, d.15)
      let d.17: tobj = con core.Prelude.List #1(t.8, d.16)
      let d.18: tobj = con core.Prelude.List #1(t.9, d.17)
      let t.19: tobj = call "$list$reverse@[Int]"(#0, d.18)
      return t.19
    }
    "#);
    insta::assert_snapshot!(function(&ir, "$list$reverse@[Int]"), @r#"
    fn "$list$reverse@[Int]"(acc.0: tobj, xs.1: tobj) -> tobj {
      switch xs.1 core.Prelude.List { #0 -> b1, #1(f.2: tobj, f.3: tobj) -> b2 }
    b1:
      return acc.0
    b2:
      let d.4: tobj = con core.Prelude.List #1(f.2, acc.0)
      let t.5: tobj = call "$list$reverse@[Int]"(d.4, f.3)
      return t.5
    }
    "#);
}

#[test]
fn a_list_literal_with_eight_calls_builds_from_the_right() {
    let elements: Vec<String> = (0..8).map(|i| format!("g {i}")).collect();
    let ir = core_text(&list_of_calls(&elements.join(", ")), Pass::Translate);
    assert!(!ir.contains("$list$reverse"), "{ir}");
    insta::assert_snapshot!(function(&ir, "f"), @"
    fn f(x.0: int) -> tobj {
      let t.1: int = call g(0)
      let t.2: int = call g(1)
      let t.3: int = call g(2)
      let t.4: int = call g(3)
      let t.5: int = call g(4)
      let t.6: int = call g(5)
      let t.7: int = call g(6)
      let t.8: int = call g(7)
      let d.9: tobj = con core.Prelude.List #1(t.8, #0)
      let d.10: tobj = con core.Prelude.List #1(t.7, d.9)
      let d.11: tobj = con core.Prelude.List #1(t.6, d.10)
      let d.12: tobj = con core.Prelude.List #1(t.5, d.11)
      let d.13: tobj = con core.Prelude.List #1(t.4, d.12)
      let d.14: tobj = con core.Prelude.List #1(t.3, d.13)
      let d.15: tobj = con core.Prelude.List #1(t.2, d.14)
      let d.16: tobj = con core.Prelude.List #1(t.1, d.15)
      return d.16
    }
    ");
}

#[test]
fn cheap_elements_do_not_count_toward_accumulation() {
    // 12のリテラルと局所変数は数えず、9つ目の呼び出しで切り替わる。それまで持っていた項は順に積まれ、後の項は
    // 評価した直後に積まれる
    let elements =
        "1, x, g 0, 2, g 1, x, g 2, 3, g 3, g 4, x, 4, g 5, g 6, 5, g 7, g 8, 6, x, 7, 8";
    let ir = core_text(&list_of_calls(elements), Pass::Translate);
    insta::assert_snapshot!(function(&ir, "f"), @r#"
    fn f(x.0: int) -> tobj {
      let t.1: int = call g(0)
      let t.2: int = call g(1)
      let t.3: int = call g(2)
      let t.4: int = call g(3)
      let t.5: int = call g(4)
      let t.6: int = call g(5)
      let t.7: int = call g(6)
      let t.8: int = call g(7)
      let t.9: int = call g(8)
      let d.10: tobj = con core.Prelude.List #1(1, #0)
      let d.11: tobj = con core.Prelude.List #1(x.0, d.10)
      let d.12: tobj = con core.Prelude.List #1(t.1, d.11)
      let d.13: tobj = con core.Prelude.List #1(2, d.12)
      let d.14: tobj = con core.Prelude.List #1(t.2, d.13)
      let d.15: tobj = con core.Prelude.List #1(x.0, d.14)
      let d.16: tobj = con core.Prelude.List #1(t.3, d.15)
      let d.17: tobj = con core.Prelude.List #1(3, d.16)
      let d.18: tobj = con core.Prelude.List #1(t.4, d.17)
      let d.19: tobj = con core.Prelude.List #1(t.5, d.18)
      let d.20: tobj = con core.Prelude.List #1(x.0, d.19)
      let d.21: tobj = con core.Prelude.List #1(4, d.20)
      let d.22: tobj = con core.Prelude.List #1(t.6, d.21)
      let d.23: tobj = con core.Prelude.List #1(t.7, d.22)
      let d.24: tobj = con core.Prelude.List #1(5, d.23)
      let d.25: tobj = con core.Prelude.List #1(t.8, d.24)
      let d.26: tobj = con core.Prelude.List #1(t.9, d.25)
      let d.27: tobj = con core.Prelude.List #1(6, d.26)
      let d.28: tobj = con core.Prelude.List #1(x.0, d.27)
      let d.29: tobj = con core.Prelude.List #1(7, d.28)
      let d.30: tobj = con core.Prelude.List #1(8, d.29)
      let t.31: tobj = call "$list$reverse@[Int]"(#0, d.30)
      return t.31
    }
    "#);
}

#[test]
fn the_reverse_is_named_by_the_list_type() {
    // 名前の型引数は要素の型でなくリテラルの型の引数から取る。型の規則が要素を1つの型にそろえても、その鍵を固定する
    let text = "mk_pure : Int -> (Int -> Int)\nmk_pure n = fn x -> n\n\nmk_loud : Int -> (Int -> <Panic> Int)\nmk_loud n = fn x -> if x == n then panic \"n\" else x\n\nfs : Unit -> <Panic> List (Int -> <Panic> Int)\nfs () = [mk_pure 0, mk_loud 1, mk_pure 2, mk_loud 3, mk_pure 4, mk_loud 5, mk_pure 6, mk_loud 7, mk_pure 8]\n\nmain : Unit -> <IO, Panic> Unit\nmain () = drop (fs ())";
    let ir = core_text(text, Pass::Translate);
    // 関数の見出しと呼び出しの両方の名前
    let mut names: Vec<&str> = ir
        .split('"')
        .filter(|part| part.starts_with("$list$reverse"))
        .collect();
    names.dedup();
    insta::assert_snapshot!(names.join("\n"), @"$list$reverse@[poly Int -> <Panic> Int]");
}

#[test]
fn interpolation_concatenates_after_each_hole() {
    let text = "f : Int -> String -> String\nf x y = \"a\\{x}b\\{y}\"\n\nmain : Unit -> <IO> Unit\nmain () = println (f 1 \"s\")";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @r#"
    fn f(x.0: int, y.1: obj) -> obj {
      let s.2: obj = const "a"
      let t.3: obj = call "core.Prelude.display@[Int]"(x.0)
      let s.4: obj = extern core.Prelude.++(s.2, t.3)
      let s.5: obj = const "b"
      let s.6: obj = extern core.Prelude.++(s.4, s.5)
      let t.7: obj = call "core.Prelude.Show String.display"(y.1)
      let s.8: obj = extern core.Prelude.++(s.6, t.7)
      return s.8
    }
    "#);
}

#[test]
fn interpolation_uses_the_extern_concatenation_even_with_a_user_plus_plus() {
    let text = "(++) : String -> String -> String\na ++ b = a\n\nf : Int -> String\nf x = \"a\\{x}\"\n\nmain : Unit -> <IO> Unit\nmain () = println (f 1)";
    let shown = function(&core_text(text, Pass::Translate), "f");
    assert!(shown.contains("extern core.Prelude.++"), "{shown}");
}

#[test]
fn record_construction_evaluates_in_source_order_and_builds_in_declaration_order() {
    let text = "data P = | P { a : Int, b : Int }\n\nf : Int -> <Panic> P\nf x = P { b = x + 1, a = x }\n\nmain : Unit -> <IO, Panic> Unit\nmain () = drop (f 1)";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @r#"
    fn f(x.0: int) -> P{int, int} {
      let t.1: int = extern "core.Prelude.Num Int.+"(x.0, 1)
      let d.2: P{int, int} = con P #0(x.0, t.1)
      return d.2
    }
    "#);
}

#[test]
fn a_projection_unpacks_and_returns_the_field() {
    let text = "data P = | P { a : String, b : Int }\n\nf : P -> Int\nf p = p.b\n\ng : (Int, String) -> String\ng t = t.1\n\nmain : Unit -> <IO> Unit\nmain () =\n  println (show (f (P { a = \"x\", b = 1 })))\n  println (g (1, \"y\"))";
    let ir = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&ir, "f"), @"
    fn f(p.0: P{obj, int}) -> int {
      unpack p.0 P #0[1](f.1: int)
      return f.1
    }
    ");
    insta::assert_snapshot!(function(&ir, "g"), @"
    fn g(t.0: (,){int, obj}) -> obj {
      unpack t.0 (,) #0[1](f.1: obj)
      return f.1
    }
    ");
}

#[test]
fn a_projection_binds_only_the_field_it_reads() {
    // 射影の`unpack`は読む場所だけを束縛する。ほかのフィールドは変数を持たないので、n個のフィールドの値のn個の射影が
    // nの2乗の変数を作らない。フィールドが1つのコンストラクタも同じ形で書く (docs/spec/core-ir.mdの「変換の規則」)
    let text = "data P = | P { a : Int, b : String, c : Int }\ndata One = | One { v : String }\n\nf : (String, String, String) -> String\nf t = t.2\n\ng : P -> String\ng p = p.b\n\nh : One -> String\nh o = o.v\n\nmain : Unit -> <IO> Unit\nmain () =\n  println (f (\"x\", \"y\", \"z\"))\n  println (g (P { a = 1, b = \"q\", c = 2 }))\n  println (h (One { v = \"o\" }))";
    let ir = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&ir, "f"), @"
    fn f(t.0: (,,){obj, obj, obj}) -> obj {
      unpack t.0 (,,) #0[2](f.1: obj)
      return f.1
    }
    ");
    insta::assert_snapshot!(function(&ir, "g"), @"
    fn g(p.0: P{int, obj, int}) -> obj {
      unpack p.0 P #0[1](f.1: obj)
      return f.1
    }
    ");
    insta::assert_snapshot!(function(&ir, "h"), @"
    fn h(o.0: One{obj}) -> obj {
      unpack o.0 One #0[0](f.1: obj)
      return f.1
    }
    ");
}

#[test]
fn a_projection_of_a_type_variable_field_is_unboxed() {
    let text = format!(
        "{HIDE}data Box a = | Box {{ x : a }}\n\nf : Box Int -> <Panic> Int\nf b = b.x + 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Hide f = hide 0 f\n  println (show (f (Box {{ x = 1 }})))"
    );
    insta::assert_snapshot!(function(&lir_text(&text, eml_lir::Pass::Boxing), "f"), @r#"
    fn f(b.0: Box{int}) -> int {
      unpack b.0 Box #0[0](f.1: int)
      let t.2: int = extern "core.Prelude.Num Int.+"(f.1, 1)
      return t.2
    }
    "#);
}

#[test]
fn an_update_evaluates_its_fields_and_builds_a_new_value() {
    let text = "data P = | P { a : Int, b : Int, c : Int }\n\nf : P -> Int -> <Panic> P\nf p n = { p | c = n + 1, a = n }\n\nmain : Unit -> <IO, Panic> Unit\nmain () = drop (f (P { a = 1, b = 2, c = 3 }) 4)";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @r#"
    fn f(p.0: P{int, int, int}, n.1: int) -> P{int, int, int} {
      let t.2: int = extern "core.Prelude.Num Int.+"(n.1, 1)
      unpack p.0 P #0(f.3: int, f.4: int, f.5: int)
      let d.6: P{int, int, int} = con P #0(n.1, f.4, t.2)
      return d.6
    }
    "#);
}

#[test]
fn a_generic_update_keeps_the_fields_at_their_instantiated_types() {
    let text = "data Box a = | Box { item : a, n : Int }\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let b = { Box { item = 41, n = 1 } | n = 2 }\n  match b with\n    | Box { item } -> println (show (item + 1))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "main"), @r#"
    fn main(p.0: unit) -> unit {
      let d.1: Box{int, int} = con Box #0(41, 1)
      unpack d.1 Box #0(f.2: int, f.3: int)
      let d.4: Box{int, int} = con Box #0(f.2, 2)
      let t.5: int = extern "core.Prelude.Num Int.+"(f.2, 1)
      let t.6: obj = extern "core.Prelude.Show Int.show"(t.5)
      let t.7: unit = extern std.Prelude.println(t.6)
      return t.7
    }
    "#);
}

/// 更新を分ける例に使う、箱に入るレコード (葉が7語で構造体にならない)。
const SPLIT_S: &str = "data S = | S { items : List Int, log : List Int, name : String, n : Int, a : Int, b : Int, c : Int }\n\n";

/// `f`を呼ぶ`main`。
const SPLIT_MAIN: &str = "\n\nmain : Unit -> <IO, Panic> Unit\nmain () = drop (f (S { items = [], log = [], name = \"x\", n = 0, a = 0, b = 0, c = 0 }) 1)";

#[test]
fn an_update_splits_before_the_first_expression_reading_an_overwritten_counted_field() {
    // `n`の式は分ける前なので自分で`unpack`する。`items`の式の前で1回だけ分け、それより後の読みは`unpack`の変数になる。
    // `con`は宣言の順である
    let text = format!(
        "{SPLIT_S}f : S -> Int -> <Panic> S\nf s x = {{ s | n = s.n + 1, items = x :: s.items, log = s.n :: s.log }}{SPLIT_MAIN}"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "f"), @r#"
    fn f(s.0: obj, x.1: int) -> obj {
      unpack s.0 S #0[3](f.2: int)
      let t.3: int = extern "core.Prelude.Num Int.+"(f.2, 1)
      unpack s.0 S #0(f.4: tobj, f.5: tobj, f.6: obj, f.7: int, f.8: int, f.9: int, f.10: int)
      let d.11: tobj = con core.Prelude.List #1(x.1, f.4)
      let d.12: tobj = con core.Prelude.List #1(f.7, f.5)
      let d.13: obj = con S #0(d.11, d.12, f.6, t.3, f.8, f.9, f.10)
      return d.13
    }
    "#);
}

#[test]
fn a_split_update_reads_one_variable_for_each_field() {
    // 同じフィールドを2回読んでも、ほかのフィールドの式が読んでも、分けた`unpack`は1つである
    let text = "data P = | P { first : String, second : String, k1 : Int, k2 : Int, k3 : Int, k4 : Int, k5 : Int }\n\nswap : P -> P\nswap p = { p | first = p.second, second = p.first }\n\nf : S -> Int -> <Panic> S\nf s x = { s | log = s.items, items = s.items }\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  drop (swap (P { first = \"a\", second = \"b\", k1 = 0, k2 = 0, k3 = 0, k4 = 0, k5 = 0 }))\n  drop (f (S { items = [], log = [], name = \"x\", n = 0, a = 0, b = 0, c = 0 }) 1)";
    let text = format!("{SPLIT_S}{text}");
    let ir = core_text(&text, Pass::Translate);
    insta::assert_snapshot!(function(&ir, "swap") + &function(&ir, "f"), @"
    fn swap(p.0: obj) -> obj {
      unpack p.0 P #0(f.1: obj, f.2: obj, f.3: int, f.4: int, f.5: int, f.6: int, f.7: int)
      let d.8: obj = con P #0(f.2, f.1, f.3, f.4, f.5, f.6, f.7)
      return d.8
    }
    fn f(s.0: obj, x.1: int) -> obj {
      unpack s.0 S #0(f.2: tobj, f.3: tobj, f.4: obj, f.5: int, f.6: int, f.7: int, f.8: int)
      let d.9: obj = con S #0(f.2, f.2, f.4, f.5, f.6, f.7, f.8)
      return d.9
    }
    ");
}

#[test]
fn a_nested_update_of_a_path_splits_both_boxes() {
    // 内側の更新の元`st.scope`は外側の`unpack`の変数なので、`unpack`は2つで3つ目はない。タプルの射影を通る道も分ける
    let text = "data Scope = | Scope { vars : List Int, names : List String, depth : Int, s1 : Int, s2 : Int, s3 : Int, s4 : Int }\n\ndata St = | St { scope : Scope, log : List Int, next : Int, t1 : Int, t2 : Int, t3 : Int, t4 : Int }\n\nstep : St -> Int -> <Panic> St\nstep st x = { st | scope = { st.scope | vars = x :: st.scope.vars } }\n\nfirst : (Scope, Int) -> Scope\nfirst pair = { pair.0 | vars = pair.1 :: pair.0.vars }\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let sc = Scope { vars = [], names = [], depth = 0, s1 = 0, s2 = 0, s3 = 0, s4 = 0 }\n  drop (first (sc, 1))\n  drop (step (St { scope = sc, log = [], next = 0, t1 = 0, t2 = 0, t3 = 0, t4 = 0 }) 1)";
    let ir = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&ir, "step") + &function(&ir, "first"), @"
    fn step(st.0: obj, x.1: int) -> obj {
      unpack st.0 St #0(f.2: obj, f.3: tobj, f.4: int, f.5: int, f.6: int, f.7: int, f.8: int)
      unpack f.2 Scope #0(f.9: tobj, f.10: tobj, f.11: int, f.12: int, f.13: int, f.14: int, f.15: int)
      let d.16: tobj = con core.Prelude.List #1(x.1, f.9)
      let d.17: obj = con Scope #0(d.16, f.10, f.11, f.12, f.13, f.14, f.15)
      let d.18: obj = con St #0(d.17, f.3, f.4, f.5, f.6, f.7, f.8)
      return d.18
    }
    fn first(pair.0: (,){obj, int}) -> obj {
      unpack pair.0 (,) #0[0](f.1: obj)
      unpack f.1 Scope #0(f.2: tobj, f.3: tobj, f.4: int, f.5: int, f.6: int, f.7: int, f.8: int)
      unpack pair.0 (,) #0[1](f.9: int)
      let d.10: tobj = con core.Prelude.List #1(f.9, f.2)
      let d.11: obj = con Scope #0(d.10, f.3, f.4, f.5, f.6, f.7, f.8)
      return d.11
    }
    ");
}

#[test]
fn an_update_without_a_read_of_an_overwritten_counted_field_of_a_path_is_not_split() {
    // 読むのが上書きする`Int`のフィールドだけ、残す数えるフィールドだけ、元が呼び出し、元が`var`の4つは分けない
    let text = format!(
        "{SPLIT_S}only_int : S -> <Panic> S\nonly_int s = {{ s | n = s.n + 1, items = [] }}\n\nonly_kept : S -> S\nonly_kept s = {{ s | log = s.items }}\n\npass : S -> S\npass s = s\n\ncalled : S -> Int -> S\ncalled s x = {{ pass s | items = x :: s.items }}\n\nf : S -> Int -> <Panic> S\nf s x =\n  var v = s\n  {{ v | items = x :: v.items }}\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let s = S {{ items = [], log = [], name = \"x\", n = 0, a = 0, b = 0, c = 0 }}\n  drop (only_int s)\n  drop (only_kept s)\n  drop (called s 1)\n  drop (f s 1)"
    );
    let ir = core_text(&text, Pass::Translate);
    insta::assert_snapshot!(
        ["only_int", "only_kept", "called", "f$var0"]
            .map(|name| function(&ir, name))
            .concat(),
        @r#"
    fn only_int(s.0: obj) -> obj {
      unpack s.0 S #0[3](f.1: int)
      let t.2: int = extern "core.Prelude.Num Int.+"(f.1, 1)
      unpack s.0 S #0(f.3: tobj, f.4: tobj, f.5: obj, f.6: int, f.7: int, f.8: int, f.9: int)
      let d.10: obj = con S #0(#0, f.4, f.5, t.2, f.7, f.8, f.9)
      return d.10
    }
    fn only_kept(s.0: obj) -> obj {
      unpack s.0 S #0[0](f.1: tobj)
      unpack s.0 S #0(f.2: tobj, f.3: tobj, f.4: obj, f.5: int, f.6: int, f.7: int, f.8: int)
      let d.9: obj = con S #0(f.2, f.1, f.4, f.5, f.6, f.7, f.8)
      return d.9
    }
    fn called(s.0: obj, x.1: int) -> obj {
      let t.2: obj = call pass(s.0)
      unpack s.0 S #0[0](f.3: tobj)
      let d.4: tobj = con core.Prelude.List #1(x.1, f.3)
      unpack t.2 S #0(f.5: tobj, f.6: tobj, f.7: obj, f.8: int, f.9: int, f.10: int, f.11: int)
      let d.12: obj = con S #0(d.4, f.6, f.7, f.8, f.9, f.10, f.11)
      return d.12
    }
    internal yields uniform from 1 fn f$var0(x.0: int, p.1: unit) -> obj {
      let t.2: obj = perform var$0$v.get(())
      let t.3: obj = perform var$0$v.get(())
      unpack t.3 S #0[0](f.4: tobj)
      let d.5: tobj = con core.Prelude.List #1(x.0, f.4)
      unpack t.2 S #0(f.6: tobj, f.7: tobj, f.8: obj, f.9: int, f.10: int, f.11: int, f.12: int)
      let d.13: obj = con S #0(d.5, f.7, f.8, f.9, f.10, f.11, f.12)
      return d.13
    }
    "#
    );
}

#[test]
fn an_update_of_a_struct_value_is_not_split() {
    // 構造体の値はフィールドを1つずつ持つので、分ける箱がない
    let text = "data T = | T { items : List Int, a : Int, b : Int, c : Int }\n\nf : T -> Int -> T\nf t x = { t | items = x :: t.items }\n\nmain : Unit -> <IO, Panic> Unit\nmain () = drop (f (T { items = [], a = 0, b = 0, c = 0 }) 1)";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @"
    fn f(t.0: T{tobj, int, int, int}, x.1: int) -> T{tobj, int, int, int} {
      unpack t.0 T #0[0](f.2: tobj)
      let d.3: tobj = con core.Prelude.List #1(x.1, f.2)
      unpack t.0 T #0(f.4: tobj, f.5: int, f.6: int, f.7: int)
      let d.8: T{tobj, int, int, int} = con T #0(d.3, f.5, f.6, f.7)
      return d.8
    }
    ");
}

#[test]
fn reads_in_lifted_bodies_neither_split_nor_are_replaced() {
    // ラムダ、ローカル関数、handleの本体と節、`var`の範囲の中の読みは数えず、置き換えない。数える読みと並んでも、
    // 持ち上げた本体は捕まえた元から射影する。handleの`from`の値の読みは数える
    let text = format!(
        "{SPLIT_S}effect Ask where\n  ask : Unit -> List Int\n\nlambda : S -> Int -> S\nlambda s x = {{ s | items = (fn y -> y :: s.items) x }}\n\nlocal : S -> Int -> S\nlocal s x = {{ s | items = let go y = y :: s.items in go x }}\n\nin_var : S -> Int -> <Panic> S\nin_var s x = {{ s | items = match x with\n                              | k ->\n                                var v = k\n                                v :: s.items }}\n\nbody : S -> Int -> S\nbody s x = {{ s | items = handle x :: s.items with\n                              | ctl ask () k -> k [] }}\n\nclause : S -> Int -> S\nclause s x = {{ s | items = handle ask () with\n                                | ctl ask () k -> k (x :: s.items) }}\n\nbeside : S -> Int -> S\nbeside s x = {{ s | items = x :: s.items, log = (fn y -> y :: s.log) x }}\n\ninit : S -> Int -> S\ninit s x = {{ s | items = handle ask () from x :: s.items with\n                              | fn ask () st -> (st, st)\n                              | return v st -> v }}\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let s = S {{ items = [], log = [], name = \"x\", n = 0, a = 0, b = 0, c = 0 }}\n  drop (lambda s 1)\n  drop (local s 1)\n  drop (body s 1)\n  drop (clause s 1)\n  drop (beside s 1)\n  drop (init s 1)\n  drop (in_var s 1)"
    );
    let ir = core_text(&text, Pass::Translate);
    insta::assert_snapshot!(
        [
            "lambda",
            "local",
            "body",
            "clause",
            "in_var",
            "beside",
            "beside$lambda0",
            "init",
        ]
            .map(|name| function(&ir, name))
            .concat(),
        @"
    fn lambda(s.0: obj, x.1: int) -> obj {
      let c.2: tobj = closure lambda$lambda0(s.0)
      let t.3: tobj = apply c.2(x.1)
      unpack s.0 S #0(f.4: tobj, f.5: tobj, f.6: obj, f.7: int, f.8: int, f.9: int, f.10: int)
      let d.11: obj = con S #0(t.3, f.5, f.6, f.7, f.8, f.9, f.10)
      return d.11
    }
    fn local(s.0: obj, x.1: int) -> obj {
      let t.2: tobj = call local$let$go(s.0, x.1)
      unpack s.0 S #0(f.3: tobj, f.4: tobj, f.5: obj, f.6: int, f.7: int, f.8: int, f.9: int)
      let d.10: obj = con S #0(t.2, f.4, f.5, f.6, f.7, f.8, f.9)
      return d.10
    }
    fn body(s.0: obj, x.1: int) -> obj {
      let c.2: tobj = closure body$handle0(s.0, x.1)
      let t.3: tobj = handle Ask((), c.2) { ask: &body$handle0$ask } return &body$handle0$return
      unpack s.0 S #0(f.4: tobj, f.5: tobj, f.6: obj, f.7: int, f.8: int, f.9: int, f.10: int)
      let d.11: obj = con S #0(t.3, f.5, f.6, f.7, f.8, f.9, f.10)
      return d.11
    }
    fn clause(s.0: obj, x.1: int) -> obj {
      let c.2: tobj = closure clause$handle0$ask(s.0, x.1)
      let t.3: tobj = handle Ask((), &clause$handle0) { ask: c.2 } return &clause$handle0$return
      unpack s.0 S #0(f.4: tobj, f.5: tobj, f.6: obj, f.7: int, f.8: int, f.9: int, f.10: int)
      let d.11: obj = con S #0(t.3, f.5, f.6, f.7, f.8, f.9, f.10)
      return d.11
    }
    fn in_var(s.0: obj, x.1: int) -> obj {
      let c.2: tobj = closure in_var$var0(s.0)
      let t.3: tobj = handle var$0$v(x.1, c.2) { get: &in_var$var0$get, set: &in_var$var0$set } return &in_var$var0$return
      unpack s.0 S #0(f.4: tobj, f.5: tobj, f.6: obj, f.7: int, f.8: int, f.9: int, f.10: int)
      let d.11: obj = con S #0(t.3, f.5, f.6, f.7, f.8, f.9, f.10)
      return d.11
    }
    fn beside(s.0: obj, x.1: int) -> obj {
      unpack s.0 S #0(f.2: tobj, f.3: tobj, f.4: obj, f.5: int, f.6: int, f.7: int, f.8: int)
      let d.9: tobj = con core.Prelude.List #1(x.1, f.2)
      let c.10: tobj = closure beside$lambda0(s.0)
      let t.11: tobj = apply c.10(x.1)
      let d.12: obj = con S #0(d.9, t.11, f.4, f.5, f.6, f.7, f.8)
      return d.12
    }
    internal uniform from 1 fn beside$lambda0(s.0: obj, y.1: int) -> tobj {
      unpack s.0 S #0[1](f.2: tobj)
      let d.3: tobj = con core.Prelude.List #1(y.1, f.2)
      return d.3
    }
    fn init(s.0: obj, x.1: int) -> obj {
      unpack s.0 S #0(f.2: tobj, f.3: tobj, f.4: obj, f.5: int, f.6: int, f.7: int, f.8: int)
      let d.9: tobj = con core.Prelude.List #1(x.1, f.2)
      let t.10: tobj = handle Ask(d.9, &init$handle0) { ask: &init$handle0$ask } return &init$handle0$return
      let d.11: obj = con S #0(t.10, f.3, f.4, f.5, f.6, f.7, f.8)
      return d.11
    }
    "
    );
    // `return`の節の読みも1つだけなら分けない。数える読みと並ぶローカル関数、handleの本体、節、`return`の節、`var`の
    // 範囲も、捕まえた元から射影する
    let text = format!(
        "{SPLIT_S}effect Ask where\n  ask : Unit -> List Int\n\nret : S -> Int -> S\nret s x = {{ s | items = handle ask () with\n                            | ctl ask () k -> k []\n                            | return v -> x :: s.items }}\n\nb_local : S -> Int -> S\nb_local s x = {{ s | items = x :: s.items, log = let go y = y :: s.log in go x }}\n\nb_body : S -> Int -> S\nb_body s x = {{ s | items = x :: s.items, log = handle x :: s.log with\n                                                 | ctl ask () k -> k [] }}\n\nb_clause : S -> Int -> S\nb_clause s x = {{ s | items = x :: s.items, log = handle ask () with\n                                                   | ctl ask () k -> k (x :: s.log) }}\n\nb_return : S -> Int -> S\nb_return s x = {{ s | items = x :: s.items, log = handle ask () with\n                                                   | ctl ask () k -> k []\n                                                   | return v -> x :: s.log }}\n\nb_var : S -> Int -> <Panic> S\nb_var s x = {{ s | items = x :: s.items, log = match x with\n                                              | k ->\n                                                var v = k\n                                                v :: s.log }}\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let s = S {{ items = [], log = [], name = \"x\", n = 0, a = 0, b = 0, c = 0 }}\n  drop (ret s 1)\n  drop (b_local s 1)\n  drop (b_body s 1)\n  drop (b_clause s 1)\n  drop (b_return s 1)\n  drop (b_var s 1)"
    );
    let ir = core_text(&text, Pass::Translate);
    insta::assert_snapshot!(
        [
            "ret",
            "ret$handle0$return",
            "b_local",
            "b_local$let$go",
            "b_body",
            "b_body$handle0",
            "b_clause",
            "b_clause$handle0$ask",
            "b_return",
            "b_return$handle0$return",
            "b_var",
            "b_var$var0",
        ]
        .map(|name| function(&ir, name))
        .concat(),
        @"
    fn ret(s.0: obj, x.1: int) -> obj {
      let c.2: tobj = closure ret$handle0$return(s.0, x.1)
      let t.3: tobj = handle Ask((), &ret$handle0) { ask: &ret$handle0$ask } return c.2
      unpack s.0 S #0(f.4: tobj, f.5: tobj, f.6: obj, f.7: int, f.8: int, f.9: int, f.10: int)
      let d.11: obj = con S #0(t.3, f.5, f.6, f.7, f.8, f.9, f.10)
      return d.11
    }
    internal uniform from 2 fn ret$handle0$return(s.0: obj, x.1: int, v.2: tobj, p.3: unit) -> tobj {
      unpack s.0 S #0[0](f.4: tobj)
      let d.5: tobj = con core.Prelude.List #1(x.1, f.4)
      return d.5
    }
    fn b_local(s.0: obj, x.1: int) -> obj {
      unpack s.0 S #0(f.2: tobj, f.3: tobj, f.4: obj, f.5: int, f.6: int, f.7: int, f.8: int)
      let d.9: tobj = con core.Prelude.List #1(x.1, f.2)
      let t.10: tobj = call b_local$let$go(s.0, x.1)
      let d.11: obj = con S #0(d.9, t.10, f.4, f.5, f.6, f.7, f.8)
      return d.11
    }
    fn b_local$let$go(s.0: obj, y.1: int) -> tobj {
      unpack s.0 S #0[1](f.2: tobj)
      let d.3: tobj = con core.Prelude.List #1(y.1, f.2)
      return d.3
    }
    fn b_body(s.0: obj, x.1: int) -> obj {
      unpack s.0 S #0(f.2: tobj, f.3: tobj, f.4: obj, f.5: int, f.6: int, f.7: int, f.8: int)
      let d.9: tobj = con core.Prelude.List #1(x.1, f.2)
      let c.10: tobj = closure b_body$handle0(s.0, x.1)
      let t.11: tobj = handle Ask((), c.10) { ask: &b_body$handle0$ask } return &b_body$handle0$return
      let d.12: obj = con S #0(d.9, t.11, f.4, f.5, f.6, f.7, f.8)
      return d.12
    }
    internal yields uniform from 2 fn b_body$handle0(s.0: obj, x.1: int, p.2: unit) -> tobj {
      unpack s.0 S #0[1](f.3: tobj)
      let d.4: tobj = con core.Prelude.List #1(x.1, f.3)
      return d.4
    }
    fn b_clause(s.0: obj, x.1: int) -> obj {
      unpack s.0 S #0(f.2: tobj, f.3: tobj, f.4: obj, f.5: int, f.6: int, f.7: int, f.8: int)
      let d.9: tobj = con core.Prelude.List #1(x.1, f.2)
      let c.10: tobj = closure b_clause$handle0$ask(s.0, x.1)
      let t.11: tobj = handle Ask((), &b_clause$handle0) { ask: c.10 } return &b_clause$handle0$return
      let d.12: obj = con S #0(d.9, t.11, f.4, f.5, f.6, f.7, f.8)
      return d.12
    }
    internal uniform from 2 fn b_clause$handle0$ask(s.0: obj, x.1: int, p.2: unit, k.3: tobj lin, p.4: unit) -> tobj {
      unpack s.0 S #0[1](f.5: tobj)
      let d.6: tobj = con core.Prelude.List #1(x.1, f.5)
      let t.7: tobj = resume k.3(d.6, ())
      return t.7
    }
    fn b_return(s.0: obj, x.1: int) -> obj {
      unpack s.0 S #0(f.2: tobj, f.3: tobj, f.4: obj, f.5: int, f.6: int, f.7: int, f.8: int)
      let d.9: tobj = con core.Prelude.List #1(x.1, f.2)
      let c.10: tobj = closure b_return$handle0$return(s.0, x.1)
      let t.11: tobj = handle Ask((), &b_return$handle0) { ask: &b_return$handle0$ask } return c.10
      let d.12: obj = con S #0(d.9, t.11, f.4, f.5, f.6, f.7, f.8)
      return d.12
    }
    internal uniform from 2 fn b_return$handle0$return(s.0: obj, x.1: int, v.2: tobj, p.3: unit) -> tobj {
      unpack s.0 S #0[1](f.4: tobj)
      let d.5: tobj = con core.Prelude.List #1(x.1, f.4)
      return d.5
    }
    fn b_var(s.0: obj, x.1: int) -> obj {
      unpack s.0 S #0(f.2: tobj, f.3: tobj, f.4: obj, f.5: int, f.6: int, f.7: int, f.8: int)
      let d.9: tobj = con core.Prelude.List #1(x.1, f.2)
      let c.10: tobj = closure b_var$var0(s.0)
      let t.11: tobj = handle var$0$v(x.1, c.10) { get: &b_var$var0$get, set: &b_var$var0$set } return &b_var$var0$return
      let d.12: obj = con S #0(d.9, t.11, f.4, f.5, f.6, f.7, f.8)
      return d.12
    }
    internal yields uniform from 1 fn b_var$var0(s.0: obj, p.1: unit) -> tobj {
      let t.2: int = perform var$0$v.get(())
      unpack s.0 S #0[1](f.3: tobj)
      let d.4: tobj = con core.Prelude.List #1(t.2, f.3)
      return d.4
    }
    "
    );
}

#[test]
fn an_update_of_the_same_path_inside_a_split_update_is_not_split_again() {
    // 内側の更新の読みは外側の`unpack`の変数になり、内側の`unpack`は内側のフィールドの式の後に元の値から取り出す
    let text = format!(
        "{SPLIT_S}f : S -> Int -> <Panic> S\nf s x = {{ s | items = x :: s.items, n = ({{ s | log = 0 :: s.log }}).n }}{SPLIT_MAIN}"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "f"), @"
    fn f(s.0: obj, x.1: int) -> obj {
      unpack s.0 S #0(f.2: tobj, f.3: tobj, f.4: obj, f.5: int, f.6: int, f.7: int, f.8: int)
      let d.9: tobj = con core.Prelude.List #1(x.1, f.2)
      let d.10: tobj = con core.Prelude.List #1(0, f.3)
      unpack s.0 S #0(f.11: tobj, f.12: tobj, f.13: obj, f.14: int, f.15: int, f.16: int, f.17: int)
      let d.18: obj = con S #0(f.11, d.10, f.13, f.14, f.15, f.16, f.17)
      unpack d.18 S #0[3](f.19: int)
      let d.20: obj = con S #0(d.9, f.3, f.4, f.19, f.6, f.7, f.8)
      return d.20
    }
    ");
}

#[test]
fn a_field_read_in_a_split_update_has_its_instantiated_repr() {
    // 上書きする`item`は配置では`tobj`だが、分けた後に読むので`G Int`で具体化した`int`で受ける
    let text = "data G a = | G { item : a, rest : List a, k1 : Int, k2 : Int, k3 : Int, k4 : Int, k5 : Int }\n\nswap : G Int -> <Panic> G Int\nswap g = { g | rest = [], item = match g.rest with\n                                   | x :: _ -> x\n                                   | [] -> g.item }\n\nmain : Unit -> <IO, Panic> Unit\nmain () = drop (swap (G { item = 7, rest = [8], k1 = 0, k2 = 0, k3 = 0, k4 = 0, k5 = 0 }))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "swap"), @"
    fn swap(g.0: obj) -> obj {
      unpack g.0 G #0(f.1: int, f.2: tobj, f.3: int, f.4: int, f.5: int, f.6: int, f.7: int)
      switch f.2 core.Prelude.List { #0 -> b1, #1(x.8: int, x.9: tobj) -> b2 }
    b1:
      jump b3(f.1)
    b2:
      jump b3(x.8)
    b3(t.10: int):
      let d.11: obj = con G #0(t.10, #0, f.3, f.4, f.5, f.6, f.7)
      return d.11
    }
    ");
}

#[test]
fn a_parameter_and_a_result_of_file_type_are_lin() {
    let text = "import std.FileIn\nclose_it : FileIn.FileIn -> <IO> Unit\nclose_it f = FileIn.close f\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let f = FileIn.open \"a.txt\"\n  close_it f";
    let ir = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&ir, "close_it"), @"
    fn close_it(f.0: obj lin) -> unit {
      let t.1: unit = extern std.FileIn.close(f.0)
      return t.1
    }
    ");
    insta::assert_snapshot!(function(&ir, "main"), @r#"
    fn main(p.0: unit) -> unit {
      let s.1: obj = const "a.txt"
      let t.2: obj lin = extern std.FileIn.open(s.1)
      let t.3: unit = call close_it(t.2)
      return t.3
    }
    "#);
}

#[test]
fn a_handle_body_and_clause_closures_take_the_join_of_their_captures() {
    // 本体と節のクロージャには HIR の型がないので、捕まえた値の印の結びにする。本体は FileIn を、節は Int を捕まえる
    let text = "import std.FileIn\neffect Ask where\n  ask : Unit -> Int\n\nuse_file : FileIn.FileIn -> <Ask, IO> Int\nuse_file f =\n  FileIn.close f\n  ask ()\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let f = FileIn.open \"a.txt\"\n  let n = 40 + 1\n  let m =\n    handle use_file f with\n      | ctl ask () k -> k n\n  println (show (m + 1))";
    let ir = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&ir, "main"), @r#"
    fn main(p.0: unit) -> unit {
      let s.1: obj = const "a.txt"
      let t.2: obj lin = extern std.FileIn.open(s.1)
      let t.3: int = extern "core.Prelude.Num Int.+"(40, 1)
      let c.4: tobj lin = closure main$handle0(t.2)
      let c.5: tobj = closure main$handle0$ask(t.3)
      let t.6: int = handle Ask((), c.4) { ask: c.5 } return &main$handle0$return
      let t.7: int = extern "core.Prelude.Num Int.+"(t.6, 1)
      let t.8: obj = extern "core.Prelude.Show Int.show"(t.7)
      let t.9: unit = extern std.Prelude.println(t.8)
      return t.9
    }
    "#);
    insta::assert_snapshot!(function(&ir, "main$handle0"), @"
    internal yields uniform from 1 fn main$handle0(f.0: obj lin, p.1: unit) -> int {
      let t.2: int = call use_file(f.0)
      return t.2
    }
    ");
}

#[test]
fn a_constructor_built_from_a_scrutinee_expression_takes_its_type_mark() {
    // `Some []` の引数はタグだけだが、式の型 `Option (List FileIn.FileIn)` は Lin なので、葉で作る `con` は `lin` になる
    let text = "import std.FileIn\nclose_all : List FileIn.FileIn -> <IO> Unit\nclose_all xs =\n  match xs with\n    | [] -> ()\n    | f :: rest ->\n        FileIn.close f\n        close_all rest\n\nclose_opt : Option (List FileIn.FileIn) -> <IO> Unit\nclose_opt o =\n  match o with\n    | None -> ()\n    | Some xs -> close_all xs\n\nmain : Unit -> <IO> Unit\nmain () =\n  match Some [] with\n    | other -> close_opt other";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "main"), @"
    fn main(p.0: unit) -> unit {
      let d.1: tobj lin = con core.Prelude.Option #1(#0)
      let t.2: unit = call close_opt(d.1)
      return t.2
    }
    ");
}

#[test]
fn a_projection_binds_the_taken_field_with_its_type_mark_and_an_update_keeps_every_mark() {
    // 射影は取り出すフィールドだけを束縛し、その変数はフィールドの型の印(FileInなので`lin`)を持つ。更新は
    // すべてのフィールドを束縛し、どのフィールドの変数も型の印を持つ
    let text = "import std.FileIn\ndata R = | R { n : Int, f : FileIn.FileIn }\n\ntake : R -> FileIn.FileIn\ntake r = r.f\n\nbump : R -> R\nbump r = { r | n = 5 }\n\nmain : Unit -> <IO> Unit\nmain () = FileIn.close (take (bump (R { n = 1, f = FileIn.open \"a.txt\" })))";
    let ir = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&ir, "take"), @"
    fn take(r.0: R{int, obj lin} lin) -> obj lin {
      unpack r.0 R #0[1](f.1: obj lin)
      return f.1
    }
    ");
    insta::assert_snapshot!(function(&ir, "bump"), @"
    fn bump(r.0: R{int, obj lin} lin) -> R{int, obj lin} lin {
      unpack r.0 R #0(f.1: int, f.2: obj lin)
      let d.3: R{int, obj lin} lin = con R #0(5, f.2)
      return d.3
    }
    ");
}

#[test]
fn derived_generators_are_unr() {
    // instance の頭の型変数は `Unr` なので、生成器の変数と戻り値はすべて `unr` である
    // (docs/spec/types.md の「`Unr` のクラス」)
    let text = "data Opt a =\n  | No\n  | Yes a\n  deriving (Eq, Ord, Show)\n\nmain : Unit -> <IO> Unit\nmain () =\n  println (show (Yes 1 == No) ++ show (Yes 1 < No))\n  println (show (Yes 1))";
    let program = eml_test_support::core_until(text, Pass::Translate);
    let generated: Vec<&eml_core_ir::CoreFn> = program
        .functions
        .iter()
        .filter(|function| function.name.contains("Opt"))
        .collect();
    assert!(generated.len() >= 4, "the generators of Opt are lowered");
    for function in generated {
        assert_eq!(function.ret_mark, eml_lir::Mark::Unr, "{}", function.name);
        for var in &function.vars {
            assert_eq!(
                var.mark,
                eml_lir::Mark::Unr,
                "{}: {}",
                function.name,
                var.name
            );
        }
    }
}

#[test]
fn wrappers_take_the_reprs_and_marks_of_their_instance() {
    // `$op$` と `$con$` は型ごとの instance なので、型変数の位置も具体化した型の Repr と印になる
    // (docs/spec/lir.md の「関数の ABI」)
    let text = "import std.FileIn\neffect Pass e where\n  pass : e -> FileIn.FileIn -> e\n\ndata Box a = | Box a FileIn.FileIn\n\nuse_op : (Int -> FileIn.FileIn -> <Pass Int, IO> Int) -> <Pass Int, IO> Int\nuse_op op = op 1 (FileIn.open \"a.txt\")\n\nmain : Unit -> <IO> Unit\nmain () =\n  let n = handle use_op pass with\n    | ctl pass x g k ->\n        FileIn.close g\n        k x\n  let mk = Box n\n  match mk (FileIn.open \"a.txt\") with\n    | Box m f ->\n        FileIn.close f\n        println (show m)";
    let ir = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&ir, "$op$pass@[Int]"), @r#"
    internal yields uniform from 0 fn "$op$pass@[Int]"(p.0: int, p.1: obj lin) -> int {
      let t.2: int = perform Pass.pass(p.0, p.1)
      return t.2
    }
    "#);
    insta::assert_snapshot!(function(&ir, "$con$Box@[Int]"), @r#"
    internal uniform from 0 fn "$con$Box@[Int]"(p.0: int, p.1: obj lin) -> Box{int, obj lin} lin {
      let d.2: Box{int, obj lin} lin = con Box #0(p.0, p.1)
      return d.2
    }
    "#);
}

const CLOSE_ALL: &str = "close_all : List FileIn.FileIn -> <IO> Unit\nclose_all [] = println \"closed\"\nclose_all (f :: rest) =\n  FileIn.close f\n  close_all rest\n\n";

const CLOSE_OPT: &str = "close_opt : Option (List FileIn.FileIn) -> <IO> Unit\nclose_opt o =\n  match o with\n    | None -> println \"none\"\n    | Some l -> close_all l\n\n";

#[test]
fn a_leaf_that_binds_nothing_non_unr_drops_the_matched_value() {
    // `[]` の葉も `(n, [])` の葉も、`lin` の引数から `unr` でない変数を何も束縛しないので、引数を `drop` する。
    // `(n, [])` の引数は構造体で箱がないので、分解した `unr` でないフィールドを `drop` する
    // (docs/spec/lir.md の「構造体の形」)
    let text = format!(
        "import std.FileIn\n{CLOSE_ALL}go : (Int, List FileIn.FileIn) -> <IO> Int\ngo p =\n  match p with\n    | (n, []) -> n\n    | (n, f :: rest) ->\n        FileIn.close f\n        close_all rest\n        n\n\nmain : Unit -> <IO> Unit\nmain () =\n  println (show (go (1, [FileIn.open \"input.txt\"])))\n  println (show (go (2, [])))"
    );
    let ir = core_text(&text, Pass::Translate);
    insta::assert_snapshot!(function(&ir, "close_all"), @r#"
    fn close_all($0.0: tobj lin) -> unit {
      switch $0.0 core.Prelude.List { #0 -> b1, #1(f.1: obj lin, rest.2: tobj lin) -> b2 }
    b1:
      let u.3: unit = drop $0.0
      let s.4: obj = const "closed"
      let t.5: unit = extern std.Prelude.println(s.4)
      return t.5
    b2:
      let t.6: unit = extern std.FileIn.close(f.1)
      let t.7: unit = call close_all(rest.2)
      return t.7
    }
    "#);
    insta::assert_snapshot!(function(&ir, "go"), @"
    fn go(p.0: (,){int, tobj lin} lin) -> int {
      unpack p.0 (,) #0(n.1: int, x.2: tobj lin)
      switch x.2 core.Prelude.List { #0 -> b1, #1(f.3: obj lin, rest.4: tobj lin) -> b2 }
    b1:
      let u.5: unit = drop x.2
      return n.1
    b2:
      let t.6: unit = extern std.FileIn.close(f.3)
      let t.7: unit = call close_all(rest.4)
      return n.1
    }
    ");
}

#[test]
fn a_leaf_that_receives_a_value_containing_v_does_not_drop_v() {
    // `(o, 0)` の葉は `h` を中に持つ `Some h` を受け取るので、`h` を drop しない
    let text = "import std.FileIn\nclose_opt : Option FileIn.FileIn -> <IO> Unit\nclose_opt o =\n  match o with\n    | None -> println \"none\"\n    | Some f -> FileIn.close f\n\ngo : FileIn.FileIn -> Int -> <IO> Unit\ngo h n =\n  match (Some h, n) with\n    | (o, 0) -> close_opt o\n    | (Some h2, _) -> FileIn.close h2\n    | (None, _) -> println \"never\"\n\nmain : Unit -> <IO> Unit\nmain () =\n  go (FileIn.open \"input.txt\") 0\n  go (FileIn.open \"input.txt\") 1";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "go"), @"
    fn go(h.0: obj lin, n.1: int) -> unit {
      switch n.1 { 0 -> b1, _ -> b2 }
    b1:
      let d.2: tobj lin = con core.Prelude.Option #1(h.0)
      let t.3: unit = call close_opt(d.2)
      return t.3
    b2:
      let t.4: unit = extern std.FileIn.close(h.0)
      return t.4
    }
    ");
}

#[test]
fn a_leaf_that_takes_part_of_v_drops_a_field_matched_away() {
    // `Read h None`の葉は`h`を受け取るので根を`drop`しない。`None`と照合した欄は受け取らないので、その欄を
    // `drop`する。最適化が根の`con`を開くと、その欄は持ち主のいない変数になるためである
    // (docs/spec/core-ir.mdの「決定木の葉の`drop`」)
    let text = "import std.FileIn\n\ndata Job =\n  | Read FileIn.FileIn (Option FileIn.FileIn)\n  | Idle\n\nf : Job -> <IO> Int\nf job = match job with\n  | Read h None ->\n      FileIn.close h\n      0\n  | Read h (Some g) ->\n      FileIn.close h\n      FileIn.close g\n      1\n  | Idle -> 2\n\nmain : Unit -> <IO> Unit\nmain () = println (show (f (Read (FileIn.open \"input.txt\") None)))";
    let f = function(&core_text(text, Pass::Translate), "f");
    // 根を`drop`するのは`Idle`の葉だけである
    assert_eq!(f.matches("drop job.0").count(), 1, "{f}");
    insta::assert_snapshot!(f, @"
    fn f(job.0: tobj lin) -> int {
      switch job.0 Job { #0(h.1: obj lin, x.2: tobj lin) -> b1, #1 -> b2 }
    b1:
      switch x.2 core.Prelude.Option { #0 -> b3, #1(g.3: obj lin) -> b4 }
    b2:
      let u.4: unit = drop job.0
      return 2
    b3:
      let u.5: unit = drop x.2
      let t.6: unit = extern std.FileIn.close(h.1)
      return 0
    b4:
      let t.7: unit = extern std.FileIn.close(h.1)
      let t.8: unit = extern std.FileIn.close(g.3)
      return 1
    }
    ");
}

#[test]
fn equal_non_unr_occurrences_are_built_apart() {
    // 同じ形の `lin` の出現を1つの `con` にまとめると、Perceus がそれを `dup` する。`unr` の出現は今のとおりまとめる
    let text = format!(
        "import std.FileIn\n{CLOSE_ALL}{CLOSE_OPT}use_ints : Option (List Int) -> Int\nuse_ints o =\n  match o with\n    | None -> 0\n    | Some l -> 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let (a, b) = (Some [], Some [])\n  close_opt a\n  close_opt b\n  let (c, d, e) = (Some [], Some [], Some [])\n  close_opt c\n  println (show (use_ints d + use_ints e))"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "main"), @r#"
    fn main(p.0: unit) -> unit {
      let d.1: tobj lin = con core.Prelude.Option #1(#0)
      let d.2: tobj lin = con core.Prelude.Option #1(#0)
      let t.3: unit = call close_opt(d.1)
      let t.4: unit = call close_opt(d.2)
      let d.5: tobj lin = con core.Prelude.Option #1(#0)
      let d.6: tobj = con core.Prelude.Option #1(#0)
      let t.7: unit = call close_opt(d.5)
      let t.8: int = call use_ints(d.6)
      let t.9: int = call use_ints(d.6)
      let t.10: int = extern "core.Prelude.Num Int.+"(t.8, t.9)
      let t.11: obj = extern "core.Prelude.Show Int.show"(t.10)
      let t.12: unit = extern std.Prelude.println(t.11)
      return t.12
    }
    "#);
}

#[test]
fn a_linear_constructor_variable_is_opened_when_no_arm_receives_it() {
    // どの枝も `j` と `o` そのものを受け取らないので、決定木は `con` の引数を直接読み、`con` は作らない
    let text = format!(
        "import std.FileIn\n{CLOSE_ALL}{HIDE}data Log =\n  | Log {{ file : FileIn.FileIn, lines : Int }}\ndata Job =\n  | Job {{ name : String, log : Log }}\n\nfinish : Log -> String -> <IO> Int\nfinish l name =\n  let j = Job {{ name = name, log = l }}\n  println \"between\"\n  let Job {{ name = n, log = Log {{ file, lines }} }} = j\n  println n\n  FileIn.close file\n  lines\n\ngo : List FileIn.FileIn -> <IO> Unit\ngo xs =\n  let o = Some xs\n  println \"between\"\n  match o with\n    | Some [] -> println \"empty\"\n    | Some l -> close_all l\n    | None -> println \"none\"\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Hide finish = hide 0 finish\n  let Hide go = hide 0 go\n  println (show (finish (Log {{ file = FileIn.open \"input.txt\", lines = 3 }}) \"job\"))\n  go []"
    );
    // 開いた `con` は使われないので、縮約が消す
    let lir = lir_text(&text, eml_lir::Pass::Perceus);
    for name in ["finish", "go"] {
        let shown = function(&lir, name);
        assert!(!shown.contains(" = con "), "{shown}");
    }
    let ir = core_text(&text, Pass::Translate);
    insta::assert_snapshot!(function(&ir, "finish"), @r#"
    fn finish(l.0: Log{obj lin, int} lin, name.1: obj) -> int {
      let d.2: Job{obj, Log{obj lin, int} lin} lin = con Job #0(name.1, l.0)
      let s.3: obj = const "between"
      let t.4: unit = extern std.Prelude.println(s.3)
      unpack l.0 Log #0(file.5: obj lin, lines.6: int)
      let t.7: unit = extern std.Prelude.println(name.1)
      let t.8: unit = extern std.FileIn.close(file.5)
      return lines.6
    }
    "#);
    insta::assert_snapshot!(function(&ir, "go"), @r#"
    fn go(xs.0: tobj lin) -> unit {
      let d.1: tobj lin = con core.Prelude.Option #1(xs.0)
      let s.2: obj = const "between"
      let t.3: unit = extern std.Prelude.println(s.2)
      switch xs.0 core.Prelude.List { #0 -> b1, _ -> b2 }
    b1:
      let u.4: unit = drop xs.0
      let s.5: obj = const "empty"
      let t.6: unit = extern std.Prelude.println(s.5)
      return t.6
    b2:
      let t.7: unit = call close_all(xs.0)
      return t.7
    }
    "#);
}

#[test]
fn a_linear_constructor_variable_received_by_an_arm_is_taken_apart() {
    // `other` の枝が `p` そのものを受け取るので、`p` を開かずに分解する。開くと、`p` の `con` が生き残ったまま
    // ほかの葉が引数を読み、Perceus が `xs` と `ys` を `dup` し、`p` を `decref` する
    let text = format!(
        "import std.FileIn\n{CLOSE_ALL}{HIDE}take : (List FileIn.FileIn, List FileIn.FileIn) -> <IO> Unit\ntake p =\n  match p with\n    | (a, b) ->\n        close_all a\n        close_all b\n\ngo : List FileIn.FileIn -> List FileIn.FileIn -> <IO> Unit\ngo xs ys =\n  let p = (xs, ys)\n  println \"between\"\n  match p with\n    | ([], b) -> close_all b\n    | other -> take other\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Hide go = hide 0 go\n  go [] [FileIn.open \"input.txt\"]\n  go [FileIn.open \"input.txt\"] []"
    );
    insta::assert_snapshot!(function(&lir_text(&text, eml_lir::Pass::Perceus), "go"), @r#"
    fn go(xs.0: tobj lin, ys.1: tobj lin) -> unit {
      let s.2: obj = const "between"
      let t.3: unit = extern std.Prelude.println(s.2)
      switch xs.0 core.Prelude.List { #0 -> b1, _ -> b2 }
    b1:
      let u.4: unit = drop xs.0
      tail call close_all(ys.1)
    b2:
      let t.5: unit = call close_all(xs.0)
      tail call close_all(ys.1)
    }
    "#);
    // `q` は `o` の枝が受け取るので開かず、`q` を根にする。`(Some [], 0)` の葉は `q` から何も束縛しないので `q` を drop する
    let text = format!(
        "import std.FileIn\n{CLOSE_ALL}{CLOSE_OPT}{HIDE}go : List FileIn.FileIn -> Int -> <IO> Unit\ngo xs n =\n  let q = Some xs\n  let p = (q, n)\n  println \"between\"\n  match p with\n    | (Some [], 0) -> println \"empty zero\"\n    | (o, _) -> close_opt o\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Hide go = hide 0 go\n  go [] 0\n  go [FileIn.open \"input.txt\"] 1"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "go"), @r#"
    fn go(xs.0: tobj lin, n.1: int) -> unit {
      let d.2: tobj lin = con core.Prelude.Option #1(xs.0)
      let d.3: (,){tobj lin, int} lin = con (,) #0(d.2, n.1)
      let s.4: obj = const "between"
      let t.5: unit = extern std.Prelude.println(s.4)
      switch d.2 core.Prelude.Option { #1(x.6: tobj lin) -> b1, _ -> b2 }
    b1:
      switch x.6 core.Prelude.List { #0 -> b3, _ -> b4 }
    b2:
      jump b7(d.2)
    b3:
      switch n.1 { 0 -> b5, _ -> b6 }
    b4:
      jump b7(d.2)
    b5:
      let u.7: unit = drop d.2
      let s.8: obj = const "empty zero"
      let t.9: unit = extern std.Prelude.println(s.8)
      return t.9
    b6:
      jump b7(d.2)
    b7(o.10: tobj lin):
      let t.11: unit = call close_opt(o.10)
      return t.11
    }
    "#);
}

#[test]
fn a_linear_constructor_variable_received_by_an_arm_stays_whole_in_the_arms() {
    // どの名前の参照も1回だが、`q`と`r`は同じ`con`の変数を指す。`r`の`match`がそれを開くと、`q`の枝に残る`con`と
    // `xs`を二重に持つ
    let text = format!(
        "import std.FileIn\n{CLOSE_ALL}{CLOSE_OPT}{HIDE}go : List FileIn.FileIn -> Int -> <IO> Unit\ngo xs n =\n  let v = Some xs\n  match (v, n) with\n    | (q, 0) -> close_opt q\n    | (r, _) -> match r with\n        | Some l -> close_all l\n        | None -> println \"none\"\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Hide go = hide 0 go\n  go [] 0\n  go [FileIn.open \"input.txt\"] 1"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "go"), @r#"
    fn go(xs.0: tobj lin, n.1: int) -> unit {
      let d.2: tobj lin = con core.Prelude.Option #1(xs.0)
      switch n.1 { 0 -> b1, _ -> b2 }
    b1:
      let t.3: unit = call close_opt(d.2)
      return t.3
    b2:
      switch d.2 core.Prelude.Option { #0 -> b3, #1(l.4: tobj lin) -> b4 }
    b3:
      let u.5: unit = drop d.2
      let s.6: obj = const "none"
      let t.7: unit = extern std.Prelude.println(s.6)
      return t.7
    b4:
      let t.8: unit = call close_all(l.4)
      return t.8
    }
    "#);
    assert!(!function(&lir_text(&text, eml_lir::Pass::Perceus), "go").contains("dup"));
}

#[test]
fn a_linear_constructor_variable_used_on_another_path_is_not_opened() {
    // `v` を参照する所が2つあるので、検査は `v` の唯一の使用でない。決定が静的でも、どの枝も `v` を受け取らなくても、
    // 開くと `xs` を2か所で使い、Perceus が `lin` の値を `dup` と `decref` する
    for text in [
        "import std.FileIn\ndata Hide a = | Hide a\n\nhide : Int -> a -> <Panic> Hide a\nhide n x = if n <= 0 then Hide x else hide (n - 1) x\n\nclose_all : List FileIn.FileIn -> <IO> Unit\nclose_all [] = println \"closed\"\nclose_all (f :: rest) =\n  FileIn.close f\n  close_all rest\n\nclose_opt : Option (List FileIn.FileIn) -> <IO> Unit\nclose_opt o =\n  match o with\n    | None -> println \"none\"\n    | Some l -> close_all l\n\ngo : Bool -> List FileIn.FileIn -> <IO> Unit\ngo c xs =\n  let v = Some xs\n  println \"between\"\n  if c then\n    match v with\n      | Some l -> close_all l\n      | None -> println \"none\"\n  else close_opt v\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Hide go = hide 0 go\n  go True [FileIn.open \"input.txt\"]\n  go False [FileIn.open \"input.txt\"]",
        "import std.FileIn\ndata Hide a = | Hide a\n\nhide : Int -> a -> <Panic> Hide a\nhide n x = if n <= 0 then Hide x else hide (n - 1) x\n\nclose_all : List FileIn.FileIn -> <IO> Unit\nclose_all [] = println \"closed\"\nclose_all (f :: rest) =\n  FileIn.close f\n  close_all rest\n\nclose_opt : Option (List FileIn.FileIn) -> <IO> Unit\nclose_opt o =\n  match o with\n    | None -> println \"none\"\n    | Some l -> close_all l\n\ngo : Bool -> List FileIn.FileIn -> <IO> Unit\ngo c xs =\n  let v = Some xs\n  println \"between\"\n  if c then\n    match v with\n      | Some [] -> println \"empty\"\n      | Some l -> close_all l\n      | None -> println \"none\"\n  else close_opt v\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Hide go = hide 0 go\n  go True [FileIn.open \"input.txt\"]\n  go True []\n  go False [FileIn.open \"input.txt\"]",
        "import std.FileIn\ndata Hide a = | Hide a\n\nhide : Int -> a -> <Panic> Hide a\nhide n x = if n <= 0 then Hide x else hide (n - 1) x\n\nclose_all : List FileIn.FileIn -> <IO> Unit\nclose_all [] = println \"closed\"\nclose_all (f :: rest) =\n  FileIn.close f\n  close_all rest\n\nident : Option (List FileIn.FileIn) -> Option (List FileIn.FileIn)\nident o = o\n\ngo : Bool -> List FileIn.FileIn -> <IO> Unit\ngo c xs =\n  let v = Some xs\n  println \"between\"\n  match (if c then v else ident v) with\n    | Some l -> close_all l\n    | None -> println \"none\"\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Hide go = hide 0 go\n  go True [FileIn.open \"input.txt\"]\n  go False [FileIn.open \"input.txt\"]",
    ] {
        let program = eml_test_support::lir(text);
        for function in &program.functions {
            for block in &function.blocks {
                for stmt in &block.stmts {
                    if let StmtKind::Dup(var) | StmtKind::Decref(var) = &stmt.kind {
                        let info = &function.vars[var.0 as usize];
                        assert_eq!(
                            info.mark,
                            Mark::Unr,
                            "{}: {} of {}\n{}",
                            function.name,
                            if matches!(&stmt.kind, StmtKind::Dup(_)) {
                                "dup"
                            } else {
                                "decref"
                            },
                            info.name,
                            eml_lir::text::write(&eml_test_support::erase_origins(&program))
                        );
                    }
                }
            }
        }
    }
    insta::assert_snapshot!(function(&lir_text("import std.FileIn\ndata Hide a = | Hide a\n\nhide : Int -> a -> <Panic> Hide a\nhide n x = if n <= 0 then Hide x else hide (n - 1) x\n\nclose_all : List FileIn.FileIn -> <IO> Unit\nclose_all [] = println \"closed\"\nclose_all (f :: rest) =\n  FileIn.close f\n  close_all rest\n\nclose_opt : Option (List FileIn.FileIn) -> <IO> Unit\nclose_opt o =\n  match o with\n    | None -> println \"none\"\n    | Some l -> close_all l\n\ngo : Bool -> List FileIn.FileIn -> <IO> Unit\ngo c xs =\n  let v = Some xs\n  println \"between\"\n  if c then\n    match v with\n      | Some l -> close_all l\n      | None -> println \"none\"\n  else close_opt v\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Hide go = hide 0 go\n  go True [FileIn.open \"input.txt\"]\n  go False [FileIn.open \"input.txt\"]", eml_lir::Pass::Perceus), "go"), @r#"
    fn go(c.0: enum, xs.1: tobj lin) -> unit {
      let d.2: tobj lin = con core.Prelude.Option #1(xs.1)
      let s.3: obj = const "between"
      let t.4: unit = extern std.Prelude.println(s.3)
      switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b4 }
    b1:
      switch d.2 core.Prelude.Option { #0 -> b2, #1(l.5: tobj lin) -> b3 }
    b2:
      let u.6: unit = drop d.2
      let s.7: obj = const "none"
      let t.8: unit = extern std.Prelude.println(s.7)
      return t.8
    b3:
      release d.2 core.Prelude.Option #1(l.5)
      tail call close_all(l.5)
    b4:
      switch d.2 core.Prelude.Option { #0 -> b5, #1(l.9: tobj lin) -> b6 }
    b5:
      let u.10: unit = drop d.2
      let s.11: obj = const "none"
      let t.12: unit = extern std.Prelude.println(s.11)
      return t.12
    b6:
      release d.2 core.Prelude.Option #1(l.9)
      tail call close_all(l.9)
    }
    "#);
}

#[test]
fn a_linear_constructor_variable_destructured_in_both_branches_is_taken_apart_in_each() {
    // `p` を参照する所が2つあるので、検査は `p` の唯一の使用でない。2つの参照が別の枝にあっても `p` は開かず、
    // 各枝が `p` そのものを `unpack` で分解する。参照は構文で数えるので、安全な側に保守的である
    // (docs/spec/core-ir.md の「translate が決める印」)
    let text = format!(
        "import std.FileIn\n{CLOSE_ALL}go : Bool -> List FileIn.FileIn -> <IO, Panic> Unit\ngo c xs =\n  let p = (xs, 1)\n  println \"between\"\n  if c then\n    let (a, n) = p\n    println (show n)\n    close_all a\n  else\n    let (b, m) = p\n    println (show (m + 1))\n    close_all b\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  go True [FileIn.open \"input.txt\"]\n  go False [FileIn.open \"input.txt\"]"
    );
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "go"), @r#"
    fn go(c.0: enum, xs.1: tobj lin) -> unit {
      let d.2: (,){tobj lin, int} lin = con (,) #0(xs.1, 1)
      let s.3: obj = const "between"
      let t.4: unit = extern std.Prelude.println(s.3)
      switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      unpack d.2 (,) #0(b.5: tobj lin, m.6: int)
      let t.7: int = extern "core.Prelude.Num Int.+"(m.6, 1)
      let t.8: obj = extern "core.Prelude.Show Int.show"(t.7)
      let t.9: unit = extern std.Prelude.println(t.8)
      let t.10: unit = call close_all(b.5)
      return t.10
    b2:
      unpack d.2 (,) #0(a.11: tobj lin, n.12: int)
      let t.13: obj = extern "core.Prelude.Show Int.show"(n.12)
      let t.14: unit = extern std.Prelude.println(t.13)
      let t.15: unit = call close_all(a.11)
      return t.15
    }
    "#);
}

#[test]
fn try_io_handles_the_io_effect() {
    let text = "import std.Fs\nmain : Unit -> <IO> Unit\nmain () =\n  match try_io (fn () -> Fs.read_text \"x\") with\n    | Ok s -> println s\n    | Err e -> println \"\\{e}\"";
    let shown = core_text(text, Pass::Translate);
    let effects: Vec<&str> = shown
        .lines()
        .filter(|line| line.starts_with("effect "))
        .collect();
    insta::assert_debug_snapshot!(effects, @r#"
    [
        "effect core.Prelude.Panic { never panicked(obj) -> never }",
        "effect std.Prelude.IO { never io_failed(enum, obj) -> never }",
        "effect std.Yield.Yield { yield(tobj poly) -> unit }",
    ]
    "#);
    assert!(shown.contains("handle std.Prelude.IO("), "{shown}");
}

#[test]
fn a_local_function_is_lifted_and_called_directly() {
    let text = "f : Int -> Int -> <Panic> Int\nf base n =\n  let go k acc = if k == 0 then acc else go (k - 1) (acc + base)\n  go n 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 2 3))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "f$let$go"), @r#"
    fn f$let$go(base.0: int, k.1: int, acc.2: int) -> int {
      let t.3: enum = extern "core.Prelude.Eq Int.=="(k.1, 0)
      switch t.3 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.4: int = extern "core.Prelude.Num Int.-"(k.1, 1)
      let t.5: int = extern "core.Prelude.Num Int.+"(acc.2, base.0)
      let t.6: int = call f$let$go(base.0, t.4, t.5)
      return t.6
    b2:
      return acc.2
    }
    "#);
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(base.0: int, n.1: int) -> int {
      let t.2: int = call f$let$go(base.0, n.1, 0)
      return t.2
    }
    ");
}

#[test]
fn local_function_names_do_not_collide_with_generated_names() {
    let text = "main : Unit -> <IO, Panic> Unit\nmain () =\n  let boxed x = x + 1\n  let k0 x = x\n  let lambda0 x = x\n  let k0 x = x + 2\n  println (show (boxed (k0 (lambda0 1))))";
    let shown = core_text(text, Pass::Translate);
    for name in [
        "main$let$boxed",
        "main$let$k0",
        "main$let$lambda0",
        "\"main$let$k0#2\"",
    ] {
        assert!(shown.contains(&format!("fn {name}(")), "{name}\n{shown}");
    }
}

#[test]
fn a_lambda_calling_a_local_function_captures_its_captures() {
    let text = "import std.List\nf : Int -> List Int -> <Panic> List Int\nf base xs =\n  let add x = x + base\n  List.map (fn x -> add x) xs\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 1 [1]))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "f$lambda0"), @"
    internal uniform from 1 fn f$lambda0(base.0: int, x.1: int) -> int {
      let t.2: int = call f$let$add(base.0, x.1)
      return t.2
    }
    ");
}

#[test]
fn a_local_function_value_becomes_a_closure() {
    let text = "import std.List\nf : Int -> List Int -> <Panic> List Int\nf base xs =\n  let add x = x + base\n  List.map add xs\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 1 [1]))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @r#"
    fn f(base.0: int, xs.1: tobj) -> tobj {
      let c.2: tobj = closure f$let$add(base.0)
      let t.3: tobj = call "std.List.map@[Int, Int]"(c.2, xs.1)
      return t.3
    }
    "#);
}

#[test]
fn nested_local_functions_pass_outer_captures() {
    let text = "f : Int -> Int -> <Panic> Int\nf a n =\n  let outer k =\n    let inner j = if j == 0 then a else outer (j - 1)\n    inner k\n  outer n\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 1 2))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "f$let$inner"), @r#"
    fn f$let$inner(a.0: int, j.1: int) -> int {
      let t.2: enum = extern "core.Prelude.Eq Int.=="(j.1, 0)
      switch t.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.3: int = extern "core.Prelude.Num Int.-"(j.1, 1)
      let t.4: int = call f$let$outer(a.0, t.3)
      return t.4
    b2:
      return a.0
    }
    "#);
}

#[test]
fn mutually_recursive_functions_share_their_captures() {
    // `even` は `a` だけ、`odd` は `b` だけを捕まえるが、組の関数はどちらも和の `a`、`b` を先頭に受ける
    let text = "f : Int -> Int -> <Panic> Int -> <Panic> Bool\nf a b n =\n  let even k = if k == a then True else odd (k - 1)\n  and odd k = if k == b then False else even (k - 1)\n  even n\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 0 0 4))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "f$let$even"), @r#"
    fn f$let$even(a.0: int, b.1: int, k.2: int) -> enum {
      let t.3: enum = extern "core.Prelude.Eq Int.=="(k.2, a.0)
      switch t.3 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.4: int = extern "core.Prelude.Num Int.-"(k.2, 1)
      let t.5: enum = call f$let$odd(a.0, b.1, t.4)
      return t.5
    b2:
      return #1
    }
    "#);
    insta::assert_snapshot!(function(&shown, "f$let$odd"), @r#"
    fn f$let$odd(a.0: int, b.1: int, k.2: int) -> enum {
      let t.3: enum = extern "core.Prelude.Eq Int.=="(k.2, b.1)
      switch t.3 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.4: int = extern "core.Prelude.Num Int.-"(k.2, 1)
      let t.5: enum = call f$let$even(a.0, b.1, t.4)
      return t.5
    b2:
      return #0
    }
    "#);
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(a.0: int, b.1: int, n.2: int) -> enum {
      let t.3: enum = call f$let$even(a.0, b.1, n.2)
      return t.3
    }
    ");
}

#[test]
fn a_group_member_as_a_value_carries_the_shared_captures() {
    let text = "import std.List\nf : Int -> Int -> List Int -> <Panic> List Bool\nf a b xs =\n  let even k = if k == a then True else odd (k - 1)\n  and odd k = if k == b then False else even (k - 1)\n  List.map even xs\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 0 0 [1, 2]))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @r#"
    fn f(a.0: int, b.1: int, xs.2: tobj) -> tobj {
      let c.3: tobj = closure f$let$even(a.0, b.1)
      let t.4: tobj = call "std.List.map@[Int, Bool]"(c.3, xs.2)
      return t.4
    }
    "#);
}

#[test]
fn a_group_without_recursion_keeps_each_members_captures() {
    // 再帰しない組では、`FileIn` を捕まえた `finish` だけがそれを受け取る。共有すると `next` の呼び出しが `f` を複製する
    let text = "import std.FileIn\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let f = FileIn.open \"input.txt\"\n  let finish () = FileIn.close f\n  and next n = n + 1\n  println (show (next 1))\n  finish ()";
    let shown = core_text(text, Pass::Translate);
    let signatures: Vec<&str> = shown
        .lines()
        .filter(|line| line.contains("fn main$let$"))
        .collect();
    insta::assert_debug_snapshot!(signatures, @r#"
    [
        "fn main$let$finish(f.0: obj lin, p.1: unit) -> unit {",
        "fn main$let$next(n.0: int) -> int {",
    ]
    "#);
}

#[test]
fn a_local_function_passed_as_a_value_inside_use() {
    // `List.each` は関数を先に受けるので、`use` で書けるようにリストを先に受ける補助関数を置く
    let text = "import std.List\nfor_each : List Int -> (Int -> <IO, Panic> Unit) -> <IO, Panic> Unit\nfor_each xs g = List.each g xs\n\nf : Int -> List Int -> <IO, Panic> Unit\nf base xs =\n  let add x = x + base\n  use x <- for_each xs\n  println (show (List.map add [x]))\n\nmain : Unit -> <IO, Panic> Unit\nmain () = f 1 [1, 2]";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f$lambda0"), @r#"
    internal uniform from 1 fn f$lambda0(base.0: int, x.1: int) -> unit {
      let c.2: tobj = closure f$let$add(base.0)
      let d.3: tobj = con core.Prelude.List #1(x.1, #0)
      let t.4: tobj = call "std.List.map@[Int, Int]"(c.2, d.3)
      let t.5: obj = call "core.Prelude.Show List.show@[Int]"(t.4)
      let t.6: unit = extern std.Prelude.println(t.5)
      return t.6
    }
    "#);
}

/// `b`から作った`count`個の整数`c0`、`c1`、…を束縛する文。
fn bound_integers(count: usize) -> String {
    (0..count).fold(String::new(), |text, i| {
        text + &format!("  let c{i} = b + {i}\n")
    })
}

/// `range`の番号の整数の和。
fn integer_sum(range: std::ops::Range<usize>) -> String {
    let terms: Vec<String> = range.map(|i| format!("c{i}")).collect();
    terms.join(" + ")
}

/// `f`の本体が`count`個の整数を束縛して`rest`を続けるプログラム。
fn wide_program(head: &str, signature: &str, count: usize, rest: &str) -> String {
    format!(
        "{head}f : Int -> {signature}\nf b =\n{}{rest}\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 1))",
        bound_integers(count)
    )
}

/// 多くの変数を並べた表示を縮める。整数の足し算の文を除き、9つ以上の要素の並びは、最初と最後の要素と数だけにする。
/// 3行以上続く、フィールドを1つ読む`unpack`は、最初と最後の行だけにする。
fn condensed(shown: &str) -> String {
    let read = |line: &str| line.trim_start().starts_with("unpack ") && line.contains(" #0[");
    let lines: Vec<&str> = shown
        .lines()
        .filter(|line| !line.contains("Num Int.+"))
        .collect();
    let mut out = String::new();
    for run in lines.chunk_by(|&a, &b| read(a) && read(b)) {
        let kept = match run {
            [first, _, .., last] => vec![
                first.to_string(),
                format!("  ... {} reads", run.len()),
                last.to_string(),
            ],
            _ => run.iter().map(ToString::to_string).collect(),
        };
        for line in kept {
            let items: Vec<&str> = line.split(", ").collect();
            if let [first, .., last] = items[..]
                && items.len() > 8
            {
                out += &format!("{first}, ... {} items, {last}\n", items.len());
            } else {
                out += &format!("{line}\n");
            }
        }
    }
    out
}

#[test]
fn a_local_function_with_many_captures_takes_one_environment() {
    // 160個までは呼び出しごとに並べ、161個からは1つの環境を渡す
    // (docs/spec/core-ir.mdの「ローカル関数の持ち上げ」)
    let shown = |count: usize| {
        let rest = format!("  let g x = x + {}\n  g 1 + g 2\n", integer_sum(0..count));
        core_text(
            &wide_program("", "<Panic> Int", count, &rest),
            Pass::Translate,
        )
    };
    let listed = shown(160);
    assert!(!listed.contains("$env"), "{listed}");
    insta::assert_snapshot!(condensed(&function(&listed, "f")), @"
    fn f(b.0: int) -> int {
      let t.161: int = call f$let$g(t.1, ... 161 items, 1)
      let t.162: int = call f$let$g(t.1, ... 161 items, 2)
      return t.163
    }
    ");
    let wide = shown(161);
    insta::assert_snapshot!(condensed(&function(&wide, "f")), @"
    fn f(b.0: int) -> int {
      let g.162: obj = con $env.int161 #0(t.1, ... 161 items, t.161)
      let t.163: int = call f$let$g(g.162, 1)
      let t.164: int = call f$let$g(g.162, 2)
      return t.165
    }
    ");
    insta::assert_snapshot!(condensed(&function(&wide, "f$let$g")), @"
    fn f$let$g(g.0: obj, x.1: int) -> int {
      unpack g.0 $env.int161 #0(c0.2: int, ... 161 items, c160.162: int)
      return t.323
    }
    ");
}

#[test]
fn a_recursive_local_function_passes_its_environment_on() {
    // 自分への呼び出しは受け取った環境を渡す。環境の`con`は関数を定義する式の位置を、入口の`unpack`は関数の本体の式の
    // 位置を持つ (docs/spec/core-ir.mdの「ローカル関数の持ち上げ」)
    let rest = format!(
        "  let go k acc = if k == 0 then acc else go (k - 1) ({})\n  go 3 0\n",
        integer_sum(0..161)
    );
    let shown = core_text_with_origins(&wide_program("", "<Panic> Int", 161, &rest));
    let environment: Vec<&str> = shown
        .lines()
        .filter(|line| line.contains(" con $env"))
        .collect();
    insta::assert_snapshot!(condensed(&environment.concat()), @r#"  let go.162: obj = con $env.int161 #0(t.1, ... 161 items, t.161) @"test.em":164:3"#);
    insta::assert_snapshot!(condensed(&function(&shown, "f$let$go")), @r#"
    fn f$let$go(go.0: obj, k.1: int, acc.2: int) -> int {
      scope s0: local "go" "f" @"test.em":164:3..164:1069
      unpack go.0 $env.int161 #0(c0.3: int, ... 161 items, c160.163: int) @"test.em":164:18
      let t.164: enum = extern "core.Prelude.Eq Int.=="(k.1, 0) @"test.em":164:23
      switch t.164 core.Prelude.Bool { #0 -> b1, #1 -> b2 } @"test.em":164:18
    b1:
      let t.165: int = extern "core.Prelude.Num Int.-"(k.1, 1) @"test.em":164:48
      let t.326: int = call f$let$go(go.0, t.165, t.325) @"test.em":164:42
      return t.326 @"test.em":164:42
    b2:
      return acc.2 @"test.em":164:33
    }
    "#);
}

#[test]
fn a_group_with_many_captures_shares_one_environment() {
    // 組の関数が捕まえる変数の和が161個になる。どの関数も同じ環境を受け、自分が使うフィールドだけを入口で取り出す
    let rest = format!(
        "  let even k = if k == 0 then c0 + c1 else odd (k - 1)\n  and odd k = if k == 0 then {} else even (k - 1)\n  even 4\n",
        integer_sum(2..161)
    );
    let shown = core_text(
        &wide_program("", "<Panic> Int", 161, &rest),
        Pass::Translate,
    );
    insta::assert_snapshot!(condensed(&function(&shown, "f$let$even")), @r#"
    fn f$let$even(even.0: obj, k.1: int) -> int {
      unpack even.0 $env.int161 #0[0](c0.2: int)
      unpack even.0 $env.int161 #0[1](c1.3: int)
      let t.4: enum = extern "core.Prelude.Eq Int.=="(k.1, 0)
      switch t.4 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.5: int = extern "core.Prelude.Num Int.-"(k.1, 1)
      let t.6: int = call f$let$odd(even.0, t.5)
      return t.6
    b2:
      return t.7
    }
    "#);
    insta::assert_snapshot!(condensed(&function(&shown, "f$let$odd")), @r#"
    fn f$let$odd(even.0: obj, k.1: int) -> int {
      unpack even.0 $env.int161 #0[2](c2.2: int)
      ... 159 reads
      unpack even.0 $env.int161 #0[160](c160.160: int)
      let t.161: enum = extern "core.Prelude.Eq Int.=="(k.1, 0)
      switch t.161 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.162: int = extern "core.Prelude.Num Int.-"(k.1, 1)
      let t.163: int = call f$let$even(even.0, t.162)
      return t.163
    b2:
      return t.321
    }
    "#);
    let outer = function(&shown, "f");
    let calls: Vec<&str> = outer
        .lines()
        .filter(|line| line.contains("$env") || line.contains("$let$"))
        .collect();
    insta::assert_snapshot!(condensed(&calls.join("\n")), @"
    let even.162: obj = con $env.int161 #0(t.1, ... 161 items, t.161)
    let t.163: int = call f$let$even(even.162, 4)
    ");
}

#[test]
fn a_lin_environment_is_opened_once_and_dropped_whole() {
    // `FileOut`を捕まえた関数は1回だけ使える。呼べば環境を入口で開き、`stop`で終わる枝では環境ごと手放す
    // (docs/spec/core-ir.mdの「ローカル関数の持ち上げ」、「戻らない呼び出しの前の `drop`」)
    let rest = format!(
        "  let out = FileOut.create \"x\"\n  let finish () =\n    FileOut.close out\n    {}\n  if b > 5 then stop b else finish ()\n",
        integer_sum(0..160)
    );
    let text = format!(
        "import std.FileOut\neffect Stop where\n  never stop : Int -> a\nf : Int -> <Stop, IO, Panic> Int\nf b =\n{}{rest}\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let r = handle f 1 with | ctl stop x -> x\n  println (show r)",
        bound_integers(160)
    );
    let shown = core_text(&text, Pass::Translate);
    insta::assert_snapshot!(condensed(&function(&shown, "f")), @r#"
    fn f(b.0: int) -> int {
      let s.161: obj = const "x"
      let t.162: obj lin = extern std.FileOut.create(s.161)
      let finish.163: obj lin = con $env.int160.obj1 #0(t.1, ... 161 items, t.162)
      let t.164: enum = extern "core.Prelude.Ord Int.>"(b.0, 5)
      switch t.164 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let t.165: int = call f$let$finish(finish.163, ())
      return t.165
    b2:
      let u.166: unit = drop finish.163
      let t.167: int = perform never Stop.stop(b.0)
      return t.167
    }
    "#);
    insta::assert_snapshot!(condensed(&function(&shown, "f$let$finish")), @"
    fn f$let$finish(finish.0: obj lin, p.1: unit) -> int {
      unpack finish.0 $env.int160.obj1 #0(c0.2: int, ... 161 items, out.162: obj lin)
      let t.163: unit = call std.FileOut.close(out.162)
      return t.322
    }
    ");
    lir_text(&text, eml_lir::Pass::Perceus);
}

#[test]
fn a_lin_environment_of_unr_fields_is_dropped_after_it_is_opened() {
    // `Token`は`Lin`と宣言した型だが、フィールドを持たないので印は`unr`である。環境から`unr`でないフィールドを
    // 取り出さないので、開いた直後に手放す。所有の段の検査まで通す (docs/spec/core-ir.mdの「変換の規則」)
    let head = "data Token : Lin =\n  | Token\n\nspend : Token -> Int\nspend t =\n  match t with\n    | Token -> 1\n\n";
    let rest = format!(
        "  let t = Token\n  let finish () = spend t + {}\n  finish ()\n",
        integer_sum(0..160)
    );
    let text = wide_program(head, "<Panic> Int", 160, &rest);
    let shown = core_text(&text, Pass::Translate);
    insta::assert_snapshot!(condensed(&function(&shown, "f$let$finish")), @"
    fn f$let$finish(finish.0: obj lin, p.1: unit) -> int {
      unpack finish.0 $env.enum1.int160 #0(t.2: enum, ... 161 items, c159.162: int)
      let u.163: unit = drop finish.0
      let t.164: int = call spend(t.2)
      return t.324
    }
    ");
    lir_text(&text, eml_lir::Pass::Perceus);
}

#[test]
fn users_of_a_local_function_with_an_environment_capture_one_value() {
    // 値、ラムダ、ガード、入れ子のローカル関数のどれから使っても、並べるのは環境だけである
    let rest = format!(
        "  let g x = x + {}\n  let nested x = if x == 0 then g 0 else nested (x - 1)\n  let lambda = fn y -> g (y + 1)\n  let guarded = match b with\n    | k when g k > 0 -> k\n    | _ -> 0\n  twice g + nested 2 + twice lambda + guarded\n",
        integer_sum(0..161)
    );
    let head = "twice : (Int -> <Panic> Int) -> <Panic> Int\ntwice h = if h 0 == 0 then 0 else h (h 1)\n\n";
    let shown = core_text(
        &wide_program(head, "<Panic> Int", 161, &rest),
        Pass::Translate,
    );
    let uses: Vec<&str> = shown
        .lines()
        .filter(|line| line.contains("f$") && !line.contains("&f$"))
        .collect();
    insta::assert_snapshot!(uses.join("\n"), @"
      let c.163: tobj = closure f$lambda0(g.162)
      let c.164: enum = call f$guard0(g.162, b.0)
      let c.166: tobj = closure f$let$g(g.162)
      let t.168: int = call f$let$nested(g.162, 2)
    fn f$guard0(g.0: obj, k.1: int) -> enum {
      let t.2: int = call f$let$g(g.0, k.1)
    internal uniform from 1 fn f$lambda0(g.0: obj, y.1: int) -> int {
      let t.3: int = call f$let$g(g.0, t.2)
    fn f$let$g(g.0: obj, x.1: int) -> int {
    fn f$let$nested(g.0: obj, x.1: int) -> int {
      let t.4: int = call f$let$nested(g.0, t.3)
      let t.5: int = call f$let$g(g.0, 0)
    ");
}

#[test]
fn the_fields_of_an_environment_are_sorted_by_repr() {
    // 配置の名前はReprごとの数を並べ、構造体のフィールドは`tobj`である
    // (docs/spec/core-ir.mdの「translate の配置」)
    let rest = format!(
        "  let s = \"s\" ++ show b\n  let p = (b, b)\n  let d = Float.of_int b\n  let t = b == 1\n  let g x =\n    let (u, v) = p\n    if t then u + v + Float.truncate d + String.byte_length s + x + {} else 0\n  g 1\n",
        integer_sum(0..157)
    );
    let shown = core_text(
        &wide_program(
            "import std.Float\nimport std.String\n",
            "<Panic> Int",
            157,
            &rest,
        ),
        Pass::Translate,
    );
    let lines: Vec<&str> = shown
        .lines()
        .filter(|line| line.starts_with("layout $env") || line.contains(" con $env"))
        .collect();
    insta::assert_snapshot!(condensed(&lines.join("\n")), @"
    layout $env.enum1.float1.int157.obj1.tobj1 { $env.enum1.float1.int157.obj1.tobj1(enum, ... 161 items, tobj) }
      let g.164: obj = con $env.enum1.float1.int157.obj1.tobj1 #0(t.163, ... 161 items, d.161)
    ");
    insta::assert_snapshot!(condensed(&function(&shown, "f$let$g")), @"
    fn f$let$g(g.0: obj, x.1: int) -> int {
      unpack g.0 $env.enum1.float1.int157.obj1.tobj1 #0(t.2: enum, ... 162 items, int})
      unpack p.162 (,) #0(u.163: int, v.164: int)
      switch t.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      return 0
    b2:
      let t.166: int = extern std.Float.truncate(d.3)
      let t.168: int = extern std.String.byte_length(s.161)
      return t.327
    }
    ");
}

#[test]
fn a_lin_enum_variable_is_unr() {
    // `Lin` と宣言したフィールドのない型の Repr は `enum` で、スカラーは資源を持たないので印は `unr` である。`lin` に
    // すると、box の挿入が足す `unr` の箱が `lin` の引数に渡り、`yield` の遅い道で死ぬ箱を Perceus が `decref` する
    // (docs/spec/core-ir.md の「translate が決める印」)。値を包む `Option` は型のとおり `lin` のままである。所有の段の
    // 検査まで通す。`spend` は展開されるので、自分を呼ぶ `spend_after` に `Token` を渡し、`yield` の後まで生かす
    // (docs/spec/core-ir.md の「インライン化」)
    let text = "import std.List\ndata Token : Lin =\n  | Token\n\ndata Box a = | Box a\n\nhide : Int -> a -> <Panic> Box a\nhide n x = if n <= 0 then Box x else hide (n - 1) x\n\neffect Ask where\n  ask : Unit -> Int\n\nspend : Token -> <Panic> Int\nspend t = spend_after 0 t\n\nspend_after : Int -> Token -> <Panic> Int\nspend_after n t =\n  if n > 0 then spend_after (n - 1) t\n  else\n    match t with\n      | Token -> 1\n\nhold : Token -> <Ask, Panic> Int\nhold t =\n  let n = ask ()\n  spend t + n\n\nopen_it : Option Token -> <Panic> Int\nopen_it o =\n  match o with\n    | None -> 0\n    | Some t -> spend t\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Box h = hide 0 hold\n  println (show (handle h Token with | ctl ask () k -> k 1))\n  println (show (open_it (Some Token)))\n  println (show (List.length (List.map spend [Token])))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "open_it"), @"
    fn open_it(o.0: tobj lin) -> int {
      switch o.0 core.Prelude.Option { #0 -> b1, #1(t.1: enum) -> b2 }
    b1:
      let u.2: unit = drop o.0
      return 0
    b2:
      let u.3: unit = drop o.0
      let t.4: int = call spend(t.1)
      return t.4
    }
    ");
    let lir = lir_text(text, eml_lir::Pass::Perceus);
    insta::assert_snapshot!(function(&lir, "hold$k0"), @r#"
    internal yields uniform from 1 fn hold$k0(t.0: enum, t.1: tobj) -> tobj {
      let t.2: int = unbox t.1
      decref t.1
      let t.3: int = call spend_after(0, t.0)
      let t.4: int = extern "core.Prelude.Num Int.+"(t.3, t.2)
      let t.5: tobj = box t.4
      return t.5
    }
    "#);
}

#[test]
fn taking_only_unr_fields_out_of_a_lin_value_drops_it() {
    // `Lin` と宣言した型のフィールドが `unr` だけなら、射影も更新も `unr` でないフィールドを取り出さないので、分解した
    // 直後に値を `drop` する。しないと、Perceus は値を `release` で解かず、`decref` が V1 に反する
    // (docs/spec/core-ir.md の「変換の規則」)。所有の段の検査まで通す。フィールドが7語あるので `Ledger` は構造体に
    // ならず、箱を持つ (docs/spec/core-ir.md の「構造体にする型」)
    let text = "data Ledger : Lin =\n  | Ledger { entries : List Int, owner : String, a : Int, b : Int, c : Int, d : Int, e : Int }\n\nempty : Ledger -> Bool\nempty l =\n  match l.entries with\n    | [] -> True\n    | _ -> False\n\nmain : Unit -> <IO> Unit\nmain () = println (show (empty (Ledger { entries = [1], owner = \"a\", a = 0, b = 0, c = 0, d = 0, e = 0 })))";
    let ir = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&ir, "empty"), @"
    fn empty(l.0: obj lin) -> enum {
      unpack l.0 Ledger #0[0](f.1: tobj)
      let u.2: unit = drop l.0
      switch f.1 core.Prelude.List { #0 -> b1, _ -> b2 }
    b1:
      return #1
    b2:
      return #0
    }
    ");
    lir_text(text, eml_lir::Pass::Perceus);
}

#[test]
fn taking_only_unr_fields_out_of_a_lin_struct_drops_nothing() {
    // 構造体になる`Lin`の値は箱を持たず、`unr`のフィールドはPerceusが1つずつ手放すので、分解した値を`drop`しない
    // (docs/spec/lir.mdの「構造体の形」)。`unr`の葉だけを持つ構造体は資源を持たないので、型が`Lin`でも印は`unr`で
    // ある (docs/spec/core-ir.mdの「translate が決める印」)。所有の段の検査まで通す
    let text = "data Ledger : Lin =\n  | Ledger { entries : List Int, owner : String }\n\nempty : Ledger -> Bool\nempty l =\n  match l.entries with\n    | [] -> True\n    | _ -> False\n\nrename : Ledger -> Ledger\nrename l = { l | owner = \"b\" }\n\nmain : Unit -> <IO> Unit\nmain () = println (show (empty (rename (Ledger { entries = [1], owner = \"a\" }))))";
    let ir = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&ir, "empty"), @"
    fn empty(l.0: Ledger{tobj, obj}) -> enum {
      unpack l.0 Ledger #0[0](f.1: tobj)
      switch f.1 core.Prelude.List { #0 -> b1, _ -> b2 }
    b1:
      return #1
    b2:
      return #0
    }
    ");
    insta::assert_snapshot!(function(&ir, "rename"), @r#"
    fn rename(l.0: Ledger{tobj, obj}) -> Ledger{tobj, obj} {
      let s.1: obj = const "b"
      unpack l.0 Ledger #0(f.2: tobj, f.3: obj)
      let d.4: Ledger{tobj, obj} = con Ledger #0(f.2, s.1)
      return d.4
    }
    "#);
    lir_text(text, eml_lir::Pass::Perceus);
}

#[test]
fn a_lin_struct_without_rc_leaves_is_unr_and_its_owner_is_dropped() {
    // `unr`でないRCの葉を持たない構造体は、型が`Lin`でも印が`unr`である。ヒープの物体の持ち主から取り出す枝は
    // `unr`の変数しか束縛しないので、translateが持ち主を`drop`し、後で使う葉か箱をPerceusが`dup`する。`FileIn`を
    // 持つ`Held`は`lin`のままで、持ち主を`release`する (docs/spec/core-ir.mdの「translate が決める印」)。
    // `lir_text`がverifierと所有の段の検査を流す
    let text = "import std.FileIn (FileIn)

data Res : Lin = | Res Int

data Name : Lin = | Name String

data Held : Lin = | Held FileIn

data Job = | Job { name : String, res : Res, a : Int, b : Int, c : Int, d : Int, e : Int }

take : Int -> (String, Res, Int, Int, Int, Int, Int) -> <Panic> Res
take n j = if n > 0 then take (n - 1) j else j.1

take_name : Int -> (String, Name, Int, Int, Int, Int, Int) -> <Panic> Name
take_name n j = if n > 0 then take_name (n - 1) j else j.1

rewrap : Int -> Job -> <Panic> Option Res
rewrap n j = if n > 0 then rewrap (n - 1) j else match j with
  | Job { res } -> Some res

held : Int -> (String, Held, Int, Int, Int, Int, Int) -> <Panic> Held
held n j = if n > 0 then held (n - 1) j else j.1

value : Res -> Int
value r = match r with
  | Res n -> n

main : Unit -> <IO, Panic> Unit
main () =
  println (show (value (take 1 (\"a\", Res 1, 1, 2, 3, 4, 5))))
  match take_name 1 (\"a\", Name \"b\", 1, 2, 3, 4, 5) with
    | Name s -> println s
  match rewrap 1 (Job { name = \"c\", res = Res 4, a = 1, b = 2, c = 3, d = 4, e = 5 }) with
    | Some r -> println (show (value r))
    | None -> println \"none\"
  match held 1 (\"a\", Held (FileIn.open \"f\"), 1, 2, 3, 4, 5) with
    | Held f -> FileIn.close f
";
    let ir = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&ir, "take"), @r#"
    fn take(n.0: int, j.1: obj lin) -> Res{int} {
      let t.2: enum = extern "core.Prelude.Ord Int.>"(n.0, 0)
      switch t.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      unpack j.1 (,,,,,,) #0[1](f.3: Res{int})
      let u.4: unit = drop j.1
      return f.3
    b2:
      let t.5: int = extern "core.Prelude.Num Int.-"(n.0, 1)
      let t.6: Res{int} = call take(t.5, j.1)
      return t.6
    }
    "#);
    let lir = lir_text(text, eml_lir::Pass::Reuse);
    insta::assert_snapshot!(function(&lir, "take"), @r#"
    fn take(n.0: int, j.1: obj lin) -> int {
      let t.2: enum = extern "core.Prelude.Ord Int.>"(n.0, 0)
      switch t.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      unpack j.1 (,,,,,,) #0[1](f.3: tobj)
      let (f.0.4: int) = unbox f.3 Res
      let u.5: unit = drop j.1
      return f.0.4
    b2:
      let t.6: int = extern "core.Prelude.Num Int.-"(n.0, 1)
      tail call take(t.6, j.1)
    }
    "#);
    insta::assert_snapshot!(function(&lir, "take_name"), @r#"
    fn take_name(n.0: int, j.1: obj lin) -> obj {
      let t.2: enum = extern "core.Prelude.Ord Int.>"(n.0, 0)
      switch t.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      unpack j.1 (,,,,,,) #0[1](f.3: tobj)
      let (f.0.4: obj) = unbox f.3 Name
      dup f.0.4
      let u.5: unit = drop j.1
      return f.0.4
    b2:
      let t.6: int = extern "core.Prelude.Num Int.-"(n.0, 1)
      tail call take_name(t.6, j.1)
    }
    "#);
    insta::assert_snapshot!(function(&lir, "rewrap"), @r#"
    fn rewrap(n.0: int, j.1: obj lin) -> tobj lin {
      let t.2: enum = extern "core.Prelude.Ord Int.>"(n.0, 0)
      switch t.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      unpack j.1 Job #0(x.3: obj, res.4: tobj, x.5: int, x.6: int, x.7: int, x.8: int, x.9: int)
      dup res.4
      let u.10: unit = drop j.1
      let d.11: tobj lin = con core.Prelude.Option #1(res.4)
      return d.11
    b2:
      let t.12: int = extern "core.Prelude.Num Int.-"(n.0, 1)
      tail call rewrap(t.12, j.1)
    }
    "#);
    insta::assert_snapshot!(function(&lir, "held"), @r#"
    fn held(n.0: int, j.1: obj lin) -> obj lin {
      let t.2: enum = extern "core.Prelude.Ord Int.>"(n.0, 0)
      switch t.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      unpack j.1 (,,,,,,) #0[1](f.3: tobj lin)
      let (f.0.4: obj lin) = unbox f.3 Held
      release j.1 (,,,,,,) #0(_, f.3, _, _, _, _, _)
      release unboxed f.3 Held #0(f.0.4)
      return f.0.4
    b2:
      let t.5: int = extern "core.Prelude.Num Int.-"(n.0, 1)
      tail call held(t.5, j.1)
    }
    "#);
}

#[test]
fn a_non_returning_call_drops_the_open_file_first() {
    // 戻らない呼び出しで終わる経路で消費しない `FileIn` は、引数を評価した後、呼び出しの直前に手放す。`unr` の `s` は
    // 手放さない (docs/spec/core-ir.md の「戻らない呼び出しの前の `drop`」)。所有の段の検査まで通す
    let text = "import std.FileIn\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let f = FileIn.open \"a\"\n  let s = \"b\"\n  exit (1 + 1)";
    let ir = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&ir, "main"), @r#"
    fn main(p.0: unit) -> unit {
      let s.1: obj = const "a"
      let t.2: obj lin = extern std.FileIn.open(s.1)
      let s.3: obj = const "b"
      let t.4: int = extern "core.Prelude.Num Int.+"(1, 1)
      let u.5: unit = drop t.2
      let t.6: unit = extern std.Prelude.exit(t.4)
      return t.6
    }
    "#);
    lir_text(text, eml_lir::Pass::Perceus);
}

#[test]
fn read_lowers_to_a_borrowed_get_and_a_pair() {
    // `MutArray.read` の行は配列を借りて要素だけを返し、translate がその結果と配列を `con` で組にする。組を受けて
    // すぐ開く形では、最適化の既知のコンストラクタで組が消える (docs/spec/core-ir.md の「組を返す extern」)
    let text = "import std.MutArray\n\
first : MutArray Int -> <Panic> (Int, MutArray Int)
first m =
  let (v, m2) = MutArray.read m 0
  (v + 1, m2)

main : Unit -> <IO, Panic> Unit
main () =
  let (v, m) = first (MutArray.make 3 7)
  let _ = MutArray.freeze m
  println (show v)
";
    let translated = function(&core_text(text, Pass::Translate), "first");
    assert!(
        translated.contains("extern std.MutArray.read(m.0, 0)"),
        "{translated}"
    );
    assert!(translated.contains("con (,)"), "{translated}");
    insta::assert_snapshot!(translated, @r#"
    fn first(m.0: obj lin) -> (,){int, obj lin} lin {
      let t.1: int = extern std.MutArray.read(m.0, 0)
      let d.2: (,){int, obj lin} lin = con (,) #0(t.1, m.0)
      unpack d.2 (,) #0(v.3: int, m2.4: obj lin)
      let t.5: int = extern "core.Prelude.Num Int.+"(v.3, 1)
      let d.6: (,){int, obj lin} lin = con (,) #0(t.5, m2.4)
      return d.6
    }
    "#);
    // `first` はエントリに展開される。使われない `freeze` も、`Lin` の配列を消費するので消さない
    let optimized = function(&core_text(text, Pass::Optimize), "entry$main");
    assert!(!optimized.contains("con"), "{optimized}");
    insta::assert_snapshot!(optimized, @r#"
    fn entry$main() -> unit {
      let t.0: obj lin = extern std.MutArray.make(3, 7)
      let t.1: int = extern std.MutArray.read(t.0, 0)
      let t.2: int = extern "core.Prelude.Num Int.+"(t.1, 1)
      let t.3: obj = extern std.MutArray.freeze(t.0)
      let t.4: obj = extern "core.Prelude.Show Int.show"(t.2)
      let t.5: unit = extern std.Prelude.println(t.4)
      return t.5
    }
    "#);
}

/// `var` の範囲は状態つきの handle になる。範囲は `()` を受ける関数に持ち上げ、`Unr` の変数の節 `get` と `set` は
/// 末尾の `resume` で終わる。変数の使いは操作の `perform` である (docs/spec/core-ir.md の「`var` の変換」)。
#[test]
fn a_var_lowers_to_a_handle() {
    let text = "main : Unit -> <IO, Panic> Unit\nmain () =\n  var x = 1\n  x <- x + 1\n  println (show x)\n";
    insta::assert_snapshot!(core_text(text, Pass::Translate), @r#"
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    effect var$0$x { get(unit) -> int, set(int) -> unit }
    entry entry$main
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
    fn main(p.0: unit) -> unit {
      let t.1: unit = handle var$0$x(1, &main$var0) { get: &main$var0$get, set: &main$var0$set } return &main$var0$return
      return t.1
    }
    internal yields uniform from 0 fn main$var0(p.0: unit) -> unit {
      let t.1: int = perform var$0$x.get(())
      let t.2: int = extern "core.Prelude.Num Int.+"(t.1, 1)
      let t.3: unit = perform var$0$x.set(t.2)
      let t.4: int = perform var$0$x.get(())
      let t.5: obj = extern "core.Prelude.Show Int.show"(t.4)
      let t.6: unit = extern std.Prelude.println(t.5)
      return t.6
    }
    internal uniform from 0 fn main$var0$get(p.0: unit, k.1: tobj lin, st.2: int) -> unit {
      let t.3: unit = resume k.1(st.2, st.2)
      return t.3
    }
    internal uniform from 0 fn main$var0$return(x.0: unit, st.1: int) -> unit {
      return x.0
    }
    internal uniform from 0 fn main$var0$set(v.0: int, k.1: tobj lin, st.2: int) -> unit {
      let t.3: unit = resume k.1((), v.0)
      return t.3
    }
    "#);
}

/// 値として生まれる関数 (ラムダ、handle と `var` の範囲の本体、節、`return` の節) は、捕獲より後ろの引数と結果が
/// 一様になる。トップレベルの関数は `split` を持たない (docs/spec/lir.md の「関数の ABI」)。
#[test]
fn lambda_and_handler_splits() {
    use eml_core_ir::text::write;
    let text = "\
effect Tick where
  tick : Int -> Unit

effect Fail where
  never fail : String -> a

main : Unit -> <IO, Panic> Unit
main () =
  let g = fn o -> match o with
    | None -> 0
    | Some y -> y
  let n = g None
  let f = fn x -> x + 1
  let m = f n
  let r = handle tick m from 0 with
    | fn tick d st -> ((), st + d)
    | return x st -> st
  var c = r
  c <- c + 1
  let s = handle (if c > 0 then fail \"big\" else c) with
    | ctl fail message -> 0
  println (show s)
";
    let program = eml_test_support::core_until(text, Pass::Translate);
    let uniform_tail = |name: &str| {
        let function = program
            .functions
            .iter()
            .find(|function| function.name == name)
            .unwrap_or_else(|| {
                panic!(
                    "no `{name}` in\n{}",
                    write(&eml_test_support::erase_core_origins(&program))
                )
            });
        function
            .split
            .map(|at| function.params().len() - at as usize)
    };
    for (name, expected) in [
        ("main", None),
        ("main$lambda0", Some(1)),
        ("main$lambda1", Some(1)),
        ("main$handle0", Some(1)),
        ("main$handle0$tick", Some(3)),
        ("main$handle0$return", Some(2)),
        ("main$var0", Some(1)),
        ("main$var0$get", Some(3)),
        ("main$var0$set", Some(3)),
        ("main$var0$return", Some(2)),
        ("main$handle1", Some(1)),
        ("main$handle1$fail", Some(2)),
    ] {
        assert_eq!(
            uniform_tail(name),
            expected,
            "{name}\n{}",
            write(&eml_test_support::erase_core_origins(&program))
        );
    }
}

/// 関数 `name` の中で名前が `var` の最初の変数 (引数か `let`) の、Repr と印の書き方。括弧と中括弧の外の `,`、`)`、
/// ` =` までを読む。
fn repr_of(shown: &str, name: &str, var: &str) -> String {
    let function = function(shown, name);
    let start = [format!("({var}."), format!(" {var}.")]
        .iter()
        .filter_map(|prefix| function.find(prefix.as_str()).map(|at| at + 1))
        .min()
        .unwrap_or_else(|| panic!("no `{var}` in\n{function}"));
    let colon = function[start..].find(": ").expect("a variable has a repr") + start + 2;
    let mut depth = 0;
    let rest = &function[colon..];
    for (at, c) in rest.char_indices() {
        match c {
            '(' | '{' => depth += 1,
            ')' | '}' if depth > 0 => depth -= 1,
            ',' | ')' if depth == 0 => return rest[..at].to_string(),
            ' ' if depth == 0 && rest[at..].starts_with(" =") => return rest[..at].to_string(),
            _ => {}
        }
    }
    panic!("the repr of `{var}` does not end in\n{function}")
}

/// IR の表示の中の、配置 `name` の行。
fn layout_line(shown: &str, name: &str) -> String {
    shown
        .lines()
        .find(|line| line.starts_with(&format!("layout {name} ")))
        .unwrap_or_else(|| panic!("no layout `{name}` in\n{shown}"))
        .to_string()
}

/// コンストラクタが1つの小さな data は構造体である
/// (docs/spec/core-ir.md の「構造体にする型」)。
#[test]
fn a_small_record_is_a_struct() {
    let text = "data Point = | Point { x : Float, y : Float }\n\npx : Point -> Float\npx p = p.x\n\nmain : Unit -> <IO> Unit\nmain () = println (show (px (Point { x = 1.0, y = 2.0 })))";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(repr_of(&shown, "px", "p"), "Point{float, float}");
}

/// 自分を直接か、ほかの宣言のフィールドを通して含む型は構造体にしない。`Iter` は `Option (a, Iter e a)` を通して
/// 自分を含む。
#[test]
fn a_recursive_group_is_not() {
    let text = "import std.Iter (Iter)\nimport std.Iter\nimport std.Yield (Yield(..))\n\ndata Rose = | Rose Int (List Rose)\n\nsize : Rose -> Int\nsize r =\n  drop r\n  1\n\ndrain : Iter <> Int -> Int\ndrain it =\n  drop it\n  0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (size (Rose 1 []) + drain (Iter.generate (fn () -> yield 1))))";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(repr_of(&shown, "size", "r"), "obj");
    assert_eq!(repr_of(&shown, "drain", "it"), "obj lin");
}

/// 自分をフィールドに持つ型は、宣言が1つだけの強連結成分でも構造体にしない。
#[test]
fn a_self_recursive_data_is_not() {
    let text = "data Loop = | Loop Loop\n\nspin : Loop -> Int\nspin l =\n  drop l\n  1\n\nmake : Unit -> <Panic> Loop\nmake () = make ()\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (spin (make ())))";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(repr_of(&shown, "spin", "l"), "obj");
}

/// コンストラクタが多い宣言は構造体にしないが、再帰の輪の一部にはなる。`Head`は`Rest`を通して自分を含む。
#[test]
fn recursion_through_a_data_with_two_constructors_is_not() {
    let text = "data Head = | Head Rest\ndata Rest = | End | More Head\n\ndrain : Head -> Int\ndrain h =\n  drop h\n  1\n\nmain : Unit -> <IO> Unit\nmain () = println (show (drain (Head End)))";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(repr_of(&shown, "drain", "h"), "obj");
}

/// 型引数の中で自分を名指すのも、自分を含むことである。
#[test]
fn recursion_through_option_is_not() {
    let text = "data Node = | Node Int (Option Node)\n\nlen : Node -> Int\nlen n =\n  drop n\n  1\n\nmain : Unit -> <IO> Unit\nmain () = println (show (len (Node 1 None)))";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(repr_of(&shown, "len", "n"), "obj");
}

/// 輪のない宣言の鎖は、宣言の順によらず構造体である。
#[test]
fn a_flat_chain_is_a_struct() {
    let text = "data Outer = | Outer Middle\ndata Middle = | Middle Inner\ndata Inner = | Inner Int\n\nf : Outer -> Int\nf o =\n  drop o\n  1\n\nmain : Unit -> <IO> Unit\nmain () = println (show (f (Outer (Middle (Inner 1)))))";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(repr_of(&shown, "f", "o"), "Outer{Middle{Inner{int}}}");
}

/// 開いた後の葉が 6 語までなら構造体で、7 語なら今のまま `obj` である。
#[test]
fn seven_words_are_not() {
    let text = "data Six = | Six Int Int Int Int Int Int\ndata Seven = | Seven Int Int Int Int Int Int Int\n\nsix : Six -> Int\nsix (Six a _ _ _ _ _) = a\n\nseven : Seven -> Int\nseven (Seven a _ _ _ _ _ _) = a\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (six (Six 1 2 3 4 5 6) + seven (Seven 1 2 3 4 5 6 7)))";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(
        repr_of(&shown, "six", "p"),
        "Six{int, int, int, int, int, int}"
    );
    assert_eq!(repr_of(&shown, "seven", "p"), "obj");
}

/// 構造体の形は16段(`MAX_STRUCT_DEPTH`)まで入れ子にする。17段目の型は構造体にせず、外の型の1語の`obj`の葉に
/// なり、その上で深さを1から数え直す(docs/spec/core-ir.mdの「構造体にする型」)。
#[test]
fn seventeen_levels_are_not() {
    let mut text = String::new();
    let mut value = "W1 1".to_string();
    for level in 1..=18 {
        let field = if level == 1 {
            "Int".to_string()
        } else {
            format!("W{}", level - 1)
        };
        text += &format!("data W{level} = | W{level} {field}\n");
        if level > 1 {
            value = format!("W{level} ({value})");
        }
    }
    text += &format!("\nmain : Unit -> <IO> Unit\nmain () =\n  drop ({value})\n  println \"ok\"");
    let shown = lir_text(&text, eml_lir::Pass::Boxing);
    let main = function(&shown, "entry$main");
    let tail: Vec<&str> = main
        .lines()
        .skip_while(|line| !line.contains("con W16"))
        .take_while(|line| !line.contains("drop"))
        .collect();
    insta::assert_snapshot!(tail.join("\n"), @"
    let d.15: W16{W15{W14{W13{W12{W11{W10{W9{W8{W7{W6{W5{W4{W3{W2{W1{int}}}}}}}}}}}}}}}} = con W16 #0(d.14)
    let d.16: obj = box d.15
    let d.17: obj = con W17 #0(d.16)
    let d.18: W18{obj} = con W18 #0(d.17)
    ");
}

/// 一様な位置の型変数 (`_`) の葉を持つ型は構造体にしない。呼ぶ側と呼ばれる側で形が違い、形どうしの変換が要るため
/// である。`depth` の `a` は多相再帰で一様な位置になる。
#[test]
fn a_uniform_leaf_is_not() {
    let text = "depth : Int -> a -> <Panic> Int\ndepth n x =\n  if n == 0 then 0\n  else\n    let pair = (x, n)\n    depth (n - 1) pair\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (depth 3 1.0))";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(repr_of(&shown, "depth@[_]", "d"), "obj");
}

/// `_` の葉は入れ子の中にあっても外側の型を構造体にしない。外側だけを構造体にすると、呼ぶ側の `(Int, (Float, Int))`
/// と `walk@[_]` の `(Int, (_, Int))` で形が違う。`data` の型の中の `_` も同じである。
#[test]
fn a_nested_uniform_leaf_is_not() {
    let text = "data Pair a b = | Pair a b\n\nwalk : Int -> (Int, (a, Int)) -> <Panic> Int\nwalk n p = if n == 0 then 0 else 1 + walk (n - 1) (1, (p, 2))\n\nwalk_pair : Int -> (Int, Pair a Int) -> <Panic> Int\nwalk_pair n p = if n == 0 then 0 else 1 + walk_pair (n - 1) (1, Pair p 2)\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  println (show (walk 5 (1, (2.5, 3))))\n  println (show (walk_pair 5 (1, Pair 2.5 3)))";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(repr_of(&shown, "walk@[_]", "p"), "obj");
    assert_eq!(repr_of(&shown, "walk_pair@[_]", "p"), "obj");
}

/// `Lin` のフィールドを持つ型も構造体にする。構造体の値は `Lin` のまま移す。
#[test]
fn a_lin_field_is_allowed() {
    let text = "import std.FileIn (FileIn)\nimport std.Fs\n\ndata Handle = | Handle Int FileIn\n\nclose_it : Handle -> <IO> Unit\nclose_it (Handle _ f) = FileIn.close f\n\nmain : Unit -> <IO> Unit\nmain () =\n  Fs.write_text \"h.txt\" \"x\"\n  close_it (Handle 1 (FileIn.open \"h.txt\"))";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(repr_of(&shown, "close_it", "p"), "Handle{int, obj lin} lin");
}

/// row の型引数を持つ型も構造体にする。Repr は row によらない。
#[test]
fn a_row_argument_is_allowed() {
    let text = "data Task <e> = | Task Int (Unit -> <e> Int)\n\nrun : Task <IO> -> <IO, Panic> Int\nrun (Task n f) = n + f ()\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (run (Task 1 (fn () -> 2))))";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(repr_of(&shown, "run", "p"), "Task{int, tobj}");
}

/// `unit` の葉は 0 語と数え、`unit` でない葉が1つ以上要る。
#[test]
fn only_unit_leaves_is_not() {
    let text = "data Units = | Units Unit Unit\n\nboth : Units -> (Unit, Unit) -> Int\nboth u t =\n  drop u\n  drop t\n  0\n\nmain : Unit -> <IO> Unit\nmain () = println (show (both (Units () ()) ((), ())))";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(repr_of(&shown, "both", "u"), "obj");
    assert_eq!(repr_of(&shown, "both", "t"), "obj");
}

/// 配置はコンストラクタのスキームから決まる。スキームの型変数は `tobj` の葉と数えるので、`(a, Int)` は構造体の型で、
/// 配置のフィールドは `tobj` になる。7 語の組は構造体でないので `obj` のままである。
#[test]
fn a_scheme_variable_is_a_tobj_leaf() {
    let text = "data Holder a = | Holder (a, Int) | Empty\ndata Wide a = | Wide (a, a, a, a, a, a, a) | Gone\n\nheld : Holder Float -> Int\nheld h =\n  match h with\n    | Holder (_, n) -> n\n    | Empty -> 0\n\nwide : Wide Int -> Int\nwide w =\n  match w with\n    | Wide (a, _, _, _, _, _, _) -> a\n    | Gone -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (held (Holder (1.0, 2)) + wide (Wide (1, 2, 3, 4, 5, 6, 7))))";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(
        layout_line(&shown, "Holder"),
        "layout Holder { Holder(tobj), Empty }"
    );
    assert_eq!(
        layout_line(&shown, "Wide"),
        "layout Wide { Wide(obj), Gone }"
    );
}

/// 配置で構造体の型を宣言したフィールドは、型変数のフィールドと同じ一様な位置の `tobj` である
/// (docs/spec/core-ir.md の「translate の配置」)。
#[test]
fn a_struct_typed_field_is_tobj_in_its_layout() {
    let text = "data Vec3 = | Vec3 Float Float Float\ndata Shape = | Ball Vec3 Float | Empty\n\nradius : Shape -> Float\nradius s =\n  match s with\n    | Ball _ r -> r\n    | Empty -> 0.0\n\nmain : Unit -> <IO> Unit\nmain () = println (show (radius (Ball (Vec3 0.0 0.0 0.0) 1.0)))";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(
        layout_line(&shown, "Shape"),
        "layout Shape { Ball(tobj, float), Empty }"
    );
}

/// 構造体の変数の印は、ほかの型と同じく型の Kind から決める。RC の対象でないことを理由に `unr` にしない
/// (docs/spec/core-ir.md の「translate が決める印」)。
#[test]
fn a_struct_takes_its_mark_from_its_kind() {
    let text = "import std.MutArray\n\nmeasure : MutArray Int -> (Int, MutArray Int)\nmeasure a = MutArray.length a\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let (n, a) = measure (MutArray.make 3 0)\n  drop a\n  println (show n)";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(repr_of(&shown, "measure", "d"), "(,){int, obj lin} lin");
}

/// rowに`Async`を持つ`main`の包みは、待つ所で2つに分かれる。始めの関数`root$main`は`main`を`bottom`で包んで根の
/// タスクを始め、その`Task`を返す。エントリ`entry$main`はその`Task`を受けて根の結果を取る。`Program.root`は始めの関数を
/// 指し、`std.Async.root`のinstanceは作らない (docs/spec/core-ir.mdの「変換の規則」)。
#[test]
fn an_async_main_is_split_at_its_wait() {
    let text = "import std.Async (Async)\nimport std.Async\n\nmain : Unit -> <IO, Async> Unit\nmain () = Async.spawn (fn () -> println \"child\")\n";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "root$main"), @r#"
    fn root$main() -> obj lin {
      let c.0: tobj = closure "std.Async.bottom@[Unit]"(&main)
      let t.1: obj lin = extern std.Async.root_start(c.0)
      return t.1
    }
    "#);
    insta::assert_snapshot!(function(&shown, "entry$main"), @r#"
    fn entry$main(t.0: obj lin) -> unit {
      let t.1: unit = extern std.Async.root_result(t.0)
      return t.1
    }
    "#);
    assert!(shown.contains("\nroot root$main\n"), "{shown}");
    assert!(!shown.contains("std.Async.root@"), "{shown}");
    // 等式に引数のない`main`では、始めの関数が`main`の返す関数値を`bottom`に渡す
    let point_free = core_text(
        "import std.Async (Async)\nimport std.Async\n\nmain : Unit -> <IO, Async> Unit\nmain = fn () -> println \"p\"\n",
        Pass::Translate,
    );
    insta::assert_snapshot!(function(&point_free, "root$main"), @r#"
    fn root$main() -> obj lin {
      let f.0: tobj = call main()
      let c.1: tobj = closure "std.Async.bottom@[Unit]"(f.0)
      let t.2: obj lin = extern std.Async.root_start(c.1)
      return t.2
    }
    "#);
}

#[test]
fn as_binds_the_occurrence() {
    // `as`の名前は欄の出現を受け、中のパターンが木を進める。分かっている値は葉でだけ作り、分解しない
    // パターンの引数は、どの名前も同じ引数を指す (docs/spec/core-ir.mdの「変換の規則」)
    let text = "data Option a = | None | Some a\n\none : a -> Int\none x = 1\n\nf : Option (Option Int) -> <Panic> Int\nf o = match o with\n  | Some (Some n as i) as s -> n + one i + one s\n  | _ -> 0\n\ng : Int -> <Panic> Int\ng k = match Some k with\n  | Some n as s -> n + one s\n  | None -> 0\n\nh : Int -> <Panic> Int\nh (x as y) = x + y\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f None + g 1 + h 2))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "f"), @r#"
    fn f(o.0: tobj) -> int {
      switch o.0 Option { #1(i.1: tobj) -> b1, _ -> b2 }
    b1:
      switch i.1 Option { #1(n.2: int) -> b3, _ -> b4 }
    b2:
      jump b5()
    b3:
      let t.3: int = call "one@[Main.Option Int]"(i.1)
      let t.4: int = extern "core.Prelude.Num Int.+"(n.2, t.3)
      let t.5: int = call "one@[Main.Option (Main.Option Int)]"(o.0)
      let t.6: int = extern "core.Prelude.Num Int.+"(t.4, t.5)
      return t.6
    b4:
      jump b5()
    b5:
      return 0
    }
    "#);
    insta::assert_snapshot!(function(&shown, "g"), @r#"
    fn g(k.0: int) -> int {
      let d.1: tobj = con Option #1(k.0)
      let t.2: int = call "one@[Main.Option Int]"(d.1)
      let t.3: int = extern "core.Prelude.Num Int.+"(k.0, t.2)
      return t.3
    }
    "#);
    insta::assert_snapshot!(function(&shown, "h"), @r#"
    fn h(x.0: int) -> int {
      let t.1: int = extern "core.Prelude.Num Int.+"(x.0, x.0)
      return t.1
    }
    "#);
}

#[test]
fn or_pattern_arm_is_a_join_block() {
    // 選択肢ごとの葉が、腕の1つのラベルへ向かう。本体は1度だけ変換する (docs/spec/core-ir.mdの「変換の規則」)
    let text = "data T = | A Int | B Int Int | C\n\nf : T -> <Panic> Int\nf t = match t with\n  | A x | B _ x -> x + 1\n  | C -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f (B 1 2)))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @r#"
    fn f(t.0: tobj) -> int {
      switch t.0 T { #0(x.1: int) -> b1, #1(x.2: int, x.3: int) -> b2, #2 -> b3 }
    b1:
      jump b4(x.1)
    b2:
      jump b4(x.3)
    b3:
      return 0
    b4(x.4: int):
      let t.5: int = extern "core.Prelude.Num Int.+"(x.4, 1)
      return t.5
    }
    "#);
}

#[test]
fn or_pattern_inside_a_constructor() {
    let text = "data T = | A | B | C\n\nf : Option T -> List Int -> Int\nf o xs = match (o, xs) with\n  | (Some (A | B), [n] | [_, n]) -> n\n  | _ -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f (Some B) [1, 2]))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @"
    fn f(o.0: tobj, xs.1: tobj) -> int {
      switch o.0 core.Prelude.Option { #1(x.2: enum) -> b1, _ -> b2 }
    b1:
      switch x.2 T { #0 -> b3, #1 -> b4, _ -> b5 }
    b2:
      jump b18()
    b3:
      switch xs.1 core.Prelude.List { #1(n.3: int, x.4: tobj) -> b6, _ -> b7 }
    b4:
      switch xs.1 core.Prelude.List { #1(n.5: int, x.6: tobj) -> b12, _ -> b13 }
    b5:
      jump b18()
    b6:
      switch x.4 core.Prelude.List { #0 -> b8, #1(n.7: int, x.8: tobj) -> b9 }
    b7:
      jump b18()
    b8:
      return n.3
    b9:
      switch x.8 core.Prelude.List { #0 -> b10, _ -> b11 }
    b10:
      return n.7
    b11:
      jump b18()
    b12:
      switch x.6 core.Prelude.List { #0 -> b14, #1(n.9: int, x.10: tobj) -> b15 }
    b13:
      jump b18()
    b14:
      return n.5
    b15:
      switch x.10 core.Prelude.List { #0 -> b16, _ -> b17 }
    b16:
      return n.9
    b17:
      jump b18()
    b18:
      return 0
    }
    ");
}

#[test]
fn an_or_alternative_that_receives_a_con_is_not_opened() {
    // 2つ目の選択肢も`q`の位置を`o`で受けるので、`q`の`con`は開かない。開くと、`o`の葉が`con`を使い、
    // ほかの葉が引数を読むので、Perceusが`lin`の値を`dup`し、Verifierが正しいプログラムを断る
    // (docs/spec/core-ir.mdの「translate が決める印」)
    let text = format!(
        "import std.FileIn\n{CLOSE_ALL}{CLOSE_OPT}{HIDE}go : List FileIn.FileIn -> Int -> <IO> Unit\ngo xs n =\n  let q = Some xs\n  println \"between\"\n  match (q, n) with\n    | (o, 0) | (o, 1) -> close_opt o\n    | (Some [], _) -> println \"empty\"\n    | (Some l, _) -> close_all l\n    | (None, _) -> println \"none\"\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Hide go = hide 0 go\n  go [] 0\n  go [FileIn.open \"input.txt\"] 2"
    );
    let _ = lir_text(&text, eml_lir::Pass::Reuse);
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "go"), @r#"
    fn go(xs.0: tobj lin, n.1: int) -> unit {
      let d.2: tobj lin = con core.Prelude.Option #1(xs.0)
      let s.3: obj = const "between"
      let t.4: unit = extern std.Prelude.println(s.3)
      switch n.1 { 0 -> b1, 1 -> b2, _ -> b3 }
    b1:
      jump b8(d.2)
    b2:
      jump b8(d.2)
    b3:
      switch d.2 core.Prelude.Option { #0 -> b4, #1(l.5: tobj lin) -> b5 }
    b4:
      let u.6: unit = drop d.2
      let s.7: obj = const "none"
      let t.8: unit = extern std.Prelude.println(s.7)
      return t.8
    b5:
      switch l.5 core.Prelude.List { #0 -> b6, _ -> b7 }
    b6:
      let u.9: unit = drop d.2
      let s.10: obj = const "empty"
      let t.11: unit = extern std.Prelude.println(s.10)
      return t.11
    b7:
      let t.12: unit = call close_all(l.5)
      return t.12
    b8(o.13: tobj lin):
      let t.14: unit = call close_opt(o.13)
      return t.14
    }
    "#);
}

#[test]
fn an_or_pattern_of_variables_takes_the_parameter_as_is() {
    // どの選択肢も値を調べないので、決定木を作らず、名前を引数そのものに対応させる。節の継続`(k | k)`も同じ道で
    // 包む (docs/spec/core-ir.mdの「変換の規則」)
    let text = "f : Int -> <Panic> Int\nf (x | x) =\n  let (y | y) = x + 1\n  y\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 1))";
    let shown = function(&core_text(text, Pass::Translate), "f");
    assert!(!shown.contains("switch"), "{shown}");
    insta::assert_snapshot!(shown, @r#"
    fn f(x.0: int) -> int {
      let t.1: int = extern "core.Prelude.Num Int.+"(x.0, 1)
      return t.1
    }
    "#);
}

#[test]
fn as_names_of_a_continuation_take_their_own_form() {
    // 継続の形は名前ごとに決まる。直接に呼ぶ`k`は引数を再開し、値として渡す`j`は同じ引数を包む
    // (docs/spec/core-ir.mdの「変換の規則」)
    let text = "effect Many where\n  multi many : Unit -> Int\n\ntwice : (Int -> <e> Int) -> <e> Int\ntwice f = f 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let n =\n    handle many () with\n      | ctl many () (k as j) -> k 2 + twice j\n  println (show n)";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "main$handle0$many"), @r#"
    internal uniform from 0 fn main$handle0$many(p.0: unit, k.1: tobj, p.2: unit) -> int {
      let c.3: tobj = closure "$cont$@[Int, Int]"(k.1)
      let t.4: int = resume k.1(2, ())
      let t.5: int = call twice(c.3)
      let t.6: int = extern "core.Prelude.Num Int.+"(t.4, t.5)
      return t.6
    }
    "#);
    let clause = function(&shown, "main$handle0$many");
    assert_eq!(clause.matches("resume k.1(").count(), 1, "{clause}");
    assert_eq!(clause.matches("closure \"$cont$").count(), 1, "{clause}");
    assert!(!clause.contains("apply k.1"), "{clause}");
}

/// 関数の表示`f`で、最初のガードの呼び出しの結果の`switch`の、2つの行き先のブロックの行。
fn guard_edges(f: &str) -> String {
    let mut lines = f.lines().skip_while(|line| !line.contains("$guard0("));
    let switch = lines.nth(1).expect("the guard's result is switched");
    let targets: Vec<String> = switch
        .split("-> ")
        .skip(1)
        .map(|target| {
            let end = target.find([',', ' ']).unwrap_or(target.len());
            format!("{}:", &target[..end])
        })
        .collect();
    let mut edges = String::new();
    let mut inside = false;
    for line in f.lines() {
        if !line.starts_with(' ') {
            inside = targets.iter().any(|target| line == target);
        }
        if inside {
            edges.push_str(line);
            edges.push('\n');
        }
    }
    edges
}

/// ガードの例が使う、`Lin`の値を持つデータと、それを最後に手放す関数。
const JOBS: &str = "import std.FileIn\n\ndata Job =\n  | Read FileIn.FileIn Int\n  | Idle\n\nfinish : Job -> <IO> Int\nfinish job = match job with\n  | Read h n ->\n      FileIn.close h\n      n\n  | Idle -> 0\n\n";

#[test]
fn a_guard_is_lifted_once() {
    // ガードは`$guardN`に1度だけ持ち上げる。orパターンの2つの選択肢の葉は、同じ関数を呼ぶ
    // (docs/spec/core-ir.mdの「変換の規則」)
    let text = "data T = | A Int | B Int Int | C\n\nf : T -> <Panic> Int\nf t = match t with\n  | A x | B _ x when x > 0 -> x\n  | _ -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f (B 1 2)))";
    let shown = core_text(text, Pass::Translate);
    assert_eq!(shown.matches("fn f$guard0(").count(), 1, "{shown}");
    assert!(!shown.contains("$guard1"), "{shown}");
    let f = function(&shown, "f");
    assert_eq!(f.matches("call f$guard0(").count(), 2, "{f}");
    insta::assert_snapshot!(format!("{f}{}", function(&shown, "f$guard0")), @r#"
    fn f(t.0: tobj) -> int {
      switch t.0 T { #0(x.1: int) -> b1, #1(x.2: int, x.3: int) -> b2, _ -> b3 }
    b1:
      let c.4: enum = call f$guard0(x.1)
      switch c.4 core.Prelude.Bool { #0 -> b4, #1 -> b5 }
    b2:
      let c.5: enum = call f$guard0(x.3)
      switch c.5 core.Prelude.Bool { #0 -> b6, #1 -> b7 }
    b3:
      jump b8()
    b4:
      jump b8()
    b5:
      return x.1
    b6:
      jump b8()
    b7:
      return x.3
    b8:
      return 0
    }
    fn f$guard0(x.0: int) -> enum {
      let t.1: enum = extern "core.Prelude.Ord Int.>"(x.0, 0)
      return t.1
    }
    "#);
}

#[test]
fn guard_node_falls_through_to_the_rows_below() {
    // ガードが偽なら、その下の行の決定木へ進む。ガードのために`default`は作らない (docs/spec/core-ir.mdの「変換の規則」)
    let text = "f : Option Int -> Int\nf o = match o with\n  | Some n when n > 10 -> 1\n  | Some n -> n\n  | None -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f (Some 3)))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @"
    fn f(o.0: tobj) -> int {
      switch o.0 core.Prelude.Option { #0 -> b1, #1(n.1: int) -> b2 }
    b1:
      return 0
    b2:
      let c.2: enum = call f$guard0(n.1)
      switch c.2 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b3:
      return n.1
    b4:
      return 1
    }
    ");
}

#[test]
fn a_leaf_below_a_guard_drops_a_value_without_linear_fields() {
    // ガードの節点が開いた`Lin`の値の欄がどれも`unr`なら、欄だけを使う葉も、組み直した値を受け取る葉も、元の値を1回だけ
    // `drop`する (docs/spec/core-ir.mdの「決定木の葉の`drop`」)
    let text = "data D : Lin = | A Int | B Int\n\neat : Int -> D -> <Panic> Int\neat n d = if n > 0 then eat (n - 1) d else match d with\n  | A k -> k\n  | B k -> k\n\nf : D -> <Panic> Int\nf d = match d with\n  | A k when k > 1 -> k\n  | A k when k > 0 -> 0\n  | y -> eat 1 y\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f (A 3)))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @"
    fn f(d.0: obj lin) -> int {
      switch d.0 D { #0(k.1: int) -> b1, _ -> b2 }
    b1:
      let c.2: enum = call f$guard0(k.1)
      switch c.2 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b2:
      jump b7(d.0)
    b3:
      let c.3: enum = call f$guard1(k.1)
      switch c.3 core.Prelude.Bool { #0 -> b5, #1 -> b6 }
    b4:
      let u.4: unit = drop d.0
      return k.1
    b5:
      let d.5: obj lin = con D #0(k.1)
      let u.6: unit = drop d.0
      jump b7(d.5)
    b6:
      let u.7: unit = drop d.0
      return 0
    b7(y.8: obj lin):
      let t.9: int = call eat(1, y.8)
      return t.9
    }
    ");
}

#[test]
fn guard_false_skips_the_other_alternatives() {
    // orパターンの腕のガードが偽なら、同じ腕のほかの選択肢を試さずに次の腕へ進む。`b`の`switch`はガードの偽の辺にない
    // (docs/spec/expressions.mdの「ガード」)
    let text = "ok : Int -> Int -> <Panic> Bool\nok a b = a + b > 3\n\nf : Int -> Int -> <Panic> Int\nf a b = match (a, b) with\n  | (0, _) | (_, 0) when ok a b -> 1\n  | _ -> 2\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 0 0))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @"
    fn f(a.0: int, b.1: int) -> int {
      switch a.0 { 0 -> b1, _ -> b2 }
    b1:
      let c.2: enum = call f$guard0(a.0, b.1)
      switch c.2 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b2:
      switch b.1 { 0 -> b5, _ -> b6 }
    b3:
      jump b10()
    b4:
      jump b9()
    b5:
      let c.3: enum = call f$guard0(a.0, b.1)
      switch c.3 core.Prelude.Bool { #0 -> b7, #1 -> b8 }
    b6:
      jump b10()
    b7:
      jump b10()
    b8:
      jump b9()
    b9:
      return 1
    b10:
      return 2
    }
    ");
}

#[test]
fn a_guarded_leaf_opens_a_lin_value() {
    // ガードの呼び出しの後は、分解した`Lin`の持ち主を名指さない。偽の辺は欄から値を組み直す
    // (docs/spec/core-ir.mdの「変換の規則」)
    let text = format!(
        "{JOBS}f : Job -> <IO> Int\nf job = match job with\n  | Read h n when n > 0 ->\n      FileIn.close h\n      n\n  | other -> finish other\n\nmain : Unit -> <IO> Unit\nmain () = println (show (f (Read (FileIn.open \"input.txt\") 1)))"
    );
    let _ = lir_text(&text, eml_lir::Pass::Reuse);
    let f = function(&core_text(&text, Pass::Translate), "f");
    assert!(!guard_edges(&f).contains("job.0"), "{f}");
    insta::assert_snapshot!(f, @"
    fn f(job.0: tobj lin) -> int {
      switch job.0 Job { #0(h.1: obj lin, n.2: int) -> b1, _ -> b2 }
    b1:
      let c.3: enum = call f$guard0(n.2)
      switch c.3 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b2:
      jump b5(job.0)
    b3:
      let d.4: tobj lin = con Job #0(h.1, n.2)
      jump b5(d.4)
    b4:
      let t.5: unit = extern std.FileIn.close(h.1)
      return n.2
    b5(other.6: tobj lin):
      let t.7: int = call finish(other.6)
      return t.7
    }
    ");
}

#[test]
fn unr_values_are_not_opened() {
    // `unr`の値はガードの前後で生きていてよいので、開かずにそのまま使う
    let text = "size : Option Int -> Int\nsize o = match o with\n  | Some n -> n\n  | None -> 0\n\nf : Option Int -> <Panic> Int\nf o = match o with\n  | Some n when n > 0 -> n\n  | other -> size other + 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f (Some 3)))";
    let f = function(&core_text(text, Pass::Translate), "f");
    assert!(!f.contains("con "), "{f}");
    insta::assert_snapshot!(f, @r#"
    fn f(o.0: tobj) -> int {
      switch o.0 core.Prelude.Option { #1(n.1: int) -> b1, _ -> b2 }
    b1:
      let c.2: enum = call f$guard0(n.1)
      switch c.2 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b2:
      jump b5(o.0)
    b3:
      jump b5(o.0)
    b4:
      return n.1
    b5(other.3: tobj):
      let t.4: int = call size(other.3)
      let t.5: int = extern "core.Prelude.Num Int.+"(t.4, 1)
      return t.5
    }
    "#);
}

#[test]
fn case_of_case_gives_up_at_a_guarded_row() {
    // 枝の終わりの値を調べずに行き着く試みは、ガードのある行で諦める。`Some`の枝の終わりは値の分からない枝の終わりに
    // なり、`None`の枝の終わりはガードのない行へ直接向かう (docs/spec/core-ir.mdの「変換の規則」)
    let text = "f : Bool -> Int -> Int\nf c n = match (if c then Some n else None) with\n  | Some m when m > 0 -> m\n  | _ -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f True 3))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @"
    fn f(c.0: enum, n.1: int) -> int {
      switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      jump b5()
    b2:
      let c.2: enum = call f$guard0(n.1)
      switch c.2 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b3:
      jump b5()
    b4:
      return n.1
    b5:
      return 0
    }
    ");
}

#[test]
fn guard_uses_the_fused_alias() {
    // ガードが`let p = ..; match p`の`p`を使うと、ガードの節点で値を1度だけ作り、ガードと偽の辺の葉の両方で使う
    let text = "ok : (Int, Int) -> Bool\nok p = p.0 < p.1\n\nf : Int -> <Panic> Int\nf n =\n  let p = (n, n + 1)\n  match p with\n    | (a, _) when ok p -> a\n    | (_, b) -> b + p.0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 3))";
    let f = function(&core_text(text, Pass::Translate), "f");
    assert_eq!(f.matches("con (,)").count(), 1, "{f}");
    insta::assert_snapshot!(f, @r#"
    fn f(n.0: int) -> int {
      let t.1: int = extern "core.Prelude.Num Int.+"(n.0, 1)
      let d.2: (,){int, int} = con (,) #0(n.0, t.1)
      let c.3: enum = call f$guard0(d.2)
      switch c.3 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      unpack d.2 (,) #0[0](f.4: int)
      let t.5: int = extern "core.Prelude.Num Int.+"(t.1, f.4)
      return t.5
    b2:
      return n.0
    }
    "#);
}

#[test]
fn a_chain_of_guarded_catch_alls_is_one_chain() {
    // ガードを持つワイルドカードの行の並びは、ガードの節点の1本の鎖になる
    let text = "f : Int -> Int\nf n = match n with\n  | m when m > 10 -> 1\n  | m when m > 5 -> 2\n  | m when m > 0 -> 3\n  | _ -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 7))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @"
    fn f(n.0: int) -> int {
      let c.1: enum = call f$guard0(n.0)
      switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let c.2: enum = call f$guard1(n.0)
      switch c.2 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b2:
      return 1
    b3:
      let c.3: enum = call f$guard2(n.0)
      switch c.3 core.Prelude.Bool { #0 -> b5, #1 -> b6 }
    b4:
      return 2
    b5:
      return 0
    b6:
      return 3
    }
    ");
}

#[test]
fn a_nested_lin_value_is_opened_at_every_level() {
    // 入れ子の持ち主も開く。偽の辺は、内側の値から順に組み直す
    let text = "import std.FileIn\n\ndata Inner = | P FileIn.FileIn | Q FileIn.FileIn\n\ndata Outer = | K Int Inner | E FileIn.FileIn\n\nfinish : Outer -> <IO> Int\nfinish t = match t with\n  | K n (P h) | K n (Q h) ->\n      FileIn.close h\n      n\n  | E h ->\n      FileIn.close h\n      0\n\nf : Outer -> <IO> Int\nf t = match t with\n  | K n (P h) when n > 0 ->\n      FileIn.close h\n      n\n  | other -> finish other\n\nmain : Unit -> <IO> Unit\nmain () = println (show (f (K 1 (P (FileIn.open \"input.txt\")))))";
    let _ = lir_text(text, eml_lir::Pass::Reuse);
    let f = function(&core_text(text, Pass::Translate), "f");
    let edges = guard_edges(&f);
    assert!(!edges.contains("t.0") && !edges.contains("x.2"), "{f}");
    insta::assert_snapshot!(f, @"
    fn f(t.0: obj lin) -> int {
      switch t.0 Outer { #0(n.1: int, x.2: obj lin) -> b1, _ -> b2 }
    b1:
      switch x.2 Inner { #0(h.3: obj lin) -> b3, _ -> b4 }
    b2:
      jump b7(t.0)
    b3:
      let c.4: enum = call f$guard0(n.1)
      switch c.4 core.Prelude.Bool { #0 -> b5, #1 -> b6 }
    b4:
      jump b7(t.0)
    b5:
      let d.5: obj lin = con Inner #0(h.3)
      let d.6: obj lin = con Outer #0(n.1, d.5)
      jump b7(d.6)
    b6:
      let t.7: unit = extern std.FileIn.close(h.3)
      return n.1
    b7(other.8: obj lin):
      let t.9: int = call finish(other.8)
      return t.9
    }
    ");
}

#[test]
fn a_struct_value_is_opened_like_a_boxed_one() {
    // 構造体の値も、`unpack`した後のガードの節点で開き、偽の辺で欄から組み直す
    let text = "import std.FileIn\n\nfinish : (FileIn.FileIn, Int) -> <IO> Int\nfinish (h, n) =\n  FileIn.close h\n  n\n\nf : (FileIn.FileIn, Int) -> <IO> Int\nf p = match p with\n  | (h, n) when n > 0 ->\n      FileIn.close h\n      n\n  | other -> finish other\n\nmain : Unit -> <IO> Unit\nmain () = println (show (f (FileIn.open \"input.txt\", 1)))";
    let _ = lir_text(text, eml_lir::Pass::Reuse);
    let f = function(&core_text(text, Pass::Translate), "f");
    assert!(!guard_edges(&f).contains("p.0"), "{f}");
    insta::assert_snapshot!(f, @"
    fn f(p.0: (,){obj lin, int} lin) -> int {
      unpack p.0 (,) #0(h.1: obj lin, n.2: int)
      let c.3: enum = call f$guard0(n.2)
      switch c.3 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let d.4: (,){obj lin, int} lin = con (,) #0(h.1, n.2)
      let t.5: int = call finish(d.4)
      return t.5
    b2:
      let t.6: unit = extern std.FileIn.close(h.1)
      return n.2
    }
    ");
}

#[test]
fn guard_arguments_are_built_once() {
    // ガードの引数に作った値は、ガードが真の辺の葉でも同じ値を使う
    let text = "ok : (Int, Int) -> Bool\nok p = p.0 < p.1\n\nf : Int -> Int -> Int\nf a b = match (a, b) with\n  | p when ok p -> p.0\n  | _ -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 1 2))";
    let f = function(&core_text(text, Pass::Translate), "f");
    assert_eq!(f.matches("con (,)").count(), 1, "{f}");
    insta::assert_snapshot!(f, @"
    fn f(a.0: int, b.1: int) -> int {
      let d.2: (,){int, int} = con (,) #0(a.0, b.1)
      let c.3: enum = call f$guard0(d.2)
      switch c.3 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      return 0
    b2:
      unpack d.2 (,) #0[0](f.4: int)
      return f.4
    }
    ");
}

#[test]
fn a_chain_of_guards_builds_a_shared_value_once() {
    // 節点がガードに作った`unr`の値は、節点が支配する偽の辺の節点と葉もそのまま使う
    let text = "ok : (Int, Int) -> Bool\nok p = p.0 < p.1\n\nko : (Int, Int) -> Bool\nko p = p.0 > p.1\n\ng : (Int, Int) -> Int\ng p = p.1\n\nf : Int -> Int -> Int\nf a b = match (a, b) with\n  | p when ok p -> 1\n  | p when ko p -> 2\n  | p -> g p\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 1 2))";
    let f = function(&core_text(text, Pass::Translate), "f");
    assert_eq!(f.matches("con (,)").count(), 1, "{f}");
    insta::assert_snapshot!(f, @"
    fn f(a.0: int, b.1: int) -> int {
      let d.2: (,){int, int} = con (,) #0(a.0, b.1)
      let c.3: enum = call f$guard0(d.2)
      switch c.3 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let c.4: enum = call f$guard1(d.2)
      switch c.4 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b2:
      return 1
    b3:
      let t.5: int = call g(d.2)
      return t.5
    b4:
      return 2
    }
    ");
}

#[test]
fn an_alias_used_by_two_guards_is_built_once_on_a_path() {
    // ガードが融合した`x`を使うと、`x`は根の出現に結んだ名前になる。値を作るのは、互いに支配しない道ごとに1度である
    let text = "ok : (Int, Int) -> Bool\nok p = p.0 < p.1\n\ng : (Int, Int) -> Int\ng p = p.1\n\nf : Int -> Int -> <Panic> Int\nf a b =\n  let x = (a, b)\n  match x with\n    | (0, _) when ok x -> 1\n    | (_, 0) when ok x -> 2\n    | (c, _) -> c + g x\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 0 0))";
    let f = function(&core_text(text, Pass::Translate), "f");
    assert_eq!(f.matches("con (,)").count(), 3, "{f}");
    // `(0, 0)`の道では、2つ目のガードが1つ目のガードに作った値を使う
    assert!(f.contains("call f$guard1(d.2)"), "{f}");
    insta::assert_snapshot!(f, @r#"
    fn f(a.0: int, b.1: int) -> int {
      switch a.0 { 0 -> b1, _ -> b2 }
    b1:
      let d.2: (,){int, int} = con (,) #0(a.0, b.1)
      let c.3: enum = call f$guard0(d.2)
      switch c.3 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b2:
      switch b.1 { 0 -> b9, _ -> b10 }
    b3:
      switch b.1 { 0 -> b5, _ -> b6 }
    b4:
      return 1
    b5:
      let c.4: enum = call f$guard1(d.2)
      switch c.4 core.Prelude.Bool { #0 -> b7, #1 -> b8 }
    b6:
      jump b14(a.0, d.2)
    b7:
      jump b14(a.0, d.2)
    b8:
      jump b13(d.2)
    b9:
      let d.5: (,){int, int} = con (,) #0(a.0, b.1)
      let c.6: enum = call f$guard1(d.5)
      switch c.6 core.Prelude.Bool { #0 -> b11, #1 -> b12 }
    b10:
      let d.7: (,){int, int} = con (,) #0(a.0, b.1)
      jump b14(a.0, d.7)
    b11:
      jump b14(a.0, d.5)
    b12:
      jump b13(d.5)
    b13(x.8: (,){int, int}):
      return 2
    b14(c.9: int, x.10: (,){int, int}):
      let t.11: int = call g(x.10)
      let t.12: int = extern "core.Prelude.Num Int.+"(c.9, t.11)
      return t.12
    }
    "#);
}

#[test]
fn a_guard_in_a_local_function_is_rooted_at_the_instance() {
    // ローカル関数の中のガードも、外側のinstanceの名前を根にする (docs/spec/core-ir.mdの「ローカル関数の持ち上げ」)
    let text = "f : Int -> Int\nf n =\n  let go m = match m with\n    | k when k > n -> k\n    | _ -> n\n  go 3\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 1))";
    let shown = core_text(text, Pass::Translate);
    assert!(!shown.contains("go$guard"), "{shown}");
    insta::assert_snapshot!(format!("{}{}", function(&shown, "f$let$go"), function(&shown, "f$guard0")), @r#"
    fn f$let$go(n.0: int, m.1: int) -> int {
      let c.2: enum = call f$guard0(n.0, m.1)
      switch c.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      return n.0
    b2:
      return m.1
    }
    fn f$guard0(n.0: int, k.1: int) -> enum {
      let t.2: enum = extern "core.Prelude.Ord Int.>"(k.1, n.0)
      return t.2
    }
    "#);
}

#[test]
fn a_guard_takes_a_local_functions_captures() {
    // ガードが使うローカル関数は、その持ち上げの捕まえる変数に置き換えて渡す
    let text = "f : Int -> <Panic> Int\nf n =\n  let big m = m > n\n  match n * 2 with\n    | k when big k -> k\n    | _ -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 1))";
    let shown = core_text(text, Pass::Translate);
    insta::assert_snapshot!(format!("{}{}", function(&shown, "f"), function(&shown, "f$guard0")), @r#"
    fn f(n.0: int) -> int {
      let t.1: int = extern "core.Prelude.Num Int.*"(n.0, 2)
      let c.2: enum = call f$guard0(n.0, t.1)
      switch c.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      return 0
    b2:
      return t.1
    }
    fn f$guard0(n.0: int, k.1: int) -> enum {
      let t.2: enum = call f$let$big(n.0, k.1)
      return t.2
    }
    "#);
}

#[test]
fn one_list_in_two_columns_is_switched_twice() {
    // 同じ`unr`の変数が2つの列にあると、1本の道で2度分ける。道に積むのは開ける値だけである
    let text = "both : List Int -> <Panic> Int\nboth xs = match (xs, xs) with\n  | (a :: _, b :: _) -> a + b\n  | _ -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (both [1, 2]))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "both"), @r#"
    fn both(xs.0: tobj) -> int {
      switch xs.0 core.Prelude.List { #1(a.1: int, x.2: tobj) -> b1, _ -> b2 }
    b1:
      switch xs.0 core.Prelude.List { #1(b.3: int, x.4: tobj) -> b3, _ -> b4 }
    b2:
      jump b5()
    b3:
      let t.5: int = extern "core.Prelude.Num Int.+"(a.1, b.3)
      return t.5
    b4:
      jump b5()
    b5:
      return 0
    }
    "#);
}

#[test]
fn a_value_and_its_copy_in_two_columns_are_switched_twice() {
    let text = "data T = | A Int | B Int\n\nboth : T -> <Panic> Int\nboth t =\n  let u = t\n  match (t, u) with\n    | (A a, A b) -> a + b\n    | (B a, _) -> a\n    | _ -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (both (A 2)))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "both"), @r#"
    fn both(t.0: obj) -> int {
      switch t.0 T { #0(a.1: int) -> b1, #1(a.2: int) -> b2 }
    b1:
      switch t.0 T { #0(b.3: int) -> b3, _ -> b4 }
    b2:
      return a.2
    b3:
      let t.4: int = extern "core.Prelude.Num Int.+"(a.1, b.3)
      return t.4
    b4:
      return 0
    }
    "#);
}

#[test]
fn a_long_chain_of_guarded_catch_alls_is_emitted_without_deep_recursion() {
    // ガードの節点の鎖はループで出すので、腕の数だけRustのスタックを使わない。どの節点も`switch`を1つ出す
    const COUNT: usize = 4_000;
    let mut text = String::from("f : Int -> <Panic> Int\nf n = match n with\n");
    for i in 0..COUNT {
        text.push_str(&format!("  | m when m == {i} -> {i}\n"));
    }
    text.push_str("  | _ -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f 7))");
    let program = eml_test_support::core_until(text.as_str(), Pass::Translate);
    let f = program
        .functions
        .iter()
        .find(|function| function.name == "f")
        .expect("f");
    let switches = f
        .blocks
        .iter()
        .filter(|block| matches!(block.term.kind, eml_core_ir::TermKind::Switch { .. }))
        .count();
    assert_eq!(switches, COUNT);
}

/// パッケージ`a`のモジュールの関数の名前は、`a`を根にしても依存にしても同じである。名前は鍵だけで決まり、キーにも
/// どれが根かにも依らない (docs/spec/modules.mdの「パッケージ」)。`a`はキー`q`で`c`のクラスに届く。instanceの
/// メソッドの名前はクラスを`c`の正式な名前で書き、キーでは綴らない。名前はtranslateで決まるので、その直後を比べる。
#[test]
fn a_package_has_the_same_function_names_as_the_root_and_as_a_dependency() {
    let vec = "import q.Cls\n\npub data Vec = | V Int | E\n\npub len : Vec -> Int\nlen v = match v with\n  | V n -> n\n  | E -> 0\n\npub twice : (x -> x) -> x -> x\ntwice f x = f (f x)\n\npub wrap : (Int -> Vec) -> Int -> Vec\nwrap f n = f n\n\ninstance Cls.Size Vec where\n  size v = len v\n\npub measure : Vec -> Int\nmeasure v = Cls.size v\n";
    let cls = "pub class Size t where\n  size : t -> Int\n";
    let body = "main : Unit -> <IO> Unit\nmain () = println (show (Vec.measure (Vec.twice (fn v -> v) (Vec.wrap Vec.V 1))))\n";
    let dependency = |key: &str, index| eml_hir::Dependency {
        key: key.to_string(),
        package: eml_hir::PackageId::new(index),
    };
    let package = |name: Option<&str>, deps| eml_hir::Package {
        name: name.map(str::to_string),
        shown: String::new(),
        deps,
        unsafe_ok: false,
    };
    let names =
        |entry: &str, packages: &eml_hir::Packages, files: &[(eml_hir::PackageId, &str, &str)]| {
            let program = eml_test_support::core_until(
                eml_test_support::with_packages(entry, packages, files),
                Pass::Translate,
            );
            let mut names: Vec<String> = program
                .functions
                .iter()
                .map(|function| function.name.clone())
                .filter(|name| name.contains("a.Base.Vec"))
                .collect();
            names.sort();
            names
        };
    let as_root = names(
        &format!("import Base.Vec\n\n{body}"),
        &eml_hir::Packages::new(
            vec![
                package(Some("a"), vec![dependency("q", 1)]),
                package(Some("c"), Vec::new()),
            ],
            Vec::new(),
        )
        .unwrap(),
        &[
            (eml_hir::PackageId::ROOT, "Base/Vec.em", vec),
            (eml_hir::PackageId::new(1), "Cls.em", cls),
        ],
    );
    let as_dependency = names(
        &format!("import k.Base.Vec\n\n{body}"),
        &eml_hir::Packages::new(
            vec![
                package(None, vec![dependency("k", 1)]),
                package(Some("a"), vec![dependency("q", 2)]),
                package(Some("c"), Vec::new()),
            ],
            Vec::new(),
        )
        .unwrap(),
        &[
            (eml_hir::PackageId::new(1), "Base/Vec.em", vec),
            (eml_hir::PackageId::new(2), "Cls.em", cls),
        ],
    );
    assert_eq!(as_root, as_dependency);
    insta::assert_debug_snapshot!(as_root, @r#"
    [
        "$con$a.Base.Vec.V",
        "a.Base.Vec.c.Cls.Size a.Base.Vec.Vec.size",
        "a.Base.Vec.len",
        "a.Base.Vec.measure",
        "a.Base.Vec.twice@[a.Base.Vec.Vec]",
        "a.Base.Vec.wrap",
    ]
    "#);
}

/// instanceのメソッドの名前は、読み込んだプログラムのほかの部分に依らない。根が同じ名前の型`Vec`を定義して表示名の
/// 修飾が変わっても、`a`のinstanceのメソッドの名前は変わらない (docs/spec/core-ir.mdの「メソッドの解決」)。
#[test]
fn an_instance_method_name_does_not_depend_on_the_rest_of_the_program() {
    let vec = "pub data Vec = | V Int\n\ninstance Show Vec where\n  show _ = \"v\"\n";
    let packages = eml_hir::Packages::new(
        vec![
            eml_hir::Package {
                name: None,
                shown: String::new(),
                deps: vec![eml_hir::Dependency {
                    key: "k".to_string(),
                    package: eml_hir::PackageId::new(1),
                }],
                unsafe_ok: false,
            },
            eml_hir::Package {
                name: Some("a".to_string()),
                shown: "a/".to_string(),
                deps: Vec::new(),
                unsafe_ok: false,
            },
        ],
        Vec::new(),
    )
    .unwrap();
    let files = [(eml_hir::PackageId::new(1), "Base/Vec.em", vec)];
    let names = |entry: &str| {
        let program = eml_test_support::core_until(
            eml_test_support::with_packages(entry, &packages, &files),
            Pass::Translate,
        );
        let mut names: Vec<String> = program
            .functions
            .iter()
            .map(|function| function.name.clone())
            .filter(|name| name.starts_with("a.Base.Vec."))
            .collect();
        names.sort();
        names
    };
    let main = "main : Unit -> <IO> Unit\nmain () = println (show (Vec.V 1))\n";
    let alone = names(&format!("import k.Base.Vec\n\n{main}"));
    let shadowed = names(&format!("import k.Base.Vec\n\ndata Vec = | R\n\n{main}"));
    assert_eq!(alone, shadowed);
    insta::assert_debug_snapshot!(alone, @r#"
    [
        "a.Base.Vec.Show a.Base.Vec.Vec.show",
    ]
    "#);
}

#[test]
fn a_wildcard_row_enters_every_case_and_the_default() {
    // 最初の欄がワイルドカードの行は、`A`と`B`の場合にも`default`にも入る。行を写さずに共有しても、どの場合でも
    // 同じ行列になる (docs/spec/core-ir.mdの「変換の規則」)
    let text = "data T = | A Int | B Int | C\n\nf : T -> Int -> Int\nf t n = match (t, n) with\n  | (A x, 0) -> x\n  | (B y, 1) -> y\n  | (_, k) -> k\n\nmain : Unit -> <IO> Unit\nmain () = println (show (f C 2))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @"
    fn f(t.0: tobj, n.1: int) -> int {
      switch t.0 T { #0(x.2: int) -> b1, #1(y.3: int) -> b2, _ -> b3 }
    b1:
      switch n.1 { 0 -> b4, _ -> b5 }
    b2:
      switch n.1 { 1 -> b6, _ -> b7 }
    b3:
      return n.1
    b4:
      return x.2
    b5:
      return n.1
    b6:
      return y.3
    b7:
      return n.1
    }
    ");
}

#[test]
fn an_or_pattern_inside_a_specialized_column_splits_its_row() {
    // `Some`で特殊化した欄のorパターンは、その欄を選んだ所で選択肢ごとの行に開く
    let text = "f : Option (Option Int) -> Int\nf o = match o with\n  | Some (Some 1 | None) -> 1\n  | Some (Some k) -> k\n  | None -> 0\n\nmain : Unit -> <IO> Unit\nmain () = println (show (f None))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @"
    fn f(o.0: tobj) -> int {
      switch o.0 core.Prelude.Option { #0 -> b1, #1(x.1: tobj) -> b2 }
    b1:
      return 0
    b2:
      switch x.1 core.Prelude.Option { #0 -> b3, #1(k.2: int) -> b4 }
    b3:
      jump b7()
    b4:
      switch k.2 { 1 -> b5, _ -> b6 }
    b5:
      jump b7()
    b6:
      return k.2
    b7:
      return 1
    }
    ");
}

#[test]
fn a_column_that_is_never_chosen_binds_its_names_at_the_leaf() {
    // 1つ目と3つ目の欄は値を調べないので選ばれず、その名前は葉で欄の出現に結ぶ
    let text = "f : (Int, Bool, Int) -> <Panic> Int\nf t = match t with\n  | (a, True, c) -> a + c\n  | (a, False, _) -> a\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f (1, True, 2)))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @r#"
    fn f(t.0: (,,){int, enum, int}) -> int {
      unpack t.0 (,,) #0(a.1: int, x.2: enum, c.3: int)
      switch x.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      return a.1
    b2:
      let t.4: int = extern "core.Prelude.Num Int.+"(a.1, c.3)
      return t.4
    }
    "#);
}

#[test]
fn a_chain_of_guards_inside_a_case() {
    // `Some`の場合の中で、ガードの節点が順に続き、最後の偽の辺は下の行の決定木へ進む
    let text = "f : Option Int -> <Panic> Int\nf o = match o with\n  | Some n when n > 10 -> 1\n  | Some n when n > 5 -> 2\n  | Some n when n > 0 -> 3\n  | _ -> 0\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (f (Some 7)))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @"
    fn f(o.0: tobj) -> int {
      switch o.0 core.Prelude.Option { #1(n.1: int) -> b1, _ -> b2 }
    b1:
      let c.2: enum = call f$guard0(n.1)
      switch c.2 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b2:
      jump b9()
    b3:
      let c.3: enum = call f$guard1(n.1)
      switch c.3 core.Prelude.Bool { #0 -> b5, #1 -> b6 }
    b4:
      return 1
    b5:
      let c.4: enum = call f$guard2(n.1)
      switch c.4 core.Prelude.Bool { #0 -> b7, #1 -> b8 }
    b6:
      return 2
    b7:
      jump b9()
    b8:
      return 3
    b9:
      return 0
    }
    ");
}

#[test]
fn a_switch_follows_the_specialization_of_a_known_constructor() {
    // タプルのリテラルは頭の分かる出現なので、その場で特殊化する。分からない1つ目の要素は`switch`で調べ、分かる
    // 2つ目の要素は調べずに場合を選ぶ
    let text = "f : Option Int -> Int\nf o = match (o, 1) with\n  | (Some k, 1) -> k\n  | (None, _) -> 0\n  | _ -> 2\n\nmain : Unit -> <IO> Unit\nmain () = println (show (f None))";
    insta::assert_snapshot!(function(&core_text(text, Pass::Translate), "f"), @"
    fn f(o.0: tobj) -> int {
      switch o.0 core.Prelude.Option { #0 -> b1, #1(k.1: int) -> b2 }
    b1:
      return 0
    b2:
      return k.1
    }
    ");
}
