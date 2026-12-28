//! reuse のパス (docs/spec/lir.md の「reuse」)。入力は Perceus の後の LIR で、入力と出力の両方が所有の段の verifier を
//! 通ることも確かめる。

use eml_lir::text::{read, write};
use eml_lir::{Pass, reuse, verify};

use crate::common::{erase_origins, function, passes_text};

fn reuse_text(text: &str) -> String {
    let mut program = read(text).unwrap_or_else(|error| panic!("{error}"));
    if let Err(error) = verify(&program) {
        panic!("the input must verify: {error}\n{text}");
    }
    reuse(&mut program);
    let shown = write(&erase_origins(&program));
    if let Err(error) = verify(&program) {
        panic!("the output must verify: {error}\n{shown}");
    }
    shown
}

/// パスが何も変えないこと。入力も `pretty` を通して比べる。
fn assert_unchanged(text: &str) {
    let input = write(&erase_origins(
        &read(text).unwrap_or_else(|error| panic!("{error}")),
    ));
    assert_eq!(reuse_text(text), input);
}

const BOOL: &str = "layout core.Prelude.Bool { False, True }\n";
const P2: &str = "layout P { P(obj, obj) }\n";

#[test]
fn a_release_pairs_with_a_con_of_the_same_size() {
    let text = format!(
        "{P2}entry swap
fn swap(x.0: obj) -> obj {{
  unpack x.0 P #0(a.1: obj, b.2: obj)
  release x.0 P #0(a.1, b.2)
  let d.3: obj = con P #0(b.2, a.1)
  return d.3
}}
"
    );
    insta::assert_snapshot!(reuse_text(&text), @"
    layout P { P(obj, obj) }
    entry swap
    fn swap(x.0: obj) -> obj {
      unpack x.0 P #0(a.1: obj, b.2: obj)
      let r.3: token = release x.0 P #0(a.1, b.2)
      let d.4: obj = con P #0(b.2, a.1) reuse r.3 in place
      return d.4
    }
    ");
}

#[test]
fn the_same_constructor_is_rebuilt_in_place_and_skips_unchanged_fields() {
    // 走査する語 (s) も生の語 (k) も、元と同じ位置なら書かない。m は新しい値なので書く
    let text = "\
layout Cell { Cell(int, int, obj) }
entry bump
fn bump(x.0: obj) -> obj {
  unpack x.0 Cell #0(n.1: int, k.2: int, s.3: obj)
  release x.0 Cell #0(_, _, s.3)
  let m.4: int = extern \"core.Prelude.Num Int.+\"(n.1, 1)
  let d.5: obj = con Cell #0(m.4, k.2, s.3)
  return d.5
}
";
    insta::assert_snapshot!(reuse_text(text), @r#"
    layout Cell { Cell(int, int, obj) }
    entry bump
    fn bump(x.0: obj) -> obj {
      unpack x.0 Cell #0(n.1: int, k.2: int, s.3: obj)
      let r.4: token = release x.0 Cell #0(_, _, s.3)
      let m.5: int = extern "core.Prelude.Num Int.+"(n.1, 1)
      let d.6: obj = con Cell #0(m.5, =k.2, =s.3) reuse r.4 in place
      return d.6
    }
    "#);
}

#[test]
fn a_unit_variable_over_a_tobj_field_is_written() {
    // u は定数`()`で、フィールドの語ではないので書く。m はフィールドの語なので書かない
    let text = "\
layout V { V(tobj, tobj) }
entry keep
fn keep(x.0: obj) -> obj {
  unpack x.0 V #0(u.1: unit, m.2: tobj)
  release x.0 V #0(_, m.2)
  let d.3: obj = con V #0(u.1, m.2)
  return d.3
}
";
    insta::assert_snapshot!(reuse_text(text), @"
    layout V { V(tobj, tobj) }
    entry keep
    fn keep(x.0: obj) -> obj {
      unpack x.0 V #0(u.1: unit, m.2: tobj)
      let r.3: token = release x.0 V #0(_, m.2)
      let d.4: obj = con V #0(u.1, =m.2) reuse r.3 in place
      return d.4
    }
    ");
}

#[test]
fn another_constructor_of_the_same_size_rewrites_the_header() {
    // cons の箱を組の箱に使う。配置が違うので、ヘッダを書き直す
    let text = "\
layout core.Prelude.List { Nil, ::(tobj, tobj) }
layout (,) { (,)(tobj, tobj) }
entry flip
fn flip(xs.0: tobj) -> tobj {
  switch xs.0 core.Prelude.List { #0 -> b1, #1(h.1: tobj, t.2: tobj) -> b2 }
b1:
  return xs.0
b2:
  release xs.0 core.Prelude.List #1(h.1, t.2)
  let d.3: obj = con (,) #0(t.2, h.1)
  return d.3
}
";
    insta::assert_snapshot!(reuse_text(text), @"
    layout (,) { (,)(tobj, tobj) }
    layout core.Prelude.List { Nil, ::(tobj, tobj) }
    entry flip
    fn flip(xs.0: tobj) -> tobj {
      switch xs.0 core.Prelude.List { #0 -> b1, #1(h.1: tobj, t.2: tobj) -> b2 }
    b1:
      return xs.0
    b2:
      let r.3: token = release xs.0 core.Prelude.List #1(h.1, t.2)
      let d.4: obj = con (,) #0(t.2, h.1) reuse r.3
      return d.4
    }
    ");
}

#[test]
fn a_lin_source_rebuilt_as_poly_is_not_in_place() {
    // ヘッダの `lin` ビットを書き直すため、その場で作り直さない。フィールドは同じ位置に残るので書かない
    // (docs/spec/object-model.md の「`lin` ビット」)
    let text = "\
layout P { P(tobj, tobj) }
entry rebuild
fn rebuild(x.0: obj lin) -> obj poly {
  unpack x.0 P #0(a.1: tobj poly, b.2: tobj poly)
  release x.0 P #0(a.1, b.2)
  let d.3: obj poly = con P #0(a.1, b.2)
  return d.3
}
";
    insta::assert_snapshot!(reuse_text(text), @"
    layout P { P(tobj, tobj) }
    entry rebuild
    fn rebuild(x.0: obj lin) -> obj poly {
      unpack x.0 P #0(a.1: tobj poly, b.2: tobj poly)
      let r.3: token = release x.0 P #0(a.1, b.2)
      let d.4: obj poly = con P #0(=a.1, =b.2) reuse r.3
      return d.4
    }
    ");
}

#[test]
fn a_decref_of_a_known_value_is_a_source() {
    // レコードの更新の形。フィールドがみなスカラーなので、Perceus は `release` でなく `decref` を出す
    let text = "\
layout Stats { Stats(int, int) }
entry count
fn count(st.0: obj) -> obj {
  unpack st.0 Stats #0(n.1: int, k.2: int)
  decref st.0
  let m.3: int = extern \"core.Prelude.Num Int.+\"(n.1, 1)
  let d.4: obj = con Stats #0(m.3, k.2)
  return d.4
}
";
    insta::assert_snapshot!(reuse_text(text), @r#"
    layout Stats { Stats(int, int) }
    entry count
    fn count(st.0: obj) -> obj {
      unpack st.0 Stats #0(n.1: int, k.2: int)
      let r.3: token = release st.0 Stats #0(_, _)
      let m.4: int = extern "core.Prelude.Num Int.+"(n.1, 1)
      let d.5: obj = con Stats #0(m.4, =k.2) reuse r.3 in place
      return d.5
    }
    "#);
}

#[test]
fn a_decref_of_an_unknown_value_is_not_a_source() {
    assert_unchanged(
        "\
layout Stats { Stats(int, int) }
entry fresh
fn fresh(st.0: obj) -> obj {
  decref st.0
  let d.1: obj = con Stats #0(1, 2)
  return d.1
}
",
    );
}

#[test]
fn a_constructor_known_on_one_path_into_a_join_is_not_known_after_it() {
    // 合流の後で分かっている構築子は共通部分である。片方の道だけの事実で`decref`を元にすると、箱の形を取り違える
    let unpack = "  unpack x.0 Stats #0(n.2: int, k.3: int)\n";
    for (first, second) in [(unpack, ""), ("", unpack)] {
        assert_unchanged(&format!(
            "{BOOL}layout Stats {{ Stats(int, int) }}
entry f
fn f(x.0: obj, c.1: enum) -> obj {{
  switch c.1 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}
b1:
{first}  jump b3()
b2:
{second}  jump b3()
b3():
  decref x.0
  let d.4: obj = con Stats #0(1, 2)
  return d.4
}}
"
        ));
    }
}

#[test]
fn a_token_flows_into_switch_targets_and_is_dropped_where_unused() {
    let text = format!(
        "{BOOL}{P2}entry f
fn f(x.0: obj, c.1: enum) -> obj {{
  unpack x.0 P #0(a.2: obj, b.3: obj)
  release x.0 P #0(a.2, b.3)
  switch c.1 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}
b1:
  let d.4: obj = con P #0(b.3, a.2)
  return d.4
b2:
  let s.5: obj = extern core.Prelude.++(a.2, b.3)
  return s.5
}}
"
    );
    insta::assert_snapshot!(reuse_text(&text), @"
    layout P { P(obj, obj) }
    layout core.Prelude.Bool { False, True }
    entry f
    fn f(x.0: obj, c.1: enum) -> obj {
      unpack x.0 P #0(a.2: obj, b.3: obj)
      let r.4: token = release x.0 P #0(a.2, b.3)
      switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let d.5: obj = con P #0(b.3, a.2) reuse r.4 in place
      return d.5
    b2:
      drop_token r.4
      let s.6: obj = extern core.Prelude.++(a.2, b.3)
      return s.6
    }
    ");
}

#[test]
fn a_token_unused_below_a_switch_target_is_dropped_once() {
    // b2 より下のどこでも使わないので、b2 のエントリで1回だけ手放す。b3 と b4 は手放さない
    let text = format!(
        "{BOOL}{P2}entry f
fn f(x.0: obj, c.1: enum, e.2: enum) -> obj {{
  unpack x.0 P #0(a.3: obj, b.4: obj)
  release x.0 P #0(a.3, b.4)
  switch c.1 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}
b1:
  let d.5: obj = con P #0(b.4, a.3)
  return d.5
b2:
  switch e.2 core.Prelude.Bool {{ #0 -> b3, #1 -> b4 }}
b3:
  let s.6: obj = extern core.Prelude.++(a.3, b.4)
  return s.6
b4:
  let s.7: obj = extern core.Prelude.++(b.4, a.3)
  return s.7
}}
"
    );
    insta::assert_snapshot!(function(&reuse_text(&text), "f"), @"
    fn f(x.0: obj, c.1: enum, e.2: enum) -> obj {
      unpack x.0 P #0(a.3: obj, b.4: obj)
      let r.5: token = release x.0 P #0(a.3, b.4)
      switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let d.6: obj = con P #0(b.4, a.3) reuse r.5 in place
      return d.6
    b2:
      drop_token r.5
      switch e.2 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b3:
      let s.7: obj = extern core.Prelude.++(a.3, b.4)
      return s.7
    b4:
      let s.8: obj = extern core.Prelude.++(b.4, a.3)
      return s.8
    }
    ");
}

#[test]
fn a_token_is_not_passed_through_a_jump() {
    assert_unchanged(&format!(
        "{P2}entry f
fn f(x.0: obj) -> obj {{
  unpack x.0 P #0(a.1: obj, b.2: obj)
  release x.0 P #0(a.1, b.2)
  jump b1(a.1, b.2)
b1(p.3: obj, q.4: obj):
  let d.5: obj = con P #0(q.4, p.3)
  return d.5
}}
"
    ));
}

#[test]
fn a_source_no_path_uses_stays_a_release() {
    assert_unchanged(&format!(
        "{BOOL}{P2}layout Box {{ Box(obj) }}
entry f
fn f(x.0: obj, c.1: enum) -> obj {{
  unpack x.0 P #0(a.2: obj, b.3: obj)
  release x.0 P #0(a.2, b.3)
  switch c.1 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}
b1:
  decref b.3
  let d.4: obj = con Box #0(a.2)
  return d.4
b2:
  let s.5: obj = extern core.Prelude.++(a.2, b.3)
  return s.5
}}
"
    ));
}

#[test]
fn a_token_crosses_a_non_yielding_call() {
    let text = format!(
        "{P2}entry g
fn g(s.0: obj) -> obj {{
  return s.0
}}
fn f(x.0: obj) -> obj {{
  unpack x.0 P #0(a.1: obj, b.2: obj)
  release x.0 P #0(a.1, b.2)
  let c.3: obj = call g(a.1)
  let d.4: obj = con P #0(c.3, b.2)
  return d.4
}}
"
    );
    insta::assert_snapshot!(function(&reuse_text(&text), "f"), @"
    fn f(x.0: obj) -> obj {
      unpack x.0 P #0(a.1: obj, b.2: obj)
      let r.3: token = release x.0 P #0(a.1, b.2)
      let c.4: obj = call g(a.1)
      let d.5: obj = con P #0(c.4, =b.2) reuse r.3 in place
      return d.5
    }
    ");
}

#[test]
fn a_token_does_not_cross_a_yielding_call() {
    // 継続を2回再開すると、同じ箱に2つの値を作ってしまう (docs/spec/core-ir.md の「yield の地点」)
    assert_unchanged(&format!(
        "{P2}entry g
yields fn g(s.0: obj) -> obj {{
  return s.0
}}
yields fn f(x.0: obj) -> obj {{
  unpack x.0 P #0(a.1: obj, b.2: obj)
  release x.0 P #0(a.1, b.2)
  let c.3: obj = call g(a.1)
  let d.4: obj = con P #0(c.3, b.2)
  return d.4
}}
"
    ));
}

#[test]
fn three_tokens_go_to_the_cons_with_the_most_skips() {
    // `bench/upsert.em` の `split` を融合した形。最も後に定義した token を先に選ぶと、x.46 の token が d.54 に行き、
    // 書かないフィールドがなくなる
    let text = "\
layout Tree { Leaf, Node(int, tobj, tobj, tobj, tobj) }
entry split
fn split(t.13: tobj) -> tobj {
  switch t.13 Tree { #1(level.37: int, a.38: tobj, k.39: obj, v.96: tobj, x.41: tobj) -> b1, _ -> b2 }
b1:
  switch x.41 Tree { #1(right_level.42: int, b.43: tobj, rk.44: obj, rv.97: tobj, x.46: tobj) -> b3, _ -> b4 }
b2:
  return t.13
b3:
  switch x.46 Tree { #1(grand_level.47: int, c.48: tobj, gk.49: obj, gv.98: tobj, d.51: tobj) -> b5, _ -> b6 }
b4:
  return t.13
b5:
  let t.53: int = extern \"core.Prelude.Num Int.+\"(right_level.42, 1)
  release t.13 Tree #1(_, a.38, k.39, v.96, x.41)
  release x.41 Tree #1(_, b.43, rk.44, rv.97, x.46)
  release x.46 Tree #1(_, c.48, gk.49, gv.98, d.51)
  let d.54: tobj = con Tree #1(level.37, a.38, k.39, v.96, b.43)
  let d.55: tobj = con Tree #1(grand_level.47, c.48, gk.49, gv.98, d.51)
  let d.56: tobj = con Tree #1(t.53, d.54, rk.44, rv.97, d.55)
  return d.56
b6:
  return t.13
}
";
    insta::assert_snapshot!(function(&reuse_text(text), "split"), @r#"
    fn split(t.0: tobj) -> tobj {
      switch t.0 Tree { #1(level.1: int, a.2: tobj, k.3: obj, v.4: tobj, x.5: tobj) -> b1, _ -> b2 }
    b1:
      switch x.5 Tree { #1(right_level.6: int, b.7: tobj, rk.8: obj, rv.9: tobj, x.10: tobj) -> b3, _ -> b4 }
    b2:
      return t.0
    b3:
      switch x.10 Tree { #1(grand_level.11: int, c.12: tobj, gk.13: obj, gv.14: tobj, d.15: tobj) -> b5, _ -> b6 }
    b4:
      return t.0
    b5:
      let t.16: int = extern "core.Prelude.Num Int.+"(right_level.6, 1)
      let r.17: token = release t.0 Tree #1(_, a.2, k.3, v.4, x.5)
      let r.18: token = release x.5 Tree #1(_, b.7, rk.8, rv.9, x.10)
      let r.19: token = release x.10 Tree #1(_, c.12, gk.13, gv.14, d.15)
      let d.20: tobj = con Tree #1(=level.1, =a.2, =k.3, =v.4, b.7) reuse r.17 in place
      let d.21: tobj = con Tree #1(=grand_level.11, =c.12, =gk.13, =gv.14, =d.15) reuse r.19 in place
      let d.22: tobj = con Tree #1(t.16, d.20, =rk.8, =rv.9, d.21) reuse r.18 in place
      return d.22
    b6:
      return t.0
    }
    "#);
}

const LIST: &str = "layout core.Prelude.List { Nil, ::(tobj, tobj) }\n";

/// std の `List.map` のループの Perceus の後の形。`b2` の本体は `body` で、`ys` を手放す `release` が新しい `con` の
/// 後にある。`g` は `yields` の印で選ぶ自分を呼ぶ関数である。
fn map_loop(yields: &str, body: &str) -> String {
    format!(
        "{LIST}entry go\n{yields}fn go(acc.1: tobj, ys.2: tobj) -> tobj {{
  switch ys.2 core.Prelude.List {{ #0 -> b1, #1(x.12: tobj, rest.4: tobj) -> b2 }}
b1:
  decref ys.2
  return acc.1
b2:
{body}}}
{yields}fn g(n.0: int) -> int {{
  return n.0
}}
"
    )
}

#[test]
fn a_release_after_a_con_moves_up_to_it() {
    let text = map_loop(
        "",
        "  let x.3: int = unbox x.12
  let t.10: int = extern \"core.Prelude.Num Int.*\"(x.3, 3)
  let t.11: int = extern \"core.Prelude.Num Int.+\"(t.10, 1)
  let t.13: tobj = box t.11
  let d.7: tobj = con core.Prelude.List #1(t.13, acc.1)
  release ys.2 core.Prelude.List #1(_, rest.4)
  tail call go(d.7, rest.4)
",
    );
    insta::assert_snapshot!(function(&reuse_text(&text), "go"), @r#"
    fn go(acc.0: tobj, ys.1: tobj) -> tobj {
      switch ys.1 core.Prelude.List { #0 -> b1, #1(x.2: tobj, rest.3: tobj) -> b2 }
    b1:
      decref ys.1
      return acc.0
    b2:
      let x.4: int = unbox x.2
      let t.5: int = extern "core.Prelude.Num Int.*"(x.4, 3)
      let t.6: int = extern "core.Prelude.Num Int.+"(t.5, 1)
      let t.7: tobj = box t.6
      let r.8: token = release ys.1 core.Prelude.List #1(_, rest.3)
      let d.9: tobj = con core.Prelude.List #1(t.7, acc.0) reuse r.8 in place
      tail call go(d.9, rest.3)
    }
    "#);
}

#[test]
fn a_release_does_not_move_above_a_use_of_an_unkept_field() {
    // `unbox x.12` が `con` と `release` の間にある。`release` を上げると、手放した x.12 を読むことになる
    assert_unchanged(&map_loop(
        "",
        "  dup acc.1
  let d.7: tobj = con core.Prelude.List #1(acc.1, acc.1)
  let x.3: int = unbox x.12
  release ys.2 core.Prelude.List #1(_, rest.4)
  let t.10: int = extern \"core.Prelude.Num Int.*\"(x.3, 3)
  tail call go(d.7, rest.4)
",
    ));
}

#[test]
fn a_release_moves_up_over_any_number_of_unrelated_statements() {
    // `con`と`release`の間の文は、どれも`ys`を分解した変数を使わない
    for between in [1, 7, 8, 9, 63, 64, 65, 300] {
        let mut body = "  let x.3: int = unbox x.12
  let t.13: tobj = box x.3
  let d.7: tobj = con core.Prelude.List #1(t.13, acc.1)
"
        .to_string();
        for var in 100..100 + between {
            body += &format!("  let n.{var}: int = extern \"core.Prelude.Num Int.+\"(x.3, 1)\n");
        }
        body += "  release ys.2 core.Prelude.List #1(_, rest.4)\n  tail call go(d.7, rest.4)\n";
        let text = reuse_text(&map_loop("", &body));
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let con = lines
            .iter()
            .position(|line| line.contains(" reuse r."))
            .unwrap_or_else(|| panic!("no reuse with {between} statements between\n{text}"));
        assert!(lines[con - 1].contains(": token = release ys."), "{text}");
    }
}

#[test]
fn a_release_does_not_move_above_a_use_of_a_nested_field() {
    // `v{depth}`は、手放す`x`から`depth`段の分解で束縛した変数である。どの深さでも、`release`の後では使えない。
    // `w{depth}`はその隣のフィールドで、分解の入れ子の番号の区間の、反対の端に来る
    for depth in [1, 2, 3, 4, 7, 8, 9, 64] {
        for field in ["v", "w"] {
            let mut body = String::new();
            for at in 1..=depth {
                let outer = if at == 1 { 0 } else { 99 + at };
                let (v, w) = (100 + at, 1000 + at);
                body += &format!("  unpack v.{outer} P #0(v.{v}: obj, w.{w}: obj)\n");
            }
            let used = depth + if field == "v" { 100 } else { 1000 };
            assert_unchanged(&format!(
                "{P2}entry f
fn f(v.0: obj, s.1: obj, t.2: obj) -> obj {{
{body}  let e.3: obj = con P #0(s.1, t.2)
  dup {field}.{used}
  let g.4: obj = con P #0({field}.{used}, e.3)
  decref v.0
  return g.4
}}
"
            ));
        }
    }
}

#[test]
fn a_release_does_not_move_across_a_yielding_call() {
    assert_unchanged(&map_loop(
        "yields ",
        "  let x.3: int = unbox x.12
  let t.13: tobj = box x.3
  let d.7: tobj = con core.Prelude.List #1(t.13, acc.1)
  let n.5: int = call g(x.3)
  release ys.2 core.Prelude.List #1(_, rest.4)
  decref rest.4
  return d.7
",
    ));
}

#[test]
fn a_release_does_not_move_when_most_variables_are_its_fields() {
    // 変数は8個で、`v.0`から分解した変数がその半分を占める。使う位置の木では、`v.0`の区間を根のすぐ下の節点が1つで受ける
    assert_unchanged(&format!(
        "{P2}entry f
fn f(v.0: obj, s.1: obj) -> obj {{
  unpack v.0 P #0(v.101: obj, w.1001: obj)
  unpack v.101 P #0(v.102: obj, w.1002: obj)
  dup s.1
  let e.3: obj = con P #0(s.1, s.1)
  dup w.1002
  let g.4: obj = con P #0(w.1002, e.3)
  decref v.0
  return g.4
}}
"
    ));
}

#[test]
fn a_release_moves_above_uses_of_all_its_kept_fields() {
    // 残すフィールドはどれも、上げた`release`の後に所有になる。`con`との間で、どの順に使っても越えられる
    for (first, second) in [("a.2", "b.3"), ("b.3", "a.2")] {
        let text = reuse_text(&format!(
            "{P2}entry f
fn f(x.0: obj, q.1: obj) -> obj {{
  unpack x.0 P #0(a.2: obj, b.3: obj)
  dup q.1
  let d.4: obj = con P #0(q.1, q.1)
  let n.5: int = extern std.String.byte_length({first})
  let m.6: int = extern std.String.byte_length({second})
  release x.0 P #0(a.2, b.3)
  let e.7: obj = con P #0(a.2, b.3)
  let g.8: obj = con P #0(d.4, e.7)
  return g.8
}}
"
        ));
        let release = text.find(": token = release x.").expect("a token");
        let con = text.find("let d.").expect("the first con");
        assert!(release < con, "{text}");
    }
}

#[test]
fn a_release_moves_within_a_later_block_after_a_move_in_an_earlier_one() {
    // 使いの位置は関数全体の通し番号で持つ。前のブロックで1つ上げた後も、後のブロックの中の位置で決める。`b1`の
    // `release`は`con`の直前へ上がり、`b2`の`release`は、残さない`c.13`の使いを越えない
    let text = reuse_text(&format!(
        "{BOOL}{P2}entry f
fn f(x.0: obj, y.1: obj, q.2: obj, c.3: enum) -> obj {{
  unpack x.0 P #0(a.4: obj, b.5: obj)
  dup q.2
  let d.6: obj = con P #0(q.2, q.2)
  release x.0 P #0(a.4, b.5)
  switch c.3 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}
b1:
  unpack y.1 P #0(c.7: obj, e.8: obj)
  let g.9: obj = con P #0(a.4, b.5)
  release y.1 P #0(c.7, e.8)
  let h.10: obj = con P #0(c.7, e.8)
  let i.11: obj = con P #0(g.9, h.10)
  let j.12: obj = con P #0(d.6, i.11)
  return j.12
b2:
  unpack y.1 P #0(c.13: obj, e.14: obj)
  let g.15: obj = con P #0(a.4, b.5)
  let n.16: int = extern std.String.byte_length(c.13)
  release y.1 P #0(_, e.14)
  let i.17: obj = con P #0(g.15, e.14)
  let j.18: obj = con P #0(d.6, i.17)
  return j.18
}}
"
    ));
    insta::assert_snapshot!(function(&text, "f"), @"
    fn f(x.0: obj, y.1: obj, q.2: obj, c.3: enum) -> obj {
      unpack x.0 P #0(a.4: obj, b.5: obj)
      dup q.2
      let r.6: token = release x.0 P #0(a.4, b.5)
      let d.7: obj = con P #0(q.2, q.2) reuse r.6 in place
      switch c.3 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      unpack y.1 P #0(c.8: obj, e.9: obj)
      let r.10: token = release y.1 P #0(c.8, e.9)
      let g.11: obj = con P #0(a.4, b.5) reuse r.10 in place
      let h.12: obj = con P #0(c.8, e.9)
      let i.13: obj = con P #0(g.11, h.12)
      let j.14: obj = con P #0(d.7, i.13)
      return j.14
    b2:
      unpack y.1 P #0(c.15: obj, e.16: obj)
      let g.17: obj = con P #0(a.4, b.5)
      let n.18: int = extern std.String.byte_length(c.15)
      let r.19: token = release y.1 P #0(_, e.16)
      let i.20: obj = con P #0(g.17, =e.16) reuse r.19 in place
      let j.21: obj = con P #0(d.7, i.20)
      return j.21
    }
    ");
}

#[test]
fn a_moved_release_without_a_partner_stays_put() {
    // 前にある `con` は1語の箱なので、2語の `ys` の箱とは組にならない
    assert_unchanged(&format!(
        "layout Box {{ Box(tobj) }}\n{}",
        map_loop(
            "",
            "  let x.3: int = unbox x.12
  let t.13: tobj = box x.3
  let d.7: obj = con Box #0(t.13)
  decref acc.1
  release ys.2 core.Prelude.List #1(_, rest.4)
  tail call go(d.7, rest.4)
",
        )
    ));
}

/// 2つの `release` が同じブロックで上がる。`blocker` は2つの `con` の間に置く文である。
fn two_moves(blocker: &str) -> String {
    format!(
        "layout P {{ P(tobj, tobj) }}
layout T {{ T(tobj, tobj, tobj, int) }}
entry f
fn f(x.0: obj, y.1: obj, p.2: tobj, q.3: tobj) -> obj {{
  unpack x.0 P #0(a.4: tobj, b.5: tobj)
  unpack y.1 P #0(c.6: tobj, d.7: tobj)
  dup p.2
  let e.8: obj = con P #0(p.2, q.3)
{blocker}  let g.10: obj = con P #0(p.2, e.8)
  release x.0 P #0(a.4, _)
  release y.1 P #0(_, d.7)
  let h.11: obj = con T #0(g.10, a.4, d.7, n.9)
  return h.11
}}
"
    )
}

#[test]
fn two_releases_move_up_in_one_block() {
    // 間に何もなければ、先の `release` が前の `con` へ、後の `release` が後ろの `con` へ上がり、順は変わらない
    let text = two_moves("").replace("  let e.8", "  let n.9: int = unbox b.5\n  let e.8");
    insta::assert_snapshot!(function(&reuse_text(&text), "f"), @"
    fn f(x.0: obj, y.1: obj, p.2: tobj, q.3: tobj) -> obj {
      unpack x.0 P #0(a.4: tobj, b.5: tobj)
      unpack y.1 P #0(c.6: tobj, d.7: tobj)
      dup p.2
      let n.8: int = unbox b.5
      let r.9: token = release x.0 P #0(a.4, _)
      let e.10: obj = con P #0(p.2, q.3) reuse r.9 in place
      let r.11: token = release y.1 P #0(_, d.7)
      let g.12: obj = con P #0(p.2, e.10) reuse r.11 in place
      let h.13: obj = con T #0(g.12, a.4, d.7, n.8)
      return h.13
    }
    ");
    // x の残さないフィールド b.5 を2つの `con` の間で読むので、x の `release` は後ろの `con` までしか上がらない。y の
    // `release` は前の `con` へ上がるので、2つの `release` の順が入れ替わる
    let text = two_moves("  let n.9: int = unbox b.5\n");
    insta::assert_snapshot!(function(&reuse_text(&text), "f"), @"
    fn f(x.0: obj, y.1: obj, p.2: tobj, q.3: tobj) -> obj {
      unpack x.0 P #0(a.4: tobj, b.5: tobj)
      unpack y.1 P #0(c.6: tobj, d.7: tobj)
      dup p.2
      let r.8: token = release y.1 P #0(_, d.7)
      let e.9: obj = con P #0(p.2, q.3) reuse r.8 in place
      let n.10: int = unbox b.5
      let r.11: token = release x.0 P #0(a.4, _)
      let g.12: obj = con P #0(p.2, e.9) reuse r.11 in place
      let h.13: obj = con T #0(g.12, a.4, d.7, n.10)
      return h.13
    }
    ");
}

#[test]
fn a_moved_decref_source() {
    // レコードの更新の形で、`decref` が新しい `con` の後にある
    let text = "\
layout Stats { Stats(int, int) }
entry bump
fn bump(st.0: obj) -> obj {
  unpack st.0 Stats #0(n.1: int, k.2: int)
  let m.3: int = extern \"core.Prelude.Num Int.+\"(n.1, 1)
  let d.4: obj = con Stats #0(m.3, 0)
  decref st.0
  return d.4
}
";
    insta::assert_snapshot!(reuse_text(text), @r#"
    layout Stats { Stats(int, int) }
    entry bump
    fn bump(st.0: obj) -> obj {
      unpack st.0 Stats #0(n.1: int, k.2: int)
      let m.3: int = extern "core.Prelude.Num Int.+"(n.1, 1)
      let r.4: token = release st.0 Stats #0(_, _)
      let d.5: obj = con Stats #0(m.3, 0) reuse r.4 in place
      return d.5
    }
    "#);
}

#[test]
fn a_moved_source_keeps_its_skips() {
    // 残すフィールド a.2 は、上げた `release` の後に所有になるので、`con` は元と同じ位置の a.2 を書かない
    let text = format!(
        "{P2}entry f
fn f(x.0: obj, q.1: obj) -> obj {{
  unpack x.0 P #0(a.2: obj, b.3: obj)
  dup a.2
  let d.4: obj = con P #0(a.2, q.1)
  release x.0 P #0(a.2, _)
  let e.5: obj = con P #0(d.4, a.2)
  return e.5
}}
"
    );
    insta::assert_snapshot!(reuse_text(&text), @"
    layout P { P(obj, obj) }
    entry f
    fn f(x.0: obj, q.1: obj) -> obj {
      unpack x.0 P #0(a.2: obj, b.3: obj)
      dup a.2
      let r.4: token = release x.0 P #0(a.2, _)
      let d.5: obj = con P #0(=a.2, q.1) reuse r.4 in place
      let e.6: obj = con P #0(d.5, a.2)
      return e.6
    }
    ");
}

#[test]
fn a_release_does_not_move_to_the_con_that_is_the_last_use() {
    // `d.4`の`con`は、残すフィールドを分解した変数を使うので越えられず、その直前も上げる先でない
    let text = format!(
        "{P2}layout Box {{ Box(obj) }}
entry f
fn f(x.0: obj) -> obj {{
  unpack x.0 P #0(a.1: obj, b.2: obj)
  unpack a.1 Box #0(c.3: obj)
  dup c.3
  dup c.3
  let d.4: obj = con P #0(c.3, c.3)
  release x.0 P #0(a.1, _)
  let e.5: obj = con P #0(d.4, a.1)
  return e.5
}}
"
    );
    insta::assert_snapshot!(function(&reuse_text(&text), "f"), @"
    fn f(x.0: obj) -> obj {
      unpack x.0 P #0(a.1: obj, b.2: obj)
      unpack a.1 Box #0(c.3: obj)
      dup c.3
      dup c.3
      let d.4: obj = con P #0(c.3, c.3)
      let r.5: token = release x.0 P #0(a.1, _)
      let e.6: obj = con P #0(d.4, a.1) reuse r.5 in place
      return e.6
    }
    ");
}

#[test]
fn a_release_does_not_move_above_the_release_that_owns_its_value() {
    // `x.0`の`release`が`e.3`の前へ上がった後も、元の位置の文は`a.5`を使う。`a.5`の`release`は、それを越えて
    // `h.4`の前へは上がらない
    let text = format!(
        "{P2}entry f
fn f(x.0: obj, s.1: obj, t.2: obj, u.11: obj, v.12: obj) -> obj {{
  unpack x.0 P #0(a.5: obj, b.6: obj)
  unpack a.5 P #0(c.7: obj, d.8: obj)
  let e.3: obj = con P #0(s.1, t.2)
  let h.4: obj = con P #0(u.11, v.12)
  release x.0 P #0(a.5, _)
  release a.5 P #0(c.7, _)
  let g.9: obj = con P #0(e.3, c.7)
  let k.10: obj = con P #0(h.4, g.9)
  return k.10
}}
"
    );
    insta::assert_snapshot!(function(&reuse_text(&text), "f"), @"
    fn f(x.0: obj, s.1: obj, t.2: obj, u.3: obj, v.4: obj) -> obj {
      unpack x.0 P #0(a.5: obj, b.6: obj)
      unpack a.5 P #0(c.7: obj, d.8: obj)
      let r.9: token = release x.0 P #0(a.5, _)
      let e.10: obj = con P #0(s.1, t.2) reuse r.9 in place
      let h.11: obj = con P #0(u.3, v.4)
      let r.12: token = release a.5 P #0(c.7, _)
      let g.13: obj = con P #0(e.10, c.7) reuse r.12 in place
      let k.14: obj = con P #0(h.11, g.13)
      return k.14
    }
    ");
}

#[test]
fn reuse_of_a_function_does_not_depend_on_the_rest_of_the_program() {
    let f = "\
fn f(x.0: obj) -> obj {
  unpack x.0 P #0(a.1: obj, b.2: obj)
  release x.0 P #0(a.1, b.2)
  let d.3: obj = con P #0(b.2, a.1)
  return d.3
}
";
    let other = "\
fn h(y.0: obj, z.1: obj) -> obj {
  unpack y.0 P #0(a.2: obj, b.3: obj)
  release y.0 P #0(a.2, b.3)
  unpack z.1 P #0(c.4: obj, d.5: obj)
  release z.1 P #0(c.4, d.5)
  let e.6: obj = con P #0(a.2, d.5)
  let g.7: obj = con P #0(c.4, b.3)
  let k.8: obj = con P #0(e.6, g.7)
  return k.8
}
";
    let alone = reuse_text(&format!("{P2}entry f\n{f}"));
    let together = reuse_text(&format!("{P2}entry h\n{other}{f}"));
    assert_eq!(function(&alone, "f"), function(&together, "f"));
}

#[test]
fn swapping_tuple_elements_still_reuses_the_box() {
    // 構造体の `unbox` の箱を解く `release unboxed` も reuse の元になる。組の要素を入れ替えて箱に戻す形では、今までの
    // `release` と `con … reuse` の組が構造体の後も残る
    // (docs/spec/lir.md の「reuse の元」)
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry swap
internal uniform from 0 fn swap(p.0: (,){float, float}) -> (,){float, float} {
  unpack p.0 (,) #0(a.1: float, b.2: float)
  let q.3: (,){float, float} = con (,) #0(b.2, a.1)
  return q.3
}
";
    insta::assert_snapshot!(function(&passes_text(text, Pass::Reuse), "swap"), @"
    internal uniform from 0 fn swap(p.0: tobj) -> tobj {
      let (p.0.1: tobj, p.1.2: tobj) = unbox p.0 (,)
      let r.3: token = release unboxed p.0 (,) #0(p.0.1, p.1.2)
      let q.4: obj = con (,) #0(p.1.2, p.0.1) reuse r.3 in place
      return q.4
    }
    ");
}

#[test]
fn a_decref_of_an_unboxed_box_becomes_a_marked_token() {
    // 葉をどれも残さない箱は、Perceus が `decref` で手放す。構築子は構造体の `unbox` で分かっているので reuse の元に
    // なり、token を作る `release` にも印を付ける。箱がダミーなら空の token を作るためである
    let text = "\
layout Tok { Tok(int, float) }
entry bump
internal uniform from 0 fn bump(t.0: Tok{int, float}) -> Tok{int, float} {
  unpack t.0 Tok #0(n.1: int, x.2: float)
  let m.3: int = extern \"core.Prelude.Num Int.+\"(n.1, 1)
  let s.4: Tok{int, float} = con Tok #0(m.3, x.2)
  return s.4
}
";
    insta::assert_snapshot!(function(&passes_text(text, Pass::Reuse), "bump"), @r#"
    internal uniform from 0 fn bump(t.0: tobj) -> tobj {
      let (t.0.1: int, t.1.2: float) = unbox t.0 Tok
      let r.3: token = release unboxed t.0 Tok #0(_, _)
      let m.4: int = extern "core.Prelude.Num Int.+"(t.0.1, 1)
      let s.5: obj = con Tok #0(m.4, =t.1.2) reuse r.3 in place
      return s.5
    }
    "#);
}

/// 2つの生の語を持つ配置。分かっている構築子の値の`decref`がtokenの元になる。
const Q: &str = "layout Q { Q(int, int) }\n";

/// 引数`x.{i}`(`i`は`range`)を分解して手放す文。欄0の変数は`m.{1000 + i}`で、`con Q #0(m.{1000 + i}, ..)`は
/// `x.{i}`のtokenを使うときだけ欄0を書かない。
fn released(range: std::ops::Range<usize>) -> String {
    range
        .map(|i| {
            format!(
                "  unpack x.{i} Q #0(m.{m}: int, n.{n}: int)\n  decref x.{i}\n",
                m = 1000 + i,
                n = 2000 + i
            )
        })
        .collect()
}

/// 引数`x.{i}: obj`の並び。読み戻すと変数は定義の順に番号を振り直すので、`params`の後の変数の番号はずれる。
fn params(range: std::ops::Range<usize>) -> String {
    range.map(|i| format!(", x.{i}: obj")).collect()
}

fn decrefs(range: std::ops::Range<usize>) -> String {
    range.map(|i| format!("  decref x.{i}\n")).collect()
}

/// `needle`を含む行の数。
fn lines_with(text: &str, needle: &str) -> usize {
    text.lines().filter(|line| line.contains(needle)).count()
}

/// `needle`を含む最初の行。
fn line_with<'a>(text: &'a str, needle: &str) -> &'a str {
    let line = text.lines().find(|line| line.contains(needle));
    line.unwrap_or_else(|| panic!("no line with {needle:?}\n{text}"))
}

#[test]
fn a_source_beyond_the_limit_pushes_out_the_first_token() {
    // 道は`TOKEN_LIMIT`個のtokenまでしか持たないので、最初のtokenが道を出る。自分のブロックで出たので元の文のまま
    // 残り、`con`は最も後のtokenを使う。最初のtokenなら欄0を書かずに済んだ(docs/spec/lir.mdの「組の選び方」)
    let n = reuse::TOKEN_LIMIT + 1;
    let text = format!(
        "{Q}entry f
fn f(c.9999: int{params}) -> obj {{
{released}  let d.3000: obj = con Q #0(m.1000, c.9999)
  return d.3000
}}
",
        params = params(0..n),
        released = released(0..n),
    );
    let shown = reuse_text(&text);
    assert_eq!(lines_with(&shown, ": token = release"), 1, "{shown}");
    assert!(shown.contains("\n  decref x.1\n"), "{shown}");
    let last = line_with(&shown, ": token = release");
    assert!(last.contains(&format!("release x.{n} ")), "{shown}");
    let con = line_with(&shown, "= con Q");
    assert!(con.contains(" reuse r.") && !con.contains("=m"), "{shown}");
}

/// `x.0`のtokenを`switch`の前で作り、`b1`より下で`TOKEN_LIMIT`個の元が`x.0`のtokenを道から押し出す。`b2`は
/// `x.0`のtokenで欄0を書かずに済む。`evicting`は押し出すブロックの本体で、`b1`か、`b1`の下の`switch`の行き先に置く。
fn evicted_in_one_arm(nested: bool) -> String {
    let k = reuse::TOKEN_LIMIT;
    let evicting = format!(
        "{released}  let d.3000: obj = con Q #0(m.1000, 1)\n  return d.3000\n",
        released = released(1..k + 1)
    );
    let b1 = if nested {
        format!(
            "  switch e.9998 core.Prelude.Bool {{ #0 -> b3, #1 -> b4 }}
b2:
  let d.3001: obj = con Q #0(m.1000, 2)
{decrefs}  return d.3001
b3:
{evicting}b4:
{rest}  return x.1
",
            decrefs = decrefs(1..k + 1),
            rest = decrefs(2..k + 1)
        )
    } else {
        format!(
            "{evicting}b2:
  let d.3001: obj = con Q #0(m.1000, 2)
{decrefs}  return d.3001
",
            decrefs = decrefs(1..k + 1)
        )
    };
    format!(
        "{BOOL}{Q}entry f
fn f(c.9999: enum, e.9998: enum{params}) -> obj {{
{released}  switch c.9999 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}
b1:
{b1}}}
",
        params = params(0..k + 1),
        released = released(0..1),
    )
}

#[test]
fn a_token_pushed_out_in_one_arm_is_dropped_there_and_reused_in_its_sibling() {
    let shown = reuse_text(&evicted_in_one_arm(false));
    let f = function(&shown, "f");
    assert_eq!(lines_with(&f, "drop_token"), 1, "{f}");
    let (b1, b2) = f.split_once("\nb2:").expect("b2");
    assert!(b1.contains("b1:\n  drop_token r."), "{f}");
    assert!(line_with(b2, "= con Q").contains("(=m."), "{f}");
    assert!(!line_with(b1, "= con Q").contains("=m."), "{f}");
}

#[test]
fn a_token_pushed_out_below_a_nested_switch_is_dropped_once_at_the_outer_entry() {
    // b1より下のどこでも使わないので、b1のエントリで1回だけ手放す。b3とb4は手放さない
    let shown = reuse_text(&evicted_in_one_arm(true));
    let f = function(&shown, "f");
    assert_eq!(lines_with(&f, "drop_token"), 1, "{f}");
    assert!(f.contains("b1:\n  drop_token r."), "{f}");
    let (_, b2) = f.split_once("\nb2:").expect("b2");
    assert!(line_with(b2, "= con Q").contains("(=m."), "{f}");
}

#[test]
fn only_the_latest_tokens_cross_a_wide_switch() {
    // n個の元の後のn + 1腕の`switch`で、腕kはk番目のtokenで欄0を書かずに済む。上限がなければ、どの腕もほかの腕の
    // tokenをみな手放し、`drop_token`はnの2乗になる。行き先へ渡るのは最後の`TOKEN_LIMIT`個のtokenだけで、ほかの
    // 腕は渡ったtokenのどれかを、欄0を書いて使う
    let n = 64;
    let arms: String = (0..n).map(|k| format!("{k} -> b{}, ", k + 1)).collect();
    let bodies: String = (0..n)
        .map(|k| {
            format!(
                "b{b}:\n  let d.{d}: obj = con Q #0(m.{m}, 1)\n  return d.{d}\n",
                b = k + 1,
                d = 3000 + k,
                m = 1000 + k
            )
        })
        .collect();
    let text = format!(
        "{Q}entry f
fn f(c.9999: int{params}) -> obj {{
{released}  switch c.9999 {{ {arms}_ -> b{default} }}
{bodies}b{default}:
  let s.9000: obj = extern \"core.Prelude.Show Int.show\"(c.9999)
  return s.9000
}}
",
        params = params(0..n),
        released = released(0..n),
        default = n + 1,
    );
    let shown = reuse_text(&text);
    assert_eq!(lines_with(&shown, " reuse r."), n, "{shown}");
    let drops = lines_with(&shown, "drop_token");
    assert!(
        drops <= reuse::TOKEN_LIMIT * (n + 1),
        "{drops} drops\n{shown}"
    );
    let skips = lines_with(&shown, "(=m.");
    assert_eq!(skips, reuse::TOKEN_LIMIT, "{shown}");
}
