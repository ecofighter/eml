//! 生存解析と Perceus の `dup` / `decref` / `release` の位置 (docs/spec/lir.md の「Perceus」)。
//! IR のテキストを入力にするテストは、入力が scope の段の verifier を、出力が所有の段の verifier を通ることも
//! 確かめる。ソースからパイプラインを通すテストは `eml_core_ir` の tests/perceus.rs にある。

use eml_lir::liveness::{Vars, counted, live_in};
use eml_lir::liveset::LiveSets;
use eml_lir::text::{read, write};
use eml_lir::verify_borrowed;
use eml_lir::{Pass, VarId, perceus, verify, verify_scopes};

use crate::common::{ENTRY, erase_origins, function, passes_text};

fn perceus_text(text: &str) -> String {
    let mut program = read(text).unwrap_or_else(|error| panic!("{error}"));
    if let Err(error) = verify_scopes(&program) {
        panic!("the input must verify: {error}\n{text}");
    }
    perceus(&mut program);
    let shown = write(&erase_origins(&program));
    if let Err(error) = verify(&program) {
        panic!("the output must verify: {error}\n{shown}");
    }
    shown
}

#[test]
fn live_in_holds_every_variable_used_later() {
    // RCの対象でない変数も入る。jumpの引数とcaseのフィールドは行き先のエントリで生きている
    let program = read(
        "\
layout core.Prelude.Bool { False, True }
layout Option { None, Some(tobj) }
entry f
fn f(x.0: int, o.1: tobj) -> int {
  let c.2: enum = extern \"core.Prelude.Ord Int.<\"(x.0, 10)
  switch c.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  jump b4(x.0)
b2:
  switch o.1 Option { #0 -> b3, #1(y.3: int) -> b5 }
b3:
  jump b4(1)
b4(t.4: int):
  return t.4
b5:
  return y.3
}
",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let mut arena = LiveSets::default();
    let sets: Vec<Vec<VarId>> = live_in(&program.functions[0], Vars::All, &mut arena)
        .into_iter()
        .map(|set| arena.iter(set).collect())
        .collect();
    let expected: [&[u32]; 6] = [&[0, 1], &[0], &[1], &[], &[4], &[3]];
    assert_eq!(
        sets,
        expected.map(|set| set.iter().copied().map(VarId).collect::<Vec<_>>())
    );
}

#[test]
fn a_second_use_is_dupped() {
    let text = "\
entry twice
fn twice(s.0: obj) -> obj {
  let t.1: obj = extern core.Prelude.++(s.0, s.0)
  return t.1
}
";
    insta::assert_snapshot!(perceus_text(text), @"
    entry twice
    fn twice(s.0: obj) -> obj {
      dup s.0
      let t.1: obj = extern core.Prelude.++(s.0, s.0)
      return t.1
    }
    ");
}

#[test]
fn unused_parameters_are_released_at_the_start() {
    // RC の対象でない引数は数えない
    let text = "\
entry first
fn first(a.0: obj, b.1: tobj, n.2: int) -> obj {
  return a.0
}
";
    insta::assert_snapshot!(perceus_text(text), @"
    entry first
    fn first(a.0: obj, b.1: tobj, n.2: int) -> obj {
      decref b.1
      return a.0
    }
    ");
}

#[test]
fn a_variable_that_dies_on_one_edge_is_released_in_that_block() {
    // `b1` は `s.1` を使わずに `b3` へ行くので、エントリで捨てる。`b2` は `s.1` を引数で渡す
    let text = "\
layout core.Prelude.Bool { False, True }
entry pick
fn pick(c.0: enum, s.1: obj) -> obj {
  switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  let t.2: obj = const \"none\"
  jump b3(t.2)
b2:
  jump b3(s.1)
b3(r.3: obj):
  return r.3
}
";
    insta::assert_snapshot!(perceus_text(text), @r#"
    layout core.Prelude.Bool { False, True }
    entry pick
    fn pick(c.0: enum, s.1: obj) -> obj {
      switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      decref s.1
      let t.2: obj = const "none"
      jump b3(t.2)
    b2:
      jump b3(s.1)
    b3(r.3: obj):
      return r.3
    }
    "#);
}

#[test]
fn an_unused_parameter_of_a_merge_block_is_released_at_its_start() {
    let text = "\
layout core.Prelude.Bool { False, True }
entry ignore
fn ignore(c.0: enum, s.1: obj) -> int {
  switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  jump b3(s.1)
b2:
  let t.2: obj = extern core.Prelude.++(s.1, s.1)
  jump b3(t.2)
b3(r.3: obj):
  return 0
}
";
    insta::assert_snapshot!(perceus_text(text), @"
    layout core.Prelude.Bool { False, True }
    entry ignore
    fn ignore(c.0: enum, s.1: obj) -> int {
      switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      jump b3(s.1)
    b2:
      dup s.1
      let t.2: obj = extern core.Prelude.++(s.1, s.1)
      jump b3(t.2)
    b3(r.3: obj):
      decref r.3
      return 0
    }
    ");
}

#[test]
fn an_unused_unpack_field_is_released_after_the_unpack() {
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry first
fn first(p.0: obj) -> obj {
  unpack p.0 (,) #0(a.1: obj, b.2: obj)
  return a.1
}
";
    insta::assert_snapshot!(perceus_text(text), @"
    layout (,) { (,)(tobj, tobj) }
    entry first
    fn first(p.0: obj) -> obj {
      unpack p.0 (,) #0(a.1: obj, b.2: obj)
      release p.0 (,) #0(a.1, _)
      return a.1
    }
    ");
}

#[test]
fn a_live_unpacked_value_dups_the_fields_used_later() {
    // `unpack` は値を読むだけなので、後でも使う `p` は複製しない。借りたフィールドのうち使う `b` だけを複製する
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry again
fn again(p.0: obj) -> obj {
  unpack p.0 (,) #0(a.1: tobj, b.2: obj)
  let r.3: obj = con (,) #0(p.0, b.2)
  return r.3
}
";
    insta::assert_snapshot!(perceus_text(text), @"
    layout (,) { (,)(tobj, tobj) }
    entry again
    fn again(p.0: obj) -> obj {
      unpack p.0 (,) #0(a.1: tobj, b.2: obj)
      dup b.2
      let r.3: obj = con (,) #0(p.0, b.2)
      return r.3
    }
    ");
}

#[test]
fn a_dead_scrutinee_is_released_where_its_fields_are_needed() {
    // どの行き先も scrutinee を所有して始まり、フィールドは借りて始まる。フィールドのない b1 は scrutinee をそのまま
    // 返す。b2 は `t` を返す所で、死んだ scrutinee を `release` で解いて `t` だけを受け取る
    let text = "\
layout List { Nil, Cons(tobj, tobj) }
entry describe
fn describe(xs.0: tobj) -> tobj {
  switch xs.0 List { #0 -> b1, #1(h.1: obj, t.2: tobj) -> b2 }
b1:
  return xs.0
b2:
  return t.2
}
";
    insta::assert_snapshot!(perceus_text(text), @"
    layout List { Nil, Cons(tobj, tobj) }
    entry describe
    fn describe(xs.0: tobj) -> tobj {
      switch xs.0 List { #0 -> b1, #1(h.1: obj, t.2: tobj) -> b2 }
    b1:
      return xs.0
    b2:
      release xs.0 List #1(_, t.2)
      return t.2
    }
    ");
}

#[test]
fn a_field_used_twice_is_dupped_after_the_release() {
    let text = "\
layout Option { None, Some(tobj) }
entry twice
fn twice(o.0: tobj) -> obj {
  switch o.0 Option { #0 -> b1, #1(s.1: obj) -> b2 }
b1:
  let e.2: obj = const \"e\"
  return e.2
b2:
  let t.3: obj = extern core.Prelude.++(s.1, s.1)
  return t.3
}
";
    insta::assert_snapshot!(perceus_text(text), @r#"
    layout Option { None, Some(tobj) }
    entry twice
    fn twice(o.0: tobj) -> obj {
      switch o.0 Option { #0 -> b1, #1(s.1: obj) -> b2 }
    b1:
      decref o.0
      let e.2: obj = const "e"
      return e.2
    b2:
      release o.0 Option #1(s.1)
      dup s.1
      let t.3: obj = extern core.Prelude.++(s.1, s.1)
      return t.3
    }
    "#);
}

#[test]
fn a_retained_owner_is_resolved_before_a_call() {
    // `o.0` は呼び出しの後で使わず、`s.1` だけが生きているので、呼び出しの前に `o.0` を解いて `s.1` を受け取る
    let text = "\
layout Option { None, Some(tobj) }
entry keep
fn keep(o.0: tobj) -> obj {
  switch o.0 Option { #0 -> b1, #1(s.1: obj) -> b2 }
b1:
  let e.2: obj = const \"e\"
  return e.2
b2:
  let n.3: int = call k(1)
  return s.1
}
fn k(a.0: int) -> int {
  return a.0
}
";
    insta::assert_snapshot!(perceus_text(text), @r#"
    layout Option { None, Some(tobj) }
    entry keep
    fn k(a.0: int) -> int {
      return a.0
    }
    fn keep(o.0: tobj) -> obj {
      switch o.0 Option { #0 -> b1, #1(s.1: obj) -> b2 }
    b1:
      decref o.0
      let e.2: obj = const "e"
      return e.2
    b2:
      release o.0 Option #1(s.1)
      let n.3: int = call k(1)
      return s.1
    }
    "#);
}

#[test]
fn an_unused_call_result_is_released() {
    let text = "\
entry run
fn run(s.0: obj, n.1: int) -> int {
  let r.2: obj = call echo(s.0)
  let m.3: int = extern \"core.Prelude.Num Int.+\"(n.1, 1)
  return m.3
}
fn echo(s.0: obj) -> obj {
  return s.0
}
";
    insta::assert_snapshot!(perceus_text(text), @r#"
    entry run
    fn echo(s.0: obj) -> obj {
      return s.0
    }
    fn run(s.0: obj, n.1: int) -> int {
      let r.2: obj = call echo(s.0)
      decref r.2
      let m.3: int = extern "core.Prelude.Num Int.+"(n.1, 1)
      return m.3
    }
    "#);
}

#[test]
fn an_argument_used_after_the_call_is_dupped() {
    let text = "\
entry around
fn around(s.0: obj) -> obj {
  let t.1: obj = call echo(s.0)
  let u.2: obj = extern core.Prelude.++(t.1, s.0)
  return u.2
}
fn echo(s.0: obj) -> obj {
  return s.0
}
";
    insta::assert_snapshot!(perceus_text(text), @"
    entry around
    fn around(s.0: obj) -> obj {
      dup s.0
      let t.1: obj = call echo(s.0)
      let u.2: obj = extern core.Prelude.++(t.1, s.0)
      return u.2
    }
    fn echo(s.0: obj) -> obj {
      return s.0
    }
    ");
}

#[test]
fn a_field_passed_to_an_arm_and_used_after_it_is_dupped_before_the_jump() {
    // case-of-case で枝のラベルへフィールドを渡し、枝の後でも使う形。`b3` は `v.2` を引数で渡し、`b5` でも使うので
    // jump の前で複製する。`b5` のエントリで生きている `v.2` は、どちらの辺でも jump の前で `o` を解いて所有にする
    let text = "\
layout Option { None, Some(tobj) }
layout core.Prelude.Bool { False, True }
layout (,) { (,)(tobj, tobj) }
entry pair
fn pair(o.0: tobj, c.1: enum) -> obj {
  switch o.0 Option { #0 -> b1, #1(v.2: obj) -> b2 }
b1:
  let e.3: obj = const \"none\"
  return e.3
b2:
  switch c.1 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
b3:
  jump b5(v.2)
b4:
  let n.4: obj = const \"n\"
  jump b5(n.4)
b5(x.5: obj):
  let r.6: obj = con (,) #0(x.5, v.2)
  return r.6
}
";
    insta::assert_snapshot!(perceus_text(text), @r#"
    layout (,) { (,)(tobj, tobj) }
    layout Option { None, Some(tobj) }
    layout core.Prelude.Bool { False, True }
    entry pair
    fn pair(o.0: tobj, c.1: enum) -> obj {
      switch o.0 Option { #0 -> b1, #1(v.2: obj) -> b2 }
    b1:
      decref o.0
      let e.3: obj = const "none"
      return e.3
    b2:
      switch c.1 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b3:
      release o.0 Option #1(v.2)
      dup v.2
      jump b5(v.2)
    b4:
      let n.4: obj = const "n"
      release o.0 Option #1(v.2)
      jump b5(n.4)
    b5(x.5: obj):
      let r.6: obj = con (,) #0(x.5, v.2)
      return r.6
    }
    "#);
}

#[test]
fn a_tail_call_that_passes_a_variable_twice_dups_it_once() {
    let text = "\
entry both
fn both(s.0: obj) -> obj {
  tail call join(s.0, s.0)
}
fn join(a.0: obj, b.1: obj) -> obj {
  let c.2: obj = extern core.Prelude.++(a.0, b.1)
  return c.2
}
";
    insta::assert_snapshot!(perceus_text(text), @"
    entry both
    fn both(s.0: obj) -> obj {
      dup s.0
      tail call join(s.0, s.0)
    }
    fn join(a.0: obj, b.1: obj) -> obj {
      let c.2: obj = extern core.Prelude.++(a.0, b.1)
      return c.2
    }
    ");
}

#[test]
fn an_unboxed_value_that_dies_is_released_after_the_unbox() {
    // `unbox` は値を読むだけなので、最後の使いなら読んだ直後に手放す
    let text = "\
entry f
fn f(b.0: tobj) -> int {
  let n.1: int = unbox b.0
  let m.2: int = extern \"core.Prelude.Num Int.+\"(n.1, 1)
  return m.2
}
";
    insta::assert_snapshot!(perceus_text(text), @r#"
    entry f
    fn f(b.0: tobj) -> int {
      let n.1: int = unbox b.0
      decref b.0
      let m.2: int = extern "core.Prelude.Num Int.+"(n.1, 1)
      return m.2
    }
    "#);
}

#[test]
fn an_unboxed_value_used_later_is_neither_dupped_nor_released() {
    let text = "\
entry f
fn f(b.0: tobj) -> tobj {
  let n.1: int = unbox b.0
  let s.2: obj = extern \"core.Prelude.Show Int.show\"(n.1)
  let u.3: unit = extern std.Prelude.println(s.2)
  return b.0
}
";
    assert_eq!(perceus_text(text), text);
}

#[test]
fn an_unboxed_field_stays_borrowed_and_its_owner_is_decrefed_after_it() {
    // `unbox` は読むだけなので、フィールドは借りたまま読む。最後の属する変数 `x` が `unbox` で死ぬので、その直後に
    // 持ち主の `o` を `decref` する
    let text = "\
layout Option { None, Some(tobj) }
entry f
fn f(o.0: tobj) -> int {
  switch o.0 Option { #0 -> b1, #1(x.1: tobj) -> b2 }
b1:
  return 0
b2:
  let n.2: int = unbox x.1
  return n.2
}
";
    insta::assert_snapshot!(perceus_text(text), @"
    layout Option { None, Some(tobj) }
    entry f
    fn f(o.0: tobj) -> int {
      switch o.0 Option { #0 -> b1, #1(x.1: tobj) -> b2 }
    b1:
      decref o.0
      return 0
    b2:
      let n.2: int = unbox x.1
      decref o.0
      return n.2
    }
    ");
}

/// 生存解析、Perceus、verifier、テキストの表示と読み込みは、プログラムの大きさに比例して Rust のスタックを使わない
/// (docs/spec/core-ir.md の「パス」)。2万の条件の列を debug ビルドで処理し、どの条件の枝でも使わない文字列を1つずつ
/// 捨てることを確かめる。translate から通す長い列は `eml_core_ir` の tests/verify.rs が確かめる。
#[test]
fn twenty_thousand_conditions_are_rewritten() {
    const CONDITIONS: u32 = 20_000;
    let mut text = String::from(
        "layout core.Prelude.Bool { False, True }\nentry entry$main\nfn entry$main(b.0: enum, s.1: obj) -> obj {\n",
    );
    for n in 0..CONDITIONS {
        let base = 3 * n;
        if n > 0 {
            text.push_str(&format!("b{base}:\n"));
        }
        text.push_str(&format!(
            "  switch b.0 core.Prelude.Bool {{ #0 -> b{}, #1 -> b{} }}\nb{}:\n  jump b{}()\nb{}:\n  let t.{}: obj = const \"x\"\n  jump b{}()\n",
            base + 1,
            base + 2,
            base + 1,
            base + 3,
            base + 2,
            n + 2,
            base + 3
        ));
    }
    text.push_str(&format!("b{}:\n  return s.1\n}}\n", 3 * CONDITIONS));
    let shown = perceus_text(&text);
    assert_eq!(shown.matches("decref t.").count(), CONDITIONS as usize);
    assert!(!shown.contains("dup"));
}

#[test]
fn a_field_of_a_live_scrutinee_is_dupped_where_it_is_consumed() {
    // 死んだ `y` は行き先のエントリで捨てる。`s` は `con` が消費する所で所有を取り、持ち主の `o` もその `con` が使うので
    // 複製する (docs/spec/lir.md の「所有を取る時点」)
    let text = "\
layout Option { None, Some(tobj) }
layout (,) { (,)(tobj, tobj) }
entry f
fn f(o.0: tobj, y.1: obj) -> obj {
  switch o.0 Option { #0 -> b1, #1(s.2: obj) -> b2 }
b1:
  return y.1
b2:
  let p.3: obj = con (,) #0(s.2, o.0)
  return p.3
}
";
    insta::assert_snapshot!(perceus_text(text), @"
    layout (,) { (,)(tobj, tobj) }
    layout Option { None, Some(tobj) }
    entry f
    fn f(o.0: tobj, y.1: obj) -> obj {
      switch o.0 Option { #0 -> b1, #1(s.2: obj) -> b2 }
    b1:
      decref o.0
      return y.1
    b2:
      decref y.1
      dup s.2
      let p.3: obj = con (,) #0(s.2, o.0)
      return p.3
    }
    ");
}

#[test]
#[should_panic(expected = "a switch with tag cases has a layout")]
fn a_tag_switch_without_a_layout_stops_perceus() {
    // `release` に写す `Ctor` が決まらない。黙って飛ばすと、フィールドを所有にする `release` が抜ける
    let mut program = read(
        "entry f\nfn f(d.0: tobj) -> obj {\n  switch d.0 { #0 -> b1, #1(x.1: obj) -> b2 }\nb1:\n  let e.2: obj = const \"e\"\n  return e.2\nb2:\n  return x.1\n}\n",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    perceus(&mut program);
}

#[test]
fn prims_read_borrowed_arguments_and_consume_the_rest() {
    // `ev_take_evv`と`ev_last_state`はevidenceを借りるだけなので、`e.0`の所有は`ev_retire`まで残り、`dup e.0`は
    // 入らない。`ev_retire`は引数を消費する (docs/spec/lir.mdの「基本操作」)
    let text = format!(
        "\
{ENTRY}fn f(e.0: ev lin) -> tobj poly {{
  let w.1: evv = prim ev_take_evv(e.0)
  let u.2: unit = prim evv_set(w.1)
  let s.3: tobj poly = prim ev_last_state(e.0)
  let h.4: rev = prim ev_retire(e.0)
  return s.3
}}
"
    );
    insta::assert_snapshot!(function(&perceus_text(&text), "f"), @"
    fn f(e.0: ev lin) -> tobj poly {
      let w.1: evv = prim ev_take_evv(e.0)
      let u.2: unit = prim evv_set(w.1)
      let s.3: tobj poly = prim ev_last_state(e.0)
      let h.4: rev = prim ev_retire(e.0)
      decref h.4
      return s.3
    }
    ");
}

#[test]
fn a_borrowed_prim_argument_is_read() {
    // `ev_take_state` と `ev_set_state` は evidence を借りるので、2回使っても `dup` しない。evidence は最後に使った
    // 文の直後で`decref`する。evidenceはフィールドにならないので (docs/spec/lir.mdの「verifier」)、借りたフィールドを
    // 渡す基本操作はない
    let shown = perceus_text(&format!(
        "\
{ENTRY}fn f(e.0: cev) -> unit {{
  let s.1: tobj poly = prim ev_take_state(e.0)
  let u.2: unit = prim ev_set_state(e.0, s.1)
  return u.2
}}
"
    ));
    assert!(!shown.contains("dup e.0"), "{shown}");
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(e.0: cev) -> unit {
      let s.1: tobj poly = prim ev_take_state(e.0)
      let u.2: unit = prim ev_set_state(e.0, s.1)
      decref e.0
      return u.2
    }
    ");
}

#[test]
fn a_field_is_released_from_a_dead_owner_without_a_dup() {
    // `Lin` の形: 持ち主は分解の後に使われないので、フィールドを消費する所で持ち主を解き、`release` で受け取る
    // (docs/spec/lir.md の「値の表現」)
    let shown = perceus_text(
        "\
layout W { W(obj, int) }
entry f
fn f(w.0: obj lin) -> unit {
  unpack w.0 W #0(h.1: obj lin, n.2: int)
  let u.3: unit = extern std.FileIn.close(h.1)
  return u.3
}
",
    );
    assert!(!shown.contains("dup h.1"), "{shown}");
    insta::assert_snapshot!(shown, @"
    layout W { W(obj, int) }
    entry f
    fn f(w.0: obj lin) -> unit {
      unpack w.0 W #0(h.1: obj lin, n.2: int)
      release w.0 W #0(h.1, _)
      let u.3: unit = extern std.FileIn.close(h.1)
      return u.3
    }
    ");
}

#[test]
fn an_intermediate_target_leaves_the_fields_borrowed() {
    // 決定木の途中の行き先 b2 では、後の行 (b3) が分解した値を使っても、フィールドに RC の命令を置かない
    let shown = perceus_text(
        "\
layout core.Prelude.Bool { False, True }
layout Option { None, Some(tobj) }
entry f
fn f(o.0: tobj, c.1: enum) -> tobj {
  switch o.0 Option { #0 -> b1, #1(x.2: tobj) -> b2 }
b1:
  return o.0
b2:
  switch c.1 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
b3:
  return o.0
b4:
  return x.2
}
",
    );
    assert!(!shown.contains("dup x.2"), "{shown}");
    insta::assert_snapshot!(shown, @"
    layout Option { None, Some(tobj) }
    layout core.Prelude.Bool { False, True }
    entry f
    fn f(o.0: tobj, c.1: enum) -> tobj {
      switch o.0 Option { #0 -> b1, #1(x.2: tobj) -> b2 }
    b1:
      return o.0
    b2:
      switch c.1 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b3:
      return o.0
    b4:
      release o.0 Option #1(x.2)
      return x.2
    }
    ");
}

#[test]
fn a_field_that_is_only_read_gets_no_rc_instruction() {
    // `unbox` は読む使いなので、借りたフィールドのまま読む。最後の属する変数が死んだ所で持ち主を `decref` する
    let shown = perceus_text(
        "\
layout Box { Box(tobj) }
entry f
fn f(b.0: obj) -> int {
  unpack b.0 Box #0(t.1: tobj)
  let n.2: int = unbox t.1
  return n.2
}
",
    );
    assert!(!shown.contains("release"), "{shown}");
    assert!(!shown.contains("dup"), "{shown}");
    insta::assert_snapshot!(shown, @"
    layout Box { Box(tobj) }
    entry f
    fn f(b.0: obj) -> int {
      unpack b.0 Box #0(t.1: tobj)
      let n.2: int = unbox t.1
      decref b.0
      return n.2
    }
    ");
}

#[test]
fn a_field_stays_borrowed_across_a_call_while_its_owner_is_needed() {
    // 持ち主が死んでいれば呼び出しの前に解く。生きていれば、フィールドは借りたまま呼び出しをまたぎ、消費する所で
    // `dup` する
    let shown = perceus_text(
        "\
layout Pair { Pair(obj, obj) }
entry g
fn g(s.0: obj) -> obj {
  return s.0
}
fn dead_owner(p.0: obj) -> obj {
  unpack p.0 Pair #0(a.1: obj, b.2: obj)
  let r.3: obj = call g(a.1)
  return b.2
}
fn live_owner(p.0: obj) -> obj {
  unpack p.0 Pair #0(a.1: obj, b.2: obj)
  let r.3: obj = call g(a.1)
  let q.4: obj = con Pair #0(p.0, b.2)
  return q.4
}
",
    );
    insta::assert_snapshot!(shown, @"
    layout Pair { Pair(obj, obj) }
    entry g
    fn dead_owner(p.0: obj) -> obj {
      unpack p.0 Pair #0(a.1: obj, b.2: obj)
      release p.0 Pair #0(a.1, b.2)
      let r.3: obj = call g(a.1)
      decref r.3
      return b.2
    }
    fn g(s.0: obj) -> obj {
      return s.0
    }
    fn live_owner(p.0: obj) -> obj {
      unpack p.0 Pair #0(a.1: obj, b.2: obj)
      dup a.1
      let r.3: obj = call g(a.1)
      decref r.3
      dup b.2
      let q.4: obj = con Pair #0(p.0, b.2)
      return q.4
    }
    ");
}

#[test]
fn a_field_live_at_a_join_is_owned_before_the_jump() {
    // 合流するブロックは所有だけで始まるので、行き先で生きている a.2 を、どちらの辺でも `jump` の前で所有にする
    let shown = perceus_text(
        "\
layout core.Prelude.Bool { False, True }
layout Pair { Pair(obj, obj) }
entry f
fn f(p.0: obj, c.1: enum) -> obj {
  unpack p.0 Pair #0(a.2: obj, b.3: obj)
  switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  jump b3(b.3)
b2:
  let s.4: obj = const \"x\"
  jump b3(s.4)
b3(r.5: obj):
  let q.6: obj = con Pair #0(r.5, a.2)
  return q.6
}
",
    );
    insta::assert_snapshot!(shown, @r#"
    layout Pair { Pair(obj, obj) }
    layout core.Prelude.Bool { False, True }
    entry f
    fn f(p.0: obj, c.1: enum) -> obj {
      unpack p.0 Pair #0(a.2: obj, b.3: obj)
      switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      release p.0 Pair #0(a.2, b.3)
      jump b3(b.3)
    b2:
      let s.4: obj = const "x"
      release p.0 Pair #0(a.2, _)
      jump b3(s.4)
    b3(r.5: obj):
      let q.6: obj = con Pair #0(r.5, a.2)
      return q.6
    }
    "#);
}

#[test]
fn a_field_live_after_its_owner_is_consumed_is_dupped_before() {
    // `| Box s -> (Some b, s)` の形。`con` が b の最後の参照を消費した後も s を使うので、その前に `dup` する
    // (spec の「所有を取る時点」の 4.)
    let shown = perceus_text(
        "\
layout Box { Box(obj) }
layout Option { None, Some(tobj) }
layout (,) { (,)(tobj, tobj) }
entry g
fn g(b.0: obj) -> obj {
  unpack b.0 Box #0(s.1: obj)
  let d.2: tobj = con Option #1(b.0)
  let d.3: obj = con (,) #0(d.2, s.1)
  return d.3
}
",
    );
    assert!(
        shown.find("dup s.1").unwrap() < shown.find("con Option").unwrap(),
        "{shown}"
    );
    insta::assert_snapshot!(shown, @"
    layout (,) { (,)(tobj, tobj) }
    layout Box { Box(obj) }
    layout Option { None, Some(tobj) }
    entry g
    fn g(b.0: obj) -> obj {
      unpack b.0 Box #0(s.1: obj)
      dup s.1
      let d.2: tobj = con Option #1(b.0)
      let d.3: obj = con (,) #0(d.2, s.1)
      return d.3
    }
    ");
}

#[test]
fn nested_values_are_released_from_the_parent_down() {
    let shown = perceus_text(
        "\
layout Outer { Outer(obj) }
layout Inner { Inner(obj, int) }
entry f
fn f(o.0: obj) -> obj {
  unpack o.0 Outer #0(c.1: obj)
  unpack c.1 Inner #0(g.2: obj, n.3: int)
  return g.2
}
",
    );
    assert!(!shown.contains("dup"), "{shown}");
    assert!(
        shown.find("release o.0").unwrap() < shown.find("release c.1").unwrap(),
        "{shown}"
    );
    insta::assert_snapshot!(shown, @"
    layout Inner { Inner(obj, int) }
    layout Outer { Outer(obj) }
    entry f
    fn f(o.0: obj) -> obj {
      unpack o.0 Outer #0(c.1: obj)
      unpack c.1 Inner #0(g.2: obj, n.3: int)
      release o.0 Outer #0(c.1)
      release c.1 Inner #0(g.2, _)
      return g.2
    }
    ");
}

#[test]
fn a_descendant_under_a_needed_field_is_dupped_before_the_release() {
    // c.1 と g.2 を同じ `con` が消費する。間の c.1 も必要なので、g.2 は `release` で受け取れず、o.0 がまだ所有されて
    // いる間に `dup` する (spec の「持ち主を解く」の 3.)
    let shown = perceus_text(
        "\
layout Outer { Outer(obj) }
layout Inner { Inner(obj, int) }
layout Pair { Pair(obj, obj) }
entry f
fn f(o.0: obj) -> obj {
  unpack o.0 Outer #0(c.1: obj)
  unpack c.1 Inner #0(g.2: obj, n.3: int)
  let p.4: obj = con Pair #0(c.1, g.2)
  return p.4
}
",
    );
    assert!(
        shown.find("dup g.2").unwrap() < shown.find("release o.0").unwrap(),
        "{shown}"
    );
    insta::assert_snapshot!(shown, @"
    layout Inner { Inner(obj, int) }
    layout Outer { Outer(obj) }
    layout Pair { Pair(obj, obj) }
    entry f
    fn f(o.0: obj) -> obj {
      unpack o.0 Outer #0(c.1: obj)
      unpack c.1 Inner #0(g.2: obj, n.3: int)
      dup g.2
      release o.0 Outer #0(c.1)
      let p.4: obj = con Pair #0(c.1, g.2)
      return p.4
    }
    ");
}

#[test]
fn two_variables_of_one_slot_keep_one_name_in_the_release() {
    // 同じ値を2回分解すると、2つの変数が同じスロットを束縛する。`release` が名前を書けるのは1つなので、番号の小さい
    // a.1 を代表にし、b.3 は `dup` する (spec の「持ち主を解く」の 2.)
    let shown = perceus_text(
        "\
layout P { P(obj, int) }
entry f
fn f(p.0: obj) -> obj {
  unpack p.0 P #0(a.1: obj, n.2: int)
  unpack p.0 P #0(b.3: obj, m.4: int)
  let r.5: obj = extern core.Prelude.++(a.1, b.3)
  return r.5
}
",
    );
    assert!(shown.contains("dup b.3"), "{shown}");
    assert!(shown.contains("release p.0 P #0(a.1, _)"), "{shown}");
    insta::assert_snapshot!(shown, @"
    layout P { P(obj, int) }
    entry f
    fn f(p.0: obj) -> obj {
      unpack p.0 P #0(a.1: obj, n.2: int)
      unpack p.0 P #0(b.3: obj, m.4: int)
      dup b.3
      release p.0 P #0(a.1, _)
      let r.5: obj = extern core.Prelude.++(a.1, b.3)
      return r.5
    }
    ");
}

#[test]
fn the_owner_of_a_borrowed_scrutinee_is_kept_at_the_target() {
    // b2 の scrutinee h.1 は借用なので、その持ち主 x.0 が、b2 で生きている v.2 のために保持される。b1 では何も
    // 生きていないので、エントリで x.0 を `decref` する
    let shown = perceus_text(
        "\
layout Option { None, Some(tobj) }
layout W { W(tobj) }
entry f
fn f(x.0: obj) -> tobj {
  unpack x.0 W #0(h.1: tobj)
  switch h.1 Option { #0 -> b1, #1(v.2: tobj) -> b2 }
b1:
  return ()
b2:
  return v.2
}
",
    );
    insta::assert_snapshot!(shown, @"
    layout Option { None, Some(tobj) }
    layout W { W(tobj) }
    entry f
    fn f(x.0: obj) -> tobj {
      unpack x.0 W #0(h.1: tobj)
      switch h.1 Option { #0 -> b1, #1(v.2: tobj) -> b2 }
    b1:
      decref x.0
      return ()
    b2:
      release x.0 W #0(h.1)
      release h.1 Option #1(v.2)
      return v.2
    }
    ");
}

#[test]
fn a_field_of_another_constructor_of_the_parent_is_dupped() {
    // x.0 を b1 でもう一度分解し、b2 では E #0 の a.1 と E #1 の c.6 がどちらも生きている。b2 は到達しない行き先
    // だが、Perceus はそれを知らずに x.0 を解く。1つの `release` に書けるのは1つのコンストラクタだけなので、番号の
    // 小さい a.1 の E #0 で x.0 を解き、c.6 は `dup` する (spec の「持ち主を解く」の 2.)
    let shown = perceus_text(
        "\
layout E { L(tobj), R(tobj, tobj) }
layout P { P(tobj, tobj) }
entry f
fn f(x.0: obj) -> obj {
  switch x.0 E { #0(a.1: tobj) -> b1, #1(b.2: tobj, c.3: tobj) -> b3 }
b1:
  switch x.0 E { #0(a.4: tobj) -> b4, #1(b.5: tobj, c.6: tobj) -> b2 }
b2:
  let p.7: obj = con P #0(a.1, c.6)
  return p.7
b3:
  return x.0
b4:
  return x.0
}
",
    );
    assert!(shown.contains("dup c.6"), "{shown}");
    assert!(shown.contains("release x.0 E #0(a.1)"), "{shown}");
    insta::assert_snapshot!(shown, @"
    layout E { L(tobj), R(tobj, tobj) }
    layout P { P(tobj, tobj) }
    entry f
    fn f(x.0: obj) -> obj {
      switch x.0 E { #0(a.1: tobj) -> b1, #1(b.2: tobj, c.3: tobj) -> b3 }
    b1:
      switch x.0 E { #0(a.4: tobj) -> b4, #1(b.5: tobj, c.6: tobj) -> b2 }
    b2:
      dup c.6
      release x.0 E #0(a.1)
      let p.7: obj = con P #0(a.1, c.6)
      return p.7
    b3:
      return x.0
    b4:
      return x.0
    }
    ");
}

#[test]
fn a_descendant_under_an_owned_field_is_dupped_when_the_owner_is_resolved() {
    // s.5 の `++` が c.2 を消費しても c.2 は後で生き、o.0 も生きているので、c.2 を `dup` で所有にする。その後 o.0 は
    // 2回目の `unpack` で死ぬ。t.7 で o.0 を解くとき、g.3 と o.0 の間の c.2 はもう所有されているので、`release` で
    // c.2 から g.3 を受け取らず、g.3 を `dup` する (spec の「持ち主を解く」の 3.)
    let shown = perceus_text(
        "\
layout Outer { Outer(obj) }
layout Inner { Inner(obj, int) }
layout Pair { Pair(obj, obj) }
entry f
fn f(o.0: obj, k.1: obj) -> obj {
  unpack o.0 Outer #0(c.2: obj)
  unpack c.2 Inner #0(g.3: obj, n.4: int)
  let s.5: obj = extern core.Prelude.++(c.2, k.1)
  unpack o.0 Outer #0(c.6: obj)
  let t.7: obj = extern core.Prelude.++(s.5, g.3)
  let q.8: obj = con Pair #0(t.7, c.2)
  return q.8
}
",
    );
    assert!(shown.contains("dup g.3"), "{shown}");
    assert!(!shown.contains("release"), "{shown}");
    insta::assert_snapshot!(shown, @"
    layout Inner { Inner(obj, int) }
    layout Outer { Outer(obj) }
    layout Pair { Pair(obj, obj) }
    entry f
    fn f(o.0: obj, k.1: obj) -> obj {
      unpack o.0 Outer #0(c.2: obj)
      unpack c.2 Inner #0(g.3: obj, n.4: int)
      dup c.2
      dup c.2
      let s.5: obj = extern core.Prelude.++(c.2, k.1)
      unpack o.0 Outer #0(c.6: obj)
      dup g.3
      decref o.0
      let t.7: obj = extern core.Prelude.++(s.5, g.3)
      let q.8: obj = con Pair #0(t.7, c.2)
      return q.8
    }
    ");
}

#[test]
fn a_long_chain_of_borrowed_switches_is_rewritten_in_linear_time() {
    // 借りたフィールドへの `switch` が深く連なる形。行き先に写す状態は、所有と持ち主ごとの生きている借りた変数
    // だけなので、時間は深さに比例する (spec の「時間」)
    const DEPTH: usize = 20000;
    let mut text =
        String::from("layout Option { None, Some(tobj) }\nentry f\nfn f(v.0: tobj) -> tobj {\n");
    // ブロック b(2k+1) は `None` の行き先で `()` を返し、b(2k+2) は次のフィールドへの `switch` を続ける
    for k in 0..DEPTH {
        if k > 0 {
            text.push_str(&format!("b{}:\n", 2 * k));
        }
        text.push_str(&format!(
            "  switch v.{k} Option {{ #0 -> b{}, #1(v.{}: tobj) -> b{} }}\nb{}:\n  return ()\n",
            2 * k + 1,
            k + 1,
            2 * k + 2,
            2 * k + 1
        ));
    }
    text.push_str(&format!("b{}:\n  return v.{DEPTH}\n}}\n", 2 * DEPTH));
    let start = std::time::Instant::now();
    perceus_text(&text);
    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(10),
        "took {elapsed:?}"
    );
}

/// 生きている変数が多い形の大きさ。debug ビルドで、線形なら形ごとに0.6〜1.6秒で終わり、1つの命令の手間が
/// 生存集合の大きさに比例すると数十秒かかる。
const MANY: usize = 32000;

/// 1つの命令の手間が生存集合の大きさに比例すると、時間は大きさの2乗で伸びる (docs/spec/lir.md の「Perceus の時間」)。
/// 大きさを2倍にしたときの時間の比で見ると、並列に流れるほかのテストの負荷で比がぶれて誤って落ちる。そこで、鎖の
/// テストと同じく、大きい1つの大きさに十分ゆるい上限を置く。
fn assert_linear_in_live_variables(generate: fn(usize) -> String) {
    let text = generate(MANY);
    let start = std::time::Instant::now();
    perceus_text(&text);
    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(10),
        "size {MANY} took {elapsed:?}"
    );
}

/// n 個の値が使う所まで生き、各文が死ぬ累積を消費する。フィールドはない。値は引数でなく局所に置く。引数の数には
/// 上限があるためである (docs/spec/lir.mdの「verifier」)。
fn many_live_values(n: usize) -> String {
    let mut text = String::from("entry f\nfn f() -> obj {\n");
    for i in 0..n {
        text.push_str(&format!("  let a.{i}: obj = const \"a\"\n"));
    }
    let mut acc = "a.0".to_string();
    for i in 1..n {
        let var = format!("s.{}", n + i);
        text.push_str(&format!(
            "  let {var}: obj = extern core.Prelude.++({acc}, a.{i})\n"
        ));
        acc = var;
    }
    text.push_str(&format!("  return {acc}\n}}\n"));
    text
}

/// 1つの持ち主から同じスロットを n 回借り、1つずつ `unbox` で読む。読むたびに、持ち主に属する変数が残るかを確かめる。
fn many_reads_of_one_owner(n: usize) -> String {
    let mut text = String::from("layout Box { Box(tobj) }\nentry f\nfn f(b.0: obj) -> int {\n");
    for i in 1..=n {
        text.push_str(&format!("  unpack b.0 Box #0(t.{i}: tobj)\n"));
    }
    for i in 1..=n {
        text.push_str(&format!("  let m.{}: int = unbox t.{i}\n", n + i));
    }
    text.push_str(&format!("  return m.{}\n}}\n", 2 * n));
    text
}

/// n 個の持ち主がフィールドを1つずつ貸し、そのフィールドを1つずつ消費する。消費のたびに持ち主を1つ解く。
fn many_owners_resolved_one_by_one(n: usize) -> String {
    let mut text = String::from("layout Box { Box(obj) }\nentry f\nfn f() -> obj {\n");
    for i in 0..n {
        text.push_str(&format!("  let c.{}: obj = const \"a\"\n", 4 * n + i));
        text.push_str(&format!("  let p.{i}: obj = con Box #0(c.{})\n", 4 * n + i));
    }
    for i in 0..n {
        text.push_str(&format!("  unpack p.{i} Box #0(x.{}: obj)\n", n + i));
    }
    let mut acc = format!("x.{n}");
    for i in 1..n {
        let var = format!("s.{}", 2 * n + i);
        text.push_str(&format!(
            "  let {var}: obj = extern core.Prelude.++({acc}, x.{})\n",
            n + i
        ));
        acc = var;
    }
    text.push_str(&format!("  return {acc}\n}}\n"));
    text
}

#[test]
fn many_live_values_are_rewritten_in_linear_time() {
    assert_linear_in_live_variables(many_live_values);
}

#[test]
fn many_reads_of_one_owner_are_rewritten_in_linear_time() {
    assert_linear_in_live_variables(many_reads_of_one_owner);
}

#[test]
fn many_owners_resolved_one_by_one_are_rewritten_in_linear_time() {
    assert_linear_in_live_variables(many_owners_resolved_one_by_one);
}

#[test]
fn a_field_live_after_a_call_that_consumes_its_owner_is_dupped_before_it() {
    // 呼び出しが持ち主の最後の参照を消費し、その後でフィールドを使う形 (docs/spec/lir.md の「所有を取る時点」の 4)
    let shown = perceus_text(
        "\
layout Pair { Pair(obj, obj) }
entry g
fn g(s.0: obj) -> obj {
  return s.0
}
fn f(p.0: obj) -> obj {
  unpack p.0 Pair #0(a.1: obj, b.2: obj)
  let r.3: obj = call g(p.0)
  let q.4: obj = con Pair #0(r.3, b.2)
  return q.4
}
",
    );
    insta::assert_snapshot!(shown, @"
    layout Pair { Pair(obj, obj) }
    entry g
    fn f(p.0: obj) -> obj {
      unpack p.0 Pair #0(a.1: obj, b.2: obj)
      dup b.2
      let r.3: obj = call g(p.0)
      let q.4: obj = con Pair #0(r.3, b.2)
      return q.4
    }
    fn g(s.0: obj) -> obj {
      return s.0
    }
    ");
}

#[test]
fn a_field_live_after_a_call_that_consumes_its_parent_is_owned_by_resolving_the_owner() {
    // 呼び出しが途中の親 `b.2` を消費し、その下のフィールド `d.4` を後で使う形。`d.4` の持ち主は `p.0` である
    let shown = perceus_text(
        "\
layout Pair { Pair(obj, obj) }
entry g
fn g(s.0: obj) -> obj {
  return s.0
}
fn h(p.0: obj) -> obj {
  unpack p.0 Pair #0(a.1: obj, b.2: obj)
  unpack b.2 Pair #0(c.3: obj, d.4: obj)
  let r.5: obj = call g(b.2)
  let q.6: obj = con Pair #0(r.5, d.4)
  return q.6
}
",
    );
    insta::assert_snapshot!(shown, @"
    layout Pair { Pair(obj, obj) }
    entry g
    fn g(s.0: obj) -> obj {
      return s.0
    }
    fn h(p.0: obj) -> obj {
      unpack p.0 Pair #0(a.1: obj, b.2: obj)
      unpack b.2 Pair #0(c.3: obj, d.4: obj)
      dup d.4
      release p.0 Pair #0(_, b.2)
      let r.5: obj = call g(b.2)
      let q.6: obj = con Pair #0(r.5, d.4)
      return q.6
    }
    ");
}

#[test]
fn a_variable_lent_and_consumed_by_one_statement_is_dupped() {
    // `std.Bytes.append_slice`は`src`を借りて`dst`を消費する。同じ変数を両方に渡すと、借用が文の間じゅう続くので、
    // 消費に渡す参照とは別に1つ要る。`dup`を置き、文の後の`decref`が借用の分を手放す
    // (docs/spec/lir.mdの「extern の借用」)。基本操作は、借りる引数と消費する引数が同じReprを持たない
    let shown = perceus_text(
        "\
entry f
fn f(b.0: obj) -> obj {
  let r.1: obj = extern std.Bytes.append_slice(0, 1, b.0, b.0)
  return r.1
}
fn g(b.0: obj) -> obj {
  let r.1: obj = extern std.Bytes.append_slice(0, 1, b.0, b.0)
  let s.2: obj = extern std.Bytes.append_slice(0, 1, b.0, r.1)
  return s.2
}
",
    );
    insta::assert_snapshot!(shown, @"
    entry f
    fn f(b.0: obj) -> obj {
      dup b.0
      let r.1: obj = extern std.Bytes.append_slice(0, 1, b.0, b.0)
      decref b.0
      return r.1
    }
    fn g(b.0: obj) -> obj {
      dup b.0
      let r.1: obj = extern std.Bytes.append_slice(0, 1, b.0, b.0)
      let s.2: obj = extern std.Bytes.append_slice(0, 1, b.0, r.1)
      decref b.0
      return s.2
    }
    ");
}

#[test]
fn perceus_leaves_a_borrowed_extern_argument_owned() {
    // `std.Array.get` は配列を借りるので、後でまた使う `again` の `a.0` も `dup` しない。`last` の `a.0` は呼び出しの
    // 直後で `decref` する (docs/spec/lir.md の「extern の借用」)
    let shown = perceus_text(
        "\
entry again
fn again(a.0: obj) -> obj {
  let x.1: tobj = extern std.Array.get(a.0, 0)
  let b.2: obj = extern std.Array.set(a.0, 1, x.1)
  return b.2
}
fn last(a.0: obj) -> tobj {
  let x.1: tobj = extern std.Array.get(a.0, 0)
  return x.1
}
",
    );
    assert!(!shown.contains("dup a.0"), "{shown}");
    insta::assert_snapshot!(shown, @"
    entry again
    fn again(a.0: obj) -> obj {
      let x.1: tobj = extern std.Array.get(a.0, 0)
      let b.2: obj = extern std.Array.set(a.0, 1, x.1)
      return b.2
    }
    fn last(a.0: obj) -> tobj {
      let x.1: tobj = extern std.Array.get(a.0, 0)
      decref a.0
      return x.1
    }
    ");
}

#[test]
fn an_unboxed_box_is_released_with_its_named_leaves() {
    // 構造体の `unbox` の葉は、`unpack` のフィールドと同じく箱から借りる。箱が死んで葉が要る所では、葉に名前を書いた
    // `release unboxed` で箱を解く。印の付いた `release` は、箱がダミーでも何もしない
    // (docs/spec/lir.md の「Perceus」)
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry g
fn g(a.0: obj) -> obj {
  return a.0
}
internal uniform from 0 fn f(p.0: (,){obj, obj}) -> obj {
  unpack p.0 (,) #0(a.1: obj, b.2: obj)
  let c.3: obj = call g(a.1)
  let d.4: obj = extern core.Prelude.++(c.3, b.2)
  return d.4
}
";
    insta::assert_snapshot!(function(&passes_text(text, Pass::Perceus), "f"), @"
    internal uniform from 0 fn f(p.0: tobj) -> obj {
      let (p.0.1: obj, p.1.2: obj) = unbox p.0 (,)
      release unboxed p.0 (,) #0(p.0.1, p.1.2)
      let c.3: obj = call g(p.0.1)
      let d.4: obj = extern core.Prelude.++(c.3, p.1.2)
      return d.4
    }
    ");
}

#[test]
fn a_lin_box_unboxed_before_a_switch_is_dropped_only_where_it_is_not_consumed() {
    // box の挿入は構造体の `unbox` を使う所の支配点 (エントリ) に置く。`b2` は箱をそのまま返して消費し、`b1` は葉だけを
    // 使う。`lin` の箱は `decref` できない (V1) ので、`b1` の道でだけ `drop` で手放す。RC の対象の葉がないので、
    // 名前を書く葉もない
    let text = "\
layout Tok { Tok(int, float) }
layout core.Prelude.Bool { False, True }
entry g
fn g(n.0: int) -> int {
  return n.0
}
internal uniform from 2 fn f(k.0: obj, c.1: enum, u.2: unit) -> Tok{int, float} lin {
  let t.3: Tok{int, float} lin = apply k.0(1)
  unpack t.3 Tok #0(n.4: int, x.5: float)
  switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  let m.6: int = call g(n.4)
  let s.7: Tok{int, float} lin = con Tok #0(m.6, x.5)
  return s.7
b2:
  return t.3
}
";
    insta::assert_snapshot!(function(&passes_text(text, Pass::Perceus), "f"), @"
    internal uniform from 2 fn f(k.0: obj, c.1: enum, u.2: unit) -> tobj lin {
      let b.3: tobj = box 1
      let t.4: tobj lin = apply k.0(b.3)
      let (t.0.5: int, t.1.6: float) = unbox t.4 Tok
      switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let u.7: unit = drop t.4
      let m.8: int = call g(t.0.5)
      let s.9: obj lin = con Tok #0(m.8, t.1.6)
      return s.9
    b2:
      return t.4
    }
    ");
}

#[test]
fn a_borrowed_leaf_word_is_named_or_dupped_around_its_lin_box() {
    // 箱の `tobj` のフィールドの語を、開くパスは箱に戻す葉にそのまま渡す (葉の単位の覗き穴)。この語も箱から借りる。
    // `named` では箱がもう要らないので、語に名前を書いた `release unboxed` で箱を解いてから、2つ目の使いの分を
    // `dup` する。`dupped` では箱が後で消費されるので、箱を解かずに語を `dup` する。どちらも `lin` の箱を `decref`
    // しない
    let text = "\
layout (,) { (,)(tobj, tobj) }
layout Option { None, Some(tobj) }
entry named
internal uniform from 0 fn named(p.0: (,){float, float} lin) -> tobj {
  unpack p.0 (,) #0(a.1: float, b.2: float)
  let q.3: (,){float, float} = con (,) #0(a.1, a.1)
  let o.4: tobj = con Option #1(q.3)
  return o.4
}
internal uniform from 0 fn dupped(p.0: (,){float, float} lin) -> obj lin {
  unpack p.0 (,) #0(a.1: float, b.2: float)
  let q.3: (,){float, float} = con (,) #0(a.1, a.1)
  let o.4: tobj = con Option #1(q.3)
  let r.5: obj lin = con (,) #0(o.4, p.0)
  return r.5
}
";
    let shown = passes_text(text, Pass::Perceus);
    insta::assert_snapshot!(function(&shown, "named"), @"
    internal uniform from 0 fn named(p.0: tobj lin) -> tobj {
      let (p.0.1: tobj, _) = unbox p.0 (,)
      release unboxed p.0 (,) #0(p.0.1, _)
      dup p.0.1
      let q.2: obj = con (,) #0(p.0.1, p.0.1)
      let o.3: tobj = con Option #1(q.2)
      return o.3
    }
    ");
    insta::assert_snapshot!(function(&shown, "dupped"), @"
    internal uniform from 0 fn dupped(p.0: tobj lin) -> obj lin {
      let (p.0.1: tobj, _) = unbox p.0 (,)
      dup p.0.1
      dup p.0.1
      let q.2: obj = con (,) #0(p.0.1, p.0.1)
      let o.3: tobj = con Option #1(q.2)
      let r.4: obj lin = con (,) #0(o.3, p.0)
      return r.4
    }
    ");
}

#[test]
fn a_lin_box_whose_leaves_are_unused_is_still_dropped_on_its_path() {
    // 葉をどれも読まない構造体の `unbox` も、`lin` の箱なら縮約は消さない。Perceus はこの文で箱を知り、`b1` の道で
    // `decref` (V1 が拒む) でなく `drop` で手放す
    let text = "\
layout Tok { Tok(int, float) }
layout core.Prelude.Bool { False, True }
entry f
internal uniform from 2 fn f(k.0: obj, c.1: enum, u.2: unit) -> Tok{int, float} lin {
  let t.3: Tok{int, float} lin = apply k.0(1)
  unpack t.3 Tok #0(n.4: int, x.5: float)
  switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  let s.6: Tok{int, float} lin = con Tok #0(1, 2.0)
  return s.6
b2:
  return t.3
}
";
    insta::assert_snapshot!(function(&passes_text(text, Pass::Perceus), "f"), @"
    internal uniform from 2 fn f(k.0: obj, c.1: enum, u.2: unit) -> tobj lin {
      let b.3: tobj = box 1
      let t.4: tobj lin = apply k.0(b.3)
      let (_, _) = unbox t.4 Tok
      switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      let u.5: unit = drop t.4
      let s.6: obj lin = con Tok #0(1, 2.0)
      return s.6
    b2:
      return t.4
    }
    ");
}

#[test]
fn a_lin_box_unboxed_before_a_switch_is_released_with_the_leaf_its_path_uses() {
    // エントリで取り出した RC の葉を `b1` だけが使う。`b1` は葉に名前を書いた `release unboxed` で箱を解き、`b2` は箱を
    // そのまま返す
    let text = "\
layout Tok { Tok(tobj, float) }
layout core.Prelude.Bool { False, True }
entry g
fn g(s.0: obj) -> int {
  return 1
}
internal uniform from 2 fn f(k.0: obj, c.1: enum, u.2: unit) -> Tok{obj, float} lin {
  let t.3: Tok{obj, float} lin = apply k.0(1)
  unpack t.3 Tok #0(s.4: obj, x.5: float)
  switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  let m.6: int = call g(s.4)
  let o.7: obj = const \"x\"
  let r.8: Tok{obj, float} lin = con Tok #0(o.7, x.5)
  return r.8
b2:
  return t.3
}
";
    insta::assert_snapshot!(function(&passes_text(text, Pass::Perceus), "f"), @r#"
    internal uniform from 2 fn f(k.0: obj, c.1: enum, u.2: unit) -> tobj lin {
      let b.3: tobj = box 1
      let t.4: tobj lin = apply k.0(b.3)
      let (t.0.5: obj, t.1.6: float) = unbox t.4 Tok
      switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      release unboxed t.4 Tok #0(t.0.5, _)
      let m.7: int = call g(t.0.5)
      decref t.0.5
      let o.8: obj = const "x"
      let r.9: obj lin = con Tok #0(o.8, t.1.6)
      return r.9
    b2:
      return t.4
    }
    "#);
}

#[test]
fn a_par_consumes_its_children() {
    // `par` は子を2つとも消費する。後でまた使う `unr` の子は `dup` し、`lin` の子には何もしない
    // (docs/spec/lir.md の「Kind の印の検査」)
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry f
fn f(c.0: tobj, l.1: tobj lin) -> obj {
  let t.2: obj = par (,) #0(c.0, l.1)
  let u.3: obj = con (,) #0(t.2, c.0)
  return u.3
}
";
    insta::assert_snapshot!(perceus_text(text), @"
    layout (,) { (,)(tobj, tobj) }
    entry f
    fn f(c.0: tobj, l.1: tobj lin) -> obj {
      dup c.0
      let t.2: obj = par (,) #0(c.0, l.1)
      let u.3: obj = con (,) #0(t.2, c.0)
      return u.3
    }
    ");
}

/// 入力は貸された引数の印を持つので、借用の段のverifier (`verify_borrowed`) を通ることを確かめる。出力は所有の段の
/// verifierを通る。所有の段は、貸された引数の静的な規則も確かめる。
fn perceus_borrowed_text(text: &str) -> String {
    let mut program = read(text).unwrap_or_else(|error| panic!("{error}"));
    if let Err(error) = verify_borrowed(&program) {
        panic!("the input must verify: {error}\n{text}");
    }
    perceus(&mut program);
    let shown = write(&erase_origins(&program));
    if let Err(error) = verify(&program) {
        panic!("the output must verify: {error}\n{shown}");
    }
    shown
}

#[test]
fn a_reader_of_a_borrowed_parameter_gets_no_rc_instruction() {
    // 貸された引数を読むだけの関数にはRCの命令が付かない。ほかの読む関数や末尾呼び出しに貸しても、何も足さない
    let shown = perceus_borrowed_text(
        "\
entry len
fn len(borrowed s.0: obj) -> int {
  let n.1: int = extern std.String.byte_length(s.0)
  return n.1
}
fn twice(borrowed s.0: obj) -> int {
  let a.1: int = call len(s.0)
  let b.2: int = call len(s.0)
  let c.3: int = extern \"core.Prelude.Num Int.+\"(a.1, b.2)
  return c.3
}
fn unused(borrowed s.0: obj) -> int {
  return 0
}
fn last(borrowed s.0: obj) -> int {
  tail call len(s.0)
}
",
    );
    insta::assert_snapshot!(shown, @r#"
    entry len
    fn last(borrowed s.0: obj) -> int {
      tail call len(s.0)
    }
    fn len(borrowed s.0: obj) -> int {
      let n.1: int = extern std.String.byte_length(s.0)
      return n.1
    }
    fn twice(borrowed s.0: obj) -> int {
      let a.1: int = call len(s.0)
      let b.2: int = call len(s.0)
      let c.3: int = extern "core.Prelude.Num Int.+"(a.1, b.2)
      return c.3
    }
    fn unused(borrowed s.0: obj) -> int {
      return 0
    }
    "#);
}

#[test]
fn a_consumed_borrowed_parameter_is_dupped_once_per_use() {
    // 貸された引数は所有にならない。消費する使いごとに、最後の使いでも、命令の直前に`dup`を1つ置く
    let shown = perceus_borrowed_text(
        "\
entry twice
fn twice(borrowed s.0: obj) -> obj {
  let t.1: obj = extern core.Prelude.++(s.0, s.0)
  let u.2: obj = extern core.Prelude.++(s.0, t.1)
  return u.2
}
fn same(borrowed s.0: obj) -> obj {
  return s.0
}
",
    );
    insta::assert_snapshot!(shown, @"
    entry twice
    fn same(borrowed s.0: obj) -> obj {
      dup s.0
      return s.0
    }
    fn twice(borrowed s.0: obj) -> obj {
      dup s.0
      dup s.0
      let t.1: obj = extern core.Prelude.++(s.0, s.0)
      dup s.0
      let u.2: obj = extern core.Prelude.++(s.0, t.1)
      return u.2
    }
    ");
}

#[test]
fn a_field_of_a_borrowed_parameter_is_borrowed_from_the_caller() {
    // 貸された引数のフィールドも呼んだ側から借りる。読むだけなら何も要らず、消費するなら`dup`が要る。持ち主の
    // 引数を手放す命令はない
    let shown = perceus_borrowed_text(
        "\
layout Pair { Pair(obj, obj) }
layout Option { None, Some(tobj) }
entry first
fn first(borrowed p.0: obj) -> obj {
  unpack p.0 Pair #0(a.1: obj, b.2: obj)
  let n.3: int = extern std.String.byte_length(b.2)
  return a.1
}
fn get(borrowed o.0: tobj, d.1: tobj) -> tobj {
  switch o.0 Option { #0 -> b1, #1(x.2: tobj) -> b2 }
b1:
  return d.1
b2:
  return x.2
}
",
    );
    insta::assert_snapshot!(shown, @"
    layout Option { None, Some(tobj) }
    layout Pair { Pair(obj, obj) }
    entry first
    fn first(borrowed p.0: obj) -> obj {
      unpack p.0 Pair #0(a.1: obj, b.2: obj)
      let n.3: int = extern std.String.byte_length(b.2)
      dup a.1
      return a.1
    }
    fn get(borrowed o.0: tobj, d.1: tobj) -> tobj {
      switch o.0 Option { #0 -> b1, #1(x.2: tobj) -> b2 }
    b1:
      return d.1
    b2:
      decref d.1
      dup x.2
      return x.2
    }
    ");
}

#[test]
fn a_borrowed_merge_parameter_is_not_owned() {
    // どの辺も呼んだ側から借りた値を渡すなら、合流するブロックの引数も貸された引数にできる。合流するブロックで生きて
    // いる、呼んだ側から借りた変数も、そこで所有にならない。所有の引数への`jump`は消費なので、借りた実引数を
    // `dup`する
    let shown = perceus_borrowed_text(
        "\
layout core.Prelude.Bool { False, True }
entry pick
fn pick(c.0: enum, borrowed s.1: obj, borrowed t.2: obj) -> int {
  switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  jump b3(s.1)
b2:
  jump b3(t.2)
b3(borrowed u.3: obj):
  let n.4: int = extern std.String.byte_length(u.3)
  let m.5: int = extern std.String.byte_length(s.1)
  let r.6: int = extern \"core.Prelude.Num Int.+\"(n.4, m.5)
  return r.6
}
fn own(c.0: enum, borrowed s.1: obj) -> obj {
  switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  jump b3(s.1)
b2:
  let t.2: obj = const \"none\"
  jump b3(t.2)
b3(u.3: obj):
  return u.3
}
",
    );
    insta::assert_snapshot!(shown, @r#"
    layout core.Prelude.Bool { False, True }
    entry pick
    fn own(c.0: enum, borrowed s.1: obj) -> obj {
      switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      dup s.1
      jump b3(s.1)
    b2:
      let t.2: obj = const "none"
      jump b3(t.2)
    b3(u.3: obj):
      return u.3
    }
    fn pick(c.0: enum, borrowed s.1: obj, borrowed t.2: obj) -> int {
      switch c.0 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      jump b3(s.1)
    b2:
      jump b3(t.2)
    b3(borrowed u.3: obj):
      let n.4: int = extern std.String.byte_length(u.3)
      let m.5: int = extern std.String.byte_length(s.1)
      let r.6: int = extern "core.Prelude.Num Int.+"(n.4, m.5)
      return r.6
    }
    "#);
}

#[test]
fn a_field_lent_by_a_call_that_consumes_its_owner_is_dupped() {
    // 呼び出しが持ち主`p.0`の最後の参照を消費し、そのフィールド`a.1`を貸す。呼ばれる側は`a.1`を読む前に`p.0`を
    // 解放しうるので、`a.1`を呼び出しの前に`dup`し、後で`decref`する (docs/spec/lir.mdの「所有を取る時点」)
    let shown = perceus_borrowed_text(
        "\
layout Pair { Pair(obj, obj) }
entry g
fn g(p.0: obj, borrowed s.1: obj) -> int {
  let n.2: int = extern std.String.byte_length(s.1)
  return n.2
}
fn f(p.0: obj) -> int {
  unpack p.0 Pair #0(a.1: obj, b.2: obj)
  let n.3: int = call g(p.0, a.1)
  return n.3
}
",
    );
    insta::assert_snapshot!(shown, @"
    layout Pair { Pair(obj, obj) }
    entry g
    fn f(p.0: obj) -> int {
      unpack p.0 Pair #0(a.1: obj, b.2: obj)
      dup a.1
      let n.3: int = call g(p.0, a.1)
      decref a.1
      return n.3
    }
    fn g(p.0: obj, borrowed s.1: obj) -> int {
      decref p.0
      let n.2: int = extern std.String.byte_length(s.1)
      return n.2
    }
    ");
}

#[test]
fn a_call_lending_an_owned_variable_is_followed_by_a_decref() {
    // 所有の変数を貸すのは読む使いである。呼び出しは数を変えず、最後の使いの直後で`decref`する。後でも使うなら
    // `dup`しない
    let shown = perceus_borrowed_text(
        "\
entry len
fn len(borrowed s.0: obj) -> int {
  let n.1: int = extern std.String.byte_length(s.0)
  return n.1
}
fn last(t.0: obj) -> int {
  let n.1: int = call len(t.0)
  return n.1
}
fn again(t.0: obj) -> obj {
  let n.1: int = call len(t.0)
  return t.0
}
",
    );
    insta::assert_snapshot!(shown, @"
    entry len
    fn again(t.0: obj) -> obj {
      let n.1: int = call len(t.0)
      return t.0
    }
    fn last(t.0: obj) -> int {
      let n.1: int = call len(t.0)
      decref t.0
      return n.1
    }
    fn len(borrowed s.0: obj) -> int {
      let n.1: int = extern std.String.byte_length(s.0)
      return n.1
    }
    ");
}

#[test]
fn a_held_owner_of_a_field_lent_to_a_call_is_resolved_before_it() {
    // 呼び出しが貸すだけのフィールド`a.1`の持ち主`o.0`は、呼び出しで必要でない (保持されている)。保持されている
    // 変数は呼び出しをまたがないので、呼び出しの前に`o.0`を解いて`a.1`を受け取り、呼び出しの直後で`decref`する
    // (docs/spec/lir.mdの「所有を取る時点」)
    let shown = perceus_borrowed_text(
        "\
layout Pair { Pair(obj, obj) }
entry len
fn len(borrowed s.0: obj) -> int {
  let n.1: int = extern std.String.byte_length(s.0)
  return n.1
}
fn f(o.0: obj) -> int {
  unpack o.0 Pair #0(a.1: obj, b.2: obj)
  let r.3: int = call len(a.1)
  return r.3
}
",
    );
    insta::assert_snapshot!(shown, @"
    layout Pair { Pair(obj, obj) }
    entry len
    fn f(o.0: obj) -> int {
      unpack o.0 Pair #0(a.1: obj, b.2: obj)
      release o.0 Pair #0(a.1, _)
      let r.3: int = call len(a.1)
      decref a.1
      return r.3
    }
    fn len(borrowed s.0: obj) -> int {
      let n.1: int = extern std.String.byte_length(s.0)
      return n.1
    }
    ");
}

/// `get`の結果は持つ値で、借用の推論はその`dup`を省かない。`set`の値の引数は消費する
/// (docs/spec/lir.mdの「縮約」、docs/spec/lir.mdの「extern の借用」)。
#[test]
fn a_heap_get_is_owned_and_a_set_consumes_its_value() {
    let text = format!(
        "{ENTRY}fn f(r.0: int, m.1: obj) -> tobj {{
  let a.2: tobj = extern std.Heap.get(r.0)
  let u.3: unit = extern std.Heap.set(r.0, m.1)
  return a.2
}}
"
    );
    insta::assert_snapshot!(function(&passes_text(&text, Pass::Perceus), "f"), @"
    fn f(r.0: int, m.1: obj) -> tobj {
      let a.2: tobj = extern std.Heap.get(r.0)
      let u.3: unit = extern std.Heap.set(r.0, m.1)
      return a.2
    }
    ");
}

/// 数える変数は、RCの対象で、呼んだ側から借りていない変数である(docs/spec/lir.mdの「生存解析」)。呼んだ側から借りた
/// 変数は、貸された引数(関数のエントリと合流のブロックの引数)と、そこから`unpack`、構造体の`unbox`、`switch`の
/// caseで束縛したフィールドである。所有する値のフィールドは数え、RCの対象でない変数は数えない。
#[test]
fn counted_leaves_out_what_the_caller_lends_and_what_is_not_counted() {
    let program = read(
        "\
layout Pair { Pair(obj, obj) }
layout Option { None, Some(tobj) }
layout (,) { (,)(tobj, tobj) }
entry f
fn f(borrowed p.0: obj, q.1: obj, o.2: tobj, borrowed t.3: tobj, n.4: int) -> int {
  unpack p.0 Pair #0(a.5: obj, b.6: obj)
  unpack q.1 Pair #0(c.7: obj, d.8: obj)
  let (u.9: tobj, v.10: tobj) = unbox t.3 (,)
  switch o.2 Option { #0 -> b1, #1(x.11: tobj) -> b2 }
b1:
  jump b3(u.9)
b2:
  jump b3(x.11)
b3(borrowed j.12: tobj):
  switch j.12 Option { #0 -> b4, #1(y.13: tobj) -> b5 }
b4:
  return n.4
b5:
  return 0
}
",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let function = &program.functions[0];
    let counted = counted(function);
    let names: Vec<&str> = (0..function.vars.len())
        .filter(|&index| counted.contains(VarId(index as u32)))
        .map(|index| function.vars[index].name.as_str())
        .collect();
    assert_eq!(names, ["q", "o", "c", "d", "x"]);
}
