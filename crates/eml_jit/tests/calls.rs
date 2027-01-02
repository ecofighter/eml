//! 直接の呼び出し、複数の値を返す呼び出し、末尾呼び出しと、呼び出しの後の巻き戻しの確かめ
//! (docs/spec/native.md の「関数の形」、docs/spec/native.md の「巻き戻しの地点」)。JITしたコードにエントリのstubを通して
//! 入るので、Miriでは流さない。
#![cfg(not(miri))]
use eml_jit::Arg;
use eml_runtime::CompileMode;

use eml_cabi::Linked;
use eml_io::Clock;
use eml_runtime::image::Options;

use crate::common::native::{agree, call, clif, machine, native, options, program};

const MAIN: &str = "fn entry$main() -> unit {\n  return ()\n}\n";

#[test]
fn a_direct_call_returns_its_result() {
    let text = "\
entry entry$main
fn show(n.0: int) -> obj {
  let s.1: obj = extern \"core.Prelude.Show Int.show\"(n.0)
  return s.1
}
fn entry$main() -> unit {
  let s.0: obj = call show(7)
  let u.1: unit = extern std.Prelude.println(s.0)
  let t.2: obj = call show(-12)
  let v.3: unit = extern std.Prelude.println(t.2)
  return v.3
}
";
    agree(text);
    assert_eq!(native(text), ("7\n-12\n".to_string(), Ok(None)));
    let text = format!(
        "entry entry$main\n{MAIN}\
         fn id(x.0: int) -> int {{\n  return x.0\n}}\n\
         fn f(x.0: int) -> int {{\n  let y.1: int = call id(x.0)\n  let z.2: int = call id(y.1)\n  return z.2\n}}\n"
    );
    for n in [0, -3, i64::MAX] {
        assert_eq!(call(&text, "f", &[Arg::I64(n)]), [Arg::I64(n)]);
    }
}

#[test]
fn many_values_come_back() {
    // 呼んだ側は、呼び出しの結果の葉をすべて、値の順に束縛する
    let text = "\
entry entry$main
fn two(a.0: int, b.1: int) -> (obj, int, obj) {
  let s.2: obj = extern \"core.Prelude.Show Int.show\"(a.0)
  let t.3: obj = extern \"core.Prelude.Show Int.show\"(b.1)
  return (t.3, a.0, s.2)
}
fn entry$main() -> unit {
  let (x.0: obj, n.1: int, y.2: obj) = call two(1, 2)
  let u.3: unit = extern std.Prelude.println(x.0)
  let z.4: obj = extern \"core.Prelude.Show Int.show\"(n.1)
  let v.5: unit = extern std.Prelude.println(z.4)
  let w.6: unit = extern std.Prelude.println(y.2)
  return w.6
}
";
    agree(text);
    assert_eq!(native(text), ("2\n1\n1\n".to_string(), Ok(None)));
    let text = format!(
        "entry entry$main\n{MAIN}\
         fn g(a.0: int) -> (enum, int, tobj) {{\n  return (#2, a.0, #3)\n}}\n\
         fn f(a.0: int) -> (int, tobj, enum) {{\n  \
         let (e.1: enum, b.2: int, t.3: tobj) = call g(a.0)\n  return (b.2, t.3, e.1)\n}}\n"
    );
    assert_eq!(
        call(&text, "f", &[Arg::I64(9)]),
        [Arg::I64(9), Arg::I64((3 << 1) | 1), Arg::I64(2)]
    );
}

#[test]
fn a_tail_call_to_a_callee_with_more_stack_arguments() {
    // 呼ぶ先は呼ぶ側より多くの引数をスタックで受けるので、末尾呼び出しは呼ぶ側の引数の領域を広げる
    let params: Vec<String> = (0..12).map(|i| format!("p.{i}: int")).collect();
    let text = format!(
        "entry entry$main\n{MAIN}\
         fn g({}) -> (int, int, int, int) {{\n  return (p.0, p.6, p.10, p.11)\n}}\n\
         fn f(a.0: int, b.1: int) -> (int, int, int, int) {{\n  \
         tail call g(a.0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, b.1)\n}}\n",
        params.join(", ")
    );
    assert_eq!(
        call(&text, "f", &[Arg::I64(-1), Arg::I64(i64::MIN)]),
        [Arg::I64(-1), Arg::I64(6), Arg::I64(10), Arg::I64(i64::MIN)]
    );
}

