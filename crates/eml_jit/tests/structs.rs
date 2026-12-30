//! 複数の値の呼び出しと戻り、構造体と箱の間の変換 (docs/spec/lir.mdの「box の挿入」、docs/spec/lir.mdの
//! 「ダミーの値」)。構造体はソースから作られないので、構造体を持つ手書きのLIRをパスに通して流す。`apply`の引数と結果の
//! 構造体は一様な箱で渡り、型どおりの関数の値は一様な変種を通る。ダミーを受ける命令は、パスの後の形のLIRを手で書いて
//! 確かめる。JITしたコードにエントリのstubを通して入るので、Miriでは流さない。
#![cfg(not(miri))]
use crate::common::native::{run_lir_stats, run_lowered_stats};

const V: &str = "Vec3{float, float, float}";

/// ヒープは作るときにダミーの物体を1つ確保し、`allocations`はそれも数える。
const DUMMY: u64 = 1;

/// LIRのテキストでは、配置を関数より前に書く。
const LAYOUTS: &str = "\
layout Vec3 { Vec3(float, float, float) }
layout core.Prelude.Bool { False, True }
";

/// `Vec3`を足す`add`と、結果の葉x、y、zを`x * 100 + y * 10 + z`にまとめて期待の値と比べ、
/// 合えばその値の文字列を、合わなければ`wrong`を出す`check`。確保をしない出力にするため、文字列は定数である。
fn prelude(expected: u32) -> String {
    format!(
        "\
fn add(a.0: {V}, b.1: {V}) -> {V} {{
  unpack a.0 Vec3 #0(x.2: float, y.3: float, z.4: float)
  unpack b.1 Vec3 #0(u.5: float, v.6: float, w.7: float)
  let p.8: float = extern \"core.Prelude.Num Float.+\"(x.2, u.5)
  let q.9: float = extern \"core.Prelude.Num Float.+\"(y.3, v.6)
  let r.10: float = extern \"core.Prelude.Num Float.+\"(z.4, w.7)
  let s.11: {V} = con Vec3 #0(p.8, q.9, r.10)
  return s.11
}}
fn check(v.0: {V}) -> unit {{
  unpack v.0 Vec3 #0(x.1: float, y.2: float, z.3: float)
  let a.4: float = extern \"core.Prelude.Num Float.*\"(x.1, 100.0)
  let b.5: float = extern \"core.Prelude.Num Float.*\"(y.2, 10.0)
  let c.6: float = extern \"core.Prelude.Num Float.+\"(a.4, b.5)
  let d.7: float = extern \"core.Prelude.Num Float.+\"(c.6, z.3)
  let e.8: enum = extern \"core.Prelude.Eq Float.==\"(d.7, {expected}.0)
  switch e.8 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}
b1:
  let s.9: obj = const \"wrong\"
  let u.10: unit = extern std.Prelude.println(s.9)
  return u.10
b2:
  let s.11: obj = const \"{expected}\"
  let u.12: unit = extern std.Prelude.println(s.11)
  return u.12
}}
"
    )
}

/// 構造体を返す直接の呼び出しは、葉を複数の値として呼び出し元に返す。構造体の値はどこでも箱にならないので、ダミーの
/// ほかに確保は起きない。
#[test]
fn a_struct_comes_back_in_registers() {
    let text = format!(
        "{LAYOUTS}\
entry main
fn main() -> unit {{
  let v.0: {V} = con Vec3 #0(1.0, 2.0, 3.0)
  let w.1: {V} = con Vec3 #0(4.0, 5.0, 6.0)
  let r.2: {V} = call add(v.0, w.1)
  let u.3: unit = call check(r.2)
  return u.3
}}
{}",
        prelude(579)
    );
    let (out, stats) = run_lowered_stats(&text);
    let stats = stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "579\n");
    assert_eq!(stats.allocations, DUMMY, "{stats:?}");
}

