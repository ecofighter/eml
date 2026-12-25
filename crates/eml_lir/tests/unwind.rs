//! 巻き戻しの点 (`Trusted::unwinds()`)。入力は所有の段のverifierを通る、Perceusの後のLIRのテキストである
//! (docs/spec/lir.mdの「巻き戻しの地点」)。

use eml_lir::text::read;
use eml_lir::unwind;
use eml_lir::{BlockId, Trusted, VarId};

/// 地点の鎖を開いた行。表を、鎖の節点の分け方によらずに比べるための形である。
#[derive(Debug, Clone, PartialEq, Eq)]
struct UnwindPoint {
    block: BlockId,
    stmt: usize,
    owned: Vec<(VarId, u32)>,
    tokens: Vec<VarId>,
    landing: Option<VarId>,
}

/// 地点ごとに鎖を開いた表。
#[derive(Debug, Clone, PartialEq, Eq)]
struct Unwinds {
    entry: Vec<(VarId, u32)>,
    points: Vec<UnwindPoint>,
}

fn opened(unwinds: &unwind::Unwinds) -> Unwinds {
    Unwinds {
        entry: unwinds.entry.clone(),
        points: unwinds
            .points
            .iter()
            .map(|point| {
                let (owned, tokens) = unwinds.released(point);
                UnwindPoint {
                    block: point.block,
                    stmt: point.stmt,
                    owned,
                    tokens,
                    landing: point.landing,
                }
            })
            .collect(),
    }
}

/// `name` の関数の巻き戻しの表。入力が所有の段の verifier を通ることも確かめる。
fn unwinds_of(text: &str, name: &str) -> Unwinds {
    let program = read(text).unwrap_or_else(|error| panic!("{error}"));
    // SAFETY: プログラムは実行しない。テストは表だけを読む
    let trusted = unsafe { Trusted::new(program) }
        .unwrap_or_else(|error| panic!("the input must verify: {error}\n{text}"));
    let index = trusted
        .functions
        .iter()
        .position(|function| function.name == name)
        .unwrap_or_else(|| panic!("no `{name}`"));
    opened(&trusted.unwinds()[index])
}

/// `name` の関数の巻き戻しの地点。
fn points_of(text: &str, name: &str) -> Vec<UnwindPoint> {
    unwinds_of(text, name).points
}

/// `name` の関数のエントリの行。
fn entry_of(text: &str, name: &str) -> Vec<(u32, u32)> {
    unwinds_of(text, name)
        .entry
        .into_iter()
        .map(|(var, count)| (var.0, count))
        .collect()
}

fn point(block: u32, stmt: usize, owned: &[(u32, u32)], landing: Option<u32>) -> UnwindPoint {
    UnwindPoint {
        block: BlockId(block),
        stmt,
        owned: owned
            .iter()
            .map(|&(var, count)| (VarId(var), count))
            .collect(),
        tokens: Vec::new(),
        landing: landing.map(VarId),
    }
}

#[test]
fn call_lists_the_owned_variables_live_after_it() {
    // 呼び出しの束縛 `r` は、呼び出しが戻らなければまだないので数えない
    let text = "\
entry g
fn g(x.0: obj) -> obj {
  let z.1: obj = extern std.Prelude.exit(1)
  decref x.0
  return z.1
}
fn f(a.0: obj, b.1: obj) -> obj {
  let r.2: obj = call g(a.0)
  decref r.2
  return b.1
}
";
    assert_eq!(points_of(text, "f"), [point(0, 0, &[(1, 1)], None)]);
    assert_eq!(points_of(text, "g"), [point(0, 0, &[(0, 1)], None)]);
}

#[test]
fn a_dupped_variable_is_listed_with_its_count() {
    let text = "\
entry g
fn g(x.0: obj) -> obj {
  let z.1: obj = extern std.Prelude.exit(1)
  decref x.0
  return z.1
}
fn f(a.0: obj, b.1: obj) -> obj {
  dup b.1
  dup b.1
  let r.2: obj = call g(a.0)
  decref r.2
  let s.3: obj = extern core.Prelude.++(b.1, b.1)
  decref s.3
  return b.1
}
";
    assert_eq!(points_of(text, "f"), [point(0, 2, &[(1, 3)], None)]);
}

