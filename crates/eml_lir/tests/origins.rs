//! 出どころの表の操作 (docs/spec/lir.mdの「出どころ」)。インライン化が使う`graft`と、切り出した関数が使う`compact`を
//! 確かめる。LIRのパスが足す文と終端の出どころも、出どころつきのテキストで確かめる。

use eml_lir::origins::{compact, depth, digest, graft, live};
use std::num::NonZeroU32;

use crate::common::function;
use eml_lir::text::{read, write};
use eml_lir::{
    At, Loc, Pass, Program, Scope, ScopeId, SourceId, VerifyError, borrow, boxing, passes_until,
    perceus, reuse, verify, verify_borrowed, verify_flattened, verify_scopes,
};

fn loc(line: u32) -> Loc {
    Loc {
        file: 0,
        line: NonZeroU32::new(line).unwrap(),
        column: 1,
    }
}

fn scope(source: u32, parent: Option<At>) -> Scope {
    Scope {
        source: SourceId(source),
        parent,
    }
}

/// 足した表の根は展開した地点を親に持ち、ほかのスコープと写した出どころの番号は、足した位置の分だけずれる。
#[test]
fn graft_shifts_scopes_and_parents() {
    let mut host = vec![
        scope(0, None),
        scope(1, Some(At::at(loc(2), ScopeId::ROOT))),
    ];
    let guest = [
        scope(2, None),
        scope(3, Some(At::at(loc(7), ScopeId::ROOT))),
        scope(4, Some(At::unplaced(ScopeId(1)))),
    ];
    let site = At::at(loc(3), ScopeId(1));
    let shift = graft(&mut host, &guest, site);
    assert_eq!(
        host,
        [
            scope(0, None),
            scope(1, Some(At::at(loc(2), ScopeId::ROOT))),
            scope(2, Some(site)),
            scope(3, Some(At::at(loc(7), ScopeId(2)))),
            scope(4, Some(At::unplaced(ScopeId(3)))),
        ]
    );
    assert_eq!(
        shift.apply(At::at(loc(8), ScopeId(2))),
        At::at(loc(8), ScopeId(4))
    );
    assert_eq!(shift.apply(At::NONE), At::unplaced(ScopeId(2)));
}

/// 届かないスコープを除き、残りは順を保って詰める。根と、届くスコープの親は残す。
#[test]
fn compact_keeps_the_reached_scopes_in_order() {
    let mut scopes = vec![
        scope(0, None),
        scope(1, Some(At::at(loc(2), ScopeId::ROOT))),
        scope(2, Some(At::at(loc(3), ScopeId(1)))),
        scope(3, Some(At::at(loc(4), ScopeId::ROOT))),
        scope(4, Some(At::at(loc(5), ScopeId(2)))),
        scope(5, Some(At::unplaced(ScopeId(3)))),
    ];
    // s4 だけに届く。その親の s2 と s1 は残り、s3 と s5 は消える
    let mut ats = [At::at(loc(9), ScopeId(4)), At::NONE];
    compact(&mut scopes, ats.iter_mut());
    assert_eq!(
        scopes,
        [
            scope(0, None),
            scope(1, Some(At::at(loc(2), ScopeId::ROOT))),
            scope(2, Some(At::at(loc(3), ScopeId(1)))),
            scope(4, Some(At::at(loc(5), ScopeId(2)))),
        ]
    );
    assert_eq!(ats, [At::at(loc(9), ScopeId(3)), At::NONE]);
    // どこにも届かなければ根だけが残る
    let mut ats: [At; 0] = [];
    compact(&mut scopes, ats.iter_mut());
    assert_eq!(scopes, [scope(0, None)]);
    // 表の外を指す出どころは、詰めても表の外を指したまま残り、verifierが報告する
    let mut ats = [At::unplaced(ScopeId(9))];
    compact(&mut scopes, ats.iter_mut());
    assert_eq!(scopes, [scope(0, None)]);
    assert_eq!(ats, [At::unplaced(ScopeId(9))]);
}

