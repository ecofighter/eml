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
fn a_field_passed_to_an_arm_and_used_after_it_is_resolved_once_before_the_switch() {
    // case-of-caseで枝のラベルへフィールドを渡し、枝の後でも使う形。`v.2`は`b2`の`switch`の2つの行き先で生きている
    // ので、`o`を行き先ごとでなく`switch`の前で1回解く(docs/spec/lir.mdの「所有を取る時点」の5.)。`b3`は`v.2`を
    // 引数で渡し、`b5`でも使うので、jumpの前で複製する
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
      release o.0 Option #1(v.2)
      switch c.1 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b3:
      dup v.2
      jump b5(v.2)
    b4:
      let n.4: obj = const "n"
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
fn a_field_live_at_a_join_is_resolved_once_before_the_switch() {
    // 持ち主`p`は合流のエントリで生きていないので、行き先で生きている`a.2`は所有にする。`a.2`は`switch`の2つの
    // 行き先で生きているので、`p`を`switch`の前で1回解く(docs/spec/lir.mdの「所有を取る時点」の5.)。`b.3`を使わない
    // `b2`はそれを手放す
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
      release p.0 Pair #0(a.2, b.3)
      switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
    b1:
      jump b3(b.3)
    b2:
      decref b.3
      let s.4: obj = const "x"
      jump b3(s.4)
    b3(r.5: obj):
      let q.6: obj = con Pair #0(r.5, a.2)
      return q.6
    }
    "#);
}