#[test]
fn a_self_tail_call_runs_in_constant_stack() {
    // 10^6回の自分への末尾呼び出し。workerのスタックは8 MiBで、`stack_limit`より上には5 MiBしかないので、フレームが
    // 積み重なれば数十万回で深さの上限に当たる
    let text = format!(
        "layout core.Prelude.Bool {{ False, True }}\n\
         entry entry$main\n\
         {MAIN}\
         fn count(n.0: int, acc.1: int) -> int {{\n  \
         let z.2: enum = extern \"core.Prelude.Eq Int.==\"(n.0, 0)\n  \
         switch z.2 core.Prelude.Bool {{ #0 -> b1, #1 -> b2 }}\n\
         b1:\n  \
         let m.3: int = extern \"core.Prelude.Num Int.-\"(n.0, 1)\n  \
         let a.4: int = extern \"core.Prelude.Num Int.+\"(acc.1, 2)\n  \
         tail call count(m.3, a.4)\n\
         b2:\n  \
         return acc.1\n}}\n"
    );
    let mut m = machine();
    m.load(&program(&text), &Linked::default())
        .unwrap_or_else(|error| panic!("{error:?}"));
    let options = Options {
        stack: 8 << 20,
        ..options()
    };
    assert_eq!(
        // SAFETY: R-5: `count`はエフェクトを使わず、`int`の引数に前提はない
        unsafe { m.call("count", &[Arg::I64(1_000_000), Arg::I64(0)], options) }
            .unwrap_or_else(|error| panic!("{error}")),
        [Arg::I64(2_000_000)]
    );
    m.close();
}

#[test]
fn float_parameters_and_results() {
    let text = format!(
        "entry entry$main\n{MAIN}\
         fn g(x.0: float, n.1: int, y.2: float) -> (float, int, float) {{\n  return (y.2, n.1, x.0)\n}}\n\
         fn h(x.0: float, y.1: float) -> float {{\n  \
         let z.2: float = extern \"core.Prelude.Div Float.%\"(x.0, y.1)\n  return z.2\n}}\n\
         fn f(x.0: float, y.1: float) -> (float, int, float, float) {{\n  \
         let (a.2: float, n.3: int, b.4: float) = call g(x.0, 5, y.1)\n  \
         let c.5: float = call h(a.2, b.4)\n  \
         tail call k(a.2, n.3, b.4, c.5)\n}}\n\
         fn k(a.0: float, n.1: int, b.2: float, c.3: float) -> (float, int, float, float) {{\n  \
         return (a.0, n.1, b.2, c.3)\n}}\n"
    );
    assert_eq!(
        call(&text, "f", &[Arg::F64(2.0), Arg::F64(7.5)]),
        [Arg::F64(7.5), Arg::I64(5), Arg::F64(2.0), Arg::F64(1.5)]
    );
}

#[test]
fn an_exit_in_a_callee_unwinds_the_caller() {
    // 呼んだ側は表示した文字列`s.0`と`t.1`を持ち、3つ目の`m.2`を渡して呼ぶ。呼ばれた側は`m.2`を消費してから
    // `exit`する。呼び出しの後の確かめが後始末へ進み、`s.0`と`t.1`だけを手放す。漏れても二重に手放しても
    // censusかヒープが誤りにする
    let text = "\
entry entry$main
fn stop(m.0: obj) -> unit {
  let u.1: unit = extern std.Prelude.println(m.0)
  let z.2: unit = extern std.Prelude.exit(5)
  return z.2
}
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(1)
  let t.1: obj = extern \"core.Prelude.Show Int.show\"(2)
  let m.2: obj = extern \"core.Prelude.Show Int.show\"(3)
  let z.3: unit = call stop(m.2)
  let u.4: unit = extern std.Prelude.println(s.0)
  let v.5: unit = extern std.Prelude.println(t.1)
  return v.5
}
";
    agree(text);
    assert_eq!(native(text), ("3\n".to_string(), Ok(Some(5))));
}