/// 展開が継ぐ表は、本体の出どころが届くスコープを`compact`と同じ規則で詰めたもので、写しは出どころをその番号に移す。
#[test]
fn live_keeps_what_the_body_reaches() {
    let scopes = [
        scope(0, None),
        scope(1, Some(At::at(loc(2), ScopeId::ROOT))),
        scope(2, Some(At::at(loc(3), ScopeId(1)))),
        scope(3, Some(At::at(loc(4), ScopeId::ROOT))),
    ];
    // s3は消した文だけが指していたスコープで、継がない
    let (kept, renumber) = live(&scopes, [At::at(loc(9), ScopeId(2)), At::NONE]);
    assert_eq!(
        kept,
        [
            scope(0, None),
            scope(1, Some(At::at(loc(2), ScopeId::ROOT))),
            scope(2, Some(At::at(loc(3), ScopeId(1)))),
        ]
    );
    assert_eq!(
        renumber.apply(At::at(loc(9), ScopeId(2))),
        At::at(loc(9), ScopeId(2))
    );
    let (kept, renumber) = live(&scopes, [At::at(loc(9), ScopeId(3))]);
    assert_eq!(
        kept,
        [
            scope(0, None),
            scope(3, Some(At::at(loc(4), ScopeId::ROOT)))
        ]
    );
    assert_eq!(
        renumber.apply(At::at(loc(9), ScopeId(3))),
        At::at(loc(9), ScopeId(1))
    );
}

/// 表の深さは、根を0とした最も長い親の鎖の長さである。
#[test]
fn depth_is_the_longest_parent_chain() {
    let scopes = [
        scope(0, None),
        scope(1, Some(At::at(loc(2), ScopeId::ROOT))),
        scope(2, Some(At::at(loc(3), ScopeId(1)))),
        scope(3, Some(At::at(loc(4), ScopeId::ROOT))),
    ];
    assert_eq!(depth(&scopes), 2);
    assert_eq!(depth(&scopes[..1]), 0);
}

type Check = fn(&Program) -> Result<(), VerifyError>;