/// 構造体を返す関数が構造体を返す関数を末尾で呼ぶと、呼ばれる側の結果の葉は、末尾で呼んだ関数の呼び出し元に直に届く。
#[test]
fn a_tail_call_returns_multiple_values_through_the_callers_frame() {
    let text = format!(
        "{LAYOUTS}\
entry main
fn main() -> unit {{
  let v.0: {V} = con Vec3 #0(1.0, 2.0, 3.0)
  let r.1: {V} = call twice(v.0)
  let u.2: unit = call check(r.1)
  return u.2
}}
fn twice(v.0: {V}) -> {V} {{
  let r.1: {V} = call add(v.0, v.0)
  return r.1
}}
{}",
        prelude(246)
    );
    let (out, stats) = run_lowered_stats(&text);
    let stats = stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "246\n");
    assert_eq!(stats.allocations, DUMMY, "{stats:?}");
}

/// 余る引数の適用で、2段目の適用が構造体を返す。`apply`の引数と結果は一様なので、構造体は箱で預けられ、結果も箱で
/// もとの`apply`に戻る。
#[test]
fn apply_rest_returns_multiple_values_to_the_original_apply() {
    let text = format!(
        "{LAYOUTS}\
entry main
fn main() -> unit {{
  let v.0: {V} = con Vec3 #0(1.0, 2.0, 3.0)
  let r.1: {V} = apply &scale(2.0, v.0)
  let u.2: unit = call check(r.1)
  return u.2
}}
fn scale(k.0: float) -> tobj {{
  let c.1: tobj = closure times(k.0)
  return c.1
}}
fn times(k.0: float, v.1: {V}) -> {V} {{
  unpack v.1 Vec3 #0(x.2: float, y.3: float, z.4: float)
  let a.5: float = extern \"core.Prelude.Num Float.*\"(k.0, x.2)
  let b.6: float = extern \"core.Prelude.Num Float.*\"(k.0, y.3)
  let c.7: float = extern \"core.Prelude.Num Float.*\"(k.0, z.4)
  let w.8: {V} = con Vec3 #0(a.5, b.6, c.7)
  return w.8
}}
{}",
        prelude(246)
    );
    let (out, stats) = run_lowered_stats(&text);
    let stats = stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "246\n");
    // 確保はクロージャと、構造体の引数の箱と結果の箱である
    assert_eq!(stats.allocations, DUMMY + 3, "{stats:?}");
}

/// 構造体を返す関数を`apply`で呼ぶと、一様な変種が葉を受けて箱を1つ作る。受けた側は箱から葉を取り出す。
#[test]
fn a_struct_result_crosses_an_apply_in_a_box() {
    let text = format!(
        "{LAYOUTS}\
entry main
fn main() -> unit {{
  let r.0: {V} = apply &make(())
  let u.1: unit = call check(r.0)
  return u.1
}}
fn make(u.0: unit) -> {V} {{
  let v.1: {V} = con Vec3 #0(1.0, 2.0, 3.0)
  return v.1
}}
{}",
        prelude(123)
    );
    let (out, stats) = run_lowered_stats(&text);
    let stats = stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "123\n");
    assert_eq!(stats.allocations, DUMMY + 1, "{stats:?}");
}

/// `apply`の構造体の引数は箱で渡る。結果が一様な`first`は箱から葉を取り出し、型どおりの`same`の一様な変種は
/// 箱から葉を取り出して`same`を呼び、結果をまた箱に入れる。
#[test]
fn struct_arguments_cross_an_apply_in_boxes() {
    let text = format!(
        "{LAYOUTS}\
entry main
fn main() -> unit {{
  let v.0: {V} = con Vec3 #0(1.0, 2.0, 3.0)
  let x.1: float = apply &first(v.0)
  let w.2: {V} = con Vec3 #0(x.1, 5.0, 6.0)
  let r.3: {V} = apply &same(w.2)
  let u.4: unit = call check(r.3)
  return u.4
}}
internal uniform from 0 fn first(v.0: {V}) -> float {{
  unpack v.0 Vec3 #0(x.1: float, y.2: float, z.3: float)
  return x.1
}}
fn same(v.0: {V}) -> {V} {{
  return v.0
}}
{}",
        prelude(156)
    );
    let (out, stats) = run_lowered_stats(&text);
    let stats = stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "156\n");
    assert_eq!(stats.allocations, DUMMY + 3, "{stats:?}");
}