#[test]
fn an_exit_in_a_callee_releases_a_value_held_twice() {
    // 呼んだ側は`s.0`を参照2つで持って呼ぶ。呼び出しの後の後始末はそれを2回手放す。1回足りなければcensusが漏れを
    // 見つける。1回多ければ、速いモードのネイティブでは解放した物体の使用で、ヒープは誤りにしない。`agree`の検査モードの
    // ネイティブのrunが確かめるのは、LIRの参照の釣り合いである
    let text = "\
entry entry$main
fn stop(m.0: obj) -> unit {
  let u.1: unit = extern std.Prelude.println(m.0)
  let z.2: unit = extern std.Prelude.exit(5)
  return z.2
}
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(1)
  dup s.0
  let m.1: obj = extern \"core.Prelude.Show Int.show\"(3)
  let z.2: unit = call stop(m.1)
  let u.3: unit = extern std.Prelude.println(s.0)
  let v.4: unit = extern std.Prelude.println(s.0)
  return v.4
}
";
    agree(text);
    assert_eq!(native(text), ("3\n".to_string(), Ok(Some(5))));
}

#[test]
fn an_exit_in_a_callee_that_borrows_an_argument() {
    // `look`は`s.0`を借りるだけなので、呼んだ側は呼び出しの後も`s.0`を持ち、後始末がそれを手放す
    let text = "\
entry entry$main
fn look(borrowed s.0: obj) -> unit {
  let q.1: obj = extern \"core.Prelude.Show String.show\"(s.0)
  let u.2: unit = extern std.Prelude.println(q.1)
  let z.3: unit = extern std.Prelude.exit(7)
  return z.3
}
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(4)
  let z.1: unit = call look(s.0)
  let u.2: unit = extern std.Prelude.println(s.0)
  return u.2
}
";
    agree(text);
    assert_eq!(native(text), ("\"4\"\n".to_string(), Ok(Some(7))));
}

#[test]
fn an_exit_below_a_tail_call() {
    // `middle`は`stop`を末尾で呼ぶので、その後に確かめはない。`stop`が戻ると、`middle`の呼び手の`entry$main`が
    // 中断を見て、自分の持つ`s.0`を手放す
    let text = "\
entry entry$main
fn stop(n.0: int) -> unit {
  let z.1: unit = extern std.Prelude.exit(n.0)
  return z.1
}
fn middle(n.0: int) -> unit {
  tail call stop(n.0)
}
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(1)
  let z.1: unit = call middle(8)
  let u.2: unit = extern std.Prelude.println(s.0)
  return u.2
}
";
    agree(text);
    assert_eq!(native(text), (String::new(), Ok(Some(8))));
}

#[test]
fn an_exit_two_frames_down() {
    // 中断は2つのフレームを抜け、どちらのフレームも自分の持つ文字列を手放す
    let text = "\
entry entry$main
fn stop(n.0: int) -> unit {
  let z.1: unit = extern std.Prelude.exit(n.0)
  return z.1
}
fn middle(n.0: int) -> unit {
  let s.1: obj = extern \"core.Prelude.Show Int.show\"(n.0)
  let z.2: unit = call stop(n.0)
  let u.3: unit = extern std.Prelude.println(s.1)
  return u.3
}
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(1)
  let u.1: unit = extern std.Prelude.println(s.0)
  let t.2: obj = extern \"core.Prelude.Show Int.show\"(2)
  let z.3: unit = call middle(6)
  let v.4: unit = extern std.Prelude.println(t.2)
  return v.4
}
";
    agree(text);
    assert_eq!(native(text), ("1\n".to_string(), Ok(Some(6))));
}

/// 直接の呼び出しを持つ関数。
const CALLER: &str = "\
fn f(s.0: obj, n.1: int) -> unit {
  let m.2: int = call g(n.1)
  tail call h(s.0, m.2)
}
fn g(n.0: int) -> int {
  return n.0
}
fn h(s.0: obj, n.1: int) -> unit {
  let u.2: unit = extern std.Prelude.println(s.0)
  return u.2
}
";

