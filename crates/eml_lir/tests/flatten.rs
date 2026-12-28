//! 開くパス (docs/spec/lir.md の「開く」)。構造体はまだソースから作られない
//! ので、手で書いた構造体の LIR を box の挿入から開くパスまで通す。

use crate::common::{erase_origins, function};
use eml_lir::text::{read, write};
use eml_lir::{Pass, passes_until, verify_flattened};

const VEC3: &str = "layout Vec3 { Vec3(float, float, float) }\n";
const PAIR: &str = "layout (,) { (,)(tobj, tobj) }\n";
const OPTION: &str = "layout Option { None, Some(tobj) }\n";

/// 開いた後の表示。表示を読み直すと同じ表示に戻り、読み直したものが開いた後の段の verifier を通ることも確かめる。
fn flatten_text(text: &str) -> String {
    let mut program = read(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    passes_until(&mut program, Pass::Flatten);
    let shown = write(&erase_origins(&program));
    let parsed = read(&shown).unwrap_or_else(|error| panic!("{error}\n{shown}"));
    assert_eq!(
        write(&erase_origins(&parsed)),
        shown,
        "the printed LIR must read back"
    );
    if let Err(error) = verify_flattened(&parsed) {
        panic!("the LIR read back must verify: {error}\n{shown}");
    }
    shown
}

#[test]
fn con_and_unpack_of_a_struct_vanish() {
    // 構造体の `con` は消え、束縛した変数の葉は `con` の引数になる。定数の引数はそのまま定数の葉になる。`unpack` も
    // 消え、フィールドの変数は値の葉に置き換わる
    let text = format!(
        "{VEC3}entry f
fn f(x.0: float, y.1: float) -> float {{
  let v.2: Vec3{{float, float, float}} = con Vec3 #0(x.0, y.1, 1.5)
  unpack v.2 Vec3 #0(a.3: float, b.4: float, c.5: float)
  let s.6: float = extern \"core.Prelude.Num Float.+\"(a.3, c.5)
  return s.6
}}
"
    );
    insta::assert_snapshot!(function(&flatten_text(&text), "f"), @r#"
    fn f(x.0: float, y.1: float) -> float {
      let s.2: float = extern "core.Prelude.Num Float.+"(x.0, 1.5)
      return s.2
    }
    "#);
}

#[test]
fn box_builds_the_layout_con() {
    // 構造体の箱は配置の `con` で、葉を配置の宣言したフィールドの Repr に合わせる。`Ball` の `tobj` のフィールドに入る
    // `Vec3` は再帰で箱にし、`float` のフィールドには葉をそのまま入れる。`(Int, Float)` の箱はどちらのフィールドも
    // `tobj` なので、葉をそれぞれ `box` する
    // (docs/spec/lir.md の「開く」)
    let text = format!(
        "{VEC3}{PAIR}{OPTION}layout Ball {{ Ball(tobj, float) }}
entry f
fn f(b.0: Ball{{Vec3{{float, float, float}}, float}}, p.1: (,){{int, float}}) -> obj {{
  let o.2: tobj = con Option #1(b.0)
  let q.3: tobj = con Option #1(p.1)
  let t.4: obj = con (,) #0(o.2, q.3)
  return t.4
}}
"
    );
    insta::assert_snapshot!(function(&flatten_text(&text), "f"), @"
    fn f(b.0.0: float, b.1.1: float, b.2.2: float, b.3.3: float, p.0.4: int, p.1.5: float) -> obj {
      let b.6: obj = con Vec3 #0(b.0.0, b.1.1, b.2.2)
      let b.7: obj = con Ball #0(b.6, b.3.3)
      let o.8: tobj = con Option #1(b.7)
      let p.9: tobj = box p.0.4
      let p.10: tobj = box p.1.5
      let p.11: obj = con (,) #0(p.9, p.10)
      let q.12: tobj = con Option #1(p.11)
      let t.13: obj = con (,) #0(o.8, q.12)
      return t.13
    }
    ");
}

#[test]
fn a_struct_result_received_by_a_tobj_variable_is_boxed_as_obj() {
    // 構造体を返す関数の結果を`tobj`の変数で受けると、boxの挿入は箱を`tobj`の変数に束縛する。`con`が束縛するのは`obj`
    // なので、開くパスは箱を新しい`obj`の変数に束縛し、`apply`、`tobj`のフィールド、`return`の使いをそれに替える
    let text = format!(
        "{PAIR}entry f
fn g(n.0: int) -> (,){{int, obj lin}} lin {{
  let s.1: obj lin = const \"s\"
  let p.2: (,){{int, obj lin}} lin = con (,) #0(n.0, s.1)
  return p.2
}}
fn f(c.0: tobj, n.1: int) -> tobj poly {{
  let r.2: tobj poly = call g(n.1)
  let q.3: tobj poly = apply c.0(r.2)
  let r.4: tobj poly = call g(n.1)
  let q.5: obj poly = con (,) #0(q.3, r.4)
  let r.6: tobj poly = call g(n.1)
  let q.7: tobj poly = apply c.0(q.5)
  let u.8: unit = drop q.7
  return r.6
}}
"
    );
    insta::assert_snapshot!(function(&flatten_text(&text), "f"), @"
    fn f(c.0: tobj, n.1: int) -> tobj poly {
      let (r.0.2: int, r.1.3: obj poly) = call g(n.1)
      let r.4: tobj = box r.0.2
      let r.5: obj poly = con (,) #0(r.4, r.1.3)
      let q.6: tobj poly = apply c.0(r.5)
      let (r.0.7: int, r.1.8: obj poly) = call g(n.1)
      let r.9: tobj = box r.0.7
      let r.10: obj poly = con (,) #0(r.9, r.1.8)
      let q.11: obj poly = con (,) #0(q.6, r.10)
      let (r.0.12: int, r.1.13: obj poly) = call g(n.1)
      let r.14: tobj = box r.0.12
      let r.15: obj poly = con (,) #0(r.14, r.1.13)
      let q.16: tobj poly = apply c.0(q.11)
      let u.17: unit = drop q.16
      return r.15
    }
    ");
}

#[test]
fn a_leaf_from_an_unbox_is_not_reboxed() {
    // 箱の `tobj` のフィールドから取り出した葉を同じ関数の中で箱に戻すときは、`box` せずにそのフィールドの語を渡す。
    // 組の要素を入れ替えて箱に戻すとき、要素ごとに `Float` の箱を作らないためである。取り出した葉はほかに使われない
    // ので、`unbox` も残らない
    let text = format!(
        "{PAIR}entry swap
internal uniform from 0 fn swap(p.0: (,){{float, float}}) -> (,){{float, float}} {{
  unpack p.0 (,) #0(a.1: float, b.2: float)
  let q.3: (,){{float, float}} = con (,) #0(b.2, a.1)
  return q.3
}}
"
    );
    insta::assert_snapshot!(function(&flatten_text(&text), "swap"), @"
    internal uniform from 0 fn swap(p.0: tobj) -> tobj {
      let (p.0.1: tobj, p.1.2: tobj) = unbox p.0 (,)
      let q.3: obj = con (,) #0(p.1.2, p.0.1)
      return q.3
    }
    ");
}

#[test]
fn unbox_becomes_a_multi_def_with_unused_leaves_skipped() {
    // 構造体の `unbox` は箱のフィールドを読んで葉を定義する1つの文になる。使わない葉は `_` と書き、読まない
    let text = format!(
        "{VEC3}entry f
internal uniform from 0 fn f(v.0: Vec3{{float, float, float}}) -> float {{
  unpack v.0 Vec3 #0(x.1: float, y.2: float, z.3: float)
  return y.2
}}
"
    );
    insta::assert_snapshot!(function(&flatten_text(&text), "f"), @"
    internal uniform from 0 fn f(v.0: tobj) -> tobj {
      let (_, v.1.1: float, _) = unbox v.0 Vec3
      let y.2: tobj = box v.1.1
      return y.2
    }
    ");
}

#[test]
fn unit_leaves_make_no_variables() {
    // `unit` の葉は変数を作らず、使う所は `()` になる。`unit` でない葉が1つだけの構造体は、値を1つ受け渡す。`apply` の
    // 引数と結果は一様なので、`int` の箱でなく `P` の箱で受け渡す
    let text = "\
layout P { P(tobj, int) }
entry g
fn g(p.0: P{unit, int}) -> P{unit, int} {
  return p.0
}
fn f(n.0: int, c.6: tobj) -> unit {
  let p.1: P{unit, int} = con P #0((), n.0)
  let q.2: P{unit, int} = call g(p.1)
  let w.7: P{unit, int} = apply c.6(q.2)
  unpack w.7 P #0(u.3: unit, m.4: int)
  let r.5: unit = extern core.Prelude.check_index(m.4, m.4)
  return u.3
}
";
    let shown = flatten_text(text);
    insta::assert_snapshot!(function(&shown, "g"), @"
    fn g(p.1.0: int) -> int {
      return p.1.0
    }
    ");
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(n.0: int, c.1: tobj) -> unit {
      let q.1.2: int = call g(n.0)
      let q.3: obj = con P #0((), q.1.2)
      let w.4: tobj = apply c.1(q.3)
      let (_, w.1.5: int) = unbox w.4 P
      let r.6: unit = extern core.Prelude.check_index(w.1.5, w.1.5)
      return ()
    }
    ");
}

#[test]
fn calls_applies_and_returns_carry_leaves() {
    // 関数の引数、直接の呼び出しの引数、ブロックの引数と `jump` の実引数を葉の並びに開く。構造体の結果は複数の値の
    // `let` で受け、`return` は値の並びを返す。関数の結果も値の並びになる。`apply` の引数と結果と、一様な変種を指す
    // `closure` の引数は一様なので、構造体の箱で渡す
    let vec3 = "Vec3{float, float, float}";
    let text = format!(
        "{VEC3}entry add
fn add(a.0: {vec3}, b.1: {vec3}) -> {vec3} {{
  unpack a.0 Vec3 #0(x.2: float, y.3: float, z.4: float)
  unpack b.1 Vec3 #0(u.5: float, v.6: float, w.7: float)
  let p.8: float = extern \"core.Prelude.Num Float.+\"(x.2, u.5)
  let q.9: float = extern \"core.Prelude.Num Float.+\"(y.3, v.6)
  let r.10: float = extern \"core.Prelude.Num Float.+\"(z.4, w.7)
  let s.11: {vec3} = con Vec3 #0(p.8, q.9, r.10)
  return s.11
}}
fn f(a.0: {vec3}, c.1: tobj) -> {vec3} {{
  let s.2: {vec3} = call add(a.0, a.0)
  let t.3: {vec3} = apply c.1(s.2)
  let k.4: tobj = closure add(t.3)
  let r.5: {vec3} = apply k.4(a.0)
  jump b1(r.5)
b1(m.6: {vec3}):
  return m.6
}}
"
    );
    let shown = flatten_text(&text);
    insta::assert_snapshot!(function(&shown, "add"), @r#"
    fn add(a.0.0: float, a.1.1: float, a.2.2: float, b.0.3: float, b.1.4: float, b.2.5: float) -> (float, float, float) {
      let p.6: float = extern "core.Prelude.Num Float.+"(a.0.0, b.0.3)
      let q.7: float = extern "core.Prelude.Num Float.+"(a.1.1, b.1.4)
      let r.8: float = extern "core.Prelude.Num Float.+"(a.2.2, b.2.5)
      return (p.6, q.7, r.8)
    }
    "#);
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(a.0.0: float, a.1.1: float, a.2.2: float, c.3: tobj) -> (float, float, float) {
      let (s.0.4: float, s.1.5: float, s.2.6: float) = call add(a.0.0, a.1.1, a.2.2, a.0.0, a.1.1, a.2.2)
      let s.7: obj = con Vec3 #0(s.0.4, s.1.5, s.2.6)
      let t.8: tobj = apply c.3(s.7)
      let (_, _, _) = unbox t.8 Vec3
      let k.9: tobj = closure add$uniform(t.8)
      let a.10: obj = con Vec3 #0(a.0.0, a.1.1, a.2.2)
      let r.11: tobj = apply k.9(a.10)
      let (r.0.12: float, r.1.13: float, r.2.14: float) = unbox r.11 Vec3
      jump b1(r.0.12, r.1.13, r.2.14)
    b1(m.0.15: float, m.1.16: float, m.2.17: float):
      return (m.0.15, m.1.16, m.2.17)
    }
    ");
}

#[test]
fn a_call_that_never_returns_binds_a_struct_to_dummy_leaves() {
    // 戻らない呼び出し (`never` の操作の `clause`、`exit`) の構造体の束縛は、`unr` の `obj` の変数で受け、葉をダミーの
    // 値で定義する。1語の位置 (`tobj`のフィールド) の使いは、boxの挿入が置いた`box`がダミーの葉から作る箱になる。
    // `t` は使われないが、縮約の前なので残る。制御が届かないので、どれも実行されない
    let text = format!(
        "{VEC3}{PAIR}{OPTION}effect Fail {{ never fail(tobj) -> never }}
entry f
yields fn f(s.2: obj) -> Vec3{{float, float, float}} {{
  let v.3: Vec3{{float, float, float}} = clause Fail.fail(s.2)
  let o.4: tobj = con Option #1(v.3)
  let t.5: obj = con (,) #0(o.4, v.3)
  return v.3
}}
fn g(n.0: int) -> (,){{obj, int}} {{
  let p.1: (,){{obj, int}} = extern std.Prelude.exit(n.0)
  return p.1
}}
"
    );
    let shown = flatten_text(&text);
    insta::assert_snapshot!(function(&shown, "f"), @"
    yields fn f(s.0: obj) -> (float, float, float) {
      let v.1: obj = clause Fail.fail(s.0)
      let v.2: obj = con Vec3 #0(0.0, 0.0, 0.0)
      let o.3: tobj = con Option #1(v.2)
      let v.4: obj = con Vec3 #0(0.0, 0.0, 0.0)
      let t.5: obj = con (,) #0(o.3, v.4)
      return (0.0, 0.0, 0.0)
    }
    ");
    insta::assert_snapshot!(function(&shown, "g"), @"
    fn g(n.0: int) -> (obj, int) {
      let p.1: obj = extern std.Prelude.exit(n.0)
      let p.0.2: obj = prim dummy()
      return (p.0.2, 0)
    }
    ");
}

#[test]
fn the_dummy_leaves_of_a_call_that_never_returns_are_unr() {
    // 構造体が `lin` の葉を持っても、戻らない呼び出しの葉のダミーは `unr` である。使われない葉は Perceus が手放すが、
    // V1 は `unr` でない変数の `decref` を拒むので、`lin` のダミーは verifier を通らない。制御が届かないので、
    // 手放す命令は実行されない (docs/spec/lir.md の「開く」)
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry h
fn h(n.0: int) -> unit {
  let p.1: (,){obj lin, int} lin = extern std.Prelude.exit(n.0)
  return ()
}
";
    let mut program = read(text).unwrap_or_else(|error| panic!("{error}"));
    passes_until(&mut program, Pass::Perceus);
    insta::assert_snapshot!(function(&write(&erase_origins(&program)), "h"), @"
    fn h(n.0: int) -> unit {
      let p.1: obj = extern std.Prelude.exit(n.0)
      decref p.1
      let p.0.2: obj = prim dummy()
      decref p.0.2
      return ()
    }
    ");
}

#[test]
fn a_struct_drop_drops_each_rc_leaf() {
    // 構造体の `drop` は、RC の対象の葉ごとの `drop` になる。結果の `unit` の変数は `()` に置き換わる
    let text = "\
layout T { T(tobj, tobj, tobj) }
entry f
fn f(t.0: T{obj lin, int, tobj poly} lin) -> unit {
  let u.1: unit = drop t.0
  return u.1
}
";
    insta::assert_snapshot!(function(&flatten_text(text), "f"), @"
    fn f(t.0.0: obj lin, t.1.1: int, t.2.2: tobj poly) -> unit {
      let u.3: unit = drop t.0.0
      let u.4: unit = drop t.2.2
      return ()
    }
    ");
}

#[test]
fn a_nested_struct_is_unboxed_from_its_tobj_field() {
    // 箱の `tobj` のフィールドにある入れ子の構造体は、外の `unbox` に続く構造体の `unbox` で開く。入れ子の葉をどれも
    // 使わなければ、その `unbox` は消え、外の `unbox` もそのフィールドを読まない
    let ball = "Ball{Vec3{float, float, float}, float}";
    let text = format!(
        "{VEC3}layout Ball {{ Ball(tobj, float) }}
entry inner
internal uniform from 0 fn inner(b.0: {ball}) -> float {{
  unpack b.0 Ball #0(v.1: Vec3{{float, float, float}}, r.2: float)
  unpack v.1 Vec3 #0(x.3: float, y.4: float, z.5: float)
  let s.6: float = extern \"core.Prelude.Num Float.+\"(y.4, r.2)
  return s.6
}}
internal uniform from 0 fn outer(b.0: {ball}) -> float {{
  unpack b.0 Ball #0(v.1: Vec3{{float, float, float}}, r.2: float)
  return r.2
}}
"
    );
    let shown = flatten_text(&text);
    insta::assert_snapshot!(function(&shown, "inner"), @r#"
    internal uniform from 0 fn inner(b.0: tobj) -> tobj {
      let (b.0.1: tobj, b.3.2: float) = unbox b.0 Ball
      let (_, b.1.3: float, _) = unbox b.0.1 Vec3
      let s.4: float = extern "core.Prelude.Num Float.+"(b.1.3, b.3.2)
      let s.5: tobj = box s.4
      return s.5
    }
    "#);
    insta::assert_snapshot!(function(&shown, "outer"), @"
    internal uniform from 0 fn outer(b.0: tobj) -> tobj {
      let (_, b.3.1: float) = unbox b.0 Ball
      let r.2: tobj = box b.3.1
      return r.2
    }
    ");
}

#[test]
fn a_struct_unbox_leaves_the_lin_box_to_perceus() {
    // 構造体の `unbox` の後に、開くパスは `lin` の箱を手放す `drop` を置かない。箱を消費するかは道ごとに違うので、
    // 道ごとに手放すのは Perceus である (docs/spec/lir.md の「開く」)
    let text = "\
layout Tok { Tok(int, float) }
entry f
internal uniform from 0 fn f(t.0: Tok{int, float} lin) -> int {
  unpack t.0 Tok #0(a.1: int, b.2: float)
  return a.1
}
internal uniform from 0 fn kept(t.0: Tok{int, float} lin) -> Tok{int, float} lin {
  unpack t.0 Tok #0(a.1: int, b.2: float)
  let c.3: unit = extern core.Prelude.check_index(a.1, a.1)
  return t.0
}
";
    let shown = flatten_text(text);
    insta::assert_snapshot!(function(&shown, "f"), @"
    internal uniform from 0 fn f(t.0: tobj lin) -> tobj {
      let (t.0.1: int, _) = unbox t.0 Tok
      let a.2: tobj = box t.0.1
      return a.2
    }
    ");
    insta::assert_snapshot!(function(&shown, "kept"), @"
    internal uniform from 0 fn kept(t.0: tobj lin) -> tobj lin {
      let (t.0.1: int, _) = unbox t.0 Tok
      let c.2: unit = extern core.Prelude.check_index(t.0.1, t.0.1)
      return t.0
    }
    ");
}

#[test]
fn a_box_taken_from_a_struct_leaf_is_unboxed_from_the_leaf() {
    // 構造体の葉にある箱から構造体を取り出すと、`unbox` は葉の変数から読む
    let text = format!(
        "{VEC3}layout W {{ W(tobj, int) }}
entry g
fn g(v.0: Vec3{{float, float, float}} lin) -> float {{
  unpack v.0 Vec3 #0(x.1: float, y.2: float, z.3: float)
  return x.1
}}
fn f(s.0: W{{tobj lin, int}} lin) -> float {{
  unpack s.0 W #0(t.1: tobj lin, n.2: int)
  let r.3: float = call g(t.1)
  let q.4: float = extern \"core.Prelude.Num Float.+\"(r.3, 1.0)
  return q.4
}}
"
    );
    insta::assert_snapshot!(function(&flatten_text(&text), "f"), @r#"
    fn f(s.0.0: tobj lin, s.1.1: int) -> float {
      let (t.0.2: float, t.1.3: float, t.2.4: float) = unbox s.0.0 Vec3
      let r.5: float = call g(t.0.2, t.1.3, t.2.4)
      let q.6: float = extern "core.Prelude.Num Float.+"(r.5, 1.0)
      return q.6
    }
    "#);
}

#[test]
fn a_box_used_in_two_branches_is_unboxed_in_each() {
    // box の挿入は使う所ごとに取り出すので、二つの枝はそれぞれ構造体を取り出す
    let text = format!(
        "{VEC3}layout W {{ W(tobj, int) }}
layout core.Prelude.Bool {{ False, True }}
entry g
fn g(v.0: Vec3{{float, float, float}} lin) -> float {{
  unpack v.0 Vec3 #0(x.1: float, y.2: float, z.3: float)
  return x.1
}}
fn f(s.0: W{{tobj lin, int}} lin, c.1: enum) -> float {{
  unpack s.0 W #0(t.2: tobj lin, n.3: int)
  switch c.1 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}
b1:
  let r.4: float = call g(t.2)
  return r.4
b2:
  let q.5: float = call g(t.2)
  let u.6: float = extern \"core.Prelude.Num Float.+\"(q.5, 1.0)
  return u.6
}}
"
    );
    insta::assert_snapshot!(function(&flatten_text(&text), "f"), @r#"
    fn f(s.0.0: tobj lin, s.1.1: int, c.2: enum) -> float {
      switch c.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let (t.0.3: float, t.1.4: float, t.2.5: float) = unbox s.0.0 Vec3
      let r.6: float = call g(t.0.3, t.1.4, t.2.5)
      return r.6
    b2:
      let (t.0.7: float, t.1.8: float, t.2.9: float) = unbox s.0.0 Vec3
      let q.10: float = call g(t.0.7, t.1.8, t.2.9)
      let u.11: float = extern "core.Prelude.Num Float.+"(q.10, 1.0)
      return u.11
    }
    "#);
}

#[test]
fn a_box_from_a_tail_position_apply_is_opened_to_its_leaves() {
    // 構造体を返す関数の末尾の位置の `apply` も、結果は `tobj` の箱である。ほかの束縛と同じく箱を葉に開いて返すので、
    // 縮約は末尾呼び出しにしない (docs/spec/lir.md の「末尾の位置の呼び出し」)
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry f
fn f(k.0: obj) -> (,){float, float} {
  let p.1: (,){float, float} = apply k.0(1)
  return p.1
}
";
    insta::assert_snapshot!(function(&flatten_text(text), "f"), @"
    fn f(k.0: obj) -> (float, float) {
      let b.1: tobj = box 1
      let p.2: tobj = apply k.0(b.1)
      let (p.0.3: tobj, p.1.4: tobj) = unbox p.2 (,)
      let p.0.5: float = unbox p.0.3
      let p.1.6: float = unbox p.1.4
      return (p.0.5, p.1.6)
    }
    ");
}

#[test]
fn a_switch_on_a_constant_leaf_becomes_a_jump() {
    // 定数を引数にした構造体の `con` を分けて `switch` すると、葉を置き換えた `switch` は定数で分ける。合う case への
    // ジャンプにし、辺の入らなくなったブロックを落として番号を振り直す
    let text = format!(
        "{OPTION}layout Color {{ Red, Green }}
entry f
fn f(o.0: tobj) -> int {{
  let p.1: (,){{enum, tobj}} = con (,) #0(#1, o.0)
  unpack p.1 (,) #0(c.2: enum, x.3: tobj)
  switch c.2 Color {{ #0 -> b1, #1 -> b2 }}
b1:
  return 1
b2:
  switch x.3 Option {{ #0 -> b3, _ -> b4 }}
b3:
  return 2
b4:
  return 3
}}
"
    );
    insta::assert_snapshot!(function(&flatten_text(&format!("{PAIR}{text}")), "f"), @"
    fn f(o.0: tobj) -> int {
      jump b1()
    b1:
      switch o.0 Option { #0 -> b2, _ -> b3 }
    b2:
      return 2
    b3:
      return 3
    }
    ");
}