/// 葉が1つの構造体も、`apply`の引数と結果では`M`の箱で渡る。1回目の`apply`の結果の箱は、取り出さずに2回目の
/// `apply`に渡る (docs/spec/lir.mdの「box の挿入」)。
#[test]
fn a_one_leaf_struct_crosses_an_apply_in_a_box() {
    let m = "M{float}";
    let text = format!(
        "\
layout M {{ M(float) }}
entry main
fn main() -> unit {{
  let m.0: {m} = con M #0(2.5)
  let r.1: {m} = apply &twice(m.0)
  let b.2: {m} = apply &twice(r.1)
  unpack b.2 M #0(x.3: float)
  let u.4: unit = call show(x.3)
  return u.4
}}
fn twice(m.0: {m}) -> {m} {{
  unpack m.0 M #0(x.1: float)
  let y.2: float = extern \"core.Prelude.Num Float.+\"(x.1, x.1)
  let n.3: {m} = con M #0(y.2)
  return n.3
}}
fn show(x.0: float) -> unit {{
  let s.1: obj = extern \"core.Prelude.Show Float.show\"(x.0)
  let u.2: unit = extern std.Prelude.println(s.1)
  return u.2
}}
"
    );
    let (out, stats) = run_lowered_stats(&text);
    let stats = stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "10.0\n");
    assert_eq!(stats.allocations, DUMMY + 2, "{stats:?}");
}

/// 構造体の引数の部分適用は、構造体の箱をクロージャに捕まえる。後の適用は構造体の引数を1つと数えて、ちょうどの数の
/// 適用にする。
#[test]
fn partial_application_captures_a_struct_box() {
    let text = format!(
        "{LAYOUTS}\
entry main
fn main() -> unit {{
  let v.0: {V} = con Vec3 #0(1.0, 2.0, 3.0)
  let c.1: tobj = apply &add(v.0)
  let w.2: {V} = con Vec3 #0(4.0, 5.0, 6.0)
  let r.3: {V} = apply c.1(w.2)
  let u.4: unit = call check(r.3)
  return u.4
}}
{}",
        prelude(579)
    );
    let (out, stats) = run_lowered_stats(&text);
    let stats = stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "579\n");
    assert_eq!(stats.allocations, DUMMY + 3, "{stats:?}");
}

/// 余る引数の適用が預かる構造体の引数は箱である。1段目が`exit`で中断すると、巻き戻しはその箱を手放す。手放さなければ
/// 検査モードがリークとして報告する。
#[test]
fn an_abort_releases_the_struct_box_held_by_apply_rest() {
    let text = "\
layout Named { Named(obj, float) }
entry main
fn main() -> unit {
  let a.0: obj = const \"held\"
  let b.1: obj = const \" here\"
  let s.2: obj = extern core.Prelude.++(a.0, b.1)
  let n.3: Named{obj, float} = con Named #0(s.2, 2.5)
  let r.4: Named{obj, float} = apply &stop(3, n.3)
  unpack r.4 Named #0(t.5: obj, x.6: float)
  let u.7: unit = extern std.Prelude.println(t.5)
  return u.7
}
fn stop(c.0: int) -> tobj {
  let x.1: tobj = extern std.Prelude.exit(c.0)
  return x.1
}
";
    let (out, stats) = run_lowered_stats(text);
    let stats = stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "");
    // `stop`、余る引数を預かる適用、`main`のフレームで、構造体の箱と文字列を1回ずつ手放す
    assert_eq!(
        (stats.unwound_frames, stats.rc_decrements),
        (3, 2),
        "{stats:?}"
    );
}