#[test]
fn a_function_with_calls_has_the_same_code_in_two_programs() {
    // 2つ目のプログラムでは、呼ぶ先の宣言の番号がほかの関数10個の分だけずれる。コードは呼ぶ先を記号で名指すので、
    // CLIFの文は変わらない
    let alone = format!("entry entry$main\n{MAIN}{CALLER}");
    let others: String = (0..10)
        .map(|i| {
            format!("fn k{i}(n.0: int) -> int {{\n  let m.1: int = call g(n.0)\n  return m.1\n}}\n")
        })
        .collect();
    let after = format!("entry entry$main\n{MAIN}{others}{CALLER}");
    assert_eq!(clif(&alone, "f"), clif(&after, "f"));
}

/// `make`が返すクロージャは、`first3`に1つめの引数だけを渡したものである。`apply &make(a, b)`の余る引数`b`を受けた
/// クロージャは、まだ3つめの引数を待つ (docs/spec/core-ir.mdのeval/apply)。
#[test]
fn a_returned_function_can_still_wait_for_more_arguments() {
    let text = "\
entry main
fn main() -> unit {
  let a.0: tobj = box 5
  let b.1: tobj = box 6
  let r.2: tobj = apply &make(a.0, b.1)
  let c.3: tobj = box 7
  let q.4: tobj = apply r.2(c.3)
  let s.5: int = unbox q.4
  decref q.4
  let t.6: obj = extern \"core.Prelude.Show Int.show\"(s.5)
  let u.7: unit = extern std.Prelude.println(t.6)
  return u.7
}
fn first3(a.0: tobj, b.1: tobj, c.2: tobj) -> tobj {
  decref b.1
  decref c.2
  return a.0
}
fn make(x.0: tobj) -> tobj {
  let c.1: tobj = closure first3(x.0)
  return c.1
}
";
    assert_eq!(
        crate::common::native::run_lir(text),
        ("5\n".to_string(), Ok(()))
    );
}

/// `first`は2つの引数のうち最初のものを返す。
const FIRST: &str = "\
fn first(a.0: tobj, b.1: tobj) -> tobj {
  decref b.1
  return a.0
}
";

/// `make`は`first`に1つめの引数だけを渡したクロージャを返す。
const MAKE: &str = "\
fn make(x.0: tobj) -> tobj {
  let c.1: tobj = closure first(x.0)
  return c.1
}
";

#[test]
fn a_function_value_is_applied_like_a_closure_without_arguments() {
    // 変数に入った関数の値で、等しい、足りない、余るの3つの場合を確かめる (docs/spec/core-ir.mdのeval/apply)
    let text = format!(
        "\
entry main
fn main() -> unit {{
  tail call each(&first, &make)
}}
fn each(f.0: tobj, m.1: tobj) -> unit {{
  let a.2: tobj = box 10
  let d.3: tobj = apply f.0(a.2)
  let b.4: tobj = box 20
  let q.5: tobj = apply d.3(b.4)
  let r.6: int = unbox q.5
  decref q.5
  let s.7: obj = extern \"core.Prelude.Show Int.show\"(r.6)
  let t.8: unit = extern std.Prelude.println(s.7)
  let c.9: tobj = box 5
  let e.10: tobj = box 6
  let p.11: tobj = apply m.1(c.9, e.10)
  let r.12: int = unbox p.11
  decref p.11
  let s.13: obj = extern \"core.Prelude.Show Int.show\"(r.12)
  let t.14: unit = extern std.Prelude.println(s.13)
  return t.14
}}
{FIRST}{MAKE}"
    );
    assert_eq!(
        crate::common::native::run_lir(&text),
        ("10\n5\n".to_string(), Ok(()))
    );
}