/// 手で書いた出どころつきのLIRに`pass`をかけ、出どころつきで表示する。表示は読み直すと同じ表示に戻り、出力と
/// 読み直したものはどちらも`check`を通る。
fn after(text: &str, pass: fn(&mut Program), check: Check) -> String {
    let mut program = read(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    pass(&mut program);
    let shown = write(&program);
    if let Err(error) = check(&program) {
        panic!("the output must verify: {error}\n{shown}");
    }
    let parsed = read(&shown).unwrap_or_else(|error| panic!("{error}\n{shown}"));
    assert_eq!(write(&parsed), shown, "the printed LIR must read back");
    if let Err(error) = check(&parsed) {
        panic!("the LIR read back must verify: {error}\n{shown}");
    }
    shown
}

/// 関数`name`の根のスコープの行。範囲は`m.em`の1行目から40行目までである。
fn root(name: &str) -> String {
    format!("  scope s0: function \"{name}\" @\"m.em\":1:1..40:80\n")
}

const SHOW: &str = "extern \"core.Prelude.Show Int.show\"";
const LENGTH: &str = "extern std.String.byte_length";

#[test]
fn a_conversion_takes_the_origin_of_its_consumer() {
    // 引数と`return`の変換は、それを使う文と終端の出どころを受ける。caseのフィールドの受け直しは、置いたブロックの
    // エントリに入るので、そのブロックの最初の文の出どころを受ける
    let text = format!(
        "\
layout Option {{ None, Some(tobj) }}
entry g
fn g(x.0: tobj) -> tobj {{
  return x.0
}}
fn f(o.0: tobj, n.1: int) -> int {{
{}  let a.2: tobj = call g(n.1) @\"m.em\":2:3
  switch o.0 Option {{ #0 -> b1, #1(y.3: int) -> b2 }} @\"m.em\":3:3
b1:
  return a.2 @\"m.em\":4:3
b2:
  let t.4: int = extern \"core.Prelude.Num Int.+\"(y.3, 1) @\"m.em\":5:3
  return t.4 @\"m.em\":6:3
}}
",
        root("f")
    );
    insta::assert_snapshot!(function(&after(&text, boxing, verify_scopes), "f"), @r#"
    fn f(o.0: tobj, n.1: int) -> int {
      scope s0: function "f" @"m.em":1:1..40:80
      let n.2: tobj = box n.1 @"m.em":2:3
      let a.3: tobj = call g(n.2) @"m.em":2:3
      switch o.0 Option { #0 -> b1, #1(y.4: tobj) -> b2 } @"m.em":3:3
    b1:
      let a.5: int = unbox a.3 @"m.em":4:3
      return a.5 @"m.em":4:3
    b2:
      let y.6: int = unbox y.4 @"m.em":5:3
      let t.7: int = extern "core.Prelude.Num Int.+"(y.6, 1) @"m.em":5:3
      return t.7 @"m.em":6:3
    }
    "#);
}

#[test]
fn a_conversion_at_the_entry_of_a_block_without_statements_takes_its_terminators_origin() {
    // 文のないブロックのエントリに置く変換は、終端の出どころを受ける。引数を合わせる変換も、caseのフィールドの
    // 受け直しも同じである
    let text = format!(
        "\
layout Option {{ None, Some(tobj) }}
entry g
internal uniform from 0 fn g(n.0: int) -> int {{
{}  return n.0 @\"m.em\":2:3
}}
fn f(o.0: tobj) -> int {{
{}  switch o.0 Option {{ #0 -> b1, #1(y.1: int) -> b2 }} @\"m.em\":3:3
b1:
  return 0 @\"m.em\":4:3
b2:
  return y.1 @\"m.em\":5:3
}}
",
        root("g"),
        root("f")
    );
    insta::assert_snapshot!(after(&text, boxing, verify_scopes), @r#"
    layout Option { None, Some(tobj) }
    entry g
    fn f(o.0: tobj) -> int {
      scope s0: function "f" @"m.em":1:1..40:80
      switch o.0 Option { #0 -> b1, #1(y.1: tobj) -> b2 } @"m.em":3:3
    b1:
      return 0 @"m.em":4:3
    b2:
      let y.2: int = unbox y.1 @"m.em":5:3
      return y.2 @"m.em":5:3
    }
    internal uniform from 0 fn g(n.0: tobj) -> tobj {
      scope s0: function "g" @"m.em":1:1..40:80
      let n.1: int = unbox n.0 @"m.em":2:3
      return n.0 @"m.em":2:3
    }
    "#);
}

#[test]
fn the_copy_form_keeps_origins_and_the_thin_form_is_unplaced() {
    // 写しの形は元の関数の出どころを写し、引数の`unbox`はエントリの最初の文の出どころを受ける。薄い形は元の関数の
    // 根のソースを根に持ち、位置を持たない
    let text = format!(
        "\
entry thin
fn thin(n.0: int) -> int {{
{}  let r.1: int = extern \"core.Prelude.Num Int.+\"(n.0, 1) @\"m.em\":2:3
  return r.1 @\"m.em\":3:3
}}
fn copied(n.0: int, c.1: tobj) -> tobj {{
{}  let r.2: tobj = apply c.1(n.0) @\"m.em\":11:3
  return r.2 @\"m.em\":12:3
}}
fn pick(a.0: tobj, b.1: tobj) -> tobj {{
  return a.0
}}
fn main() -> tobj {{
  let p.0: tobj = call pick(&thin, &copied)
  return p.0
}}
",
        root("thin"),
        root("copied")
    );
    let shown = after(&text, boxing, verify_scopes);
    insta::assert_snapshot!(function(&shown, "thin$uniform"), @r#"
    fn thin$uniform(n.0: tobj) -> tobj {
      scope s0: function "thin" @"m.em":1:1..40:80
      let n.1: int = unbox n.0
      let r.2: int = call thin(n.1)
      let r.3: tobj = box r.2
      return r.3
    }
    "#);
    insta::assert_snapshot!(function(&shown, "copied$uniform"), @r#"
    fn copied$uniform(n.0: tobj, c.1: tobj) -> tobj {
      scope s0: function "copied" @"m.em":1:1..40:80
      let n.2: int = unbox n.0 @"m.em":11:3
      let r.3: tobj = apply c.1(n.0) @"m.em":11:3
      return r.3 @"m.em":12:3
    }
    "#);
}

#[test]
fn the_leaves_of_a_statement_share_its_origin() {
    // 開くパスが1つの文の代わりに置く文は、どれもその文の出どころを受ける。構造体の箱は、それを使う文の所で作るので、
    // 使う文の出どころを受ける
    let text = format!(
        "\
layout Vec3 {{ Vec3(float, float, float) }}
layout Option {{ None, Some(tobj) }}
entry f
fn f(v.0: Vec3{{float, float, float}}, x.1: float) -> tobj {{
{}  let w.2: Vec3{{float, float, float}} = con Vec3 #0(x.1, x.1, 1.5) @\"m.em\":2:3
  let o.3: tobj = con Option #1(w.2) @\"m.em\":3:3
  let p.4: tobj = con Option #1(v.0) @\"m.em\":4:3
  let q.5: tobj = con Option #1(p.4) @\"m.em\":5:3
  return q.5 @\"m.em\":6:3
}}
",
        root("f")
    );
    let flatten: fn(&mut Program) = |program| passes_until(program, Pass::Flatten);
    insta::assert_snapshot!(function(&after(&text, flatten, verify_flattened), "f"), @r#"
    fn f(v.0.0: float, v.1.1: float, v.2.2: float, x.3: float) -> tobj {
      scope s0: function "f" @"m.em":1:1..40:80
      let w.4: obj = con Vec3 #0(x.3, x.3, 1.5) @"m.em":3:3
      let o.5: tobj = con Option #1(w.4) @"m.em":3:3
      let v.6: obj = con Vec3 #0(v.0.0, v.1.1, v.2.2) @"m.em":4:3
      let p.7: tobj = con Option #1(v.6) @"m.em":4:3
      let q.8: tobj = con Option #1(p.7) @"m.em":5:3
      return q.8 @"m.em":6:3
    }
    "#);
}

#[test]
fn a_tail_call_takes_the_calls_origin() {
    // 末尾呼び出しは呼び出しの文から作る終端なので、`return`でなく呼び出しの文の出どころを受ける
    let text = format!(
        "\
entry g
fn g(x.0: int) -> int {{
  return x.0
}}
fn f(n.0: int) -> int {{
{}  let r.1: int = call g(n.0) @\"m.em\":2:3
  return r.1 @\"m.em\":3:3
}}
",
        root("f")
    );
    let contract: fn(&mut Program) = |program| passes_until(program, Pass::Contract);
    insta::assert_snapshot!(function(&after(&text, contract, verify_flattened), "f"), @r#"
    fn f(n.0: int) -> int {
      scope s0: function "f" @"m.em":1:1..40:80
      tail call g(n.0) @"m.em":2:3
    }
    "#);
}

#[test]
fn an_owned_copy_keeps_origins() {
    // `$owned`の写しは、元の関数のスコープの表と出どころをそのまま写す
    let text = format!(
        "\
entry g
fn g(s.0: obj, k.1: tobj) -> tobj {{
{}  let n.2: int = {LENGTH}(s.0) @\"m.em\":2:3
  let t.3: obj = {SHOW}(n.2) @\"m.em\":3:3
  tail apply k.1(t.3) @\"m.em\":4:3
}}
fn h(n.0: int, k.1: tobj) -> tobj {{
  let s.2: obj = {SHOW}(n.0)
  tail call g(s.2, k.1)
}}
",
        root("g")
    );
    insta::assert_snapshot!(function(&after(&text, borrow, verify_borrowed), "g$owned"), @r#"
    fn g$owned(s.0: obj, k.1: tobj) -> tobj {
      scope s0: function "g" @"m.em":1:1..40:80
      let n.2: int = extern std.String.byte_length(s.0) @"m.em":2:3
      let t.3: obj = extern "core.Prelude.Show Int.show"(n.2) @"m.em":3:3
      tail apply k.1(t.3) @"m.em":4:3
    }
    "#);
}

#[test]
fn a_demoted_tail_call_gives_both_statements_its_origin() {
    // 降格した末尾呼び出しの`let`と`return`は、どちらも末尾呼び出しの出どころを受ける
    let text = format!(
        "\
entry reader
fn reader(s.0: obj) -> int {{
  let k.1: int = {LENGTH}(s.0)
  return k.1
}}
fn caller(n.0: int) -> int {{
{}  let s.1: obj = {SHOW}(n.0) @\"m.em\":2:3
  tail call reader(s.1) @\"m.em\":3:3
}}
",
        root("caller")
    );
    insta::assert_snapshot!(function(&after(&text, borrow, verify_borrowed), "caller"), @r#"
    fn caller(n.0: int) -> int {
      scope s0: function "caller" @"m.em":1:1..40:80
      let s.1: obj = extern "core.Prelude.Show Int.show"(n.0) @"m.em":2:3
      let r.2: int = call reader(s.1) @"m.em":3:3
      return r.2 @"m.em":3:3
    }
    "#);
}

#[test]
fn rc_statements_take_the_origin_they_are_inserted_for() {
    // 使う前の`dup`と、最後に使った後の`decref`は、その使いの文の出どころを受ける。ブロックのエントリで落とす
    // `decref`は、そのブロックの最初の文の出どころを受ける
    let text = format!(
        "\
layout core.Prelude.Bool {{ False, True }}
entry take
fn take(s.0: obj) -> int {{
  let k.1: int = {LENGTH}(s.0)
  return k.1
}}
fn f(s.0: obj, t.1: obj, c.2: enum) -> int {{
{}  let a.3: int = call take(s.0) @\"m.em\":2:3
  let b.4: int = {LENGTH}(s.0) @\"m.em\":3:3
  switch c.2 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }} @\"m.em\":4:3
b1:
  let d.5: int = call take(t.1) @\"m.em\":5:3
  return d.5 @\"m.em\":6:3
b2:
  let e.6: int = extern \"core.Prelude.Num Int.+\"(a.3, b.4) @\"m.em\":7:3
  return e.6 @\"m.em\":8:3
}}
",
        root("f")
    );
    insta::assert_snapshot!(function(&after(&text, perceus, verify), "f"), @r#"
    fn f(s.0: obj, t.1: obj, c.2: enum) -> int {
      scope s0: function "f" @"m.em":1:1..40:80
      dup s.0 @"m.em":2:3
      let a.3: int = call take(s.0) @"m.em":2:3
      let b.4: int = extern std.String.byte_length(s.0) @"m.em":3:3
      decref s.0 @"m.em":3:3
      switch c.2 core.Prelude.Bool { #0 -> b1, #1 -> b2 } @"m.em":4:3
    b1:
      let d.5: int = call take(t.1) @"m.em":5:3
      return d.5 @"m.em":6:3
    b2:
      decref t.1 @"m.em":7:3
      let e.6: int = extern "core.Prelude.Num Int.+"(a.3, b.4) @"m.em":7:3
      return e.6 @"m.em":8:3
    }
    "#);
}

#[test]
fn a_drop_token_takes_the_next_origin() {
    // 使わない行き先のエントリで手放すtokenは、そのブロックの最初の文の出どころを受ける。tokenの形になった文は
    // 自身の出どころを保つ
    let text = format!(
        "\
layout core.Prelude.Bool {{ False, True }}
layout P {{ P(obj, obj) }}
entry f
fn f(x.0: obj, c.1: enum) -> obj {{
{}  unpack x.0 P #0(a.2: obj, b.3: obj) @\"m.em\":2:3
  release x.0 P #0(a.2, b.3) @\"m.em\":3:3
  switch c.1 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }} @\"m.em\":4:3
b1:
  let d.4: obj = con P #0(b.3, a.2) @\"m.em\":5:3
  return d.4 @\"m.em\":6:3
b2:
  let s.5: obj = extern core.Prelude.++(a.2, b.3) @\"m.em\":7:3
  return s.5 @\"m.em\":8:3
}}
",
        root("f")
    );
    insta::assert_snapshot!(function(&after(&text, reuse, verify), "f"), @r#"
    fn f(x.0: obj, c.1: enum) -> obj {
      scope s0: function "f" @"m.em":1:1..40:80
      unpack x.0 P #0(a.2: obj, b.3: obj) @"m.em":2:3
      let r.4: token = release x.0 P #0(a.2, b.3) @"m.em":3:3
      switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 } @"m.em":4:3
    b1:
      let d.5: obj = con P #0(b.3, a.2) reuse r.4 in place @"m.em":5:3
      return d.5 @"m.em":6:3
    b2:
      drop_token r.4 @"m.em":7:3
      let s.6: obj = extern core.Prelude.++(a.2, b.3) @"m.em":7:3
      return s.6 @"m.em":8:3
    }
    "#);
}

/// `name`の関数のダイジェスト。
fn digest_of(text: &str, name: &str) -> u64 {
    let program = read(text).unwrap_or_else(|error| panic!("{error}\n{text}"));
    verify_scopes(&program).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let function = program
        .functions
        .iter()
        .find(|function| function.name == name)
        .unwrap_or_else(|| panic!("no `{name}` in\n{text}"));
    digest(&program, function)
}

/// ダイジェストは、`files`と`sources`の順、スコープを足した順、どの文も届かないスコープに依らない。
#[test]
fn the_digest_ignores_numbering() {
    let first = "\
entry g
fn g() -> int {
  scope s0: function \"g\" @\"b.em\":1:1..9:9
  return 1 @\"b.em\":2:1
}
fn f() -> int {
  scope s0: function \"f\" @\"a.em\":1:1..9:9
  scope s1: lambda \"f\" @\"a.em\":2:1..3:9 <- @\"a.em\":2:1
  scope s2: local \"h\" \"f\" @\"a.em\":4:1..5:9 <- @\"a.em\":4:1
  let x.0: int = extern \"core.Prelude.Num Int.+\"(1, 2) @\"a.em\":2:5 s1
  let y.1: int = extern \"core.Prelude.Num Int.+\"(x.0, 2) @\"a.em\":4:5 s2
  return y.1 @\"a.em\":6:1
}
";
    // 関数の順が逆で、`files`と`sources`の順が変わる。s1 と s2 は逆の順で足し、どの文も届かないスコープが1つある
    let second = "\
entry f
fn f() -> int {
  scope s0: function \"f\" @\"a.em\":1:1..9:9
  scope s1: local \"h\" \"f\" @\"a.em\":4:1..5:9 <- @\"a.em\":4:1
  scope s2: lambda \"f\" @\"a.em\":2:1..3:9 <- @\"a.em\":2:1
  scope s3: generated \"unused\" <- @\"a.em\":7:1
  let x.0: int = extern \"core.Prelude.Num Int.+\"(1, 2) @\"a.em\":2:5 s2
  let y.1: int = extern \"core.Prelude.Num Int.+\"(x.0, 2) @\"a.em\":4:5 s1
  return y.1 @\"a.em\":6:1
}
fn g() -> int {
  scope s0: function \"g\" @\"b.em\":1:1..9:9
  return 1 @\"b.em\":2:1
}
";
    assert_eq!(digest_of(first, "f"), digest_of(second, "f"));
    assert_eq!(digest_of(first, "g"), digest_of(second, "g"));
    assert_ne!(digest_of(first, "f"), digest_of(first, "g"));
}

/// 文の位置か、文が届くスコープの親の位置か、親のスコープが違えば、ダイジェストも違う。
#[test]
fn the_digest_sees_a_moved_statement() {
    let base = "\
entry f
fn f() -> int {
  scope s0: function \"f\" @\"a.em\":1:1..9:9
  scope s1: lambda \"f\" @\"a.em\":2:1..3:9 <- @\"a.em\":2:1
  scope s2: local \"h\" \"f\" @\"a.em\":2:1..3:9 <- @\"a.em\":2:2 s1
  let x.0: int = extern \"core.Prelude.Num Int.+\"(1, 2) @\"a.em\":2:5 s2
  return x.0 @\"a.em\":6:1
}
";
    let original = digest_of(base, "f");
    let variants = [
        // 文の位置
        base.replace("@\"a.em\":2:5 s2", "@\"a.em\":2:6 s2"),
        // 終端の位置
        base.replace("@\"a.em\":6:1", "@\"a.em\":6:2"),
        // 文のスコープ
        base.replace("@\"a.em\":2:5 s2", "@\"a.em\":2:5 s1"),
        // スコープの親の位置
        base.replace("<- @\"a.em\":2:2 s1", "<- @\"a.em\":2:3 s1"),
        // スコープの親のスコープ
        base.replace("<- @\"a.em\":2:2 s1", "<- @\"a.em\":2:2"),
        // 届くスコープのソースの名前、種類、範囲
        base.replace("lambda \"f\"", "lambda \"q\""),
        base.replace("lambda \"f\"", "handle \"f\""),
        base.replace("@\"a.em\":2:1..3:9 <-", "@\"a.em\":2:1..3:8 <-"),
        // ファイルのパス
        base.replace("a.em", "c.em"),
    ];
    for variant in &variants {
        assert_ne!(original, digest_of(variant, "f"), "{variant}");
    }
}