/// 特殊化しないhandlerの下で、構造体の箱を返す一様な関数を`apply`で呼び、その関数がyieldする。yield中は
/// 関数がダミーを返し、構造体の`unbox`はダミーから葉のダミーを書き、`release unboxed`は何もしない。yieldしな
/// ければ、同じ道は箱から葉を取り出す。
#[test]
fn a_struct_unbox_on_a_dummy_gives_leaf_dummies() {
    let text = |yielding: bool| {
        let (op, leave, before, after, rest) = if yielding {
            (
                "  let u.2: unit = prim yield_to(e.0, (), ())
  return ()",
                "  let d.2: obj = prim dummy()
  return d.2",
                "b1:
  let u.14: unit = drop ev.0
  decref r.2
  return ()
b2:
  let u.15: unit = drop ev.0
  let k.5: tobj = prim yield_cont_take()
  decref k.5
  let c.6: tobj = prim yield_finish()
  decref c.6
",
                "  decref n.3
",
                "",
            )
        } else {
            (
                "  decref e.0
  return ()",
                "  let s.1: obj = const \"named\"
  let n.2: obj = con Named #0(s.1, 2.5)
  return n.2",
                "b1:
  let u.14: unit = drop ev.0
",
                "  let v.25: unit = extern std.Prelude.println(n.3)
",
                "b2:
  let u.15: unit = drop ev.0
  let k.5: tobj = prim yield_cont_take()
  decref k.5
  let c.6: tobj = prim yield_finish()
  decref c.6
  decref r.2
  return ()
",
            )
        };
        format!(
            "\
layout Named {{ Named(obj, float) }}
effect E {{ op(unit) -> unit }}
entry main
fn main() -> unit {{
  let w.0: evv = prim evv_get()
  dup w.0
  let e.1: ev lin = evidence E((), w.0) [&op$entry]
  let w.10: evv = prim evv_get()
  let w.11: evv = prim evv_enter(w.10, e.1)
  let u.12: unit = prim evv_set(w.11)
  let r.2: tobj = yields apply &leave(()) prompt e.1
  let u.8: unit = call prompt$(e.1, r.2)
  let u.13: unit = prim evv_set(w.0)
  return u.8
}}
fn prompt$(ev.0: ev lin, r.2: tobj) -> unit {{
  let s.1: int = prim yield_status(ev.0)
  switch s.1 {{ 0 -> b1, _ -> b2 }}
{before}  let (n.3: obj, x.4: float) = unbox r.2 Named
  release unboxed r.2 Named #0(n.3, _)
{after}  let s.7: obj = extern \"core.Prelude.Show Float.show\"(x.4)
  let u.8: unit = extern std.Prelude.println(s.7)
  return u.8
{rest}}}
yields fn leave(p.0: unit) -> obj {{
  let u.5: unit = clause E.op(())
{leave}
}}
internal clause E.op fn op$entry(e.0: cev, u.1: unit) -> unit {{
{op}
}}
"
        )
    };
    let (out, stats) = run_lir_stats(&text(true));
    stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "0.0\n");

    let (out, stats) = run_lir_stats(&text(false));
    stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "named\n2.5\n");
}

/// 箱の欄が`tobj`と宣言された構造体は、スカラーの葉も箱に入れて欄に置く。`BigInt`の大きさの`int`、箱の
/// `float`、ヒープの文字列を持つ箱を、`apply`の一様な結果で受けて共有のまま2回取り出す。共有の箱から取り出すときは、
/// 葉をdupして箱の参照を減らす。最後に取り出すときは、葉を移して箱を空ける。
#[test]
fn a_shared_box_gives_its_scalar_leaves_twice() {
    let t = "(,,){int, float, obj}";
    let text = format!(
        "\
layout (,,) {{ (,,)(tobj, tobj, tobj) }}
entry main
fn main() -> unit {{
  let w.0: tobj = apply &make(())
  let x.1: int = apply &first(w.0)
  let y.2: obj = apply &third(w.0)
  let s.3: obj = extern \"core.Prelude.Show Int.show\"(x.1)
  let u.4: unit = extern std.Prelude.println(s.3)
  let u.5: unit = extern std.Prelude.println(y.2)
  return u.5
}}
fn make(u.0: unit) -> {t} {{
  let a.1: obj = const \"he\"
  let b.2: obj = const \"llo\"
  let s.3: obj = extern core.Prelude.++(a.1, b.2)
  let p.4: {t} = con (,,) #0(4611686018427387904, 2.5, s.3)
  return p.4
}}
fn first(p.0: {t}) -> int {{
  unpack p.0 (,,) #0(x.1: int, y.2: float, z.3: obj)
  return x.1
}}
fn third(p.0: {t}) -> obj {{
  unpack p.0 (,,) #0(x.1: int, y.2: float, z.3: obj)
  return z.3
}}
"
    );
    let (out, stats) = run_lowered_stats(&text);
    let stats = stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "4611686018427387904\nhello\n");
    // `box`は`make`の結果の`int`と`float`の葉と、`first`の結果の`int`の3つである。`first`と`third`の変種が
    // 葉の箱を2つずつ開け、`main`が`first`の結果の箱を開ける
    assert_eq!((stats.boxes, stats.unboxes), (3, 5), "{stats:?}");
}

