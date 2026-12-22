//! translateが付ける出どころと、本体を別の関数へ写すパスがスコープを継ぐこと (docs/spec/core-ir.mdの「位置」、
//! docs/spec/lir.mdの「出どころ」)。

use eml_core_ir::text::{read, write};
use eml_core_ir::{Pass, Program, verify_placed, verify_translated};
use eml_lir::origins::{At, Scope, ScopeId, SourceKind};

use crate::common::{
    core_text_with_origins, core_text_with_origins_until, function, lir_text_with_origins_until,
    session_lir,
};

/// 関数`name`の、根から展開の地点をたどったソースの種類の並び。文ごとに、内側から順に並べる。
fn frames(program: &Program, name: &str) -> Vec<Vec<String>> {
    let function = program
        .functions
        .iter()
        .find(|function| function.name == name)
        .unwrap_or_else(|| panic!("no `{name}`"));
    let chain = |mut at: At| {
        let mut frames = Vec::new();
        loop {
            let Scope { source, parent } = function.scopes[at.scope.0 as usize];
            let source = &program.sources[source.0 as usize];
            let position = at
                .loc
                .map_or_else(String::new, |loc| format!(" {}:{}", loc.line, loc.column));
            frames.push(format!("{:?} {}{position}", source.kind, source.name));
            match parent {
                Some(parent) => at = parent,
                None => return frames,
            }
        }
    };
    function.ats().map(chain).collect()
}