#[test]
fn an_owner_resolved_before_a_yield_switch_is_resolved_before_the_check() {
    // `prim yielding()`はブロックの最後の文なので、`switch`の前で解く持ち主は、その前で解く
    // (docs/spec/lir.mdの「所有を取る時点」の5.)
    let text = "\
layout Pair { Pair(tobj, tobj) }
entry f
yields fn f(c.0: tobj, n.1: int) -> tobj {
  let p.2: Pair{tobj, tobj} = yields apply c.0(n.1)
  let y.3: int = prim yielding()
  switch y.3 { 0 -> b2, _ -> b1 }
b1:
  let u.4: unit = drop p.2
  let d.5: obj = prim dummy()
  return d.5
b2:
  unpack p.2 Pair #0(a.6: tobj, b.7: tobj)
  let q.8: obj = con Pair #0(b.7, a.6)
  return q.8
}
";
    let shown = passes_text(text, Pass::Perceus);
    insta::assert_snapshot!(function(&shown, "f"), @"
    yields fn f(c.0: tobj, n.1: int) -> tobj {
      let n.2: tobj = box n.1
      let p.3: tobj = yields apply c.0(n.2)
      let (p.0.4: tobj, p.1.5: tobj) = unbox p.3 Pair
      release unboxed p.3 Pair #0(p.0.4, p.1.5)
      let y.6: int = prim yielding()
      switch y.6 { 0 -> b2, _ -> b1 }
    b1:
      let u.7: unit = drop p.0.4
      let u.8: unit = drop p.1.5
      let d.9: obj = prim dummy()
      return d.9
    b2:
      let q.10: obj = con Pair #0(p.1.5, p.0.4)
      return q.10
    }
    ");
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
fn a_descendant_consumed_with_a_needed_field_is_dupped_after_the_release() {
    // c.1とg.2を同じ`con`が消費する。o.0を解くとc.1が所有になり、g.2はc.1から借りる。c.1はその`con`で要るので、g.2の
    // 消費に`dup`を1つ置く(docs/spec/lir.mdの「所有を取る時点」の1.)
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
        shown.find("release o.0").unwrap() < shown.find("dup g.2").unwrap(),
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
      release o.0 Outer #0(c.1)
      dup g.2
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
fn a_field_consumed_while_its_owner_lives_stays_borrowed() {
    // s.5の`++`がc.2を消費しても、o.0はまだ生きているので、c.2は借りたままで、消費の`dup`を1つだけ置く(specの
    // 「所有を取る時点」)。o.0は2回目の`unpack`で死んで保持され、t.7がg.3を消費する所で解く。g.3の上のc.2もこの後で
    // 要るので、所有になるのはc.2だけで、g.3はc.2から借りたまま、消費に`dup`を1つ受ける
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
    assert_eq!(shown.matches("dup c.2").count(), 1, "{shown}");
    assert!(
        shown.find("release o.0 Outer #0(c.2)").unwrap() < shown.find("dup g.3").unwrap(),
        "{shown}"
    );
    insta::assert_snapshot!(shown, @"
    layout Inner { Inner(obj, int) }
    layout Outer { Outer(obj) }
    layout Pair { Pair(obj, obj) }
    entry f
    fn f(o.0: obj, k.1: obj) -> obj {
      unpack o.0 Outer #0(c.2: obj)
      unpack c.2 Inner #0(g.3: obj, n.4: int)
      dup c.2
      let s.5: obj = extern core.Prelude.++(c.2, k.1)
      unpack o.0 Outer #0(c.6: obj)
      release o.0 Outer #0(c.2)
      dup g.3
      let t.7: obj = extern core.Prelude.++(s.5, g.3)
      let q.8: obj = con Pair #0(t.7, c.2)
      return q.8
    }
    ");
}

#[test]
fn a_long_chain_of_borrowed_switches_is_rewritten_in_linear_time() {
    // 借りたフィールドへの`switch`が深く連なる形。行き先に写す状態は大きさによらないので、時間は深さに比例する
    // (docs/spec/lir.mdの「Perceus の時間」)。段の数は1つの鎖で上限までなので、鎖の関数を2つ置く
    const DEPTH: usize = eml_lir::MAX_ORIGIN_DEPTH;
    let mut text = String::from("layout Option { None, Some(tobj) }\nentry f0\n");
    for f in 0..2 {
        text.push_str(&format!("fn f{f}(v.0: tobj) -> tobj {{\n"));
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
    }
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
    // 呼び出しが途中の親`b.2`を消費し、その下のフィールド`d.4`を後で使う形。`p.0`を解くと`b.2`が`d.4`の持ち主になり、
    // 呼び出しがその最後の参照を消費するので、`d.4`を`dup`する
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
      release p.0 Pair #0(_, b.2)
      dup d.4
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
fn a_field_of_a_consumed_owner_stays_borrowed_while_the_owner_has_a_reference_left() {
    // `f`は呼び出しの後も持ち主`p.0`を使い、`h`は持ち主を同じ呼び出しに貸す。どちらも`p.0`の参照が1つ残るので、
    // 後で読む`a.2`も、一緒に貸す`a.1`も、借りたまま使える (docs/spec/lir.mdの「所有を取る時点」の4.)
    let shown = perceus_borrowed_text(
        "\
layout Pair { Pair(obj, obj) }
entry g
fn g(p.0: obj, borrowed q.1: obj, borrowed s.2: obj) -> int {
  let n.3: int = extern std.String.byte_length(s.2)
  return n.3
}
fn f(p.0: obj, t.1: obj) -> obj {
  unpack p.0 Pair #0(a.2: obj, b.3: obj)
  let n.4: int = call g(p.0, t.1, t.1)
  let m.5: int = extern std.String.byte_length(a.2)
  return p.0
}
fn h(p.0: obj) -> int {
  unpack p.0 Pair #0(a.1: obj, b.2: obj)
  let n.3: int = call g(p.0, p.0, a.1)
  return n.3
}
",
    );
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(p.0: obj, t.1: obj) -> obj {
      unpack p.0 Pair #0(a.2: obj, b.3: obj)
      dup p.0
      let n.4: int = call g(p.0, t.1, t.1)
      decref t.1
      let m.5: int = extern std.String.byte_length(a.2)
      return p.0
    }
    ");
    insta::assert_snapshot!(function(&shown, "h"), @"
    fn h(p.0: obj) -> int {
      unpack p.0 Pair #0(a.1: obj, b.2: obj)
      dup p.0
      let n.3: int = call g(p.0, p.0, a.1)
      decref p.0
      return n.3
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
fn a_poly_variable_lent_to_a_call_is_dropped_after_it() {
    // 貸された引数は`unr`なので、そこへ渡した`poly`の値は`Unr`である。`unr`でない変数は`decref`できない (V1) ので、
    // `drop`で手放す (docs/spec/lir.mdの「Perceus」)
    let shown = perceus_borrowed_text(
        "\
entry len
fn len(borrowed s.0: obj) -> int {
  let n.1: int = extern std.String.byte_length(s.0)
  return n.1
}
fn f(x.0: tobj poly, y.1: tobj) -> int {
  let n.2: int = call len(x.0)
  let m.3: int = call len(y.1)
  let r.4: int = extern \"core.Prelude.Num Int.+\"(n.2, m.3)
  return r.4
}
",
    );
    insta::assert_snapshot!(function(&shown, "f"), @r#"
    fn f(x.0: tobj poly, y.1: tobj) -> int {
      let n.2: int = call len(x.0)
      let u.3: unit = drop x.0
      let m.4: int = call len(y.1)
      decref y.1
      let r.5: int = extern "core.Prelude.Num Int.+"(n.2, m.4)
      return r.5
    }
    "#);
}

#[test]
fn a_lin_variable_that_dies_after_an_extern_reads_it_is_refused() {
    // externの借用の引数は`lin`の値も受けるので、読んだだけで死ぬ`lin`の値は使い残しである。`drop`で手放さず、
    // `decref`を置いてV1に拒ませる
    let mut program = read(
        "\
entry f
fn f(m.0: obj lin) -> int {
  let n.1: int = extern std.MutArray.length(m.0)
  return n.1
}
",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(verify_borrowed(&program), Ok(()));
    perceus(&mut program);
    assert_eq!(
        verify(&program).map_err(|error| error.to_string()),
        Err("`m.0` (lin) is released, but only unr can be in `f`".to_string())
    );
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

/// `held_join`の腕の形。
#[derive(Clone, Copy, PartialEq)]
enum Arm {
    /// 文字列の定数を合流へ渡す
    Value,
    /// 呼び出しの後に定数を渡す
    Call,
    /// 腕7だけが`panic`を呼ぶ
    Panic,
    /// `Box`を作って渡す。reuseのパスが`release`をtokenにする
    Con,
}

/// n個の持ち主`p.i`がフィールド`s.i`を1つずつ貸して死に(保持され)、どの`s.i`もm本の腕の`switch`の後の合流で使う。
/// 腕の`jump`ごとに持ち主を解くと、解く命令はn(m + 1)個になる。`owners_in_default`なら、`default`が持ち主を
/// すべて使うので、持ち主は`default`の行き先でだけ生きる。
fn held_join(n: usize, m: usize, arm: Arm, owners_in_default: bool) -> String {
    let mut text = String::from(
        "layout Box { Box(obj) }\nentry f\nfn num(n.0: int) -> int {\n  return n.0\n}\n\
         fn keep(p.0: obj) -> int {\n  return 1\n}\nfn f(t.0: int) -> obj {\n",
    );
    for i in 0..n {
        text.push_str(&format!("  let c.{}: obj = const \"a\"\n", 1 + i));
        text.push_str(&format!(
            "  let p.{}: obj = con Box #0(c.{})\n",
            1 + n + i,
            1 + i
        ));
    }
    for i in 0..n {
        text.push_str(&format!(
            "  unpack p.{} Box #0(s.{}: obj)\n",
            1 + n + i,
            1 + 2 * n + i
        ));
    }
    let cases: Vec<String> = (0..m).map(|k| format!("{k} -> b{}", k + 1)).collect();
    text.push_str(&format!(
        "  switch t.0 {{ {}, _ -> b{} }}\n",
        cases.join(", "),
        m + 1
    ));
    let mut next = 1 + 3 * n;
    let mut fresh = || {
        next += 1;
        next - 1
    };
    let join = m + 2;
    for k in 0..m {
        text.push_str(&format!("b{}:\n", k + 1));
        match arm {
            Arm::Call => {
                text.push_str(&format!("  let x.{}: int = call num({k})\n", fresh()));
            }
            Arm::Panic if k == 7 => {
                let message = fresh();
                text.push_str(&format!("  let e.{message}: obj = const \"no\"\n"));
                text.push_str(&format!(
                    "  let x.{}: int = extern core.Prelude.panic(e.{message})\n",
                    fresh()
                ));
            }
            _ => {}
        }
        let value = fresh();
        text.push_str(&format!("  let e.{value}: obj = const \"v\"\n"));
        if arm == Arm::Con {
            let boxed = fresh();
            text.push_str(&format!("  let q.{boxed}: obj = con Box #0(e.{value})\n"));
            text.push_str(&format!("  jump b{join}(q.{boxed})\n"));
        } else {
            text.push_str(&format!("  jump b{join}(e.{value})\n"));
        }
    }
    text.push_str(&format!("b{}:\n", m + 1));
    if owners_in_default {
        for i in 0..n {
            text.push_str(&format!(
                "  let d.{}: int = call keep(p.{})\n",
                fresh(),
                1 + n + i
            ));
        }
    }
    let value = fresh();
    text.push_str(&format!(
        "  let e.{value}: obj = const \"d\"\n  jump b{join}(e.{value})\n"
    ));
    let joined = fresh();
    text.push_str(&format!("b{join}(r.{joined}: obj):\n"));
    let mut acc = format!("r.{joined}");
    for i in 0..n {
        let var = format!("a.{}", fresh());
        text.push_str(&format!(
            "  let {var}: obj = extern core.Prelude.++({acc}, s.{})\n",
            1 + 2 * n + i
        ));
        acc = var;
    }
    text.push_str(&format!("  return {acc}\n}}\n"));
    text
}

/// `release`の文の数。tokenを定義する`release`も数える。
fn releases(shown: &str) -> usize {
    shown
        .lines()
        .filter(|line| {
            let line = line.trim_start();
            line.starts_with("release ") || line.contains(": token = release ")
        })
        .count()
}

/// 保持された持ち主のフィールドが`switch`の2つ以上の行き先で生きるなら、持ち主は行き先ごとでなく`switch`の前で
/// 1回解く(docs/spec/lir.mdの「所有を取る時点」の5.)。腕が定数を渡しても、呼び出しても、1本が`panic`しても、
/// 64個の持ち主の`release`は64個で、どれも`switch`のブロックにある。
#[test]
fn held_owners_live_across_a_wide_switch_are_resolved_once_before_it() {
    for arm in [Arm::Value, Arm::Call, Arm::Panic] {
        let shown = perceus_text(&held_join(64, 64, arm, false));
        let f = function(&shown, "f");
        let (head, arms) = f.split_once("\n  switch t.0 ").expect("the switch");
        assert_eq!(releases(head), 64, "{f}");
        assert_eq!(releases(arms), 0, "{f}");
    }
}

/// 前で解いた64個の`release`はreuseの元になるが、道が持つtokenは16個までなので、行き先のエントリで手放すtokenも
/// 16個までである(docs/spec/lir.mdの「組の選び方」)。
#[test]
fn early_releases_drop_at_most_sixteen_tokens_per_switch_edge() {
    let shown = passes_text(&held_join(64, 64, Arm::Con, false), Pass::Reuse);
    let f = function(&shown, "f");
    assert_eq!(releases(&f), 64, "{f}");
    assert!(f.contains(" reuse r."), "{f}");
    let (_, arms) = f.split_once("\n  switch t.0 ").expect("the switch");
    for block in arms.split("\nb").skip(1) {
        let drops = block
            .lines()
            .filter(|line| line.trim_start().starts_with("drop_token "))
            .count();
        assert!(drops <= 16, "{drops} drop_tokens in b{block}");
    }
}

/// 持ち主が`default`の行き先でだけ生きる形(`jd`)。振り分けのパスが`switch`を木に分け、`default`を持たない節点で
/// 持ち主が死ぬ。そこではフィールドが両方の子で生きるので、持ち主をその節点の前で1回解く。木の深さはlog₂ mなので、
/// `release`はn·log m個ほどになり、n(m + 1)個にならない(docs/spec/lir.mdの「Perceus の時間」)。
#[test]
fn owners_live_into_the_default_only_are_resolved_once_per_tree_level() {
    let shown = passes_text(&held_join(64, 64, Arm::Value, true), Pass::Perceus);
    let f = function(&shown, "f");
    assert_eq!(releases(&f), 1152, "{f}");
}

/// n個の持ち主`p.i`がフィールド`s.i`を貸して死に、n本の腕の`switch`の腕kが`s.k`だけを合流へ渡す。どのフィールドも
/// 1つの行き先でしか生きないので、持ち主は腕の中で解く。ほかの腕の持ち主は、振り分けのパスが分けた木の節点で
/// 手放す。
fn held_arms(n: usize) -> String {
    let mut text = String::from("layout Box { Box(obj) }\nentry f\nfn f(t.0: int) -> obj {\n");
    for i in 0..n {
        text.push_str(&format!("  let c.{}: obj = const \"a\"\n", 1 + i));
        text.push_str(&format!(
            "  let p.{}: obj = con Box #0(c.{})\n",
            1 + n + i,
            1 + i
        ));
        text.push_str(&format!(
            "  unpack p.{} Box #0(s.{}: obj)\n",
            1 + n + i,
            1 + 2 * n + i
        ));
    }
    let cases: Vec<String> = (0..n).map(|k| format!("{k} -> b{}", k + 1)).collect();
    text.push_str(&format!(
        "  switch t.0 {{ {}, _ -> b{} }}\n",
        cases.join(", "),
        n + 1
    ));
    for k in 0..n {
        text.push_str(&format!(
            "b{}:\n  jump b{}(s.{})\n",
            k + 1,
            n + 2,
            1 + 2 * n + k
        ));
    }
    text.push_str(&format!(
        "b{}:\n  let e.{}: obj = const \"d\"\n  jump b{}(e.{})\nb{}(r.{}: obj):\n  return r.{}\n}}\n",
        n + 1,
        1 + 3 * n,
        n + 2,
        1 + 3 * n,
        n + 2,
        2 + 3 * n,
        2 + 3 * n
    ));
    text
}

/// n個の所有した文字列とn個の`int`を交互の番号で作り、どれもn本の腕の`switch`の後の合流で使う。所有しうる変数と
/// ほかの変数の生存集合は形が違うので、全部の変数の上で差を求めると、行き先ごとの手間が生存集合の大きさに比例する
/// (docs/spec/lir.mdの「生存解析」)。
fn interleaved_live_values(n: usize) -> String {
    let mut text = String::from(
        "entry f\nfn num(n.0: int) -> int {\n  return n.0\n}\nfn f(t.0: int) -> obj {\n",
    );
    for i in 0..n {
        text.push_str(&format!("  let s.{}: obj = const \"a\"\n", 1 + 2 * i));
        text.push_str(&format!("  let k.{}: int = call num({i})\n", 2 + 2 * i));
    }
    let cases: Vec<String> = (0..n).map(|k| format!("{k} -> b{}", k + 1)).collect();
    text.push_str(&format!(
        "  switch t.0 {{ {}, _ -> b{} }}\n",
        cases.join(", "),
        n + 1
    ));
    for k in 0..=n {
        text.push_str(&format!("b{}:\n  jump b{}({k})\n", k + 1, n + 2));
    }
    let mut next = 1 + 2 * n;
    text.push_str(&format!("b{}(r.{next}: int):\n", n + 2));
    let mut sum = format!("r.{next}");
    let mut acc = "s.1".to_string();
    for i in 0..n {
        next += 1;
        if i > 0 {
            text.push_str(&format!(
                "  let a.{next}: obj = extern core.Prelude.++({acc}, s.{})\n",
                1 + 2 * i
            ));
            acc = format!("a.{next}");
            next += 1;
        }
        text.push_str(&format!(
            "  let m.{next}: int = extern \"core.Prelude.Num Int.+\"({sum}, k.{})\n",
            2 + 2 * i
        ));
        sum = format!("m.{next}");
    }
    next += 1;
    text.push_str(&format!(
        "  let u.{next}: int = call num({sum})\n  return {acc}\n}}\n"
    ));
    text
}

/// n個の持ち主`p.i`がフィールド`s.i`を1つずつ貸し、m本の腕の`switch`の後の合流で、どの`s.i`も読み、どの`p.i`も
/// 消費する(`jl`の形)。持ち主は合流で生きているので、`s.i`は借りたまま合流をまたぐ。`jump`ごとに`s.i`の所有を
/// 取ると、`dup`はn(m + 1)個になる(docs/spec/lir.mdの「所有を取る時点」の3.)。
fn live_join(n: usize, m: usize) -> String {
    let mut text = String::from(
        "layout Box { Box(obj) }\nentry f\nfn keep(p.0: obj) -> int {\n  return 1\n}\nfn f(t.0: int) -> int {\n",
    );
    for i in 0..n {
        text.push_str(&format!("  let c.{}: obj = const \"a\"\n", 1 + i));
        text.push_str(&format!(
            "  let p.{}: obj = con Box #0(c.{})\n",
            1 + n + i,
            1 + i
        ));
        text.push_str(&format!(
            "  unpack p.{} Box #0(s.{}: obj)\n",
            1 + n + i,
            1 + 2 * n + i
        ));
    }
    let cases: Vec<String> = (0..m).map(|k| format!("{k} -> b{}", k + 1)).collect();
    text.push_str(&format!(
        "  switch t.0 {{ {}, _ -> b{} }}\n",
        cases.join(", "),
        m + 1
    ));
    let join = m + 2;
    for k in 0..=m {
        text.push_str(&format!("b{}:\n  jump b{join}({k})\n", k + 1));
    }
    let mut next = 1 + 3 * n;
    text.push_str(&format!("b{join}(r.{next}: int):\n"));
    let joined = next;
    for i in 0..n {
        text.push_str(&format!(
            "  let l.{}: int = extern std.String.byte_length(s.{})\n",
            next + 1,
            1 + 2 * n + i
        ));
        text.push_str(&format!(
            "  let k.{}: int = call keep(p.{})\n",
            next + 2,
            1 + n + i
        ));
        next += 2;
    }
    text.push_str(&format!("  return r.{joined}\n}}\n"));
    text
}

fn wide_live_join(n: usize) -> String {
    live_join(n, n)
}

/// 1つの持ち主`o.0`のn個のフィールドが、n本の腕の`switch`の後の合流をまたいで読まれ、合流の後で`o.0`を消費する。
/// どの`jump`も所有を取らず何も置かないので、`jump`の前で写像の全体を歩き、持ち主に属する変数を回すと、出力を
/// 変えずにフィールドと腕の積の手間を取る。持ち主が1つなので、`live_join`より大きい形を1秒以内に流せる。
fn live_fields_join(n: usize) -> String {
    let slots = vec!["obj"; n].join(", ");
    let fields: Vec<String> = (0..n).map(|i| format!("s.{}: obj", 2 + i)).collect();
    let mut text = format!(
        "layout Big {{ Big({slots}) }}\nentry f\nfn keep(p.0: obj) -> int {{\n  return 1\n}}\nfn f(o.0: obj, t.1: int) -> int {{\n  unpack o.0 Big #0({})\n",
        fields.join(", ")
    );
    let cases: Vec<String> = (0..n).map(|k| format!("{k} -> b{}", k + 1)).collect();
    text.push_str(&format!(
        "  switch t.1 {{ {}, _ -> b{} }}\n",
        cases.join(", "),
        n + 1
    ));
    let join = n + 2;
    for k in 0..=n {
        text.push_str(&format!("b{}:\n  jump b{join}({k})\n", k + 1));
    }
    let joined = 2 + n;
    text.push_str(&format!("b{join}(r.{joined}: int):\n"));
    for i in 0..n {
        text.push_str(&format!(
            "  let l.{}: int = extern std.String.byte_length(s.{})\n",
            joined + 1 + i,
            2 + i
        ));
    }
    text.push_str(&format!(
        "  let k.{}: int = call keep(o.0)\n  return r.{joined}\n}}\n",
        joined + 1 + n
    ));
    text
}

/// `dup`の文の数。
fn dups_of(shown: &str) -> usize {
    shown
        .lines()
        .filter(|line| line.trim_start().starts_with("dup "))
        .count()
}

/// 借りたフィールドは持ち主を所有している間は借りたままなので、持ち主が合流の後で生きていれば、合流をまたいでも
/// 所有を取らない。どの辺も同じ所有と同じ写像を渡し、合流の後でフィールドを読んでも何も足さない
/// (docs/spec/lir.mdの「所有を取る時点」)。
#[test]
fn borrowed_fields_of_live_owners_cross_a_join_without_a_dup() {
    let shown = perceus_text(&live_join(2, 2));
    insta::assert_snapshot!(function(&shown, "f"), @r#"
    fn f(t.0: int) -> int {
      let c.1: obj = const "a"
      let p.2: obj = con Box #0(c.1)
      unpack p.2 Box #0(s.3: obj)
      let c.4: obj = const "a"
      let p.5: obj = con Box #0(c.4)
      unpack p.5 Box #0(s.6: obj)
      switch t.0 { 0 -> b1, 1 -> b2, _ -> b3 }
    b1:
      jump b4(0)
    b2:
      jump b4(1)
    b3:
      jump b4(2)
    b4(r.7: int):
      let l.8: int = extern std.String.byte_length(s.3)
      let k.9: int = call keep(p.2)
      let l.10: int = extern std.String.byte_length(s.6)
      let k.11: int = call keep(p.5)
      return r.7
    }
    "#);
    let shown = perceus_text(&live_join(64, 64));
    let f = function(&shown, "f");
    assert_eq!(dups_of(&f), 0, "{f}");
    assert_eq!(releases(&f), 0, "{f}");
}

/// 合流をまたぐ借りたフィールドが多い形を、`WIDE`個の持ち主と`WIDE`本の腕(`jl`の形)と、1つの持ち主の`MANY`個の
/// フィールドと`MANY`本の腕で流す。`jump`ごとに借りた変数の所有を取るか、`jump`の前で写像の全体を歩くと、
/// フィールドと腕の積の手間を取る(docs/spec/lir.mdの「Perceus の時間」)。
#[test]
fn borrowed_fields_crossing_a_wide_join_are_rewritten_in_linear_time() {
    assert_linear_in_width(
        &[(wide_live_join, WIDE), (live_fields_join, MANY)],
        |text| {
            perceus_text(text);
        },
    );
}

/// 持ち主がまだ生きている間にフィールドを消費しても、フィールドは借りたままで、消費の`dup`を1つだけ置く。後で
/// 読むフィールドに、所有を取る`dup`も、手放す`decref`も足さない(docs/spec/lir.mdの「所有を取る時点」の1.)。
#[test]
fn a_field_consumed_and_read_while_its_owner_lives_gets_one_dup() {
    let shown = perceus_text(
        "\
layout P { P(obj, int) }
entry f
fn own(s.0: obj) -> obj {
  return s.0
}
fn keep(p.0: obj) -> int {
  return 1
}
fn f(p.0: obj) -> obj {
  unpack p.0 P #0(s.1: obj, n.2: int)
  let b.3: obj = call own(s.1)
  let l.4: int = extern std.String.byte_length(s.1)
  let k.5: int = call keep(p.0)
  return b.3
}
",
    );
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(p.0: obj) -> obj {
      unpack p.0 P #0(s.1: obj, n.2: int)
      dup s.1
      let b.3: obj = call own(s.1)
      let l.4: int = extern std.String.byte_length(s.1)
      let k.5: int = call keep(p.0)
      return b.3
    }
    ");
}

/// 合流を越えて読む借りたフィールドの持ち主と、それを読む関数`read`の宣言。
const BOX_HEAD: &str = "\
layout Box { Box(obj) }
entry f
fn keep(p.0: obj) -> int {
  return 1
}
fn read(borrowed o.0: obj, c.1: obj) -> int {
  return 1
}
";

#[test]
fn a_field_of_an_owner_a_jump_passes_on_is_owned_on_every_edge() {
    // 持ち主`p`は`jump`の引数として消費され、合流のエントリで生きていない。`p`から借りた`s`は合流の後で読むので、
    // `jump`が最後の参照を消費する持ち主のフィールドとして、どの辺でも所有にして`dup`する。所有にしないと、`s`は
    // 手放した持ち主から借りたまま合流をまたぐ(docs/spec/lir.mdの「所有を取る時点」の3.)
    let shown = perceus_borrowed_text(&format!(
        "{BOX_HEAD}\
fn f(t.0: int, p.1: obj) -> int {{
  unpack p.1 Box #0(s.2: obj)
  switch t.0 {{ 0 -> b1, _ -> b2 }}
b1:
  jump b3(p.1)
b2:
  jump b3(p.1)
b3(q.3: obj):
  let l.4: int = extern std.String.byte_length(s.2)
  let k.5: int = call keep(q.3)
  return l.4
}}
"
    ));
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(t.0: int, p.1: obj) -> int {
      unpack p.1 Box #0(s.2: obj)
      switch t.0 { 0 -> b1, _ -> b2 }
    b1:
      dup s.2
      jump b3(p.1)
    b2:
      dup s.2
      jump b3(p.1)
    b3(q.3: obj):
      let l.4: int = extern std.String.byte_length(s.2)
      decref s.2
      let k.5: int = call keep(q.3)
      return l.4
    }
    ");
}

#[test]
fn a_borrowed_field_one_edge_passes_on_leaves_the_map_of_the_join() {
    // `s`は片方の辺だけで`jump`の引数として消費され、合流のエントリで生きていない。その辺は`s`を写像から除くので、
    // 合流へは両方の辺から同じ写像が届く。これを確かめるのはdebugビルドの、写像が等しいことの`debug_assert`である
    // (docs/spec/lir.mdの「経路ごとの状態」)
    let shown = perceus_borrowed_text(&format!(
        "{BOX_HEAD}\
fn f(t.0: int, p.1: obj) -> obj {{
  unpack p.1 Box #0(s.2: obj)
  switch t.0 {{ 0 -> b1, _ -> b2 }}
b1:
  jump b3(s.2)
b2:
  let c.4: obj = const \"x\"
  jump b3(c.4)
b3(x.3: obj):
  let k.5: int = call keep(p.1)
  return x.3
}}
"
    ));
    insta::assert_snapshot!(function(&shown, "f"), @r#"
    fn f(t.0: int, p.1: obj) -> obj {
      unpack p.1 Box #0(s.2: obj)
      switch t.0 { 0 -> b1, _ -> b2 }
    b1:
      dup s.2
      jump b3(s.2)
    b2:
      let c.3: obj = const "x"
      jump b3(c.3)
    b3(x.4: obj):
      let k.5: int = call keep(p.1)
      return x.4
    }
    "#);
}

#[test]
fn a_field_consumed_by_the_call_its_owner_is_lent_to_stays_borrowed() {
    // `o`は`read`に貸され、その呼び出しの後で生きていない。`c`を消費する使いの間も`o`は呼び出しに要るので、`c`は
    // 借りたまま`dup`を1つ受ける。`o`を解くのは呼び出しの後である(docs/spec/lir.mdの「所有を取る時点」の1.)
    let shown = perceus_borrowed_text(&format!(
        "{BOX_HEAD}\
fn f(o.0: obj) -> obj {{
  unpack o.0 Box #0(c.1: obj)
  let a.2: int = call read(o.0, c.1)
  return c.1
}}
"
    ));
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(o.0: obj) -> obj {
      unpack o.0 Box #0(c.1: obj)
      dup c.1
      let a.2: int = call read(o.0, c.1)
      release o.0 Box #0(c.1)
      return c.1
    }
    ");
}

#[test]
fn a_field_consumed_with_the_last_reference_of_its_owner_is_owned_after() {
    // 最初の呼び出しは`o`の最後の参照と`c`を一緒に消費し、`c`はその後も生きている。`c`はその命令で所有になり
    // (規則4.)、`dup`は2つになる。2つ目の呼び出しの`c`は所有なので、何も置かない
    let shown = perceus_borrowed_text(&format!(
        "{BOX_HEAD}\
fn two(o.0: obj, c.1: obj) -> int {{
  return 1
}}
fn f(o.0: obj, z.3: obj) -> obj {{
  unpack o.0 Box #0(c.1: obj)
  let a.2: int = call two(o.0, c.1)
  let b.4: int = call two(z.3, c.1)
  return z.3
}}
"
    ));
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(o.0: obj, z.1: obj) -> obj {
      unpack o.0 Box #0(c.2: obj)
      dup c.2
      dup c.2
      let a.3: int = call two(o.0, c.2)
      dup z.1
      let b.4: int = call two(z.1, c.2)
      return z.1
    }
    ");
}

/// 持ち主と腕が多い形の大きさ。持ち主と腕の数がどちらもこの数なので、腕ごとに持ち主を解けば1,600万個の命令に
/// なる。debugのビルドで、線形なら1秒以内に終わる。
const WIDE: usize = 4000;

fn wide_held_join(n: usize) -> String {
    held_join(n, n, Arm::Value, false)
}

/// 大きさからLIRのテキストを作る生成器。
type Make = fn(usize) -> String;

/// `assert_linear_in_live_variables`と同じく、1つの大きさに十分ゆるい上限を置く。
fn assert_linear_in_width(shapes: &[(Make, usize)], passes: fn(&str)) {
    for &(make, size) in shapes {
        let text = make(size);
        let start = std::time::Instant::now();
        passes(&text);
        let elapsed = start.elapsed();
        assert!(
            elapsed < std::time::Duration::from_secs(10),
            "size {size} took {elapsed:?}"
        );
    }
}

/// Perceusだけを通す。`switch`の前で解く持ち主でも、所有しうる変数とほかの変数の交わる生存集合でも、時間は線形
/// である(docs/spec/lir.mdの「Perceus の時間」)。交わる生存集合の2乗は1つの差の手間が小さいので、`MANY`で見る。
#[test]
fn wide_switches_are_rewritten_in_linear_time() {
    let shapes = [
        (wide_held_join as fn(usize) -> String, WIDE),
        (interleaved_live_values, MANY),
    ];
    assert_linear_in_width(&shapes, |text| {
        perceus_text(text);
    });
}

/// 振り分けのパスとPerceusを続けて通す。振り分けのパスは`held_arms`の`switch`を木に分け、腕で解かない持ち主を
/// 木の節点で手放す。
#[test]
fn wide_switches_are_dispatched_and_rewritten_in_linear_time() {
    assert_linear_in_width(&[(held_arms, WIDE)], |text| {
        let mut program = read(text).unwrap_or_else(|error| panic!("{error}"));
        eml_lir::passes_until(&mut program, Pass::Perceus);
    });
}

/// `std.Map.lookup`の形。保持された`m.1`のフィールドを3本の腕が1つずつ使う。どのフィールドも1つの行き先でしか
/// 生きないので、持ち主は`switch`の前でなく、腕ごとに要るフィールドだけを書いて解く。持ち主のフィールドが合わせて
/// 2つ以上の行き先で生きることでは解かない(docs/spec/lir.mdの「所有を取る時点」の5.)。
#[test]
fn an_owner_whose_fields_each_reach_one_target_is_resolved_in_the_arms() {
    let shown = perceus_text(
        "\
layout Map { Tip, Bin(tobj, int, obj, tobj) }
entry lookup
fn lookup(k.0: int, m.1: tobj) -> obj {
  switch m.1 Map { #0 -> b1, #1(l.2: tobj, x.3: int, v.4: obj, r.5: tobj) -> b2 }
b1:
  let n.6: obj = const \"none\"
  return n.6
b2:
  let c.7: int = extern \"core.Prelude.Num Int.+\"(k.0, x.3)
  switch c.7 { 0 -> b3, 1 -> b4, _ -> b5 }
b3:
  tail call lookup(k.0, l.2)
b4:
  return v.4
b5:
  tail call lookup(k.0, r.5)
}
",
    );
    insta::assert_snapshot!(shown, @r#"
    layout Map { Tip, Bin(tobj, int, obj, tobj) }
    entry lookup
    fn lookup(k.0: int, m.1: tobj) -> obj {
      switch m.1 Map { #0 -> b1, #1(l.2: tobj, x.3: int, v.4: obj, r.5: tobj) -> b2 }
    b1:
      decref m.1
      let n.6: obj = const "none"
      return n.6
    b2:
      let c.7: int = extern "core.Prelude.Num Int.+"(k.0, x.3)
      switch c.7 { 0 -> b3, 1 -> b4, _ -> b5 }
    b3:
      release m.1 Map #1(l.2, _, _, _)
      tail call lookup(k.0, l.2)
    b4:
      release m.1 Map #1(_, _, v.4, _)
      return v.4
    b5:
      release m.1 Map #1(_, _, _, r.5)
      tail call lookup(k.0, r.5)
    }
    "#);
}

/// `match xs with x :: rest -> match x with …`の形。内の`switch`のscrutinee`x.1`は`xs.0`から借りていて、`rest.2`は
/// 3つの行き先で生きる。`xs.0`を前で解くと、`x.1`を所有にして、そのフィールドを使わない`C`の腕で手放すことになる。
/// そこで、借りたscrutineeの持ち主は前で解かず、腕ごとに解く(docs/spec/lir.mdの「所有を取る時点」の5.)。
#[test]
fn the_owner_of_a_borrowed_scrutinee_is_resolved_in_the_arms() {
    let shown = perceus_text(
        "\
layout List { Nil, Cons(obj, tobj) }
layout T { A(obj), B(obj), C(int) }
entry walk
fn g(s.0: obj) -> obj {
  return s.0
}
fn walk(xs.0: tobj) -> tobj {
  switch xs.0 List { #0 -> b1, #1(x.1: obj, rest.2: tobj) -> b2 }
b1:
  return xs.0
b2:
  switch x.1 T { #0(s.4: obj) -> b3, #1(s.5: obj) -> b4, #2(n.6: int) -> b5 }
b3:
  let a.7: obj = call g(s.4)
  let b.8: obj = con T #0(a.7)
  let w.9: tobj = call walk(rest.2)
  let r.10: tobj = con List #1(b.8, w.9)
  return r.10
b4:
  let b.11: obj = con T #1(s.5)
  let w.12: tobj = call walk(rest.2)
  let r.13: tobj = con List #1(b.11, w.12)
  return r.13
b5:
  tail call walk(rest.2)
}
",
    );
    insta::assert_snapshot!(function(&shown, "walk"), @"
    fn walk(xs.0: tobj) -> tobj {
      switch xs.0 List { #0 -> b1, #1(x.1: obj, rest.2: tobj) -> b2 }
    b1:
      return xs.0
    b2:
      switch x.1 T { #0(s.3: obj) -> b3, #1(s.4: obj) -> b4, #2(n.5: int) -> b5 }
    b3:
      release xs.0 List #1(x.1, rest.2)
      release x.1 T #0(s.3)
      let a.6: obj = call g(s.3)
      let b.7: obj = con T #0(a.6)
      let w.8: tobj = call walk(rest.2)
      let r.9: tobj = con List #1(b.7, w.8)
      return r.9
    b4:
      release xs.0 List #1(x.1, rest.2)
      release x.1 T #1(s.4)
      let b.10: obj = con T #1(s.4)
      let w.11: tobj = call walk(rest.2)
      let r.12: tobj = con List #1(b.10, w.11)
      return r.12
    b5:
      release xs.0 List #1(_, rest.2)
      tail call walk(rest.2)
    }
    ");
}

/// 保持された持ち主のRCの対象でないフィールドへの`switch`。ほかのフィールドは2つ以上の行き先で生きているが、
/// scrutineeが属する持ち主なので、`switch`の前では解かず、行き先ごとに解く(docs/spec/lir.mdの「所有を取る時点」の5.)。
#[test]
fn the_owner_of_a_switched_field_is_resolved_in_the_arms() {
    let shown = perceus_borrowed_text(
        "\
layout P { P(int, obj, obj) }
entry f
fn k(borrowed p.0: obj) -> int {
  return 0
}
fn g(a.0: obj, b.1: obj) -> obj {
  return a.0
}
fn f(o.0: obj) -> obj {
  unpack o.0 P #0(t.1: int, a.2: obj, b.3: obj)
  let n.4: int = call k(o.0)
  switch t.1 { 0 -> b1, 1 -> b2, _ -> b3 }
b1:
  tail call g(a.2, b.3)
b2:
  tail call g(b.3, a.2)
b3:
  return a.2
}
",
    );
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(o.0: obj) -> obj {
      unpack o.0 P #0(t.1: int, a.2: obj, b.3: obj)
      let n.4: int = call k(o.0)
      switch t.1 { 0 -> b1, 1 -> b2, _ -> b3 }
    b1:
      release o.0 P #0(_, a.2, b.3)
      tail call g(a.2, b.3)
    b2:
      release o.0 P #0(_, a.2, b.3)
      tail call g(b.3, a.2)
    b3:
      release o.0 P #0(_, a.2, _)
      return a.2
    }
    ");
}

/// 持ち主が生きている間に消費されたscrutineeの持ち主も、`switch`の前では解かない。`x`は消費する使いで`dup`を
/// 1つ受け、借りたままである。持ち主`o`は呼び出しの後で保持され、`y`は両方の腕で生きる。
#[test]
fn the_owner_of_an_owned_scrutinee_is_resolved_in_the_arms() {
    // `con`がx.1を消費しても、o.0は呼び出しまで生きているので、x.1は所有にならず借りたままである(specの
    // 「所有を取る時点」)。`switch`のscrutineeが属するo.0は前で解かず、腕ごとに解く(同じ節の5.)
    let shown = perceus_borrowed_text(
        "\
layout P { P(obj, obj) }
layout T { A(obj), B(obj) }
entry f
fn k(borrowed p.0: obj) -> int {
  return 0
}
fn h(y.0: obj, r.1: obj) -> obj {
  return y.0
}
fn f(o.0: obj) -> obj {
  unpack o.0 P #0(x.1: obj, y.2: obj)
  let r.3: obj = con T #0(x.1)
  let n.4: int = call k(o.0)
  switch x.1 T { #0(s.5: obj) -> b1, #1(s.6: obj) -> b2 }
b1:
  tail call h(y.2, r.3)
b2:
  tail call h(y.2, r.3)
}
",
    );
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(o.0: obj) -> obj {
      unpack o.0 P #0(x.1: obj, y.2: obj)
      dup x.1
      let r.3: obj = con T #0(x.1)
      let n.4: int = call k(o.0)
      switch x.1 T { #0(s.5: obj) -> b1, #1(s.6: obj) -> b2 }
    b1:
      release o.0 P #0(_, y.2)
      tail call h(y.2, r.3)
    b2:
      release o.0 P #0(_, y.2)
      tail call h(y.2, r.3)
    }
    ");
}

/// 除くのはscrutineeが属する持ち主1つだけである。2つ目の保持された持ち主`q`のフィールドは2つの行き先で生きるので、
/// `q`は`switch`の前で1回解き、`o`は行き先ごとに解く。
#[test]
fn only_the_scrutinee_owner_is_exempt() {
    let shown = perceus_borrowed_text(
        "\
layout P { P(int, obj, obj) }
layout Q { Q(obj) }
entry f
fn k(borrowed p.0: obj, borrowed q.1: obj) -> int {
  return 0
}
fn g(a.0: obj, b.1: obj) -> obj {
  return a.0
}
fn g3(a.0: obj, b.1: obj, c.2: obj) -> obj {
  return a.0
}
fn f(o.0: obj, q.1: obj) -> obj {
  unpack o.0 P #0(t.2: int, a.3: obj, b.4: obj)
  unpack q.1 Q #0(c.5: obj)
  let n.6: int = call k(o.0, q.1)
  switch t.2 { 0 -> b1, 1 -> b2, _ -> b3 }
b1:
  tail call g3(a.3, b.4, c.5)
b2:
  tail call g3(b.4, a.3, c.5)
b3:
  tail call g(a.3, c.5)
}
",
    );
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(o.0: obj, q.1: obj) -> obj {
      unpack o.0 P #0(t.2: int, a.3: obj, b.4: obj)
      unpack q.1 Q #0(c.5: obj)
      let n.6: int = call k(o.0, q.1)
      release q.1 Q #0(c.5)
      switch t.2 { 0 -> b1, 1 -> b2, _ -> b3 }
    b1:
      release o.0 P #0(_, a.3, b.4)
      tail call g3(a.3, b.4, c.5)
    b2:
      release o.0 P #0(_, a.3, b.4)
      tail call g3(b.4, a.3, c.5)
    b3:
      release o.0 P #0(_, a.3, _)
      tail call g(a.3, c.5)
    }
    ");
}

/// 保持された持ち主の最後の借りた変数が`switch`の辺で死ぬと、持ち主はその行き先のエントリで手放す
/// (docs/spec/lir.mdの「持ち主を手放す時点」)。終端まで持ち越さない。
#[test]
fn an_owner_whose_last_field_dies_on_an_edge_is_dropped_at_the_entry() {
    let shown = perceus_borrowed_text(
        "\
layout P { P(obj, obj) }
entry f
fn k(borrowed p.0: obj) -> int {
  return 0
}
fn f(o.0: obj, t.1: int) -> obj {
  unpack o.0 P #0(a.2: obj, b.3: obj)
  let n.4: int = call k(o.0)
  switch t.1 { 0 -> b1, _ -> b2 }
b1:
  return a.2
b2:
  let e.5: obj = const \"e\"
  return e.5
}
",
    );
    insta::assert_snapshot!(function(&shown, "f"), @r#"
    fn f(o.0: obj, t.1: int) -> obj {
      unpack o.0 P #0(a.2: obj, b.3: obj)
      let n.4: int = call k(o.0)
      switch t.1 { 0 -> b1, _ -> b2 }
    b1:
      release o.0 P #0(a.2, _)
      return a.2
    b2:
      decref o.0
      let e.5: obj = const "e"
      return e.5
    }
    "#);
}

/// 合わせてn段の入れ子を分解し、途中の値`r.i`をすべて後で使う。持ち主の所有が終わるたびに、残りの変数が次の持ち主に
/// 属する。段の数は1つの入れ子で上限(`MAX_ORIGIN_DEPTH`)までなので、2つの関数に分ける。
fn nested(n: usize, uses: fn(usize, usize) -> String) -> String {
    let mut text = String::from(
        "layout Pair { Pair(obj, obj) }\nentry f0\n\
         fn keep(p.0: obj) -> int {\n  return 1\n}\n",
    );
    let n = n / 2;
    for f in 0..2 {
        text.push_str(&format!("fn f{f}(r.0: obj) -> int {{\n"));
        for i in 0..n {
            text.push_str(&format!(
                "  unpack r.{} Pair #0(x.{}: obj, r.{}: obj)\n",
                2 * i,
                2 * i + 1,
                2 * i + 2
            ));
        }
        for i in 0..n {
            text.push_str(&uses(n, i));
        }
        text.push_str("  return 0\n}\n");
    }
    text
}

/// 外側から消費する。
fn nested_outermost_first(n: usize) -> String {
    nested(n, |n, i| {
        format!(
            "  let u.{}: int = call keep(r.{})\n",
            2 * n + 1 + i,
            2 * i + 2
        )
    })
}

/// 内側から消費する。最も外側の値が、ほかのすべての持ち主になる。
fn nested_innermost_first(n: usize) -> String {
    nested(n, |n, i| {
        format!(
            "  let u.{}: int = call keep(r.{})\n",
            2 * n + 1 + i,
            2 * (n - i)
        )
    })
}

/// 値とその部分がどちらも後で要る入れ子で、持ち主を解いても、残りの変数を1つずつ動かさない。どの変数も1回だけ所有に
/// なるので、時間は線形である(docs/spec/lir.mdの「Perceus の時間」)。
#[test]
fn nested_values_that_stay_needed_are_rewritten_in_linear_time() {
    assert_linear_in_live_variables(nested_outermost_first);
    assert_linear_in_live_variables(nested_innermost_first);
}

/// `Lin`の値とその部分が、`switch`の違う行き先で要る形。持ち主`e.0`を`switch`の前で解くと`q.2`だけが所有になり、
/// `a.3`と`r.4`は`q.2`から借りたままになる。`dup`はない(docs/spec/lir.mdの「所有を取る時点」)。
#[test]
fn a_lin_value_and_its_parts_needed_by_different_targets_are_not_dupped() {
    let shown = perceus_text(
        "\
layout Box { Box(obj) }
layout Pair { Pair(obj, tobj) }
entry f
fn part(a.0: obj lin, r.1: tobj lin) -> int {
  let u.2: unit = drop a.0
  let u.3: unit = drop r.1
  return 1
}
fn whole(q.0: obj lin) -> int {
  let u.1: unit = drop q.0
  return 2
}
fn f(e.0: obj lin, n.1: int) -> int {
  unpack e.0 Box #0(q.2: obj lin)
  unpack q.2 Pair #0(a.3: obj lin, r.4: tobj lin)
  switch n.1 { 0 -> b1, 1 -> b2, _ -> b3 }
b1:
  tail call part(a.3, r.4)
b2:
  let k.5: int = call part(a.3, r.4)
  return k.5
b3:
  tail call whole(q.2)
}
",
    );
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(e.0: obj lin, n.1: int) -> int {
      unpack e.0 Box #0(q.2: obj lin)
      unpack q.2 Pair #0(a.3: obj lin, r.4: tobj lin)
      release e.0 Box #0(q.2)
      switch n.1 { 0 -> b1, 1 -> b2, _ -> b3 }
    b1:
      release q.2 Pair #0(a.3, r.4)
      tail call part(a.3, r.4)
    b2:
      release q.2 Pair #0(a.3, r.4)
      let k.5: int = call part(a.3, r.4)
      return k.5
    b3:
      tail call whole(q.2)
    }
    ");
}

/// 同じ組が、呼び出しと合流をまたぐ。持ち主は呼び出しの前で解け、`q.2`から借りた`a.3`と`r.4`は、どの辺でも借りたまま
/// 合流に入る。
#[test]
fn a_lin_value_and_its_parts_cross_a_call_and_a_join() {
    let shown = perceus_text(
        "\
layout Bool { False, True }
layout Box { Box(obj) }
layout Pair { Pair(obj, tobj) }
entry f
fn num(n.0: int) -> int {
  return n.0
}
fn part(a.0: obj lin, r.1: tobj lin) -> int {
  let u.2: unit = drop a.0
  let u.3: unit = drop r.1
  return 1
}
fn whole(q.0: obj lin) -> int {
  let u.1: unit = drop q.0
  return 2
}
fn f(e.0: obj lin, c.1: enum) -> int {
  unpack e.0 Box #0(q.2: obj lin)
  unpack q.2 Pair #0(a.3: obj lin, r.4: tobj lin)
  switch c.1 Bool { #0 -> b1, #1 -> b2 }
b1:
  let z.5: int = call num(1)
  jump b3(z.5)
b2:
  jump b3(2)
b3(z.6: int):
  switch c.1 Bool { #0 -> b4, #1 -> b5 }
b4:
  tail call part(a.3, r.4)
b5:
  tail call whole(q.2)
}
",
    );
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(e.0: obj lin, c.1: enum) -> int {
      unpack e.0 Box #0(q.2: obj lin)
      unpack q.2 Pair #0(a.3: obj lin, r.4: tobj lin)
      release e.0 Box #0(q.2)
      switch c.1 Bool { #0 -> b1, #1 -> b2 }
    b1:
      let z.5: int = call num(1)
      jump b3(z.5)
    b2:
      jump b3(2)
    b3(z.6: int):
      switch c.1 Bool { #0 -> b4, #1 -> b5 }
    b4:
      release q.2 Pair #0(a.3, r.4)
      tail call part(a.3, r.4)
    b5:
      tail call whole(q.2)
    }
    ");
}

/// 持ち主の最後の参照を消費する命令の前では、上に要る変数のないものだけを`dup`する。`g.2`は`c.1`から借りたままになり、
/// `c.1`が死んだ後で受け取る。
#[test]
fn only_the_outermost_needed_field_of_a_consumed_owner_is_dupped() {
    let shown = perceus_text(
        "\
layout Outer { Outer(obj) }
layout Inner { Inner(obj, int) }
entry f
fn keep(p.0: obj) -> int {
  return 1
}
fn f(o.0: obj) -> obj {
  unpack o.0 Outer #0(c.1: obj)
  unpack c.1 Inner #0(g.2: obj, n.3: int)
  let k.4: int = call keep(o.0)
  let l.5: int = extern std.String.byte_length(c.1)
  return g.2
}
",
    );
    insta::assert_snapshot!(function(&shown, "f"), @"
    fn f(o.0: obj) -> obj {
      unpack o.0 Outer #0(c.1: obj)
      unpack c.1 Inner #0(g.2: obj, n.3: int)
      dup c.1
      let k.4: int = call keep(o.0)
      let l.5: int = extern std.String.byte_length(c.1)
      release c.1 Inner #0(g.2, _)
      return g.2
    }
    ");
}

/// 1つの道で`Lin`の値を消費した後に、その部分も消費するIRは、参照が2つ要るので、Perceusが`dup`を置き、V1が拒む。
/// 型の正しいソースからは出ない。
#[test]
fn a_lin_part_consumed_after_its_whole_is_refused() {
    let mut program = read(
        "\
layout Pair { Pair(obj, obj) }
entry f
fn f(q.0: obj lin) -> unit {
  unpack q.0 Pair #0(a.1: obj lin, b.2: obj lin)
  let u.3: unit = drop q.0
  let v.4: unit = drop a.1
  return v.4
}
",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    perceus(&mut program);
    assert_eq!(
        verify(&program).map_err(|error| error.to_string()),
        Err("`a.1` (lin) is duplicated, but only unr can be in `f`".to_string())
    );
}