/// `tobj`と宣言された欄に入った構造体は、箱の中でも箱になる。一様な変種が入れ子の箱を作り、共有の箱から2回取り出す
/// たびに、入れ子の箱からも葉を取り出す。
#[test]
fn a_nested_struct_boxes_and_unboxes_its_inner_struct() {
    let seg = "Seg{Vec2{float, float}, int}";
    let text = format!(
        "\
layout Vec2 {{ Vec2(float, float) }}
layout Seg {{ Seg(tobj, int) }}
entry main
fn main() -> unit {{
  let w.0: tobj = apply &make(())
  let x.1: float = apply &sum(w.0)
  let y.2: float = apply &sum(w.0)
  let z.3: float = extern \"core.Prelude.Num Float.+\"(x.1, y.2)
  let s.4: obj = extern \"core.Prelude.Show Float.show\"(z.3)
  let u.5: unit = extern std.Prelude.println(s.4)
  return u.5
}}
fn make(u.0: unit) -> {seg} {{
  let v.1: Vec2{{float, float}} = con Vec2 #0(1.5, 2.25)
  let s.2: {seg} = con Seg #0(v.1, 9)
  return s.2
}}
fn sum(s.0: {seg}) -> float {{
  unpack s.0 Seg #0(v.1: Vec2{{float, float}}, n.2: int)
  unpack v.1 Vec2 #0(x.3: float, y.4: float)
  let z.5: float = extern \"core.Prelude.Num Float.+\"(x.3, y.4)
  return z.5
}}
"
    );
    let (out, stats) = run_lowered_stats(&text);
    let stats = stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "7.5\n");
    // `box`は`sum`の変種の`float`の結果の2つで、`main`がどちらも開ける。入れ子の箱は`con`で作る
    assert_eq!((stats.boxes, stats.unboxes), (2, 2), "{stats:?}");
}