/// 末尾の位置の`apply`で引数が足りなければ、作ったクロージャを返す。
#[test]
fn a_tail_apply_with_too_few_arguments_returns_a_closure() {
    let text = format!(
        "\
entry main
fn main() -> unit {{
  let a.0: tobj = box 5
  let f.1: tobj = call partial(a.0)
  let b.2: tobj = box 6
  let r.3: tobj = apply f.1(b.2)
  let n.4: int = unbox r.3
  decref r.3
  let s.5: obj = extern \"core.Prelude.Show Int.show\"(n.4)
  let u.6: unit = extern std.Prelude.println(s.5)
  return u.6
}}
fn partial(x.0: tobj) -> tobj {{
  tail apply &first(x.0)
}}
{FIRST}"
    );
    assert_eq!(
        crate::common::native::run_lir(&text),
        ("5\n".to_string(), Ok(()))
    );
}

/// `n`個のconsを作ってから捨てる。consは自分への末尾呼び出しのループで作るので、スタックは伸びず、ヒープだけが伸びる。
fn cons_loop(n: u32) -> String {
    format!(
        "\
layout Bool {{ False, True }}
layout List {{ Nil, Cons(tobj, tobj) }}
entry main
fn main() -> unit {{
  let r.0: unit = call build({n}, #0)
  return r.0
}}
fn build(n.0: int, acc.1: tobj) -> unit {{
  let d.2: enum = extern \"core.Prelude.Eq Int.==\"(n.0, 0)
  switch d.2 Bool {{ #0 -> b1, #1 -> b2 }}
b1:
  let m.3: int = extern \"core.Prelude.Num Int.-\"(n.0, 1)
  let c.4: tobj = con List #1(#0, acc.1)
  tail call build(m.3, c.4)
b2:
  decref acc.1
  return ()
}}
"
    )
}

/// 確保量の上限で、次の安全点で止まる。上限は実行のヒープの最初のページより大きくし、小さいループは同じ上限の中で
/// 終わることも確かめる (docs/spec/object-model.mdの「実行の制御」)。
#[test]
fn a_growing_heap_hits_the_memory_limit() {
    for mode in [CompileMode::Debug, CompileMode::Release] {
        let run = |n: u32| {
            let control = std::sync::Arc::new(eml_heap::Control::new(eml_heap::Limits {
                max_bytes: 4 * 0x1_0000,
                ..eml_heap::Limits::default()
            }));
            let config = eml_runtime::RunConfig::new(Clock::virtual_time())
                .with_mode(mode)
                .with_control(control);
            crate::common::native::execute(&program(&cons_loop(n)), &config).1
        };
        assert!(run(100).is_ok(), "mode = {mode:?}");
        assert_eq!(
            run(1_000_000).unwrap_err().to_string(),
            "the memory limit is exceeded in `build`",
            "mode = {mode:?}"
        );
    }
}

/// 自分への末尾呼び出しは、引数を同時に置き換える。入れ替えても、先に書いた値を後の引数が読まない
/// (docs/spec/native.mdの「関数の形」)。
#[test]
fn a_loop_swaps_its_parameters_each_round() {
    let text = format!(
        "entry entry$main\n{MAIN}\
fn swap(a.0: int, b.1: int, x.2: float, y.3: float, n.4: int) -> (int, int, float, float) {{
  switch n.4 {{ 0 -> b1, 1 -> b2, _ -> b3 }}
b1:
  return (a.0, b.1, x.2, y.3)
b2:
  tail call swap(b.1, a.0, y.3, x.2, 0)
b3:
  let m.5: int = extern \"core.Prelude.Num Int.-\"(n.4, 1)
  tail call swap(b.1, a.0, y.3, x.2, m.5)
}}
"
    );
    let swapped = |n| {
        call(
            &text,
            "swap",
            &[
                Arg::I64(1),
                Arg::I64(2),
                Arg::F64(0.5),
                Arg::F64(1.5),
                Arg::I64(n),
            ],
        )
    };
    let even = [Arg::I64(1), Arg::I64(2), Arg::F64(0.5), Arg::F64(1.5)];
    let odd = [Arg::I64(2), Arg::I64(1), Arg::F64(1.5), Arg::F64(0.5)];
    for (n, expected) in [(0, &even), (1, &odd), (2, &even), (9, &odd)] {
        assert_eq!(&swapped(n)[..], &expected[..], "{n}");
    }
}