#[test]
fn a_borrowed_field_crossing_a_call_is_not_listed() {
    // `s` は `p` から借りているので、巻き戻しで手放すのは持ち主の `p` だけである
    let text = "\
layout P { P(obj) }
entry g
fn g(x.0: obj) -> obj {
  let z.1: obj = extern std.Prelude.exit(1)
  decref x.0
  return z.1
}
fn f(p.0: obj, x.1: obj) -> obj {
  switch p.0 P { #0(s.2: obj) -> b1 }
b1:
  let r.3: obj = call g(x.1)
  decref r.3
  dup s.2
  decref p.0
  return s.2
}
";
    assert_eq!(points_of(text, "f"), [point(1, 0, &[(0, 1)], None)]);
}

#[test]
fn a_borrowed_field_crossing_a_join_and_a_call_is_not_listed() {
    // `s.3`は`p.1`から借りたまま合流をまたぎ、合流の後の呼び出しもまたぐ。巻き戻しで手放すのは持ち主の`p.1`だけで
    // ある(docs/spec/lir.mdの「所有を取る時点」)
    let text = "\
layout P { P(obj) }
entry g
fn g(x.0: obj) -> obj {
  let z.1: obj = extern std.Prelude.exit(1)
  decref x.0
  return z.1
}
fn f(t.0: int, p.1: obj, x.2: obj) -> obj {
  unpack p.1 P #0(s.3: obj)
  switch t.0 { 0 -> b1, _ -> b2 }
b1:
  jump b3(1)
b2:
  jump b3(2)
b3(n.4: int):
  let r.5: obj = call g(x.2)
  decref r.5
  dup s.3
  decref p.1
  return s.3
}
";
    assert_eq!(points_of(text, "f"), [point(3, 0, &[(1, 1)], None)]);
}

#[test]
fn effectful_extern_and_yield_abort_are_points() {
    let text = "\
entry g
fn g(t.0: obj) -> obj {
  let z.1: obj = extern std.Prelude.exit(1)
  decref t.0
  return z.1
}
fn f(s.0: obj, t.1: obj, e.2: cev, c.3: tobj) -> obj {
  let u.5: unit = extern std.Prelude.println(s.0)
  let w.6: unit = prim yield_abort(e.2, c.3)
  return t.1
}
";
    assert_eq!(
        points_of(text, "f"),
        [
            point(0, 0, &[(1, 1), (2, 1), (3, 1)], None),
            point(0, 1, &[(1, 1)], None),
        ]
    );
    assert_eq!(points_of(text, "g"), [point(0, 0, &[(0, 1)], None)]);
}

#[test]
fn pure_extern_and_tail_call_are_not() {
    let text = "\
entry g
fn g(x.0: obj) -> obj {
  return x.0
}
fn f(n.0: int, s.1: obj) -> obj {
  let m.2: obj = extern \"core.Prelude.Show Int.show\"(n.0)
  decref m.2
  tail call g(s.1)
}
";
    assert_eq!(points_of(text, "f"), []);
}

/// `Panic`を起こすextern (`Panics`) も、誤りのとき`try_panic`まで巻き戻すので点である
/// (docs/spec/lir.mdの「巻き戻しの地点」)。
#[test]
fn panicking_extern_is_a_point() {
    let text = "\
entry f
fn f(n.0: int, s.1: obj) -> obj {
  let q.2: int = extern \"core.Prelude.Num Int.+\"(n.0, 2)
  let t.3: obj = extern core.Prelude.panic(s.1)
  return t.3
}
";
    assert_eq!(
        points_of(text, "f"),
        [point(0, 0, &[(1, 1)], None), point(0, 1, &[], None)]
    );
}

#[test]
fn landing_is_the_prompt_variable() {
    let text = "\
effect Land { land(unit) -> tobj }
entry entry$main
fn entry$main() -> unit {
  return ()
}
yields fn f(b.0: tobj, w.1: evv) -> tobj {
  let ev.2: ev lin = evidence Land((), w.1) [&land$entry]
  let x.3: tobj = yields apply b.0(()) prompt ev.2
  let r.4: tobj = call prompt$(ev.2, x.3)
  return r.4
}
yields fn prompt$(ev.0: ev lin, x.1: tobj poly) -> tobj poly {
  let u.2: unit = drop ev.0
  return x.1
}
internal clause Land.land fn land$entry(e.0: cev, u.1: unit) -> tobj {
  decref e.0
  return ()
}
";
    assert_eq!(
        points_of(text, "f"),
        [point(0, 1, &[(2, 1)], Some(2)), point(0, 2, &[], None)]
    );
}

#[test]
fn clause_call_is_a_point() {
    let text = "\
effect Ask { ask(unit) -> tobj }
entry f
fn f(k.0: obj) -> obj {
  let x.1: tobj = clause Ask.ask(())
  decref x.1
  return k.0
}
";
    assert_eq!(points_of(text, "f"), [point(0, 0, &[(0, 1)], None)]);
}

/// 所有の段のverifierが拒む関数は、自分の表を持たない。`Trusted::new`はその誤りでプログラムを断り、
/// `Trusted::unverified`はその関数に何も手放さない表を与える。
#[test]
fn a_refused_function_has_a_table_that_releases_nothing() {
    let text = "entry f\nfn f(a.0: obj) -> unit {\n  return ()\n}\n";
    let read = || read(text).unwrap_or_else(|error| panic!("{error}"));
    // SAFETY: プログラムは実行しない。テストは誤りと表だけを読む
    let error = unsafe { Trusted::new(read()) }.unwrap_err();
    assert_eq!(
        error.to_string(),
        "`a.0` is still owned at the end of the function in `f`"
    );
    // SAFETY: プログラムは実行しない。テストは誤りと表だけを読む
    let trusted = unsafe { Trusted::unverified(read()) };
    assert_eq!(
        trusted.unwinds().iter().map(opened).collect::<Vec<_>>(),
        [Unwinds {
            entry: Vec::new(),
            points: Vec::new(),
        }]
    );
}

#[test]
fn a_live_token_is_listed_apart_from_owned() {
    // token は RC の対象でないので `owned` に入れず、巻き戻しで `drop_token` するものとして別に並べる
    let text = "\
layout P { P(obj, obj) }
entry g
fn g(s.0: obj) -> obj {
  let z.1: obj = extern std.Prelude.exit(1)
  decref s.0
  return z.1
}
fn f(x.0: obj) -> obj {
  unpack x.0 P #0(a.1: obj, b.2: obj)
  let r.3: token = release x.0 P #0(a.1, b.2)
  let z.4: obj = call g(a.1)
  let d.5: obj = con P #0(z.4, b.2) reuse r.3
  return d.5
}
";
    assert_eq!(
        points_of(text, "f"),
        [UnwindPoint {
            tokens: vec![VarId(3)],
            ..point(0, 2, &[(2, 1)], None)
        }]
    );
}

/// `apply` は、呼ぶ関数によらず地点である。すぐに再開する節は操作を起こしたフレームの上でその場で動くので、
/// どの閉包の呼び出しにも中断が通りうる (docs/spec/lir.md の「巻き戻しの地点」)。末尾の `apply` は地点にならない。
#[test]
fn apply_is_always_a_point() {
    let text = "\
entry g
fn g(x.0: tobj) -> tobj {
  return x.0
}
fn f(x.0: tobj, s.1: obj) -> obj {
  let r.3: tobj = apply &g(x.0)
  decref r.3
  return s.1
}
fn h(c.0: tobj) -> tobj {
  tail apply c.0(())
}
";
    assert_eq!(points_of(text, "f"), [point(0, 0, &[(1, 1)], None)]);
    assert_eq!(points_of(text, "h"), []);
}

#[test]
fn leaves_of_a_multi_value_call_are_not_owned() {
    // 複数の値を返す呼び出しの結果は、呼び出しが戻らなければまだないので、どの葉も数えない
    // (docs/spec/lir.mdの「巻き戻しの地点」)
    let text = "\
entry g
fn g(x.0: obj) -> (obj, obj) {
  let z.1: obj = extern std.Prelude.exit(1)
  return (x.0, z.1)
}
fn f(a.0: obj, b.1: obj) -> obj {
  let (p.2: obj, q.3: obj) = call g(a.0)
  decref p.2
  decref q.3
  return b.1
}
";
    assert_eq!(points_of(text, "f"), [point(0, 0, &[(1, 1)], None)]);
}

/// `par`は着地の印のない地点である。joinの後に、子の`Panic`を親で上げるためである
/// (docs/spec/lir.mdの「巻き戻しの地点」)。子に移った`a`と`b`は持たず、`s`だけを持つ。
#[test]
fn par_is_a_point_with_no_landing() {
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry f
fn f(a.0: tobj, b.1: tobj, s.2: obj) -> obj {
  let t.3: obj = par (,) #0(a.0, b.1)
  decref t.3
  return s.2
}
";
    assert_eq!(points_of(text, "f"), [point(0, 0, &[(2, 1)], None)]);
}

/// 呼ばれる側が中断するかを問わず、末尾でない呼び出しはすべて地点である (docs/spec/lir.md の「巻き戻しの地点」)。
#[test]
fn every_direct_call_is_a_point() {
    let text = "\
entry g
fn g(x.0: obj) -> obj {
  return x.0
}
fn f(a.0: obj, b.1: obj) -> obj {
  let r.2: obj = call g(a.0)
  decref r.2
  return b.1
}
";
    assert_eq!(points_of(text, "f"), [point(0, 0, &[(1, 1)], None)]);
    assert_eq!(points_of(text, "g"), []);
}

/// エントリの行は、RC の表現を持つ引数だけを数 1 で持つ (docs/spec/lir.md の「巻き戻しの地点」)。
#[test]
fn the_entry_row_owns_the_rc_parameters() {
    let text = "\
entry f
fn f(a.0: obj, n.1: int, t.2: tobj) -> int {
  decref a.0
  decref t.2
  return n.1
}
";
    assert_eq!(entry_of(text, "f"), [(0, 1), (2, 1)]);
}

#[test]
fn an_io_c_row_without_narrowing_is_no_unwind_point() {
    // `pure` でない C の行は `Effectful` だが、`IO` を上げない。中断しない行は地点にならない
    let text = "\
cfn \"M.tick\" symbol \"tick\" link [] (i64) -> i64
entry f
fn f(n.0: int, b.1: obj) -> obj {
  let r.2: int = extern M.tick(n.0)
  return b.1
}
";
    assert_eq!(points_of(text, "f"), []);
}

#[test]
fn a_narrowing_c_row_is_an_unwind_point() {
    // `i32` の引数は範囲を外れると `Panic` を上げるので、行の `faults` が立ち、地点になる
    let text = "\
cfn \"M.tick\" symbol \"tick\" link [] (i32) -> i64
entry f
fn f(n.0: int, b.1: obj) -> obj {
  let r.2: int = extern M.tick(n.0)
  return b.1
}
";
    assert_eq!(points_of(text, "f"), [point(0, 0, &[(1, 1)], None)]);
}

#[test]
fn a_submit_without_narrowing_is_no_unwind_point() {
    // 受け付けは範囲を確かめる引数がなければ中断しない。IO の失敗と取り消しは取り出しで起こす
    let text = "\
cfn \"M.tick\" symbol \"tick\" blocking link [] (i64) -> i64
entry f
fn f(n.0: int, b.1: obj) -> obj {
  let r.2: int = extern submit M.tick(n.0)
  return b.1
}
";
    assert_eq!(points_of(text, "f"), []);
}

#[test]
fn a_submit_with_narrowing_is_an_unwind_point() {
    // 範囲の確かめは記録を作る前に走り、外れると `Panic` を上げる
    let text = "\
cfn \"M.tick\" symbol \"tick\" blocking link [] (i32) -> i64
entry f
fn f(n.0: int, b.1: obj) -> obj {
  let r.2: int = extern submit M.tick(n.0)
  return b.1
}
";
    assert_eq!(points_of(text, "f"), [point(0, 0, &[(1, 1)], None)]);
}

#[test]
fn a_take_is_an_unwind_point() {
    // 取り出しは IO の失敗と取り消しをいつも起こしうるので、引数の幅によらず地点になる
    let text = "\
cfn \"M.tick\" symbol \"tick\" blocking link [] (i64) -> i64
entry f
fn f(op.0: int, w.1: enum, b.2: obj) -> obj {
  let r.3: int = extern take M.tick(op.0, w.1)
  return b.2
}
";
    assert_eq!(points_of(text, "f"), [point(0, 0, &[(2, 1)], None)]);
}

#[test]
fn the_entry_row_omits_a_borrowed_parameter() {
    // 貸された引数は呼んだ側が生かしておくので、エントリの行も呼ばれる側の地点も、それを手放さない
    let text = "\
entry len
fn len(borrowed s.0: obj) -> int {
  let n.1: int = extern std.String.byte_length(s.0)
  return n.1
}
fn f(borrowed s.0: obj, t.1: obj) -> int {
  let n.2: int = call len(s.0)
  decref t.1
  return n.2
}
";
    assert_eq!(entry_of(text, "f"), [(1, 1)]);
    assert_eq!(points_of(text, "f"), [point(0, 0, &[(1, 1)], None)]);
    assert_eq!(entry_of(text, "len"), []);
}

/// EPの補助の関数は6つの名前 (`mask$[..]`は項目の並びごとに1つ) で、`ep_helper`はそれだけを選ぶ。名前の似たほかの
/// 関数は選ばない。ネイティブのコードは、選んだ関数のエントリではタスクの上限を起こさない (docs/spec/native.mdの
/// 「タスクの上限」)。
#[test]
fn ep_helper_names_only_the_ep_helpers() {
    let helpers = [
        "id$",
        "compose$",
        "prompt$",
        "resume$",
        "rewind$",
        "mask$[State]",
        "mask$[Yield@1]",
    ];
    for name in helpers {
        assert!(eml_lir::ep_helper(name), "{name}");
    }
    for name in ["f", "$cont$@[X]", "compose$x"] {
        assert!(!eml_lir::ep_helper(name), "{name}");
    }
}