/// ダミーの箱の葉は、配置が宣言したReprの値である。数える葉は箱の語で、`int`は0、`float`は0.0、`enum`は`#0`、`unit`は`()`で
/// ある。`unit`の葉を`tobj`の変数で名指しても (`unit`と`tobj`は互換である)、`unit`の変数で名指して`tobj`の位置へ渡しても、
/// RCの命令は即値を見て何もしない (docs/spec/lir.mdの「ダミーの値」)。
#[test]
fn a_dummy_box_gives_every_leaf_a_value_of_its_repr() {
    let text = |leaf: &str| {
        format!(
            "\
layout Named {{ Named(obj, float, unit, int, enum, tobj) }}
effect E {{ op(unit) -> unit }}
entry main
fn main() -> unit {{
  let w.0: evv = prim evv_get()
  dup w.0
  let e.1: ev lin = evidence E((), w.0) [&op$entry]
  let w.10: evv = prim evv_get()
  let w.11: evv = prim evv_enter(w.10, e.1)
  let u.12: unit = prim evv_set(w.11)
  let r.2: tobj = yields apply &leave(()) prompt e.1
  let u.15: unit = call prompt$(e.1, r.2)
  let u.13: unit = prim evv_set(w.0)
  return u.15
}}
fn prompt$(ev.0: ev lin, r.2: tobj) -> unit {{
  let s.1: int = prim yield_status(ev.0)
  switch s.1 {{ 0 -> b1, _ -> b2 }}
b1:
  let u.14: unit = drop ev.0
  decref r.2
  return ()
b2:
  let u.16: unit = drop ev.0
  let k.5: tobj = prim yield_cont_take()
  decref k.5
  let c.6: tobj = prim yield_finish()
  decref c.6
{leaf}
  let bi.24: tobj = box i.22
  decref bi.24
  let bg.25: tobj = box g.23
  decref bg.25
  dup t.26
  decref t.26
  release unboxed r.2 Named #0(n.3, _, _, _, _, _)
  decref n.3
  let s.7: obj = extern \"core.Prelude.Show Float.show\"(x.4)
  let u.8: unit = extern std.Prelude.println(s.7)
  let s.9: obj = extern \"core.Prelude.Show Int.show\"(i.22)
  let u.15: unit = extern std.Prelude.println(s.9)
  return u.15
}}
yields fn leave(p.0: unit) -> obj {{
  let u.5: unit = clause E.op(())
  let d.2: obj = prim dummy()
  return d.2
}}
internal clause E.op fn op$entry(e.0: cev, u.1: unit) -> unit {{
  let u.2: unit = prim yield_to(e.0, (), ())
  return ()
}}
"
        )
    };
    let named_tobj = "  let (n.3: obj, x.4: float, a.20: tobj, i.22: int, g.23: enum, t.26: tobj) = unbox r.2 Named
  dup a.20
  decref a.20";
    let named_unit = "  let (n.3: obj, x.4: float, a.20: unit, i.22: int, g.23: enum, t.26: tobj) = unbox r.2 Named
  jump b3(a.20)
b3(a.21: tobj):
  decref a.21";
    for leaf in [named_tobj, named_unit] {
        let (out, stats) = run_lir_stats(&text(leaf));
        stats.unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(out, "0.0\n0\n");
    }
}

/// `unit`の変数を読むと、束縛した語によらず`()`である。`tobj`の欄を`unit`の変数で受けても、箱を手放した後にその変数から
/// 参照は取り出せない (docs/spec/lir.mdの「値の表現」)。
#[test]
fn a_unit_variable_bound_to_a_tobj_field_reads_as_unit() {
    let text = "\
layout W { W(float, unit) }
layout V { V(tobj, tobj) }
entry main
fn main() -> unit {
  let w.0: obj = con W #0(1.5, ())
  let v.1: obj = con V #0(w.0, ())
  unpack v.1 V #0(l.2: unit, m.3: tobj)
  decref v.1
  jump b1(l.2)
b1(a.4: tobj):
  let n.5: obj = con W #0(2.5, ())
  decref a.4
  let m.6: obj = con W #0(3.5, ())
  let (x.7: float, _) = unbox n.5 W
  let t.8: obj = extern \"core.Prelude.Show Float.show\"(x.7)
  let t.9: unit = extern std.Prelude.println(t.8)
  decref n.5
  decref m.6
  return t.9
}
";
    let (out, stats) = run_lir_stats(text);
    stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "2.5\n");
}

/// `tobj`の結果を`unit`の変数で受けると、その物体は手放されずに残る。変数を2回`tobj`の位置へ渡しても、渡るのは`()`で、
/// 物体は2回手放されない (docs/spec/lir.mdの「値の表現」)。
#[test]
fn a_unit_variable_bound_to_a_tobj_result_leaks_it() {
    let text = "\
layout W { W(float, unit) }
entry main
fn main() -> unit {
  let u.0: unit = call mk(())
  jump b1(u.0, u.0)
b1(a.1: tobj, b.2: tobj):
  decref a.1
  let n.3: obj = con W #0(2.5, ())
  decref b.2
  let m.4: obj = con W #0(3.5, ())
  let (x.5: float, _) = unbox n.3 W
  let t.6: obj = extern \"core.Prelude.Show Float.show\"(x.5)
  let t.7: unit = extern std.Prelude.println(t.6)
  decref n.3
  decref m.4
  return t.7
}
fn mk(p.0: unit) -> tobj {
  let d.1: obj = con W #0(1.5, ())
  return d.1
}
";
    let (out, result) = crate::common::native::run_lir(text);
    assert_eq!(out, "2.5\n");
    assert_eq!(
        result.unwrap_err().to_string(),
        "memory leak: objects were not freed: 1 Data"
    );
}