#[test]
fn translate_gives_every_user_statement_a_position() {
    let text = "\
data Shape =
  | Circle Int
  | Square Int

effect Ask where
  ask : Unit -> Int

area : Shape -> <Panic> Int
area s =
  match s with
    | Circle r -> r * 3
    | Square w -> w * w

main : Unit -> <IO, Panic> Unit
main () =
  let go n = n + 1
  let f = fn x -> go x
  let n =
    handle f (ask ()) with
      | ctl ask () k -> k (area (Circle 2))
      | return x -> x + 1
  println (show n)";
    let shown = core_text_with_origins(text);
    let names = [
        "area",
        "main",
        "main$let$go",
        "main$lambda0",
        "main$handle0",
        "main$handle0$ask",
        "main$handle0$return",
    ];
    let picked: Vec<String> = names.iter().map(|name| function(&shown, name)).collect();
    insta::assert_snapshot!(picked.concat(), @r#"
    fn area(s.0: obj) -> int {
      scope s0: function "area" @"test.em":9:6..12:24
      switch s.0 Shape { #0(r.1: int) -> b1, #1(w.2: int) -> b2 } @"test.em":10:3
    b1:
      let t.3: int = extern "core.Prelude.Num Int.*"(r.1, 3) @"test.em":11:21
      return t.3 @"test.em":11:19
    b2:
      let t.4: int = extern "core.Prelude.Num Int.*"(w.2, w.2) @"test.em":12:21
      return t.4 @"test.em":12:19
    }
    fn main(p.0: unit) -> unit {
      scope s0: function "main" @"test.em":15:6..22:19
      let c.1: tobj = closure main$handle0(&main$lambda0) @"test.em":19:5
      let t.2: int = handle Ask((), c.1) { ask: &main$handle0$ask } return &main$handle0$return @"test.em":19:5
      let t.3: obj = extern "core.Prelude.Show Int.show"(t.2) @"test.em":22:12
      let t.4: unit = extern std.Prelude.println(t.3) @"test.em":22:3
      return t.4 @"test.em":22:3
    }
    fn main$let$go(n.0: int) -> int {
      scope s0: local "go" "main" @"test.em":16:3..16:19
      let t.1: int = extern "core.Prelude.Num Int.+"(n.0, 1) @"test.em":16:16
      return t.1 @"test.em":16:14
    }
    internal uniform from 0 fn main$lambda0(x.0: int) -> int {
      scope s0: lambda "main" @"test.em":17:11..17:23
      let t.1: int = call main$let$go(x.0) @"test.em":17:19
      return t.1 @"test.em":17:19
    }
    internal yields uniform from 1 fn main$handle0(f.0: tobj, p.1: unit) -> int {
      scope s0: handle "main" @"test.em":19:12..19:22
      let t.2: int = perform Ask.ask(()) @"test.em":19:15
      let t.3: int = apply f.0(t.2) @"test.em":19:12
      return t.3 @"test.em":19:12
    }
    internal uniform from 0 fn main$handle0$ask(p.0: unit, k.1: tobj lin, p.2: unit) -> int {
      scope s0: clause "Ask.ask" "main" @"test.em":20:7..20:44
      let d.3: obj = con Shape #0(2) @"test.em":20:34
      let t.4: int = call area(d.3) @"test.em":20:28
      let t.5: int = resume k.1(t.4, ()) @"test.em":20:25
      return t.5 @"test.em":20:25
    }
    internal uniform from 0 fn main$handle0$return(x.0: int, p.1: unit) -> int {
      scope s0: return "main" @"test.em":21:7..21:26
      let t.2: int = extern "core.Prelude.Num Int.+"(x.0, 1) @"test.em":21:23
      return t.2 @"test.em":21:21
    }
    "#);
}

#[test]
fn a_split_unpack_has_the_position_of_the_update() {
    // 分けた`unpack`はフィールドの式の間に置くが、更新が自分のために作る文なので更新の式の位置を持つ
    let text = "\
data S = | S { items : List Int, log : List Int, name : String, n : Int, a : Int, b : Int, c : Int }

f : S -> Int -> <Panic> S
f s x =
  { s | n = s.n + 1,
        items = x :: s.items }

main : Unit -> <IO, Panic> Unit
main () = drop (f (S { items = [], log = [], name = \"x\", n = 0, a = 0, b = 0, c = 0 }) 1)";
    insta::assert_snapshot!(function(&core_text_with_origins(text), "f"), @r#"
    fn f(s.0: obj, x.1: int) -> obj {
      scope s0: function "f" @"test.em":4:3..6:31
      unpack s.0 S #0(f.2: tobj, f.3: tobj, f.4: obj, f.5: int, f.6: int, f.7: int, f.8: int) @"test.em":5:13
      let t.9: int = extern "core.Prelude.Num Int.+"(f.5, 1) @"test.em":5:17
      unpack s.0 S #0(f.10: tobj, f.11: tobj, f.12: obj, f.13: int, f.14: int, f.15: int, f.16: int) @"test.em":5:3
      let d.17: tobj = con core.Prelude.List #1(x.1, f.10) @"test.em":6:17
      let d.18: obj = con S #0(d.17, f.11, f.12, t.9, f.14, f.15, f.16) @"test.em":5:3
      return d.18 @"test.em":5:3
    }
    "#);
}

#[test]
fn generated_functions_are_unplaced() {
    let text = "\
data Color =
  | Red
  | Green
  deriving (Eq)

effect Ask where
  ask : Unit -> Int

apply : (a -> <e> b) -> a -> <e> b
apply f x = f x

asker : Unit -> <Ask> Int
asker () =
  apply ask ()

main : Unit -> <IO, Panic> Unit
main () =
  apply println (show (Red == Green))
  println (show (handle asker () with | ctl ask () k -> k 1))";
    let shown = core_text_with_origins(text);
    let names = ["entry$main", "Eq Color.==", "$op$ask", "main$extern0"];
    let picked: Vec<String> = names.iter().map(|name| function(&shown, name)).collect();
    insta::assert_snapshot!(picked.concat(), @r#"
    fn entry$main() -> unit {
      let t.0: unit = call main(())
      return t.0
    }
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
    internal yields uniform from 0 fn $op$ask(p.0: unit) -> int {
      let t.1: int = perform Ask.ask(p.0)
      return t.1
    }
    internal uniform from 0 fn main$extern0(p.0: obj) -> unit {
      let t.1: unit = extern std.Prelude.println(p.0) @"test.em":18:9
      return t.1
    }
    "#);
}

#[test]
fn instances_share_one_source() {
    let text = "\
twice : (a -> <e> a) -> a -> <e> a
twice f x = f (f x)

main : Unit -> <IO, Panic> Unit
main () =
  println (twice (fn s -> s) \"a\")
  println (show (twice (fn n -> n + 1) 1))";
    let program = eml_test_support::core_until(text, Pass::Translate);
    let roots: Vec<_> = program
        .functions
        .iter()
        .filter(|function| function.name.starts_with("twice@"))
        .map(|function| function.scopes[0].source)
        .collect();
    assert_eq!(roots.len(), 2, "{roots:?}");
    assert_eq!(roots[0], roots[1]);
    let source = &program.sources[roots[0].0 as usize];
    assert_eq!(
        (source.name.as_str(), &source.kind),
        ("twice", &SourceKind::Function)
    );
}

#[test]
fn a_user_function_without_a_position_is_refused() {
    let text = "\
entry f
fn f(x.0: int) -> int {
  scope s0: function \"Main.f\" @\"main.em\":1:1..3:5
  let t.1: int = extern \"core.Prelude.Num Int.+\"(x.0, 1) @\"main.em\":2:3
  return t.1
}
";
    let program = read(text).unwrap_or_else(|error| panic!("{error}"));
    verify_translated(&program).unwrap_or_else(|error| panic!("{error}"));
    let error = verify_placed(&program).expect_err("the return has no position");
    insta::assert_snapshot!(error, @"a statement or terminator of a function with a source range has no position in `f`");
    // 範囲のないソースの関数は、位置のない文を持ってよい
    let generated =
        read(&text.replace(" @\"main.em\":1:1..3:5", "")).unwrap_or_else(|error| panic!("{error}"));
    verify_placed(&generated).unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn an_inlined_call_adds_a_scope_under_the_call() {
    let text = "\
inner : Int -> <Panic> Int
inner x = x * 3

outer : Int -> <Panic> Int
outer y = inner (y + 1) + 2

main : Unit -> <IO, Panic> Unit
main () = println (show (outer 4))";
    let program = eml_test_support::core_until(text, Pass::Optimize);
    insta::assert_snapshot!(format!("{:#?}", frames(&program, "entry$main")), @r#"
    [
        [
            "Function outer 5:20",
            "Function main 8:26",
            "Generated entry$main",
        ],
        [
            "Function inner 2:13",
            "Function outer 5:11",
            "Function main 8:26",
            "Generated entry$main",
        ],
        [
            "Function outer 5:25",
            "Function main 8:26",
            "Generated entry$main",
        ],
        [
            "Function main 8:20",
            "Generated entry$main",
        ],
        [
            "Function main 8:11",
            "Generated entry$main",
        ],
        [
            "Function main 8:11",
            "Generated entry$main",
        ],
    ]
    "#);
    let shown = core_text_with_origins_until(text, &[], Pass::Optimize);
    insta::assert_snapshot!(function(&shown, "entry$main"), @r#"
    fn entry$main() -> unit {
      scope s0: generated "entry$main"
      scope s1: function "main" @"test.em":8:6..8:35 <- @s0
      scope s2: function "outer" @"test.em":5:7..5:28 <- @"test.em":8:26 s1
      scope s3: function "inner" @"test.em":2:7..2:16 <- @"test.em":5:11 s2
      let t.1: int = extern "core.Prelude.Num Int.+"(4, 1) @"test.em":5:20 s2
      let t.2: int = extern "core.Prelude.Num Int.*"(t.1, 3) @"test.em":2:13 s3
      let t.3: int = extern "core.Prelude.Num Int.+"(t.2, 2) @"test.em":5:25 s2
      let t.4: obj = extern "core.Prelude.Show Int.show"(t.3) @"test.em":8:20 s1
      let t.5: unit = extern std.Prelude.println(t.4) @"test.em":8:11 s1
      return t.5 @"test.em":8:11 s1
    }
    "#);
}

/// 写す本体が、写す先の関数の中のラムダでも、スコープは継ぐ。ラムダの根は写す先の根と同じ番号なので、番号を
/// ずらさないとverifierには見えない。
#[test]
fn an_inlined_lambda_of_the_host_gets_its_own_scope() {
    let text = "\
apply : (Int -> <Panic> Int) -> Int -> <Panic> Int
apply f x = f x

main : Unit -> <IO, Panic> Unit
main () =
  let k = 2
  println (show (apply (fn n -> n * k) 5))";
    let program = eml_test_support::core_until(text, Pass::Optimize);
    insta::assert_snapshot!(format!("{:#?}", frames(&program, "entry$main")), @r#"
    [
        [
            "Lambda main 7:35",
            "Function apply 2:13",
            "Function main 7:18",
            "Generated entry$main",
        ],
        [
            "Function main 7:12",
            "Generated entry$main",
        ],
        [
            "Function main 7:3",
            "Generated entry$main",
        ],
        [
            "Function main 7:3",
            "Generated entry$main",
        ],
    ]
    "#);
}

#[test]
fn an_expanded_clause_is_a_scope_under_the_perform() {
    let text = "\
effect Ask where
  ask : Unit -> Int

run : (Unit -> <Ask, IO, Panic> Int) -> <IO, Panic> Int
run action =
  handle action () with
    | ctl ask () k ->
      println \"asked\"
      k 7

main : Unit -> <IO, Panic> Unit
main () = println (show (run (fn () -> ask () + 1)))";
    let program = eml_test_support::core_until(text, Pass::Optimize);
    // 節のスコープに届く文を持つ関数の、文ごとの展開の道
    let expanded: Vec<String> = program
        .functions
        .iter()
        .filter(|function| {
            frames(&program, &function.name)
                .iter()
                .flatten()
                .any(|frame| frame.starts_with("Clause"))
        })
        .map(|function| format!("{}: {:#?}", function.name, frames(&program, &function.name)))
        .collect();
    insta::assert_snapshot!(expanded.join("\n"), @r#"
    entry$main: [
        [
            "Clause(\"Ask.ask\") run 8:15",
            "Lambda main 12:40",
            "Handle run 6:10",
            "Function run 6:3",
            "Function main 12:26",
            "Generated entry$main",
        ],
        [
            "Clause(\"Ask.ask\") run 8:7",
            "Lambda main 12:40",
            "Handle run 6:10",
            "Function run 6:3",
            "Function main 12:26",
            "Generated entry$main",
        ],
        [
            "Lambda main 12:47",
            "Handle run 6:10",
            "Function run 6:3",
            "Function main 12:26",
            "Generated entry$main",
        ],
        [
            "Function main 12:20",
            "Generated entry$main",
        ],
        [
            "Function main 12:11",
            "Generated entry$main",
        ],
        [
            "Function main 12:11",
            "Generated entry$main",
        ],
    ]
    "#);
}

#[test]
fn std_sources_are_marked() {
    let text = "\
import std.List

main : Unit -> <IO, Panic> Unit
main () = println (show (List.map (fn x -> x) [Some 1]))";
    let program = eml_test_support::core_until(text, Pass::Translate);
    let std = |prefix: &str| {
        let function = program
            .functions
            .iter()
            .find(|function| function.name.starts_with(prefix))
            .unwrap_or_else(|| panic!("no `{prefix}`"));
        program.sources[function.scopes[0].source.0 as usize].std
    };
    assert_eq!(
        [
            std("std.List.map@"),
            std("core.Prelude.Show Option.show"),
            std("entry$main")
        ],
        [true, true, false]
    );
}

/// 表示関数のソースの`std`は、表示する型の宣言のモジュールで決まる。タプルはPreludeの型として扱う。
#[test]
fn display_functions_take_std_from_the_displayed_type() {
    let std = |inputs: &[&str], name: &str| {
        let program = session_lir(inputs);
        let function = program
            .functions
            .iter()
            .find(|function| function.name == name)
            .unwrap_or_else(|| panic!("no `{name}`"));
        program.sources[function.scopes[0].source.0 as usize].std
    };
    let list = ["[fn x -> x + 1]"];
    let user = ["data B = | B (Int -> Int) Int", "B (fn x -> x) 1"];
    let tuple = ["(fn x -> x + 1, 1)"];
    assert_eq!(
        [
            std(&list, "display$1$0"),
            std(&list, "display$1$0$rest"),
            std(&user, "display$2$0"),
            std(&tuple, "display$1$0"),
        ],
        [true, true, false, true]
    );
}

#[test]
fn a_user_module_named_like_a_std_one_is_not_std() {
    let entry = "\
import List
import std.List as L

main : Unit -> <IO, Panic> Unit
main () = println (show (List.twice 2 + L.length [1]))";
    let list = "pub twice : Int -> <Panic> Int\ntwice n = n * 2";
    let program = eml_test_support::core_until(
        eml_test_support::with_modules(entry, &[("List.em", list)]),
        Pass::Translate,
    );
    let std = |name: &str| {
        let function = program
            .functions
            .iter()
            .find(|function| function.name.starts_with(name))
            .unwrap_or_else(|| panic!("no `{name}`"));
        let source = &program.sources[function.scopes[0].source.0 as usize];
        (source.name.clone(), source.std)
    };
    insta::assert_snapshot!(format!("{:?}", [std("List.twice"), std("std.List.length")]), @r#"[("List.twice", false), ("std.List.length", true)]"#);
}

/// 出どころ付きの表示を読み直すと同じ表示に戻り、読み直したIRが同じ段のverifierを通る。translateの直後と最適化の
/// 後の、関数が多く、スコープを継いだプログラムで確かめる。
#[test]
fn real_programs_read_back_with_their_origins() {
    let text = "\
import std.List

effect Ask where
  ask : Unit -> Int

inner : Int -> <Panic> Int
inner x = x * 3

run : (Unit -> <Ask, Panic> Int) -> <Panic> Int
run action =
  handle action () with
    | ctl ask () k -> k 7

main : Unit -> <IO, Panic> Unit
main () =
  let ys = List.map (fn x -> inner x) [1, 2]
  println (show (run (fn () -> ask () + inner 1)))
  println (show ys)";
    for last in [Pass::Translate, Pass::Optimize] {
        let shown = core_text_with_origins_until(text, &[], last);
        let program = read(&shown).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(write(&program), shown);
        assert!(
            shown.contains("scope s1:") == (last == Pass::Optimize),
            "{shown}"
        );
    }
}

/// LIRのパスを通した後も、出どころ付きの表示は読み直すと同じ表示に戻り、読み直したLIRはその段のverifierを通る。
/// 関数が多く、インライン化したスコープを持つ実際のプログラムで、LIRのパスごとに確かめる。
#[test]
fn real_lir_reads_back_with_its_origins() {
    let text = "\
import std.List

twice : Int -> <Panic> Int
twice x = x * 2

apply : (Int -> <Panic> Int) -> Int -> <Panic> Int
apply f x = f x

main : Unit -> <IO, Panic> Unit
main () =
  let ys = List.map twice [1, 2]
  println (show (apply twice 3))
  println (show ys)";
    for last in [
        eml_lir::Pass::Boxing,
        eml_lir::Pass::Flatten,
        eml_lir::Pass::Contract,
        eml_lir::Pass::Borrow,
        eml_lir::Pass::Perceus,
        eml_lir::Pass::Reuse,
    ] {
        let shown = lir_text_with_origins_until(text, last);
        assert!(shown.contains("scope s1:"), "{shown}");
    }
}

/// 標準ライブラリの関数の複製に展開したラムダは、複製の中でラムダのスコープを持つ。複製の根は呼び出し先のソースの
/// ままである(docs/spec/core-ir.mdの「既知の閉包」)。
#[test]
fn a_lambda_inlined_into_a_std_copy_keeps_its_source() {
    let text = "\
import std.List

main : Unit -> <IO, Panic> Unit
main () = println (show (List.map (fn x -> x + 1) [1, 2]))";
    let shown = core_text_with_origins_until(text, &[], Pass::Optimize);
    insta::assert_snapshot!(function(&shown, "std.List.map@[Int, Int]$let$go{0=main$lambda0}"), @r#"
    fn "std.List.map@[Int, Int]$let$go{0=main$lambda0}"(acc.1: tobj, ys.2: tobj) -> tobj {
      scope s0: std local "go" "std.List.map" @"<std>/List.em":25:3..28:42
      scope s1: std function "std.List.reverse" @"<std>/List.em":5:9..5:33 <- @"<std>/List.em":27:16
      scope s2: lambda "main" @"test.em":4:36..4:49 <- @"<std>/List.em":28:26
      switch ys.2 core.Prelude.List { #0 -> b1, #1(x.3: int, rest.4: tobj) -> b2 } @"<std>/List.em":26:5
    b1:
      let t.9: tobj = call "std.List.reverse_onto@[Int]"(#0, acc.1) @"<std>/List.em":5:14 s1
      return t.9 @"<std>/List.em":5:14 s1
    b2:
      let t.10: int = extern "core.Prelude.Num Int.+"(x.3, 1) @"test.em":4:46 s2
      let d.7: tobj = con core.Prelude.List #1(t.10, acc.1) @"<std>/List.em":28:26
      let t.8: tobj = call "std.List.map@[Int, Int]$let$go{0=main$lambda0}"(d.7, rest.4) @"<std>/List.em":28:22
      return t.8 @"<std>/List.em":28:22
    }
    "#);
}

/// 既知の閉包についての複製も、`con`の値の形についての複製も、呼び出し先の根のソースを保つ。複製に展開した閉包の
/// 本体は、呼び出しの下のスコープを持つ(docs/spec/core-ir.mdの「複製」)。
#[test]
fn a_copy_has_the_source_of_its_callee() {
    let root = |program: &Program, name: &str| {
        let function = program
            .functions
            .iter()
            .find(|function| function.name == name)
            .unwrap_or_else(|| panic!("no `{name}`"));
        program.sources[function.scopes[0].source.0 as usize].clone()
    };
    let lambda = "\
import std.List

main : Unit -> <IO, Panic> Unit
main () = println (show (List.map (fn x -> x + 1) [1, 2]))";
    let translated = eml_test_support::core_until(lambda, Pass::Translate);
    let optimized = eml_test_support::core_until(lambda, Pass::Optimize);
    assert_eq!(
        root(&optimized, "std.List.map@[Int, Int]$let$go{0=main$lambda0}"),
        root(&translated, "std.List.map@[Int, Int]$let$go")
    );
    let con = "\
apply_n : (Int -> <Panic> Int, Int) -> Int -> <Panic> Int
apply_n (f, x) n = if n == 0 then x else apply_n (f, f x) (n - 1)

main : Unit -> <IO, Panic> Unit
main () =
  let k = 3
  println (show (apply_n ((fn y -> y + k), 1) 10))";
    let translated = eml_test_support::core_until(con, Pass::Translate);
    let optimized = eml_test_support::core_until(con, Pass::Optimize);
    let copy = "apply_n{0=(,) #0(main$lambda0/1, _)}";
    assert_eq!(root(&optimized, copy), root(&translated, "apply_n"));
    let shown = core_text_with_origins_until(con, &[], Pass::Optimize);
    insta::assert_snapshot!(function(&shown, copy), @r#"
    fn "apply_n{0=(,) #0(main$lambda0/1, _)}"(k.9: int, p.11: int, n.1: int) -> int {
      scope s0: function "apply_n" @"test.em":2:9..2:66
      scope s1: lambda "main" @"test.em":7:28..7:41 <- @"test.em":2:54
      let t.4: enum = extern "core.Prelude.Eq Int.=="(n.1, 0) @"test.em":2:25
      switch t.4 core.Prelude.Bool { #0 -> b1, #1 -> b2 } @"test.em":2:20
    b1:
      let t.12: int = extern "core.Prelude.Num Int.+"(p.11, k.9) @"test.em":7:38 s1
      let t.7: int = extern "core.Prelude.Num Int.-"(n.1, 1) @"test.em":2:62
      let t.8: int = call "apply_n{0=(,) #0(main$lambda0/1, _)}"(k.9, t.12, t.7) @"test.em":2:42
      return t.8 @"test.em":2:42
    b2:
      return p.11 @"test.em":2:35
    }
    "#);
}

/// 包む関数への`apply`を命令に戻した文は、`apply`の出どころを持つ(docs/spec/core-ir.mdの「既知の閉包」)。
#[test]
fn a_reopened_wrapper_call_keeps_the_calls_origin() {
    let text = "\
import std.List

main : Unit -> <IO, Panic> Unit
main () =
  let f = Some
  println (show (List.length [f 1]))";
    let line = |last: Pass, needle: &str| {
        let shown = core_text_with_origins_until(text, &[], last);
        shown
            .lines()
            .find(|line| line.contains(needle))
            .unwrap_or_else(|| panic!("no `{needle}` in\n{shown}"))
            .trim()
            .to_string()
    };
    let applied = line(Pass::Translate, "apply &");
    let reopened = line(Pass::Optimize, "con core.Prelude.Option");
    insta::assert_snapshot!(format!("{applied}\n{reopened}"), @r#"
    let t.1: tobj = apply &"$con$core.Prelude.Some@[Int]"(1) @"test.em":6:31
    let t.1: tobj = con core.Prelude.Option #1(1) @"test.em":6:31 s1
    "#);
}

/// 展開した本体の`return`から作る`jump`は、その`return`の出どころを、呼び出しの下のスコープで持つ
/// (docs/spec/core-ir.mdの「インライン化」)。
#[test]
fn the_jump_out_of_an_inlined_body_has_the_returns_origin() {
    let text = "\
inner : Int -> <Panic> Int
inner x = if x > 0 then x else 0 - x

outer : Int -> <Panic> Int
outer y = inner y + 1

main : Unit -> <IO, Panic> Unit
main () = println (show (outer 4))";
    let shown = core_text_with_origins_until(text, &[], Pass::Optimize);
    insta::assert_snapshot!(function(&shown, "entry$main"), @r#"
    fn entry$main() -> unit {
      scope s0: generated "entry$main"
      scope s1: function "main" @"test.em":8:6..8:35 <- @s0
      scope s2: function "outer" @"test.em":5:7..5:22 <- @"test.em":8:26 s1
      scope s3: function "inner" @"test.em":2:7..2:37 <- @"test.em":5:11 s2
      let t.1: enum = extern "core.Prelude.Ord Int.>"(4, 0) @"test.em":2:16 s3
      switch t.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 } @"test.em":2:11 s3
    b1:
      let t.2: int = extern "core.Prelude.Num Int.-"(0, 4) @"test.em":2:34 s3
      jump b3(t.2) @"test.em":2:32 s3
    b2:
      jump b3(4) @"test.em":2:25 s3
    b3(t.3: int):
      let t.4: int = extern "core.Prelude.Num Int.+"(t.3, 1) @"test.em":5:19 s2
      let t.5: obj = extern "core.Prelude.Show Int.show"(t.4) @"test.em":8:20 s1
      let t.6: unit = extern std.Prelude.println(t.5) @"test.em":8:11 s1
      return t.6 @"test.em":8:11 s1
    }
    "#);
}

/// 状態を渡す形の複製で、展開した節の`resume`から作る`jump`は、その`resume`の出どころを節のスコープで持つ
/// (docs/spec/core-ir.mdの「handler の複製」)。
#[test]
fn the_jump_that_replaces_a_resume_keeps_its_origin() {
    let text = "\
effect Ask where
  ask : Int -> Int

sum : Int -> <Ask, Panic> Int
sum n = if n == 0 then 0 else ask n + sum (n - 1)

main : Unit -> <IO, Panic> Unit
main () = println (show (handle sum 5 with | ctl ask x k -> if x > 2 then k x else k 0))";
    let shown = core_text_with_origins_until(text, &[], Pass::Optimize);
    insta::assert_snapshot!(function(&shown, "\"sum{H=main$handle0$return}\""), @r#"
    fn "sum{H=main$handle0$return}"(n.0: int) -> int {
      scope s0: function "sum" @"test.em":5:5..5:50
      scope s1: clause "Ask.ask" "main" @"test.em":8:44..8:87 <- @"test.em":5:31
      let t.1: enum = extern "core.Prelude.Eq Int.=="(n.0, 0) @"test.em":5:14
      switch t.1 core.Prelude.Bool { #0 -> b1, #1 -> b5 } @"test.em":5:9
    b1:
      let t.6: enum = extern "core.Prelude.Ord Int.>"(n.0, 2) @"test.em":8:66 s1
      switch t.6 core.Prelude.Bool { #0 -> b2, #1 -> b3 } @"test.em":8:61 s1
    b2:
      jump b4(0) @"test.em":8:84 s1
    b3:
      jump b4(n.0) @"test.em":8:75 s1
    b4(t.2: int):
      let t.3: int = extern "core.Prelude.Num Int.-"(n.0, 1) @"test.em":5:46
      let t.4: int = call "sum{H=main$handle0$return}"(t.3) @"test.em":5:39
      let t.5: int = extern "core.Prelude.Num Int.+"(t.2, t.4) @"test.em":5:37
      return t.5 @"test.em":5:31
    b5:
      return 0 @"test.em":5:24
    }
    "#);
}

/// 継続の関数`f{H}$hN`と合流のブロックの関数`f{H}$hjJ`は、`f`のソースを根に持ち、本体が届くスコープだけを持つ。
/// 切り出す前に展開した節のスコープは、ほかの続きにしか届かなければ表に残らない (docs/spec/core-ir.mdの
/// 「handler の複製」)。
#[test]
fn a_region_function_has_its_functions_source_and_only_its_scopes() {
    let text = "\
effect Walk where
  step : Int -> Unit
  never stop : Unit -> a

walk : Int -> <Walk, Panic> Unit
walk i =
  if i > 9 then stop ()
  else
    let j = if i == 4 then
        step i
        i + 1
      else
        step (0 - i)
        i + 2
    walk j

main : Unit -> <IO, Panic> Unit
main () =
  handle walk 1 with
    | fn step n -> println (show n)
    | ctl stop () -> println \"stopped\"
";
    let shown = core_text_with_origins_until(text, &[], Pass::Optimize);
    let regions: Vec<String> = shown
        .lines()
        .filter(|line| line.starts_with("fn \"") && line.contains("}$h"))
        .map(|line| function(&shown, line.split('"').nth(1).unwrap()))
        .collect();
    insta::assert_snapshot!(regions.join("\n"), @r#"
    fn "walk{H=main$handle0$return}$h2"(i.0: int, t.1: unit) -> unit {
      scope s0: function "walk" @"test.em":6:6..15:11
      let t.2: int = extern "core.Prelude.Num Int.+"(i.0, 1) @"test.em":11:11
      let t.3: unit = call "walk{H=main$handle0$return}$hj5"(t.2) @"test.em":11:9
      return t.3 @"test.em":11:9
    }

    fn "walk{H=main$handle0$return}$hj5"(t.0: int) -> unit {
      scope s0: function "walk" @"test.em":6:6..15:11
      let t.1: unit = call "walk{H=main$handle0$return}"(t.0) @"test.em":15:5
      return t.1 @"test.em":15:5
    }

    fn "walk{H=main$handle0$return}$h1"(i.0: int, t.1: unit) -> unit {
      scope s0: function "walk" @"test.em":6:6..15:11
      let t.2: int = extern "core.Prelude.Num Int.+"(i.0, 2) @"test.em":14:11
      let t.3: unit = call "walk{H=main$handle0$return}$hj5"(t.2) @"test.em":14:9
      return t.3 @"test.em":14:9
    }
    "#);
}

/// 状態を渡す形の複製で、経路の関数の複製の呼び出しが受けた組を開く`unpack`は呼び出しの出どころを持ち、`return`に
/// 代わって組を作る`con`と`return`は、もとの`return`の出どころを持つ。handleの地点で組を開く文は、handleの出どころを
/// 持つ (docs/spec/core-ir.mdの「handler の複製」)。
#[test]
fn state_threading_takes_the_origin_it_serves() {
    let text = "\
effect Count where
  bump : Unit -> Int

count : Int -> <Count, Panic> Int
count n = if n == 0 then 0 else bump () + count (n - 1)

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle count 3 from 0 with
    | fn bump () s -> (s, s + 1)
    | return x s -> x + s
  println (show r)";
    let shown = core_text_with_origins_until(text, &[], Pass::Optimize);
    insta::assert_snapshot!(
        format!(
            "{}\n{}",
            function(&shown, "entry$main"),
            function(&shown, "\"count{H=main$handle0$return}\"")
        ),
        @r#"
    fn entry$main() -> unit {
      scope s0: generated "entry$main"
      scope s1: function "main" @"test.em":8:6..12:19 <- @s0
      scope s2: handle "main" @"test.em":9:18..9:25 <- @"test.em":9:11 s1
      scope s3: return "main" @"test.em":11:5..11:26 <- @"test.em":9:11 s1
      let t.1: (,){int, int} = call "count{H=main$handle0$return}"(3, 0) @"test.em":9:18 s2
      unpack t.1 (,) #0(t.2: int, s.3: int) @"test.em":9:11 s1
      let t.4: int = extern "core.Prelude.Num Int.+"(t.2, s.3) @"test.em":11:23 s3
      let t.5: obj = extern "core.Prelude.Show Int.show"(t.4) @"test.em":12:12 s1
      let t.6: unit = extern std.Prelude.println(t.5) @"test.em":12:3 s1
      return t.6 @"test.em":12:3 s1
    }

    fn "count{H=main$handle0$return}"(n.0: int, s.6: int) -> (,){int, int} {
      scope s0: function "count" @"test.em":5:7..5:56
      scope s1: clause "Count.bump" "main" @"test.em":10:5..10:33 <- @"test.em":5:33
      let t.1: enum = extern "core.Prelude.Eq Int.=="(n.0, 0) @"test.em":5:16
      switch t.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 } @"test.em":5:11
    b1:
      let t.7: int = extern "core.Prelude.Num Int.+"(s.6, 1) @"test.em":10:29 s1
      let t.3: int = extern "core.Prelude.Num Int.-"(n.0, 1) @"test.em":5:52
      let t.9: (,){int, int} = call "count{H=main$handle0$return}"(t.3, t.7) @"test.em":5:43
      unpack t.9 (,) #0(t.4: int, s.10: int) @"test.em":5:43
      let t.5: int = extern "core.Prelude.Num Int.+"(s.6, t.4) @"test.em":5:41
      let d.11: (,){int, int} = con (,) #0(t.5, s.10) @"test.em":5:33
      return d.11 @"test.em":5:33
    b2:
      let d.12: (,){int, int} = con (,) #0(0, s.6) @"test.em":5:26
      return d.12 @"test.em":5:26
    }
    "#
    );
}

/// 状態を渡す形のhandleの地点で呼ぶ`return`の節は、handleの出どころを持つ。融合がその呼び出しを展開するので、
/// `return`の節のスコープの親がhandleの位置になる (docs/spec/core-ir.mdの「handler の複製」)。
#[test]
fn the_return_clause_call_has_the_handles_origin() {
    let text = "\
effect Ask where
  ask : Int -> Int

sum : Int -> <Ask, Panic> Int
sum n = if n == 0 then 0 else ask n + sum (n - 1)

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle sum 5 with
    | fn ask x -> x * 2
    | return r -> r + 1
  println (show r)";
    let shown = core_text_with_origins_until(text, &[], Pass::Optimize);
    insta::assert_snapshot!(function(&shown, "entry$main"), @r#"
    fn entry$main() -> unit {
      scope s0: generated "entry$main"
      scope s1: function "main" @"test.em":8:6..12:19 <- @s0
      scope s2: handle "main" @"test.em":9:18..9:23 <- @"test.em":9:11 s1
      scope s3: return "main" @"test.em":11:5..11:24 <- @"test.em":9:11 s1
      let t.1: int = call "sum{H=main$handle0$return}"(5) @"test.em":9:18 s2
      let t.2: int = extern "core.Prelude.Num Int.+"(t.1, 1) @"test.em":11:21 s3
      let t.3: obj = extern "core.Prelude.Show Int.show"(t.2) @"test.em":12:12 s1
      let t.4: unit = extern std.Prelude.println(t.3) @"test.em":12:3 s1
      return t.4 @"test.em":12:3 s1
    }
    "#);
}

/// 末尾の経路の形の複製で、`never`の操作の`perform`に代わる節の関数の呼び出しは、`perform`の出どころを持つ。融合が
/// その呼び出しを展開するので、節のスコープの親が`perform`の位置になる (docs/spec/core-ir.mdの「handler の複製」)。
#[test]
fn a_never_operations_clause_call_has_the_performs_origin() {
    let text = "\
effect Walk where
  step : Int -> Unit
  never stop : Unit -> a

walk : Int -> <Walk, Panic> Unit
walk i =
  if i == 3 then stop ()
  else
    step i
    walk (i + 1)

main : Unit -> <IO, Panic> Unit
main () =
  handle walk 1 with
    | fn step n -> println (show n)
    | ctl stop () -> println \"stopped\"
";
    let shown = core_text_with_origins_until(text, &[], Pass::Optimize);
    insta::assert_snapshot!(function(&shown, "\"walk{H=main$handle0$return}\""), @r#"
    fn "walk{H=main$handle0$return}"(i.0: int) -> unit {
      scope s0: function "walk" @"test.em":6:6..10:17
      scope s1: clause "Walk.step" "main" @"test.em":15:5..15:36 <- @"test.em":9:5
      scope s2: clause "Walk.stop" "main" @"test.em":16:5..16:39 <- @"test.em":7:18
      let t.1: enum = extern "core.Prelude.Eq Int.=="(i.0, 3) @"test.em":7:8
      switch t.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 } @"test.em":7:3
    b1:
      let t.9: obj = extern "core.Prelude.Show Int.show"(i.0) @"test.em":15:29 s1
      let t.10: unit = extern std.Prelude.println(t.9) @"test.em":15:20 s1
      let t.11: unit = call "walk{H=main$handle0$return}$h0"(i.0, t.10) @"test.em":15:20 s1
      return t.11 @"test.em":15:20 s1
    b2:
      let s.12: obj = const "stopped" @"test.em":16:30 s2
      let t.13: unit = extern std.Prelude.println(s.12) @"test.em":16:22 s2
      return t.13 @"test.em":16:22 s2
    }
    "#);
}

const ASK: &str = "effect Ask where\n  ask : Unit -> Int\n\n";

/// 関数の値をデータに通して隠す。取り出した値の呼び出しは特殊化されないので、handle、`perform`、`resume`はEPまで
/// 残る (docs/spec/core-ir.mdの「既知の閉包」)。
const HIDE: &str = "data Box a = | Box a\n\nhide : Int -> a -> <Panic> Box a\nhide n x = if n <= 0 then Box x else hide (n - 1) x\n\n";

/// handleの本体の`ask`を呼ぶラムダ。`main$lambda0`の`perform`がyieldの地点になる。
fn asking(clause: &str) -> String {
    format!(
        "{ASK}{HIDE}main : Unit -> <IO, Panic> Unit\nmain () =\n  let Box b = hide 0 (fn () -> ask () + 1)\n  let r =\n    handle b () with\n      | ctl ask () k ->{clause}\n  println (show r)"
    )
}

/// 継続の関数`f$kN`と合流のブロックの関数`f$jJ`は、`f`のソースを根に持ち、本体が届くスコープだけを持つ。`f`に
/// 展開した`twice`のスコープは、地点より前の文しか使わないので、どちらの表にも残らない。`f$jJ`を呼ぶ文と`return`は、
/// 置き換えた`jump`の出どころを持つ (docs/spec/core-ir.mdの「継続の関数」)。
#[test]
fn a_continuation_function_has_its_functions_source_and_only_its_scopes() {
    let text = format!(
        "{ASK}{HIDE}twice : Int -> <Panic> Int\ntwice x = x * 2\n\nf : Int -> <Ask, Panic> Int\nf n =\n  let a = twice n\n  let b = if n > 0 then ask () else 0\n  a + b + 1\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Box g = hide 0 f\n  let r =\n    handle g 3 with\n      | ctl ask () k -> k 41\n  println (show r)"
    );
    let shown = core_text_with_origins_until(&text, &[], Pass::Evidence);
    insta::assert_snapshot!(
        format!("{}\n{}", function(&shown, "f$k0"), function(&shown, "f$j3")),
        @r#"
    internal yields uniform from 1 fn f$k0(t.1: int, t.0: int) -> int {
      scope s0: function "f" @"test.em":13:3..16:12
      let r.2: int = call f$j3(t.1, t.0) @"test.em":15:25
      return r.2 @"test.em":15:25
    }

    yields uniform from 2 fn f$j3(t.3: int, t.0: int) -> int {
      scope s0: function "f" @"test.em":13:3..16:12
      let t.1: int = extern "core.Prelude.Num Int.+"(t.3, t.0) @"test.em":16:5
      let t.2: int = extern "core.Prelude.Num Int.+"(t.1, 1) @"test.em":16:9
      return t.2 @"test.em":16:3
    }
    "#
    );
}

/// yieldの確認と遅い道は、地点の呼び出しの出どころを持つ (docs/spec/core-ir.mdの「yield の地点」)。
#[test]
fn the_yield_test_takes_the_calls_origin() {
    let shown = core_text_with_origins_until(&asking(" k 41"), &[], Pass::Evidence);
    insta::assert_snapshot!(function(&shown, "main$lambda0"), @r#"
    internal yields fn main$lambda0(p.0: unit) -> int {
      scope s0: lambda "main" @"test.em":11:23..11:42
      let t.1: int = clause Ask.ask(()) @"test.em":11:32
      let y.3: int = prim yielding() @"test.em":11:32
      switch y.3 { 0 -> b2, _ -> b1 } @"test.em":11:32
    b1:
      let k.4: tobj poly = prim yield_cont_take() @"test.em":11:32
      let k.5: tobj poly = closure compose$(k.4, &main$lambda0$k0) @"test.em":11:32
      let u.6: unit = prim yield_cont_set(k.5) @"test.em":11:32
      return 0 @"test.em":11:32
    b2:
      let t.2: int = extern "core.Prelude.Num Int.+"(t.1, 1) @"test.em":11:39
      return t.2 @"test.em":11:32
    }
    "#);
}

/// `perform`に代わる`clause`の文は`perform`の出どころを保ち、handleに代わる文はどれもhandleの出どころを持つ
/// (docs/spec/core-ir.mdの「`perform` と節の3つの形」、「handle と `prompt$`」)。
#[test]
fn a_lowered_perform_keeps_its_origin() {
    let text = asking(" k 41");
    let line = |last: Pass, needle: &str| {
        let shown = core_text_with_origins_until(&text, &[], last);
        let lambda = function(&shown, "main$lambda0");
        let line = lambda.lines().find(|line| line.contains(needle)).unwrap();
        line[line.rfind(" @").unwrap()..].to_string()
    };
    assert_eq!(
        line(Pass::Optimize, "perform Ask.ask"),
        line(Pass::Evidence, "clause Ask.ask")
    );
    let shown = core_text_with_origins_until(&text, &[], Pass::Evidence);
    insta::assert_snapshot!(function(&shown, "main"), @r#"
    fn main(p.0: unit) -> unit {
      scope s0: function "main" @"test.em":10:6..15:19
      let t.1: Box{tobj} = call "hide@[Unit -> <Ask, Panic> Int]{1=main$lambda0}"(0) @"test.em":11:15
      unpack t.1 Box #0(b.2: tobj) @"test.em":11:7
      let c.3: tobj = closure main$handle0(b.2) @"test.em":13:5
      let w.7: evv = prim evv_get() @"test.em":13:5
      let ev.8: ev lin = evidence Ask((), w.7) [&main$handle0$ask$entry] @"test.em":13:5
      let w.9: evv = prim evv_enter(w.7, ev.8) @"test.em":13:5
      let u.10: unit = prim evv_set(w.9) @"test.em":13:5
      let x.11: tobj poly = yields apply c.3(()) prompt ev.8 @"test.em":13:5
      let t.4: int = call prompt$(ev.8, &main$handle0$return, x.11) @"test.em":13:5
      let t.5: obj = extern "core.Prelude.Show Int.show"(t.4) @"test.em":15:12
      let t.6: unit = extern std.Prelude.println(t.5) @"test.em":15:3
      return t.6 @"test.em":15:3
    }
    "#);
}

/// yieldを始めるエントリ`g$entry`は、節のソースを根に持ち、文は位置を持たない。その場で書き換えるunderの形の
/// エントリは節の表を保ち、先頭に足す文は最初の文の出どころを、`evv`の戻しは`resume`の出どころを受ける
/// (docs/spec/core-ir.mdの「`perform` と節の3つの形」)。
#[test]
fn an_entry_function_is_unplaced_under_its_clauses_source() {
    let yielding = core_text_with_origins_until(
        &asking("\n        let v = k 10\n        v * 2"),
        &[],
        Pass::Evidence,
    );
    let in_place = core_text_with_origins_until(
        &asking("\n        println \"a\"\n        k 41"),
        &[],
        Pass::Evidence,
    );
    insta::assert_snapshot!(
        format!(
            "{}\n{}\n{}",
            function(&yielding, "main$handle0$ask$entry"),
            function(&yielding, "main$handle0$ask"),
            function(&in_place, "main$handle0$ask$entry")
        ),
        @r#"
    internal yields clause Ask.ask fn main$handle0$ask$entry(e.0: cev, p.1: unit) -> int {
      scope s0: clause "Ask.ask" "main" @"test.em":14:7..16:14
      let c.2: tobj = closure main$handle0$ask(p.1)
      let u.3: unit = prim yield_to(e.0, c.2, &id$)
      return 0
    }

    internal uniform from 0 fn main$handle0$ask(p.0: unit, k.1: tobj lin, p.2: unit) -> int {
      scope s0: clause "Ask.ask" "main" @"test.em":14:7..16:14
      let t.3: int = apply k.1(10, ()) @"test.em":15:17
      let t.4: int = extern "core.Prelude.Num Int.*"(t.3, 2) @"test.em":16:11
      return t.4 @"test.em":16:9
    }

    internal clause Ask.ask fn main$handle0$ask$entry(e.6: cev, p.0: unit) -> int {
      scope s0: clause "Ask.ask" "main" @"test.em":14:7..16:13
      let w.7: evv = prim evv_get() @"test.em":15:17
      let o.8: evv = prim ev_evv(e.6) @"test.em":15:17
      let u.11: unit = prim evv_set(o.8) @"test.em":15:17
      let p.2: unit = prim ev_take_state(e.6) @"test.em":15:17
      let s.3: obj = const "a" @"test.em":15:17
      let t.4: unit = extern std.Prelude.println(s.3) @"test.em":15:9
      let u.9: unit = prim ev_set_state(e.6, ()) @"test.em":16:9
      let u.10: unit = prim evv_set(w.7) @"test.em":16:9
      return 41 @"test.em":16:9
    }
    "#
    );
}

/// EPの補助の関数は、関数と同じ名前の`generated`のソースを根に持ち、`std`は偽で、文と終端は位置を持たない
/// (docs/spec/core-ir.mdの「EP が作る補助の関数」)。
#[test]
fn helpers_are_generated() {
    let text = format!(
        "effect State s where\n  get : Unit -> s\n  put : s -> Unit\n\n{HIDE}run : (Unit -> <e> String) -> <State Int | e> String\nrun cb =\n  let n = get ()\n  let s = cb ()\n  s ++ show n\n\ncb : Unit -> <State String> String\ncb () = get () ++ \"!\"\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Box f = hide 0 cb\n  let r = handle (handle run f with\n                    | ctl get () k -> k 42\n                    | ctl put _ k -> k ()) with\n            | ctl get () k -> k \"str\"\n            | ctl put _ k -> k ()\n  println r"
    );
    let program = eml_test_support::core_until(text.as_str(), Pass::Evidence);
    for name in ["prompt$", "resume$", "mask$[State]"] {
        let function = program
            .functions
            .iter()
            .find(|function| function.name == name)
            .unwrap_or_else(|| panic!("no `{name}`"));
        let [
            Scope {
                source,
                parent: None,
            },
        ] = function.scopes[..]
        else {
            panic!("`{name}` has one root scope: {:?}", function.scopes);
        };
        let source = &program.sources[source.0 as usize];
        assert_eq!(
            (source.name.as_str(), &source.kind, source.std, source.span),
            (name, &SourceKind::Generated, false, None)
        );
        assert!(
            function.ats().all(|at| at == At::unplaced(ScopeId::ROOT)),
            "`{name}` is unplaced"
        );
    }
}

/// `resume`に代わる`apply`は、`resume`の出どころを保つ (docs/spec/core-ir.mdの「再開と状態」)。
#[test]
fn a_resume_becomes_an_apply_with_its_origin() {
    let text = asking("\n        let v = k 10\n        v * 2");
    let line = |last: Pass, needle: &str| {
        let shown = core_text_with_origins_until(&text, &[], last);
        let clause = function(&shown, "main$handle0$ask");
        let line = clause.lines().find(|line| line.contains(needle)).unwrap();
        line[line.rfind(" @").unwrap()..].to_string()
    };
    let resumed = line(Pass::Optimize, "resume k.1");
    assert!(resumed.starts_with(" @\"test.em\""), "{resumed}");
    assert_eq!(resumed, line(Pass::Evidence, "apply k.1"));
}

/// `mask`の包みの文は`mask`付きの呼び出しの出どころを持つ。継続の関数の中の地点で次の継続の関数を呼ぶ文と
/// `return`も、その地点の呼び出しの出どころを持つ (docs/spec/core-ir.mdの「`mask` の包み」、「継続の関数」)。
#[test]
fn the_mask_wrapper_and_the_next_continuation_call_take_the_calls_origin() {
    let text = format!(
        "effect State s where\n  get : Unit -> s\n  put : s -> Unit\n\n{HIDE}run : (Unit -> <e> String) -> <State Int | e> String\nrun cb =\n  let a = cb ()\n  let b = cb ()\n  a ++ b\n\ncb : Unit -> <State String> String\ncb () = get ()\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let Box f = hide 0 cb\n  let Box run = hide 0 run\n  let r = handle (handle run f with\n                    | ctl get () k -> k 42\n                    | ctl put _ k -> k ()) with\n            | ctl get () k -> k \"str\"\n            | ctl put _ k -> k ()\n  println r"
    );
    let shown = core_text_with_origins_until(&text, &[], Pass::Evidence);
    let run = shown
        .lines()
        .find_map(|line| line.split("fn \"run").nth(1))
        .and_then(|rest| rest.split('"').next())
        .map(|rest| format!("run{rest}$k0"))
        .unwrap();
    insta::assert_snapshot!(function(&shown, &run), @r#"
    internal yields uniform from 1 fn "run<e>$k0"(cb.0: tobj, t.1: obj) -> obj {
      scope s0: function "run" @"test.em":11:5..14:9
      let w.3: evv = prim evv_get() @"test.em":13:11
      let w.4: evv = prim evv_mask[State](w.3) @"test.em":13:11
      let u.5: unit = prim evv_set(w.4) @"test.em":13:11
      let t.2: obj = yields apply cb.0(()) @"test.em":13:11
      let y.7: int = prim yielding() @"test.em":13:11
      switch y.7 { 0 -> b2, _ -> b1 } @"test.em":13:11
    b1:
      let k.8: tobj poly = prim yield_cont_take() @"test.em":13:11
      let k.9: tobj poly = closure "mask$[State]"(k.8) @"test.em":13:11
      let c.10: tobj = closure "run<e>$k1"(t.1) @"test.em":13:11
      let k.11: tobj poly = closure compose$(k.9, c.10) @"test.em":13:11
      let u.12: unit = prim yield_cont_set(k.11) @"test.em":13:11
      let d.13: obj poly = prim dummy() @"test.em":13:11
      return d.13 @"test.em":13:11
    b2:
      let u.6: unit = prim evv_set(w.3) @"test.em":13:11
      let r.14: obj = call "run<e>$k1"(t.1, t.2) @"test.em":13:11
      return r.14 @"test.em":13:11
    }
    "#);
}

#[test]
fn guard_call_and_switch_have_the_guard_position() {
    // ガードの呼び出しとその結果の`switch`はガードの式の位置を持ち、`$guardN`はガードの式を覆う`guard`のソースを持つ。
    // 組み直す`con`は`match`の式の位置を持つ (docs/spec/core-ir.mdの「位置」)
    let text = "\
import std.FileIn

data Job =
  | Read FileIn.FileIn Int
  | Idle

finish : Job -> <IO> Int
finish job = match job with
  | Read h n ->
      FileIn.close h
      n
  | Idle -> 0

f : Job -> <IO> Int
f job =
  match job with
    | Read h n when n > 0 ->
        FileIn.close h
        n
    | other -> finish other

main : Unit -> <IO> Unit
main () = println (show (f (Read (FileIn.open \"input.txt\") 1)))";
    let shown = core_text_with_origins(text);
    insta::assert_snapshot!(format!("{}{}", function(&shown, "f"), function(&shown, "f$guard0")), @r#"
    fn f(job.0: tobj lin) -> int {
      scope s0: function "f" @"test.em":15:3..20:28
      switch job.0 Job { #0(h.1: obj lin, n.2: int) -> b1, _ -> b2 } @"test.em":16:3
    b1:
      let c.3: enum = call f$guard0(n.2) @"test.em":17:21
      switch c.3 core.Prelude.Bool { #0 -> b3, #1 -> b4 } @"test.em":17:21
    b2:
      jump b5(job.0) @"test.em":16:3
    b3:
      let d.4: tobj lin = con Job #0(h.1, n.2) @"test.em":16:3
      jump b5(d.4) @"test.em":16:3
    b4:
      let t.5: unit = extern std.FileIn.close(h.1) @"test.em":18:9
      return n.2 @"test.em":19:9
    b5(other.6: tobj lin):
      let t.7: int = call finish(other.6) @"test.em":20:16
      return t.7 @"test.em":20:16
    }
    fn f$guard0(n.0: int) -> enum {
      scope s0: guard "f" @"test.em":17:21..17:26
      let t.1: enum = extern "core.Prelude.Ord Int.>"(n.0, 0) @"test.em":17:23
      return t.1 @"test.em":17:21
    }
    "#);
}
