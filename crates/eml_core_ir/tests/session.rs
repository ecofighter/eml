//! REPL の入力の変換 (docs/spec/object-model.md の「セッションの根」)。

use crate::common::{function, session_core_text, session_lir, session_lir_text};
use eml_core_ir::Pass;

#[test]
fn a_let_input_puts_its_value_in_a_root() {
    insta::assert_snapshot!(session_core_text(&["let x = 41"], Pass::Translate), @"
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    entry entry$input$1
    fn input$1(p.0: unit) -> int {
      return 41
    }
    fn entry$input$1() -> unit {
      let t.0: int = call input$1(())
      let u.1: unit = prim root_set[1](t.0)
      return u.1
    }
    ");
}

#[test]
fn a_binding_is_read_from_its_root_and_the_result_is_returned_as_text() {
    // 根は `tobj` なので、型の Repr への変換は box の挿入が入れる。`Show` を書いた型の値は Prelude の `show` で文字列に
    // し、書くのは `Repl` である
    insta::assert_snapshot!(session_core_text(&["let x = 41", "x + 1"], Pass::Translate), @r#"
    effect core.Prelude.Panic { never panicked(obj) -> never }
    effect std.Prelude.IO { never io_failed(enum, obj) -> never }
    entry entry$input$2
    fn input$2(p.0: unit) -> int {
      let r.1: int = prim root_get[1]()
      let t.2: int = extern "core.Prelude.Num Int.+"(r.1, 1)
      return t.2
    }
    fn entry$input$2() -> obj {
      let t.0: int = call input$2(())
      let s.1: obj = extern "core.Prelude.Show Int.show"(t.0)
      return s.1
    }
    "#);
}

#[test]
fn roots_are_boxed_and_unboxed_after_the_lir_passes() {
    let stored = session_lir_text(&["let x = 41"]);
    insta::assert_snapshot!(function(&stored, "entry$input$1"), @"
    fn entry$input$1() -> unit {
      let b.2: tobj = box 41
      let u.1: unit = prim root_set[1](b.2)
      return u.1
    }
    ");
    let read = session_lir_text(&["let x = 41", "x + 1"]);
    insta::assert_snapshot!(function(&read, "entry$input$2"), @r#"
    fn entry$input$2() -> obj {
      let r.4: tobj = prim root_get[1]()
      let r.2: int = unbox r.4
      decref r.4
      let t.3: int = extern "core.Prelude.Num Int.+"(r.2, 1)
      let s.1: obj = extern "core.Prelude.Show Int.show"(t.3)
      return s.1
    }
    "#);
}

#[test]
fn a_function_definition_reads_a_binding_from_its_root() {
    let shown = session_core_text(
        &[
            "let base = 10",
            "f : Int -> <Panic> Int\nf n = n + base",
            "f 1",
        ],
        Pass::Translate,
    );
    insta::assert_snapshot!(function(&shown, "f"), @r#"
    fn f(n.0: int) -> int {
      let r.1: int = prim root_get[1]()
      let t.2: int = extern "core.Prelude.Num Int.+"(n.0, r.1)
      return t.2
    }
    "#);
}

#[test]
fn a_function_input_is_called_and_returns_fn() {
    let shown = session_core_text(&["fn x -> x + 1"], Pass::Translate);
    insta::assert_snapshot!(function(&shown, "entry$input$1"), @r#"
    fn entry$input$1() -> obj {
      let t.0: tobj = call input$1(())
      let s.1: obj = const "<fn>"
      return s.1
    }
    "#);
}

#[test]
fn a_structural_input_calls_its_display_function() {
    let shown = session_core_text(
        &["data B = | B (Int -> Int) Int", "B (fn x -> x) (-3)"],
        Pass::Translate,
    );
    insta::assert_snapshot!(function(&shown, "entry$input$2"), @r#"
    fn entry$input$2() -> obj {
      let t.0: B{tobj, int} = call input$2(())
      let s.1: obj = const ""
      let r.2: obj = call display$2$0(s.1, 300, 0, 0, t.0)
      unpack r.2 (,) #0(s.3: obj, n.4: int)
      return s.3
    }
    "#);
    insta::assert_snapshot!(function(&shown, "display$2$0"), @r#"
    fn display$2$0(acc.0: obj, budget.1: int, depth.2: int, prec.3: int, x.4: B{tobj, int}) -> obj {
      let c.5: enum = extern "core.Prelude.Eq Int.=="(budget.1, 0)
      switch c.5 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let n.9: int = extern "core.Prelude.Num Int.-"(budget.1, 1)
      let c.10: enum = extern "core.Prelude.Ord Int.>="(depth.2, 100)
      switch c.10 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b2:
      let s.6: obj = const "..."
      let s.7: obj = extern core.Prelude.++(acc.0, s.6)
      let r.8: obj = con (,) #0(s.7, budget.1)
      return r.8
    b3:
      let n.14: int = extern "core.Prelude.Num Int.+"(depth.2, 1)
      unpack x.4 B #0(a.15: tobj, a.16: int)
      let c.17: enum = extern "core.Prelude.Ord Int.>"(prec.3, 10)
      switch c.17 core.Prelude.Bool { #0 -> b5, #1 -> b6 }
    b4:
      let s.11: obj = const "..."
      let s.12: obj = extern core.Prelude.++(acc.0, s.11)
      let r.13: obj = con (,) #0(s.12, n.9)
      return r.13
    b5:
      jump b7(acc.0)
    b6:
      let s.18: obj = const "("
      let s.19: obj = extern core.Prelude.++(acc.0, s.18)
      jump b7(s.19)
    b7(acc.20: obj):
      let s.21: obj = const "B"
      let s.22: obj = extern core.Prelude.++(acc.20, s.21)
      let s.23: obj = const " "
      let s.24: obj = extern core.Prelude.++(s.22, s.23)
      let c.25: enum = extern "core.Prelude.Eq Int.=="(n.9, 0)
      switch c.25 core.Prelude.Bool { #0 -> b8, #1 -> b9 }
    b8:
      let n.28: int = extern "core.Prelude.Num Int.-"(n.9, 1)
      let c.29: enum = extern "core.Prelude.Ord Int.>="(n.14, 100)
      switch c.29 core.Prelude.Bool { #0 -> b10, #1 -> b11 }
    b9:
      let s.26: obj = const "..."
      let s.27: obj = extern core.Prelude.++(s.24, s.26)
      jump b12(s.27, n.9)
    b10:
      let s.32: obj = const "<fn>"
      let s.33: obj = extern core.Prelude.++(s.24, s.32)
      jump b12(s.33, n.28)
    b11:
      let s.30: obj = const "..."
      let s.31: obj = extern core.Prelude.++(s.24, s.30)
      jump b12(s.31, n.28)
    b12(acc.34: obj, budget.35: int):
      let s.36: obj = const " "
      let s.37: obj = extern core.Prelude.++(acc.34, s.36)
      let c.38: enum = extern "core.Prelude.Eq Int.=="(budget.35, 0)
      switch c.38 core.Prelude.Bool { #0 -> b13, #1 -> b14 }
    b13:
      let n.41: int = extern "core.Prelude.Num Int.-"(budget.35, 1)
      let c.42: enum = extern "core.Prelude.Ord Int.>="(n.14, 100)
      switch c.42 core.Prelude.Bool { #0 -> b15, #1 -> b16 }
    b14:
      let s.39: obj = const "..."
      let s.40: obj = extern core.Prelude.++(s.37, s.39)
      jump b17(s.40, budget.35)
    b15:
      let t.45: obj = call "core.Prelude.Show Int.show_prec"(11, a.16)
      let s.46: obj = extern core.Prelude.++(s.37, t.45)
      jump b17(s.46, n.41)
    b16:
      let s.43: obj = const "..."
      let s.44: obj = extern core.Prelude.++(s.37, s.43)
      jump b17(s.44, n.41)
    b17(acc.47: obj, budget.48: int):
      switch c.17 core.Prelude.Bool { #0 -> b18, #1 -> b19 }
    b18:
      jump b20(acc.47)
    b19:
      let s.49: obj = const ")"
      let s.50: obj = extern core.Prelude.++(acc.47, s.49)
      jump b20(s.50)
    b20(acc.51: obj):
      let r.52: obj = con (,) #0(acc.51, budget.48)
      return r.52
    }
    "#);
}

/// リストの背骨は補助の関数 `display$N$k$rest` がたどる。自分を末尾で呼ぶので、縮約が末尾呼び出しにし、長いリストでも
/// スタックが伸びない (docs/spec/core-ir.md の「表示関数」)。
#[test]
fn a_list_display_walks_its_spine_in_a_tail_calling_helper() {
    let lowered = session_lir_text(&["[fn x -> x + 1]"]);
    let main = function(&lowered, "display$1$0");
    assert!(main.contains("tail call display$1$0$rest("), "{main}");
    let rest = function(&lowered, "display$1$0$rest");
    assert!(rest.contains("tail call display$1$0$rest("), "{rest}");
}

#[test]
fn a_unit_result_is_returned_without_printing() {
    let shown = session_core_text(&["println \"hi\""], Pass::Translate);
    insta::assert_snapshot!(function(&shown, "entry$input$1"), @"
    fn entry$input$1() -> unit {
      let t.0: unit = call input$1(())
      return t.0
    }
    ");
}

#[test]
fn the_display_calls_the_prelude_show_even_when_shadowed() {
    let shown = session_core_text(
        &["show : Int -> String\nshow n = \"mine\"", "41"],
        Pass::Translate,
    );
    insta::assert_snapshot!(function(&shown, "entry$input$2"), @r#"
    fn entry$input$2() -> obj {
      let t.0: int = call input$2(())
      let s.1: obj = extern "core.Prelude.Show Int.show"(t.0)
      return s.1
    }
    "#);
}

#[test]
fn a_redefined_function_is_named_after_its_input_and_old_callers_keep_the_old_one() {
    // 前のバージョンの名前は後の入力で変わらない。`g` は入力 2 の時点の `f` を呼び続ける
    let shown = session_core_text(
        &[
            "f : Int -> <Panic> Int\nf n = n",
            "g : Int -> <Panic> Int\ng n = f n",
            "f : Int -> <Panic> Int\nf n = n + 1",
            "g (f 1)",
        ],
        Pass::Translate,
    );
    insta::assert_snapshot!(function(&shown, "g"), @r"
    fn g(n.0: int) -> int {
      let t.1: int = call f(n.0)
      return t.1
    }
    ");
    insta::assert_snapshot!(function(&shown, "f#3"), @r#"
    fn "f#3"(n.0: int) -> int {
      let t.1: int = extern "core.Prelude.Num Int.+"(n.0, 1)
      return t.1
    }
    "#);
}

#[test]
fn a_redefined_effect_gets_its_own_name_and_number() {
    // 名前で照らす追記がエフェクトを名前で引くので、定義し直したエフェクトは別の名前でなければならない
    let shown = session_core_text(
        &[
            "effect Ask where\n  ask : Unit -> Int",
            "effect Ask where\n  ask : Unit -> Int",
            "handle ask () with\n  | ctl ask () k -> k 1\n  | return r -> r",
        ],
        Pass::Translate,
    );
    assert!(shown.contains("effect Ask { ask(unit) -> int }"), "{shown}");
    // エフェクトと配置の名前は `#` を含んでも1つの語として読み直せるので、関数の名前と違って引用符で囲まない
    assert!(
        shown.contains("effect Ask#2 { ask(unit) -> int }"),
        "{shown}"
    );
    assert!(shown.contains("handle Ask#2("), "{shown}");
    // Perceus の後の LIR も読み直せる (`session_lir_text` が確かめる)
    let lowered = session_lir_text(&[
        "effect Ask where\n  ask : Unit -> Int",
        "effect Ask where\n  ask : Unit -> Int",
        "handle ask () with\n  | ctl ask () k -> k 1\n  | return r -> r",
    ]);
    assert!(lowered.contains("Ask#2"), "{lowered}");
}

#[test]
fn derived_functions_of_a_redefined_type_are_told_apart() {
    // 導出した関数の名前は、型のバージョンを持つ。持たないと、2つの `C` の `show` が同じ名前になる
    let shown = session_core_text(
        &[
            "data C = | A deriving (Show)",
            "let a = A",
            "data C = | B deriving (Show)",
            "show (a, B)",
        ],
        Pass::Translate,
    );
    assert!(shown.contains("fn \"Show C.show_prec\"("), "{shown}");
    assert!(shown.contains("fn \"Show C#3.show_prec\"("), "{shown}");
    assert!(shown.contains("layout C { A }"), "{shown}");
    assert!(shown.contains("layout C#3 { B }"), "{shown}");
}

#[test]
fn instance_names_carry_the_version_of_their_type_arguments() {
    // instance の名前の型は中段の名前で書くので、定義し直した型の instance は別の名前になる。Prelude と同じ名前の型は
    // `Main.` で修飾する
    let shown = session_core_text(
        &[
            "data C = | A",
            "id : a -> a\nid x = x",
            "let a = A",
            "data C = | B",
            "data Bool = | Yes",
            "(id a, id B, id Yes)",
        ],
        Pass::Translate,
    );
    assert!(shown.contains(r#"fn "id@[C]"("#), "{shown}");
    assert!(shown.contains(r#"fn "id@[C#4]"("#), "{shown}");
    assert!(shown.contains(r#"fn "id@[Main.Bool]"("#), "{shown}");
}

#[test]
fn instance_methods_of_a_redefined_type_keep_their_names() {
    // 利用者向けの表示名は古い型を `Color#1` と書くが、中段の名前は後の入力で変わらない。古い instance のメソッドは
    // `Show Color.show` のままで、新しい型の instance のメソッドは型のバージョンを持つ
    let shown = session_core_text(
        &[
            "data Color = | Red",
            "instance Show Color where\n  show c = \"red\"",
            "let red = Red",
            "data Color = | Blue",
            "instance Show Color where\n  show c = \"blue\"",
            "(red, Blue)",
        ],
        Pass::Translate,
    );
    assert!(shown.contains(r#"fn "Show Color.show"("#), "{shown}");
    assert!(shown.contains(r#"fn "Show Color#4.show"("#), "{shown}");
}

/// 表示関数の名前の一覧。`display$N$k$rest` は数えない。
fn displays(shown: &str) -> Vec<&str> {
    shown
        .lines()
        .filter_map(|line| line.strip_prefix("fn "))
        .map(|rest| &rest[..rest.find('(').expect("a function header")])
        .filter(|name| name.starts_with("display$") && !name.ends_with("$rest"))
        .collect()
}

/// 表示関数の名前は入力の番号と見つけた順の番号から作る。型の表示から作らないので、型が長くても名前は短い
/// (docs/spec/core-ir.md の「表示関数」)。
#[test]
fn display_functions_are_named_after_their_input() {
    let shown = session_core_text(
        &["let n = 1", "(n, fn x -> x + 1, [(n, n)])"],
        Pass::Translate,
    );
    assert_eq!(
        displays(&shown),
        ["display$2$0", "display$2$1", "display$2$2"]
    );
}

/// 入れ子の型は段ごとに新しい型をたどる。表示関数は段の上限 (100) と数の上限 (1000) で止まる。
#[test]
fn nested_types_are_cut_by_depth_and_by_count() {
    let shown = session_core_text(
        &[
            "data Nest a = | NNil | NCons a (Nest (a, a))",
            "NCons (fn x -> x + 1) NNil",
        ],
        Pass::Translate,
    );
    // 段 0 から 99 の `Nest` と、段 2 から 99 のタプル
    assert_eq!(displays(&shown).len(), 198);
    let shown = session_core_text(
        &[
            "data W a = | WNil | W a (W (a, Int)) (W (a, Bool))",
            "W (fn x -> x + 1) WNil WNil",
        ],
        Pass::Translate,
    );
    let names = displays(&shown);
    assert_eq!(names.len(), 1000);
    assert_eq!(names.last(), Some(&"display$2$999"));
}

/// 文脈が型引数で解けない instance は使わず、構造で書く。instance のメソッドは作らない
/// (docs/spec/core-ir.md の「表示関数」)。
#[test]
fn an_instance_whose_context_fails_is_not_used() {
    let shown = session_core_text(
        &[
            "data Box a = | Box a",
            "instance Show a => Show (Box a) where\n  show (Box x) = show x",
            "Box (fn x -> x + 1)",
        ],
        Pass::Translate,
    );
    assert_eq!(displays(&shown), ["display$3$0"]);
    assert!(!shown.contains("Show Box.show"), "{shown}");
}

/// 変換が作るエントリの関数の名前は、`eml_lir::entry_function`が読む形である。名前の規則と、それを作る変換とHIRの
/// 入力の名前が食い違えば、ネイティブのコードはエントリの関数の入口でも失敗を起こしうる形になり、verifierの規則は
/// 何も確かめなくなる (docs/spec/lir.mdの「verifier」、docs/spec/native.mdの「安全点」)。
#[test]
fn the_entry_function_has_the_name_the_lir_reads() {
    let entry =
        |program: &eml_lir::Program| program.functions[program.entry.0 as usize].name.clone();
    let main = eml_test_support::lir("main : Unit -> <IO> Unit\nmain () = println \"main\"");
    let input = session_lir(&["let x = 41", "x + 1"]);
    for name in [entry(&main), entry(&input)] {
        assert!(eml_lir::entry_function(&name), "{name}");
    }
    assert_eq!(
        [entry(&main), entry(&input)],
        ["entry$main", "entry$input$2"]
    );
}

/// rowに`Async`を持つ入力は、`main`と同じく始めの関数`root$input$N`とエントリに分かれる。始めの関数が入力の関数を
/// `std.Async.bottom`の閉包に包んで根の`Task`を返し、エントリはその`Task`を1つの引数に受けて結果を取り、値を書いた
/// 文字列を返す (docs/spec/core-ir.mdの「REPLの入力」)。
#[test]
fn an_async_input_has_a_root_start_and_a_one_parameter_entry() {
    let inputs = [
        "import std.Async",
        "Async.await (Async.start (fn () -> 41)) + 1",
    ];
    let shown = session_core_text(&inputs, Pass::Translate);
    insta::assert_snapshot!(function(&shown, "root$input$2"), @r#"
    fn root$input$2() -> obj lin {
      let c.0: tobj = closure "std.Async.bottom@[Int]"(&input$2)
      let t.1: obj lin = extern std.Async.root_start(c.0)
      return t.1
    }
    "#);
    insta::assert_snapshot!(function(&shown, "entry$input$2"), @r#"
    fn entry$input$2(t.0: obj lin) -> obj {
      let t.1: int = extern std.Async.root_result(t.0)
      let s.2: obj = extern "core.Prelude.Show Int.show"(t.1)
      return s.2
    }
    "#);
    let lowered = session_lir(&inputs);
    let root = lowered.root.expect("an async input has a start function");
    let (root, entry) = (lowered.function(root), lowered.function(lowered.entry));
    assert_eq!(
        (root.name.as_str(), entry.name.as_str()),
        ("root$input$2", "entry$input$2")
    );
    assert_eq!((root.params().len(), entry.params().len()), (0, 1));
}
