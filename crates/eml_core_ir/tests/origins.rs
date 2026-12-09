//! translateが付ける出どころと、本体を別の関数へ写すパスがスコープを継ぐこと (docs/spec/core-ir.mdの「位置」、
//! docs/spec/lir.mdの「出どころ」)。

use eml_core_ir::{Pass, Program, parse, pretty_with_origins, verify_placed, verify_translated};
use eml_lir::origins::{At, Scope, SourceKind};

use crate::common::{core_text_with_origins, core_text_with_origins_until, function, session_lir};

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
      let t.3: int = extern "Prelude.Num Int.*"(r.1, 3) @"test.em":11:21
      return t.3 @"test.em":11:19
    b2:
      let t.4: int = extern "Prelude.Num Int.*"(w.2, w.2) @"test.em":12:21
      return t.4 @"test.em":12:19
    }
    fn main(p.0: unit) -> unit {
      scope s0: function "main" @"test.em":15:6..22:19
      let c.1: tobj = closure main$handle0(&main$lambda0) @"test.em":19:5
      let t.2: int = handle Ask((), c.1) { ask: &main$handle0$ask } return &main$handle0$return @"test.em":19:5
      let t.3: obj = extern "Prelude.Show Int.show"(t.2) @"test.em":22:12
      let t.4: unit = extern Prelude.println(t.3) @"test.em":22:3
      return t.4 @"test.em":22:3
    }
    fn main$let$go(n.0: int) -> int {
      scope s0: local "go" "main" @"test.em":16:3..16:19
      let t.1: int = extern "Prelude.Num Int.+"(n.0, 1) @"test.em":16:16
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
      let t.2: int = extern "Prelude.Num Int.+"(x.0, 1) @"test.em":21:23
      return t.2 @"test.em":21:21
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
      let t.1: unit = extern Prelude.println(p.0) @"test.em":18:9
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
fn f(x.0: int) -> int {
  scope s0: function \"Main.f\" @\"main.em\":1:1..3:5
  let t.1: int = extern \"Prelude.Num Int.+\"(x.0, 1) @\"main.em\":2:3
  return t.1
}
";
    let program = parse(text).unwrap_or_else(|error| panic!("{error}"));
    verify_translated(&program).unwrap_or_else(|error| panic!("{error}"));
    let error = verify_placed(&program).expect_err("the return has no position");
    insta::assert_snapshot!(error, @"a statement or terminator of a function with a source range has no position in `f`");
    // 範囲のないソースの関数は、位置のない文を持ってよい
    let generated = parse(&text.replace(" @\"main.em\":1:1..3:5", ""))
        .unwrap_or_else(|error| panic!("{error}"));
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
      let t.1: int = extern "Prelude.Num Int.+"(4, 1) @"test.em":5:20 s2
      let t.2: int = extern "Prelude.Num Int.*"(t.1, 3) @"test.em":2:13 s3
      let t.3: int = extern "Prelude.Num Int.+"(t.2, 2) @"test.em":5:25 s2
      let t.4: obj = extern "Prelude.Show Int.show"(t.3) @"test.em":8:20 s1
      let t.5: unit = extern Prelude.println(t.4) @"test.em":8:11 s1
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
import List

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
            std("Std.List.map@"),
            std("Prelude.Show Option.show"),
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
import Std.List as L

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
    insta::assert_snapshot!(format!("{:?}", [std("List.twice"), std("Std.List.length")]), @r#"[("List.twice", false), ("Std.List.length", true)]"#);
}

/// 出どころ付きの表示を読み直すと同じ表示に戻り、読み直したIRが同じ段のverifierを通る。translateの直後と最適化の
/// 後の、関数が多く、スコープを継いだプログラムで確かめる。
#[test]
fn real_programs_read_back_with_their_origins() {
    let text = "\
import List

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
        let program = parse(&shown).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(pretty_with_origins(&program), shown);
        assert!(
            shown.contains("scope s1:") == (last == Pass::Optimize),
            "{shown}"
        );
    }
}
