//! box の挿入のパス (docs/spec/lir.md の「box の挿入」)。手で書いた LIR を入力にする。ソースからパイプラインを通す
//! テストは `eml_core_ir` の tests/boxing.rs にある。

use crate::common::{erase_origins, function};
use eml_lir::text::{read, write};
use eml_lir::{Pass, boxing, passes_until, verify_lowered, verify_scopes};

/// 入力がエントリの段の verifier を、出力が範囲の段の verifier を通ることも確かめる。
fn boxing_text(text: &str) -> String {
    let mut program = read(text).unwrap_or_else(|error| panic!("{error}"));
    if let Err(error) = verify_lowered(&program) {
        panic!("the input must verify: {error}\n{text}");
    }
    boxing(&mut program);
    let shown = write(&erase_origins(&program));
    if let Err(error) = verify_scopes(&program) {
        panic!("the output must verify: {error}\n{shown}");
    }
    shown
}

#[test]
fn a_value_boxed_by_the_pass_is_passed_on_without_a_new_unbox() {
    // `int` の結果を受け直して `box` した変数を `int` の位置へ渡すときは、`unbox` を作らずに受け直した変数を渡す。
    // translate の出力には現れない形なので、IR のテキストで確かめる
    let text = "\
entry g
fn g() -> int {
  return 1
}
fn h(n.0: int) -> int {
  return n.0
}
fn f() -> int {
  let r.0: tobj = call g()
  let s.1: int = call h(r.0)
  return s.1
}
";
    insta::assert_snapshot!(function(&boxing_text(text), "f"), @"
    fn f() -> int {
      let r.0: int = call g()
      let r.1: tobj = box r.0
      let s.2: int = call h(r.0)
      return s.2
    }
    ");
}

#[test]
fn an_apply_boxes_constant_arguments_like_variables() {
    // `apply` の引数はどれも `tobj` なので、変数の引数も定数の引数も `box` する (docs/spec/lir.md の「box の挿入」)
    let text = "\
entry f
fn f(c.0: tobj, n.1: int) -> int {
  let r.2: int = apply c.0(n.1, 5)
  let s.3: int = extern \"core.Prelude.Num Int.+\"(r.2, 1)
  return s.3
}
";
    insta::assert_snapshot!(boxing_text(text), @r#"
    entry f
    fn f(c.0: tobj, n.1: int) -> int {
      let n.2: tobj = box n.1
      let b.3: tobj = box 5
      let r.4: tobj = apply c.0(n.2, b.3)
      let r.5: int = unbox r.4
      let s.6: int = extern "core.Prelude.Num Int.+"(r.5, 1)
      return s.6
    }
    "#);
}

#[test]
fn an_apply_converts_its_arguments_and_result() {
    // `apply` は引数も結果も `tobj` である。結果を `tobj` の新しい変数で受け、元の変数を直後の `unbox` で定義する。
    // 使う所の変数は書き換えない
    let text = "\
entry f
fn f(c.0: tobj, n.1: int) -> int {
  let r.2: int = apply c.0(n.1)
  let s.3: int = extern \"core.Prelude.Num Int.+\"(r.2, 1)
  return s.3
}
";
    insta::assert_snapshot!(boxing_text(text), @r#"
    entry f
    fn f(c.0: tobj, n.1: int) -> int {
      let n.2: tobj = box n.1
      let r.3: tobj = apply c.0(n.2)
      let r.4: int = unbox r.3
      let s.5: int = extern "core.Prelude.Num Int.+"(r.4, 1)
      return s.5
    }
    "#);
}

#[test]
fn a_direct_call_to_a_lambda_converts_nothing() {
    // 内部の関数も型どおりの ABI を持つので、展開しないラムダを直接呼ぶ所に `box` も `unbox` も入らない
    // (docs/spec/lir.md の「関数の ABI」)
    let text = "\
entry main$lambda0
internal fn main$lambda0(x.0: float) -> float {
  let y.1: float = extern \"core.Prelude.Num Float.+\"(x.0, 1.0)
  return y.1
}
fn main(x.0: float) -> float {
  let r.1: float = call main$lambda0(x.0)
  let s.2: float = extern \"core.Prelude.Num Float.+\"(r.1, 2.0)
  return s.2
}
";
    insta::assert_snapshot!(boxing_text(text), @r#"
    entry main$lambda0
    fn main(x.0: float) -> float {
      let r.1: float = call main$lambda0(x.0)
      let s.2: float = extern "core.Prelude.Num Float.+"(r.1, 2.0)
      return s.2
    }
    internal fn main$lambda0(x.0: float) -> float {
      let y.1: float = extern "core.Prelude.Num Float.+"(x.0, 1.0)
      return y.1
    }
    "#);
}

#[test]
fn a_split_boxes_only_its_uniform_positions() {
    // 節の関数は `k` と状態と結果だけが一様である。捕まえた `n` と操作の引数 `x` は `int` のまま受ける
    // (docs/spec/lir.md の「関数の ABI」)
    let text = "\
entry g
internal uniform from 2 fn g(n.0: int, x.1: int, k.2: tobj, s.3: int) -> int {
  let t.4: int = extern \"core.Prelude.Num Int.+\"(n.0, x.1)
  let r.5: int = extern \"core.Prelude.Num Int.+\"(t.4, s.3)
  return r.5
}
";
    insta::assert_snapshot!(boxing_text(text), @r#"
    entry g
    internal uniform from 2 fn g(n.0: int, x.1: int, k.2: tobj, s.3: tobj) -> tobj {
      let s.4: int = unbox s.3
      let t.5: int = extern "core.Prelude.Num Int.+"(n.0, x.1)
      let r.6: int = extern "core.Prelude.Num Int.+"(t.5, s.4)
      let r.7: tobj = box r.6
      return r.7
    }
    "#);
}

#[test]
fn closure_arguments_convert_to_the_callee_params() {
    // 型どおりの関数の `closure` は一様な変種 `depth@[_]$uniform` を指し、引数を変種の一様な引数へ変換する。`_` の instance
    // の部分適用では、`int` の `5` を `box` して捕まえる (docs/spec/lir.md の「関数の ABI」)
    let text = "\
entry \"depth@[_]\"
fn \"depth@[_]\"(x.0: tobj, n.1: int) -> int {
  return n.1
}
fn main() -> int {
  let c.0: tobj = closure \"depth@[_]\"(5)
  let r.1: int = apply c.0(2)
  return r.1
}
";
    insta::assert_snapshot!(function(&boxing_text(text), "main"), @r#"
    fn main() -> int {
      let b.0: tobj = box 5
      let c.1: tobj = closure "depth@[_]$uniform"(b.0)
      let b.2: tobj = box 2
      let r.3: tobj = apply c.1(b.2)
      let r.4: int = unbox r.3
      return r.4
    }
    "#);
}

#[test]
fn an_incompatible_tail_position_call_is_not_a_tail_call() {
    // `g` は `tobj` を返し、`f` は `int` を返す。末尾の位置の呼び出しの結果もほかの呼び出しと同じく `unbox` するので、
    // 縮約は末尾呼び出しにしない (docs/spec/lir.md の「末尾の位置の呼び出し」)
    let text = "\
entry g
fn g(x.0: tobj) -> tobj {
  return x.0
}
fn f(n.0: int) -> int {
  let r.1: int = call g(n.0)
  return r.1
}
";
    let mut program = read(text).unwrap_or_else(|error| panic!("{error}"));
    passes_until(&mut program, Pass::Contract);
    insta::assert_snapshot!(function(&write(&erase_origins(&program)), "f"), @"
    fn f(n.0: int) -> int {
      let n.1: tobj = box n.0
      let r.2: tobj = call g(n.1)
      let r.3: int = unbox r.2
      return r.3
    }
    ");
}

#[test]
#[should_panic(expected = "internal error: the boxing pass cannot pass 5 to obj in `f`")]
fn a_constant_that_cannot_go_to_its_position_is_an_internal_error() {
    // 変換の段は直接の呼び出しの引数を比べないので、`obj` の引数に渡す `Int` の定数は box の挿入まで届く。型からは
    // 起きない変換なので、パスはパニックする (docs/spec/lir.md の「box の挿入」)
    let text = "\
entry h
fn h(x.0: obj) -> int {
  return 1
}
fn f() -> int {
  let r.0: int = call h(5)
  return r.0
}
";
    boxing_text(text);
}

#[test]
fn prim_operands_are_converted_like_call_arguments() {
    // `evidence`は状態を`tobj`で受けるので、`int`の状態は`box`して渡す
    let text = "effect State { get(unit) -> tobj, put(tobj) -> unit }\nentry f\nfn f(n.0: int) -> unit {\n  let w.1: evv = prim evv_get()\n  let e.2: ev lin = evidence State(n.0, w.1) [&g, &p]\n  let u.5: unit = drop e.2\n  return ()\n}\ninternal clause State.get fn g(e.0: cev, u.1: unit) -> tobj {\n  return ()\n}\ninternal clause State.put fn p(e.0: cev, x.1: tobj) -> unit {\n  return ()\n}\n";
    insta::assert_snapshot!(function(&boxing_text(text), "f"), @"
    fn f(n.0: int) -> unit {
      let w.1: evv = prim evv_get()
      let n.2: tobj = box n.0
      let e.3: ev lin = evidence State(n.2, w.1) [&g, &p]
      let u.4: unit = drop e.3
      return ()
    }
    ");
}

#[test]
fn a_prim_result_is_rebound_to_its_row_repr() {
    // `yielding` の結果は `int` なので、`tobj` の変数で受けるなら `int` の新しい変数で受けて `box` する
    let text = "entry f\nfn f() -> tobj {\n  let y.0: tobj = prim yielding()\n  return y.0\n}\n";
    insta::assert_snapshot!(function(&boxing_text(text), "f"), @"
    fn f() -> tobj {
      let y.0: int = prim yielding()
      let y.1: tobj = box y.0
      return y.1
    }
    ");
}

#[test]
fn a_clause_call_uses_the_reprs_of_its_operation() {
    // `put` の `int` の引数へ `tobj` の n.2 を `unbox` して渡す。`get` の結果は末尾の位置でも操作の `int` で受け直し、
    // `box` して返す
    let text = "effect Counter { get(unit) -> int, put(int) -> unit }\nentry f\nfn f(n.2: tobj) -> tobj {\n  let u.3: unit = clause Counter.put(n.2)\n  let m.5: tobj = clause Counter.get(())\n  return m.5\n}\n";
    insta::assert_snapshot!(function(&boxing_text(text), "f"), @"
    fn f(n.0: tobj) -> tobj {
      let n.1: int = unbox n.0
      let u.2: unit = clause Counter.put(n.1)
      let m.3: int = clause Counter.get(())
      let m.4: tobj = box m.3
      return m.4
    }
    ");
}

#[test]
fn a_clause_function_takes_the_reprs_of_its_operation() {
    // 引数 n は `put` の `int` になり、エントリで元の `tobj` の変数を `box` で定義する。`ret` は `unit` になる
    let text = "effect Counter { get(unit) -> int, put(int) -> unit }\nentry main\nfn main() -> unit {\n  let w.0: evv = prim evv_get()\n  let e.1: ev lin = evidence Counter(0, w.0) [&h, &g]\n  return ()\n}\ninternal yields clause Counter.put fn g(e.0: cev, n.1: tobj) -> tobj {\n  return ()\n}\ninternal clause Counter.get fn h(e.0: cev, u.1: unit) -> int {\n  return 0\n}\n";
    let shown = boxing_text(text);
    insta::assert_snapshot!(function(&shown, "g"), @"
    internal yields clause Counter.put fn g(e.0: cev, n.1: int) -> unit {
      let n.2: tobj = box n.1
      return ()
    }
    ");
    insta::assert_snapshot!(function(&shown, "main"), @"
    fn main() -> unit {
      let w.0: evv = prim evv_get()
      let b.1: tobj = box 0
      let e.2: ev lin = evidence Counter(b.1, w.0) [&h, &g]
      return ()
    }
    ");
}

#[test]
fn a_clause_function_keeps_its_captures_uniform() {
    // `int` の捕獲は `tobj` で受けてエントリで `unbox` し、`closure` は捕獲を `box` して渡す。evidence と `get` の引数と
    // `ret` はすでに操作の表と合っている
    let text = "effect Counter { get(unit) -> int, put(int) -> unit }\nentry main\nfn main(k.0: int) -> unit {\n  let w.1: evv = prim evv_get()\n  let e.2: ev lin = evidence Counter((), w.1) [closure g(k.0), &p]\n  return ()\n}\ninternal yields clause Counter.get fn g(k.0: int, e.1: cev, u.2: unit) -> int {\n  return k.0\n}\ninternal clause Counter.put fn p(e.0: cev, n.1: int) -> unit {\n  return ()\n}\n";
    let shown = boxing_text(text);
    insta::assert_snapshot!(function(&shown, "g"), @"
    internal yields clause Counter.get fn g(k.0: tobj, e.1: cev, u.2: unit) -> int {
      let k.3: int = unbox k.0
      return k.3
    }
    ");
    insta::assert_snapshot!(function(&shown, "main"), @"
    fn main(k.0: int) -> unit {
      let w.1: evv = prim evv_get()
      let k.2: tobj = box k.0
      let e.3: ev lin = evidence Counter((), w.1) [closure g(k.2), &p]
      return ()
    }
    ");
}

#[test]
fn a_never_clause_call_is_not_rebound() {
    // `never` の操作の節の呼び出しは戻らないので、`int` の束縛を受け直さず、`return` にも変換を入れない
    let text = "effect Fail { never fail(tobj) -> never }\nentry f\nyields fn f(s.2: obj) -> int {\n  let r.3: int = clause Fail.fail(s.2)\n  return r.3\n}\n";
    insta::assert_snapshot!(function(&boxing_text(text), "f"), @"
    yields fn f(s.0: obj) -> int {
      let r.1: int = clause Fail.fail(s.0)
      return r.1
    }
    ");
}

#[test]
fn the_uses_of_a_never_clause_binder_are_converted() {
    // `int`の束縛を`tobj`の位置 (一様な`apply`の引数と`tobj`の`ret`の`return`) へ渡すときは、ほかの変数と同じく`box`する
    // (docs/spec/lir.mdの「`never` の操作」)
    let text = "effect Fail { never fail(tobj) -> never }\nentry f\nyields fn f(s.2: obj, k.3: tobj) -> tobj {\n  let r.4: int = clause Fail.fail(s.2)\n  let t.5: tobj = apply k.3(r.4)\n  return t.5\n}\nyields fn g(s.2: obj) -> tobj {\n  let r.3: int = clause Fail.fail(s.2)\n  return r.3\n}\n";
    let shown = boxing_text(text);
    insta::assert_snapshot!(function(&shown, "f"), @"
    yields fn f(s.0: obj, k.1: tobj) -> tobj {
      let r.2: int = clause Fail.fail(s.0)
      let r.3: tobj = box r.2
      let t.4: tobj = apply k.1(r.3)
      return t.4
    }
    ");
    insta::assert_snapshot!(function(&shown, "g"), @"
    yields fn g(s.0: obj) -> tobj {
      let r.1: int = clause Fail.fail(s.0)
      let r.2: tobj = box r.1
      return r.2
    }
    ");
}

#[test]
fn the_result_of_exit_is_converted_where_it_is_used() {
    // 戻らないexternの`int`の束縛は受け直さないが、`tobj`を返す`return`へは、ほかの変数と同じく`box`して渡す
    let text = "entry f\nfn f(n.0: int) -> tobj {\n  let t.1: int = extern std.Prelude.exit(n.0)\n  return t.1\n}\n";
    insta::assert_snapshot!(function(&boxing_text(text), "f"), @"
    fn f(n.0: int) -> tobj {
      let t.1: int = extern std.Prelude.exit(n.0)
      let t.2: tobj = box t.1
      return t.2
    }
    ");
}

#[test]
fn a_clause_function_unboxes_its_return_to_a_scalar_operation_result() {
    // `Counter.get` の結果は `int` なので、節の関数の `ret` を `int` にし、`tobj` の値を返す `return` の前で `unbox` する
    let text = "effect Counter { get(unit) -> int, put(int) -> unit }\nentry main\nfn main() -> unit {\n  let w.0: evv = prim evv_get()\n  let e.1: ev lin = evidence Counter((), w.0) [&g, &p]\n  return ()\n}\ninternal yields clause Counter.get fn g(e.0: cev, u.1: unit) -> tobj {\n  let s.2: tobj = prim ev_take_state(e.0)\n  return s.2\n}\ninternal clause Counter.put fn p(e.0: cev, n.1: int) -> unit {\n  return ()\n}\n";
    insta::assert_snapshot!(function(&boxing_text(text), "g"), @"
    internal yields clause Counter.get fn g(e.0: cev, u.1: unit) -> int {
      let s.2: tobj = prim ev_take_state(e.0)
      let s.3: int = unbox s.2
      return s.3
    }
    ");
}

#[test]
fn a_never_clause_function_returns_obj() {
    // `never` の操作の節のエントリはダミーの物体を返すので、`ret` は `obj` になる
    let text = "effect Fail { never fail(tobj) -> never }\nentry main\nfn main() -> unit {\n  let w.0: evv = prim evv_get()\n  let e.1: ev lin = evidence Fail((), w.0) [&g]\n  return ()\n}\ninternal yields clause Fail.fail fn g(e.0: cev, s.1: tobj) -> tobj {\n  let d.2: obj = prim dummy()\n  return d.2\n}\n";
    insta::assert_snapshot!(function(&boxing_text(text), "g"), @"
    internal yields clause Fail.fail fn g(e.0: cev, s.1: tobj) -> obj {
      let d.2: obj = prim dummy()
      return d.2
    }
    ");
}

/// case のフィールド `y` を、後の2つの枝で使う関数。`b3` は `tobj` の位置 (`con`) で、`b4` は `int` の位置
/// (`extern`) で使う。`both` が真なら、`b3` も `int` の位置で使う。
fn case_field_in_branches(both: bool) -> String {
    let b3 = if both {
        "  let s.3: int = extern \"core.Prelude.Num Int.+\"(y.2, 2)\n  let u.6: tobj = con Option #1(s.3)\n  return u.6\n"
    } else {
        "  let u.6: tobj = con Option #1(y.2)\n  return u.6\n"
    };
    format!(
        "\
layout core.Prelude.Bool {{ False, True }}
layout Option {{ None, Some(tobj) }}
entry f
fn f(o.0: tobj, c.1: enum) -> tobj {{
  switch o.0 Option {{ #0 -> b1, #1(y.2: int) -> b2 }}
b1:
  return #0
b2:
  switch c.1 core.Prelude.Bool {{ #0 -> b3, #1 -> b4 }}
b3:
{b3}b4:
  let t.4: int = extern \"core.Prelude.Num Int.+\"(y.2, 1)
  let v.5: tobj = con Option #1(t.4)
  return v.5
}}
"
    )
}

#[test]
fn a_case_field_is_unboxed_in_the_one_branch_that_uses_it_as_a_scalar() {
    // `y` を `int` で使うのは `b4` だけなので、`unbox` は case の行き先の `b2` でなく `b4` の先頭に置く。`b3` は
    // `tobj` のままのフィールドを渡す。`b3` を通る実行は `unbox` を踏まない (docs/spec/lir.md の「box の挿入」)
    insta::assert_snapshot!(function(&boxing_text(&case_field_in_branches(false)), "f"), @r#"
    fn f(o.0: tobj, c.1: enum) -> tobj {
      switch o.0 Option { #0 -> b1, #1(y.2: tobj) -> b2 }
    b1:
      return #0
    b2:
      switch c.1 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b3:
      let u.3: tobj = con Option #1(y.2)
      return u.3
    b4:
      let y.4: int = unbox y.2
      let t.5: int = extern "core.Prelude.Num Int.+"(y.4, 1)
      let t.6: tobj = box t.5
      let v.7: tobj = con Option #1(t.6)
      return v.7
    }
    "#);
}

#[test]
fn a_case_field_used_as_a_scalar_in_two_branches_is_unboxed_at_their_common_dominator() {
    // `b3` と `b4` の共通の支配者で最も近いのは `b2` なので、`unbox` は `b2` の先頭に1つだけ置く
    insta::assert_snapshot!(function(&boxing_text(&case_field_in_branches(true)), "f"), @r#"
    fn f(o.0: tobj, c.1: enum) -> tobj {
      switch o.0 Option { #0 -> b1, #1(y.2: tobj) -> b2 }
    b1:
      return #0
    b2:
      let y.3: int = unbox y.2
      switch c.1 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b3:
      let s.4: int = extern "core.Prelude.Num Int.+"(y.3, 2)
      let s.5: tobj = box s.4
      let u.6: tobj = con Option #1(s.5)
      return u.6
    b4:
      let t.7: int = extern "core.Prelude.Num Int.+"(y.3, 1)
      let t.8: tobj = box t.7
      let v.9: tobj = con Option #1(t.8)
      return v.9
    }
    "#);
}

#[test]
fn a_case_field_never_used_as_a_scalar_is_not_unboxed() {
    let text = "\
layout Option { None, Some(tobj) }
entry f
fn f(o.0: tobj) -> tobj {
  switch o.0 Option { #0 -> b1, #1(y.1: int) -> b2 }
b1:
  return #0
b2:
  let u.2: tobj = con Option #1(y.1)
  return u.2
}
";
    insta::assert_snapshot!(function(&boxing_text(text), "f"), @"
    fn f(o.0: tobj) -> tobj {
      switch o.0 Option { #0 -> b1, #1(y.1: tobj) -> b2 }
    b1:
      return #0
    b2:
      let u.2: tobj = con Option #1(y.1)
      return u.2
    }
    ");
}

/// case のフィールド `y` を、`b3` の下の枝で使う関数。`b5` と `b6` は合流の `b7` へ jump する。`arg5` は `b5` が
/// `b7` に渡す値である。`b7` は `int` の引数 `t` を受け、`join` を足して返す。
fn case_field_before_a_join(arg5: &str, join: &str) -> String {
    format!(
        "\
layout core.Prelude.Bool {{ False, True }}
layout Option {{ None, Some(tobj) }}
entry f
fn f(o.0: tobj, c.1: enum, d.2: enum) -> int {{
  switch o.0 Option {{ #0 -> b1, #1(y.3: int) -> b2 }}
b1:
  return 0
b2:
  switch c.1 core.Prelude.Bool {{ #0 -> b3, #1 -> b4 }}
b3:
  switch d.2 core.Prelude.Bool {{ #0 -> b5, #1 -> b6 }}
b4:
  return 1
b5:
  jump b7({arg5})
b6:
  jump b7(2)
b7(t.4: int):
  let r.5: int = extern \"core.Prelude.Num Int.+\"(t.4, {join})
  return r.5
}}
"
    )
}

#[test]
fn a_case_field_used_after_a_join_is_unboxed_before_the_join() {
    // `y` を使う所は合流の `b7` だけである。`b7` に置くと、借りた `tobj` のフィールドが jump の行き先で生きるので、
    // Perceus が `b5` と `b6` で所有を取る (`dup`)。そのため、行き先から switch の辺だけで届く最も深い所、`b3` に置く
    // (docs/spec/lir.md の「box の挿入」)
    insta::assert_snapshot!(function(&boxing_text(&case_field_before_a_join("1", "y.3")), "f"), @r#"
    fn f(o.0: tobj, c.1: enum, d.2: enum) -> int {
      switch o.0 Option { #0 -> b1, #1(y.3: tobj) -> b2 }
    b1:
      return 0
    b2:
      switch c.1 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b3:
      let y.4: int = unbox y.3
      switch d.2 core.Prelude.Bool { #0 -> b5, #1 -> b6 }
    b4:
      return 1
    b5:
      jump b7(1)
    b6:
      jump b7(2)
    b7(t.5: int):
      let r.6: int = extern "core.Prelude.Num Int.+"(t.5, y.4)
      return r.6
    }
    "#);
}

#[test]
fn a_case_field_passed_as_a_jump_argument_is_unboxed_in_the_jumping_block() {
    // jump の実引数は、jump するブロックでの使いである。`b5` は合流の前なので、そこに置く
    let text = case_field_before_a_join("y.3", "1");
    insta::assert_snapshot!(function(&boxing_text(&text), "f"), @r#"
    fn f(o.0: tobj, c.1: enum, d.2: enum) -> int {
      switch o.0 Option { #0 -> b1, #1(y.3: tobj) -> b2 }
    b1:
      return 0
    b2:
      switch c.1 core.Prelude.Bool { #0 -> b3, #1 -> b4 }
    b3:
      switch d.2 core.Prelude.Bool { #0 -> b5, #1 -> b6 }
    b4:
      return 1
    b5:
      let y.4: int = unbox y.3
      jump b7(y.4)
    b6:
      jump b7(2)
    b7(t.5: int):
      let r.6: int = extern "core.Prelude.Num Int.+"(t.5, 1)
      return r.6
    }
    "#);
}

#[test]
fn boxing_converts_extern_tobj_boundaries() {
    // 型変数の位置の引数と結果は `tobj` である。`int` の結果は受け直して `unbox` し、`int` の引数は `box` する
    // (docs/spec/lir.md の「box の挿入」)
    let text = "\
entry read
fn read(a.0: obj, i.1: int) -> int {
  let x.2: int = extern std.Array.get(a.0, i.1)
  return x.2
}
fn fill(n.0: int, v.1: int) -> obj {
  let a.2: obj = extern std.Array.make(n.0, v.1)
  return a.2
}
";
    let shown = boxing_text(text);
    insta::assert_snapshot!(function(&shown, "read"), @"
    fn read(a.0: obj, i.1: int) -> int {
      let x.2: tobj = extern std.Array.get(a.0, i.1)
      let x.3: int = unbox x.2
      return x.3
    }
    ");
    insta::assert_snapshot!(function(&shown, "fill"), @"
    fn fill(n.0: int, v.1: int) -> obj {
      let v.2: tobj = box v.1
      let a.3: obj = extern std.Array.make(n.0, v.2)
      return a.3
    }
    ");
}

// 構造体

#[test]
fn a_struct_passed_to_a_uniform_position_is_boxed() {
    // 構造体は箱を要する Repr として、一様な位置 (`apply` の引数と結果、`tobj` のフィールド) との間で変換する。
    // 箱の束縛は `obj` で、`tobj` の位置へ命令なしで渡る。受け直した構造体を `tobj` の位置へ渡すときは、`box` せずに
    // 元の箱を渡す。足す変数は元の変数の印を写す
    // (docs/spec/lir.md の「box の挿入」)
    let text = "\
layout (,) { (,)(tobj, tobj) }
layout Option { None, Some(tobj) }
layout P { P(tobj, tobj) }
entry f
fn f(c.0: tobj, v.1: P{int, obj lin} lin) -> obj lin {
  let r.2: P{int, obj lin} lin = apply c.0(v.1)
  let o.3: tobj lin = con Option #1(r.2)
  let p.4: obj lin = con (,) #0(o.3, r.2)
  return p.4
}
";
    insta::assert_snapshot!(boxing_text(text), @"
    layout (,) { (,)(tobj, tobj) }
    layout Option { None, Some(tobj) }
    layout P { P(tobj, tobj) }
    entry f
    fn f(c.0: tobj, v.1: P{int, obj lin} lin) -> obj lin {
      let v.2: obj lin = box v.1
      let r.3: tobj lin = apply c.0(v.2)
      let r.4: P{int, obj lin} lin = unbox r.3
      let o.5: tobj lin = con Option #1(r.3)
      let p.6: obj lin = con (,) #0(o.5, r.3)
      return p.6
    }
    ");
}

#[test]
fn a_struct_result_of_another_shape_is_converted_through_the_box() {
    // 同じ配置の、葉のReprが違う形で結果を受けるときは、受け取る形の変数を箱に入れ、箱から元の変数を取り出す
    // (docs/spec/lir.mdの「boxの挿入」)
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry f
fn g(x.0: tobj poly, s.1: int) -> (,){tobj poly, int} poly {
  let d.2: (,){tobj poly, int} poly = con (,) #0(x.0, s.1)
  return d.2
}
fn f(n.0: int) -> int {
  let t.1: (,){int, int} poly = call g(n.0, 1)
  unpack t.1 (,) #0(a.2: int, s.3: int)
  let r.4: int = extern \"core.Prelude.Num Int.+\"(a.2, s.3)
  return r.4
}
";
    insta::assert_snapshot!(function(&boxing_text(text), "f"), @r#"
    fn f(n.0: int) -> int {
      let n.1: tobj = box n.0
      let t.2: (,){tobj poly, int} poly = call g(n.1, 1)
      let t.3: obj poly = box t.2
      let t.4: (,){int, int} poly = unbox t.3
      unpack t.4 (,) #0(a.5: int, s.6: int)
      let r.7: int = extern "core.Prelude.Num Int.+"(a.5, s.6)
      return r.7
    }
    "#);
}

#[test]
fn a_converted_struct_result_passes_its_box_on() {
    // 形を変えて受けた結果を一様な位置にも渡すときは、変換に使った箱をそのまま渡し、2つ目の箱を作らない。元の変数の印が
    // `poly`なので、形の葉の`lin`は`poly`として渡り、`unr`のフィールドで受けられる(docs/spec/lir.mdの「box の挿入」)
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry f
fn g(p.0: (,){obj lin, int} poly) -> (,){obj lin, int} poly {
  return p.0
}
fn f(c.0: tobj, p.1: (,){obj lin, int} poly) -> tobj poly {
  let q.2: (,){obj, tobj} poly = call g(p.1)
  let r.3: tobj poly = apply c.0(q.2)
  return r.3
}
";
    insta::assert_snapshot!(function(&boxing_text(text), "f"), @"
    fn f(c.0: tobj, p.1: (,){obj lin, int} poly) -> tobj poly {
      let q.2: (,){obj lin, int} poly = call g(p.1)
      let q.3: obj poly = box q.2
      let q.4: (,){obj, tobj} poly = unbox q.3
      let r.5: tobj poly = apply c.0(q.3)
      return r.5
    }
    ");
}

#[test]
#[should_panic(
    expected = "internal error: the boxing pass cannot pass `q.1` (B{obj, tobj}) to A{obj, int} in `f`"
)]
fn a_struct_result_of_another_layout_is_refused() {
    // フィールドのReprが合っても、箱の配置が違えば別の型の物体である。箱を`B`として読む`unbox`は開いた後の段でも正しい形なので、
    // ここで止めないとどの検査も気づかない(docs/spec/lir.mdの「box の挿入」)
    boxing_text(
        "\
layout A { A(tobj, tobj) }
layout B { B(tobj, tobj) }
entry f
fn g(p.0: A{obj, int}) -> A{obj, int} {
  return p.0
}
fn f(p.0: A{obj, int}) -> B{obj, tobj} {
  let q.1: B{obj, tobj} = call g(p.0)
  return q.1
}
",
    );
}

#[test]
#[should_panic(
    expected = "internal error: the boxing pass cannot pass `q.1` ((,){(,){obj lin, tobj}, int}) to (,){(,){obj lin, int} lin, int} in `f`"
)]
fn a_struct_result_whose_outer_field_drops_the_lin_mark_is_refused() {
    // 内側の葉の印は両方とも`lin`だが、受ける側は外側のフィールドの印が`unr`なので、その葉は`unr`である
    // (docs/spec/lir.mdの「構造体の形」)
    boxing_text(
        "\
layout (,) { (,)(tobj, tobj) }
entry f
fn g(p.0: (,){(,){obj lin, int} lin, int} lin) -> (,){(,){obj lin, int} lin, int} lin {
  return p.0
}
fn f(p.0: (,){(,){obj lin, int} lin, int} lin) -> (,){(,){obj lin, tobj}, int} lin {
  let q.1: (,){(,){obj lin, tobj}, int} lin = call g(p.0)
  return q.1
}
",
    );
}

#[test]
#[should_panic(
    expected = "internal error: the boxing pass cannot pass `q.1` ((,){float, tobj}) to (,){int, tobj} in `f`"
)]
fn a_struct_result_whose_field_does_not_convert_is_refused() {
    // 箱の`tobj`のフィールドには`Int`の箱が入っていて、`float`としては読めない。開いた後の`con`と`unbox`は正しい形なので、
    // ここで止めないとどの検査も気づかない(docs/spec/lir.mdの「box の挿入」)
    boxing_text(
        "\
layout (,) { (,)(tobj, tobj) }
entry f
fn g(p.0: (,){int, tobj}) -> (,){int, tobj} {
  return p.0
}
fn f(p.0: (,){int, tobj}) -> (,){float, tobj} {
  let q.1: (,){float, tobj} = call g(p.0)
  return q.1
}
",
    );
}

#[test]
#[should_panic(
    expected = "internal error: the boxing pass cannot pass `q.1` ((,){(,){float, tobj}, int}) to (,){(,){int, tobj}, int} in `f`"
)]
fn a_struct_result_whose_nested_field_does_not_convert_is_refused() {
    // 外側のフィールドはどちらも構造体で、内側のフィールドだけが変換できない(docs/spec/lir.mdの「box の挿入」)
    boxing_text(
        "\
layout (,) { (,)(tobj, tobj) }
entry f
fn g(p.0: (,){(,){int, tobj}, int}) -> (,){(,){int, tobj}, int} {
  return p.0
}
fn f(p.0: (,){(,){int, tobj}, int}) -> (,){(,){float, tobj}, int} {
  let q.1: (,){(,){float, tobj}, int} = call g(p.0)
  return q.1
}
",
    );
}

#[test]
#[should_panic(
    expected = "internal error: the boxing pass cannot pass `q.1` ((,){obj, tobj}) to (,){obj lin, int} in `f`"
)]
fn a_struct_result_whose_field_drops_the_lin_mark_is_refused() {
    // 変数の印は`lin`で同じだが、最初のフィールドは`lin`を`unr`で受けるので、V2と同じく拒む。変換の要る2番目のフィールドが
    // なければ箱を通らず、開いた後のV2が葉を比べる(docs/spec/lir.mdの「box の挿入」)
    boxing_text(
        "\
layout (,) { (,)(tobj, tobj) }
entry f
fn g(p.0: (,){obj lin, int} lin) -> (,){obj lin, int} lin {
  return p.0
}
fn f(p.0: (,){obj lin, int} lin) -> (,){obj, tobj} lin {
  let q.1: (,){obj, tobj} lin = call g(p.0)
  return q.1
}
",
    );
}

#[test]
fn a_struct_parameter_in_a_uniform_position_is_unboxed_at_entry() {
    // `split` 以降の位置の構造体の引数は、エントリで `unbox` して受け直す。捕獲の位置は型どおりなので、構造体のまま
    // 受ける。`clause` の印の関数は、操作の表が `obj` とする構造体の引数を同じく受け直す
    // (docs/spec/lir.md の「box の挿入」)
    let text = "\
layout P { P(tobj, tobj) }
effect Put { put(obj) -> unit }
entry g
internal uniform from 1 fn g(c.0: P{int, float}, k.1: tobj, s.2: P{int, float}) -> P{int, float} {
  unpack c.0 P #0(a.3: int, b.4: float)
  unpack s.2 P #0(x.5: int, y.6: float)
  let n.7: int = extern \"core.Prelude.Num Int.+\"(a.3, x.5)
  let q.8: P{int, float} = con P #0(n.7, y.6)
  return q.8
}
internal yields clause Put.put fn h(e.0: cev, p.1: P{int, float}) -> unit {
  unpack p.1 P #0(x.2: int, y.3: float)
  return ()
}
fn main() -> unit {
  let w.0: evv = prim evv_get()
  let e.1: ev lin = evidence Put((), w.0) [&h]
  return ()
}
";
    let shown = boxing_text(text);
    insta::assert_snapshot!(function(&shown, "g"), @r#"
    internal uniform from 1 fn g(c.0: P{int, float}, k.1: tobj, s.2: tobj) -> tobj {
      let s.3: P{int, float} = unbox s.2
      unpack c.0 P #0(a.4: int, b.5: float)
      unpack s.3 P #0(x.6: int, y.7: float)
      let n.8: int = extern "core.Prelude.Num Int.+"(a.4, x.6)
      let q.9: P{int, float} = con P #0(n.8, y.7)
      let q.10: obj = box q.9
      return q.10
    }
    "#);
    insta::assert_snapshot!(function(&shown, "h"), @"
    internal yields clause Put.put fn h(e.0: cev, p.1: obj) -> unit {
      let p.2: P{int, float} = unbox p.1
      unpack p.2 P #0(x.3: int, y.4: float)
      return ()
    }
    ");
}

#[test]
fn a_struct_bound_to_a_par_is_unboxed_from_its_obj_pair() {
    // `par`の組は実行系が作る`obj`の箱なので、構造体の束縛は受け直しの`unbox`が取り出す。`obj`の束縛は変換しない
    // (docs/spec/lir.mdの「boxの挿入」)
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry f
fn f(a.0: tobj, b.1: tobj) -> float {
  let t.2: (,){float, int} = par (,) #0(a.0, b.1)
  unpack t.2 (,) #0(x.3: float, y.4: int)
  return x.3
}
fn g(a.0: tobj, b.1: tobj) -> obj {
  let t.2: obj = par (,) #0(a.0, b.1)
  return t.2
}
";
    insta::assert_snapshot!(boxing_text(text), @"
    layout (,) { (,)(tobj, tobj) }
    entry f
    fn f(a.0: tobj, b.1: tobj) -> float {
      let t.2: obj = par (,) #0(a.0, b.1)
      let t.3: (,){float, int} = unbox t.2
      unpack t.3 (,) #0(x.4: float, y.5: int)
      return x.4
    }
    fn g(a.0: tobj, b.1: tobj) -> obj {
      let t.2: obj = par (,) #0(a.0, b.1)
      return t.2
    }
    ");
}
