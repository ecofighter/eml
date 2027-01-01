//! 下ろしたコードの`par` (docs/spec/native.mdの「`par`」)。1つのworkerの`par`のテストを、手書きのLIRで
//! ネイティブのコードに流す。右の子がほかのworkerで`job`の`Door`を通って動くテストも置く。`fatal::`には、深さの上限を
//! workerのスタックで起こし、子の誤りの規則 (docs/spec/stdlib.mdの「`std.Par`」) をネイティブのコードの値で確かめる
//! テストもある。JITしたコードを動かすので、Miriでは流さない。
#![cfg(not(miri))]
use eml_runtime::CompileMode;
use std::sync::Arc;

use eml_heap::{Control, Fault, HeapError, Limits};
use eml_io::Clock;
use eml_runtime::{Finished, RunConfig, RunFault, RuntimeError};
use eml_sched::config::Sched;
use eml_test_support::{capture, execute, link};

use crate::common::native::{
    agree, clif, interrupting_host, machine, native, program, run_lir, run_shallow, run_unverified,
};

/// 組の構築子、`Panic`と`Fail`のエフェクト、`prompt$`とその補助の関数である。
const PRELUDE: &str = "\
layout (,) { (,)(tobj, tobj) }
effect core.Prelude.Panic { never panicked(obj) -> never }
effect Fail { never fail(int) -> never }
yields fn prompt$state(ev.0: ev lin, ret.1: tobj poly, x.2: tobj poly) -> tobj poly {
  let w.3: evv = prim ev_take_evv(ev.0)
  let u.4: unit = prim evv_set(w.3)
  let s.5: int = prim yield_status(ev.0)
  switch s.5 { 0 -> b1, 1 -> b2, 2 -> b3, _ -> b4 }
b1:
  let st.6: tobj poly = prim ev_last_state(ev.0)
  let u.25: unit = drop ev.0
  tail yields apply ret.1(x.2, st.6)
b2:
  let u.8: unit = drop x.2
  let k.9: tobj poly = prim yield_cont_take()
  let c.10: tobj poly = prim yield_finish()
  let st.11: tobj poly = prim ev_last_state(ev.0)
  let h.26: rev = prim ev_retire(ev.0)
  let k.12: tobj poly = closure resume$state(h.26, ret.1, k.9)
  tail yields apply c.10(k.12, st.11)
b3:
  let u.14: unit = drop ret.1
  let u.15: unit = drop x.2
  let c.16: tobj poly = prim yield_finish()
  let st.17: tobj poly = prim ev_last_state(ev.0)
  let u.27: unit = drop ev.0
  tail yields apply c.16(st.17)
b4:
  let u.19: unit = drop x.2
  let st.20: tobj poly = prim ev_last_state(ev.0)
  let k.21: tobj poly = prim yield_cont_take()
  let h.28: rev = prim ev_retire(ev.0)
  let k.22: tobj poly = closure rewind$state(h.28, ret.1, st.20, k.21)
  let u.23: unit = prim yield_cont_set(k.22)
  let d.24: obj poly = prim dummy()
  return d.24
}
yields fn resume$state(h.0: rev, ret.1: tobj poly, k.2: tobj poly, v.3: tobj poly, s.4: tobj poly) -> tobj poly {
  let e.5: ev lin = prim ev_renew(h.0, s.4)
  decref h.0
  let w.6: evv = prim evv_get()
  let w.7: evv = prim evv_enter(w.6, e.5)
  let u.8: unit = prim evv_set(w.7)
  let x.9: tobj poly = yields apply k.2(v.3) prompt e.5
  tail call prompt$state(e.5, ret.1, x.9)
}
yields fn rewind$state(h.0: rev, ret.1: tobj poly, s.2: tobj poly, k.3: tobj poly, v.4: tobj poly) -> tobj poly {
  tail call resume$state(h.0, ret.1, k.3, v.4, s.2)
}
fn return$(r.0: tobj, s.1: unit) -> tobj {
  return r.0
}
fn show_pair(t.0: tobj) -> unit {
  let (a.1: tobj, b.2: tobj) = unbox t.0 (,)
  let m.3: int = unbox a.1
  let n.4: int = unbox b.2
  decref t.0
  let s.5: obj = extern \"core.Prelude.Show Int.show\"(m.3)
  let u.6: unit = extern std.Prelude.println(s.5)
  let s.7: obj = extern \"core.Prelude.Show Int.show\"(n.4)
  let u.8: unit = extern std.Prelude.println(s.7)
  return u.8
}
fn one(p.0: unit) -> tobj {
  let n.1: tobj = box 1
  return n.1
}
fn two(p.0: unit) -> tobj {
  let n.1: tobj = box 2
  return n.1
}
fn fail7(p.0: unit) -> tobj {
  let t.3: tobj = clause Fail.fail(7)
  return t.3
}
fn with_outer(f.0: tobj) -> tobj {
  let w.1: evv = prim evv_get()
  dup w.1
  let ev.2: ev lin = evidence Fail((), w.1) [&outer$entry]
  let w.4: evv = prim evv_enter(w.1, ev.2)
  let u.5: unit = prim evv_set(w.4)
  let x.6: tobj poly = yields apply f.0(()) prompt ev.2
  tail call prompt$state(ev.2, &return$, x.6)
}
clause Fail.fail fn outer$entry(e.0: cev, n.1: int) -> obj poly {
  let n.2: tobj = box n.1
  let c.3: tobj = closure outer$clause(n.2)
  let u.4: unit = prim yield_abort(e.0, c.3)
  let d.5: obj poly = prim dummy()
  return d.5
}
fn outer$clause(n.0: tobj, s.1: unit) -> tobj {
  let h.2: tobj = box 100
  let t.3: obj = con (,) #0(n.0, h.2)
  return t.3
}
fn try_panic(f.0: tobj, c.1: tobj) -> tobj {
  let w.2: evv = prim evv_get()
  dup w.2
  let ev.3: ev lin = evidence core.Prelude.Panic(c.1, w.2) [&panicked$entry]
  let w.5: evv = prim evv_enter(w.2, ev.3)
  let u.6: unit = prim evv_set(w.5)
  let x.7: tobj poly = yields apply f.0(()) prompt ev.3
  tail call prompt$state(ev.3, &return$, x.7)
}
clause core.Prelude.Panic.panicked fn panicked$entry(e.0: cev, m.1: obj) -> obj poly {
  decref m.1
  let u.2: unit = prim yield_abort(e.0, &panicked$clause)
  let d.3: obj poly = prim dummy()
  return d.3
}
fn panicked$clause(c.0: tobj) -> tobj {
  return c.0
}
fn boom(p.0: unit) -> tobj {
  let m.1: obj = const \"boom\"
  let r.2: tobj = extern core.Prelude.panic(m.1)
  return r.2
}
fn spin(n.0: int) -> unit {
  switch n.0 { 0 -> b1, _ -> b2 }
b1:
  return ()
b2:
  let m.1: int = extern \"core.Prelude.Num Int.-\"(n.0, 1)
  let u.2: unit = call spin(m.1)
  return u.2
}
fn spin_two(p.0: unit) -> tobj {
  let u.1: unit = call spin(40)
  let n.2: tobj = box 2
  return n.2
}
";

/// エントリは最初の関数なので、`PRELUDE`の前に置く。レイアウトとエフェクトの宣言は先頭に要る。
fn with_prelude(text: &str) -> String {
    let (decls, functions) = PRELUDE.split_at(
        PRELUDE
            .find("yields fn ")
            .expect("the prelude has functions"),
    );
    format!("{decls}{text}{functions}")
}

/// 検査モードのネイティブのコードで流し、通れば速いコードでも流して出力を比べる (`run_lir`)。
fn run_par(text: &str) -> (String, Result<(), RuntimeError>) {
    run_lir(&with_prelude(text))
}

fn error_text(result: Result<(), RuntimeError>) -> String {
    result.unwrap_err().to_string()
}

/// forkからjoinまでの列は、`eml_rt_fork`、左の子の`eml$apply$1`、`eml_rt_left`、取られていない右の子の
/// `eml$apply$1`、`eml_rt_join`である。`par`は巻き戻しの地点で、確かめは`eml_rt_join`の後のfaultの語の読み込み
/// 1つだけである。子の適用と`eml_rt_left`の後に`abort`のバイトは読まない。記録はフレームのスタックの領域である。
#[test]
fn the_sequence_checks_the_fault_word_once_after_the_join() {
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry f
fn f(g.0: tobj) -> obj {
  let t.1: obj = par (,) #0(&one, g.0)
  return t.1
}
fn one(p.0: unit) -> tobj {
  let n.1: tobj = box 1
  return n.1
}
";
    let f = clif(text, "f");
    let fault = format!("v0+{}", eml_heap::CTX_FAULT);
    let abort = format!("v0+{}", eml_heap::CTX_YIELD_ABORT);
    assert_eq!(f.matches(&fault).count(), 1, "{f}");
    assert!(!f.contains(&abort), "{f}");
    let join = f.find("call fn6(").expect("the join");
    assert!(f.find(&fault).unwrap() > join, "{f}");
    insta::assert_snapshot!(f, @"
    function %f:f(i64, i64) -> i64 tail {
        ss0 = explicit_slot 64, align = 8
        gv0 = symbol colocated %v:one
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64) c
        sig4 = (i64, i64, i64) -> i64 tail
        sig5 = (i64, i64) -> i64 c
        sig6 = (i64, i64, i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_rt_fork sig3
        fn4 = colocated %eml$apply$1 sig4
        fn5 = %eml_rt_left sig5
        fn6 = %eml_rt_join sig6

    block0(v0: i64, v1: i64):
        v2 = load.i64 notrap aligned v0+72
        v3 = iconst.i64 -1
        v4 = iadd v2, v3  ; v3 = -1
        store notrap aligned v4, v0+72
        v5 = iconst.i64 0
        v6 = icmp slt v4, v5  ; v5 = 0
        brif v6, block1, block4

    block4:
        v7 = load.i64 notrap aligned v0+40
        v8 = load.i32 notrap aligned volatile v7
        v9 = iconst.i32 0
        v10 = icmp ne v8, v9  ; v9 = 0
        brif v10, block1, block5

    block5:
        v11 = get_stack_pointer.i64 
        v12 = load.i64 notrap aligned v0+48
        v13 = icmp ult v11, v12
        brif v13, block1, block3

    block1 cold:
        v14 = func_addr.i64 fn0
        v15 = iconst.i64 -9223372036854775806
        v16 = call fn1(v0, v14, v15)  ; v15 = -9223372036854775806
        brif v16, block2, block3

    block2 cold:
        call fn2(v0, v1)
        jump block6

    block3:
        v17 = symbol_value.i64 gv0
        v18 = load.i64 notrap aligned v17
        v19 = stack_addr.i64 ss0
        call fn3(v0, v1, v19)
        v20 = iconst.i64 1
        v21 = call fn4(v0, v18, v20)  ; v20 = 1
        v22 = call fn5(v0, v19)
        v24 = icmp eq v22, v20  ; v20 = 1
        brif v24, block8(v20), block7  ; v20 = 1

    block7:
        v25 = call fn4(v0, v22, v20)  ; v20 = 1
        jump block8(v25)

    block8(v23: i64):
        v26 = iconst.i64 0
        v27 = call fn6(v0, v21, v23, v26, v19)  ; v26 = 0
        v28 = load.i64 notrap aligned v0+32
        brif v28, block9, block11

    block9 cold:
        v29 = func_addr.i64 fn0
        v30 = iconst.i64 1
        v31 = call fn1(v0, v29, v30)  ; v30 = 1
        jump block10

    block10 cold:
        jump block6

    block11:
        return v27

    block6 cold:
        v32 = iconst.i64 1
        return v32  ; v32 = 1
    }
    ");
}

/// `par`の文は位置の行を1つ持ち、その行は`par`の文の出どころの位置を持つ。行は文の順に並ぶ
/// (docs/spec/native.mdの「巻き戻しの地点」)。子の`Panic`を親で上げるとき、置いたpanicが位置を持たなければ、
/// この行が失敗の位置になる。
#[test]
fn the_par_statement_has_a_site_row_at_its_origin() {
    let text = "\
layout (,) { (,)(tobj, tobj) }
entry f
fn f(g.0: tobj, a.1: int) -> obj {
  let n.2: int = extern \"core.Prelude.Num Int.+\"(a.1, 1) @\"main.em\":2:3
  let t.3: obj = par (,) #0(&one, g.0) @\"main.em\":3:5
  return t.3
}
fn one(p.0: unit) -> tobj {
  let n.1: tobj = box 1
  return n.1
}
";
    let program = program(text);
    let mut machine = machine();
    machine
        .load(&program, &link(&program))
        .unwrap_or_else(|error| panic!("{error:?}"));
    let image = machine.image().expect("a program is loaded");
    // SAFETY: マシンが生きている間、`Image`の表はマシンのもので変わらない
    let (functions, files) = unsafe { (image.functions.as_slice(), image.files.as_slice()) };
    let f = functions
        .iter()
        // SAFETY: 上と同じ
        .find(|row| unsafe { row.name.as_str() } == "f")
        .expect("`f` is loaded");
    // SAFETY: 上と同じ
    let sites: Vec<(&str, u32, u32)> = unsafe { f.sites.as_slice() }
        .iter()
        // SAFETY: 上と同じ
        .map(|site| {
            (
                unsafe { files[site.file as usize].as_str() },
                site.line,
                site.column,
            )
        })
        .collect();
    assert_eq!(sites, [("main.em", 2, 3), ("main.em", 3, 5)]);
    machine.close();
}

/// 両方の子が値を返すと、joinは2つの値の組を作る。
#[test]
fn both_children_return_values() {
    let (out, result) = run_par(
        "\
entry main
fn main() -> unit {
  let t.0: obj = par (,) #0(&one, &two)
  tail call show_pair(t.0)
}
",
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(out, "1\n2\n");
}

/// 子の中の`try_panic`は、子の中の`panic`を捕まえる。
#[test]
fn a_child_panic_is_caught_by_the_child_try_panic() {
    for (left, right, expected) in [("catches", "two", "42\n2\n"), ("one", "catches", "1\n42\n")] {
        let (out, result) = run_par(&format!(
            "\
entry main
fn main() -> unit {{
  let t.0: obj = par (,) #0(&{left}, &{right})
  tail call show_pair(t.0)
}}
fn catches(p.0: unit) -> tobj {{
  let c.1: tobj = box 42
  tail call try_panic(&boom, c.1)
}}
"
        ));
        assert!(result.is_ok(), "{left}, {right}: {result:?}");
        assert_eq!(out, expected, "{left}, {right}");
    }
}

/// 入れ子の`par`。
#[test]
fn nested_pars_return_nested_pairs() {
    let (out, result) = run_par(
        "\
entry main
fn main() -> unit {
  let t.0: obj = par (,) #0(&left, &right)
  let (a.1: tobj, b.2: tobj) = unbox t.0 (,)
  dup a.1
  dup b.2
  decref t.0
  let u.3: unit = call show_pair(a.1)
  tail call show_pair(b.2)
}
fn left(p.0: unit) -> tobj {
  let t.1: obj = par (,) #0(&one, &spin_two)
  return t.1
}
fn right(p.0: unit) -> tobj {
  let t.1: obj = par (,) #0(&spin_two, &one)
  return t.1
}
",
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(out, "1\n2\n2\n1\n");
}

/// 右の子の閉包が捕まえた`MutArray`は、forkで子へ移り、子がその場で書き換える。joinで親の局所に戻るので、親もその
/// 場で書き換えられる。印付けか移し戻しを外すと、検査モードが`WrongOwner`を返す。
#[test]
fn a_transferred_mut_array_is_written_by_both() {
    let (out, result) = run_par(
        "\
entry main
fn main() -> unit {
  let z.0: tobj = box 0
  let a.1: obj lin = extern std.MutArray.make(2, z.0)
  let g.2: tobj lin = closure writer(a.1)
  let t.3: obj = par (,) #0(&one, g.2)
  unpack t.3 (,) #0(x.4: tobj, b.5: tobj lin)
  release t.3 (,) #0(_, b.5)
  let v.7: tobj = box 9
  let d.8: obj lin = extern std.MutArray.write(b.5, 1, v.7)
  let r.12: obj = extern std.MutArray.freeze(d.8)
  let e.9: tobj = extern std.Array.get(r.12, 0)
  let f.10: tobj = extern std.Array.get(r.12, 1)
  decref r.12
  let p.11: obj = con (,) #0(e.9, f.10)
  tail call show_pair(p.11)
}
fn writer(a.0: obj lin, p.1: unit) -> tobj lin {
  let v.2: tobj = box 5
  let b.3: obj lin = extern std.MutArray.write(a.0, 0, v.2)
  return b.3
}
",
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(out, "5\n9\n");
}

/// 右の閉包が捕まえた`lin`でない組は親も持つので (rc 2)、forkはそれに共有の印を付けて、所有を移さない。右の子は
/// 組を読んで新しい組を返し、親はjoinの後で同じ組を読んで手放す。
#[test]
fn a_captured_value_the_parent_keeps_is_marked_and_shared() {
    let (out, result) = run_par(
        "\
entry main
fn main() -> unit {
  let a.0: obj = con (,) #0(#5, #6)
  dup a.0
  let g.1: tobj = closure swap(a.0)
  let t.2: obj = par (,) #0(&one, g.1)
  let (x.3: tobj, p.4: tobj) = unbox t.2 (,)
  dup p.4
  decref t.2
  let u.5: unit = call show_pair(p.4)
  tail call show_pair(a.0)
}
fn swap(a.0: obj, p.1: unit) -> tobj {
  let (x.2: tobj, y.3: tobj) = unbox a.0 (,)
  dup x.2
  dup y.3
  decref a.0
  let t.4: obj = con (,) #0(y.3, x.2)
  return t.4
}
",
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(out, "6\n5\n5\n6\n");
}

/// 右の子が返した`lin`の値は、移し戻しで親の局所の物体になるので、親が手放せる。
#[test]
fn a_lin_result_moves_back_to_the_parent() {
    let (out, result) = run_par(
        "\
entry main
fn main() -> unit {
  let z.0: tobj = box 3
  let a.1: obj lin = extern std.MutArray.make(2, z.0)
  let g.2: tobj lin = closure keep(a.1)
  let t.3: obj = par (,) #0(&one, g.2)
  unpack t.3 (,) #0(x.4: tobj, b.5: tobj lin)
  release t.3 (,) #0(_, b.5)
  let r.10: obj = extern std.MutArray.freeze(b.5)
  let e.7: tobj = extern std.Array.get(r.10, 1)
  decref r.10
  let n.8: int = unbox e.7
  decref e.7
  let s.9: obj = extern \"core.Prelude.Show Int.show\"(n.8)
  tail call print(s.9)
}
fn keep(a.0: obj lin, p.1: unit) -> tobj lin {
  return a.0
}
fn print(s.0: obj) -> unit {
  let u.1: unit = extern std.Prelude.println(s.0)
  return u.1
}
",
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(out, "3\n");
}

/// 1つのworkerの右の子は親のフレームの中で動く。左の子は`spin`して`Atomic`の数が1になるのを待ち、それを1にするのは
/// 右の子だけなので、runが終わるのは、worker 1が右の子を仕事として取り、`job`の`Door`で`eml$apply$1`に入ったとき
/// だけである。`Door`がなければ内部の誤りで止まり、ほかの`Door`に入れば止まらない。LIRはエフェクトに
/// 型を付けないので、`Atomic`の行を書ける。
#[test]
fn a_right_child_taken_by_another_worker_enters_the_job_door() {
    let text = with_prelude(
        "\
entry main
fn main() -> unit {
  let c.0: int = extern std.Atomic.new(0)
  let f.1: tobj = closure wait(c.0)
  let g.2: tobj = closure set(c.0)
  let t.3: obj = par (,) #0(f.1, g.2)
  tail call show_pair(t.3)
}
fn wait(c.0: int, p.1: unit) -> tobj {
  let v.2: int = extern std.Atomic.load(c.0)
  switch v.2 { 0 -> b1, _ -> b2 }
b1:
  tail call wait(c.0, ())
b2:
  let n.3: tobj = box 1
  return n.3
}
fn set(c.0: int, p.1: unit) -> tobj {
  let u.2: unit = extern std.Atomic.store(1, c.0)
  let n.3: tobj = box 2
  return n.3
}
",
    );
    let program = program(&text);
    for mode in [CompileMode::Debug, CompileMode::Release] {
        let host = capture();
        let out = host.output();
        let config = RunConfig::new(Clock::virtual_time())
            .with_mode(mode)
            .with_control(Arc::new(Control::new(Limits {
                workers: 2,
                ..Limits::default()
            })));
        let result = execute(&program, &link(&program), &config, host.into_ref());
        let finished: Result<Finished, RuntimeError> = result;
        assert!(finished.is_ok(), "{mode:?}: {finished:?}");
        assert_eq!(out.contents(), "1\n2\n", "{mode:?}");
    }
}

/// ほかのworkerが取った右の子の捕まえない`Panic`のバックトレースは、子のフレーム、間を省いた印、`par`の文から上の
/// 親のフレームの順に並ぶ。右の子を動かせるのはworker 1だけなので、取られた子の道を必ず通る。releaseモードの誤りは
/// バックトレースを持たない (docs/spec/native.mdの「バックトレース」)。
#[test]
fn a_taken_right_child_lists_its_frames_a_gap_and_its_parents() {
    let text = with_prelude(
        "\
entry main
fn main() -> unit {
  let r.0: tobj = call body(()) @\"main.em\":1:1
  tail call show_pair(r.0)
}
fn body(p.0: unit) -> tobj {
  let c.1: int = extern std.Atomic.new(0)
  let f.2: tobj = closure wait(c.1)
  let g.3: tobj = closure set(c.1)
  let t.4: obj = par (,) #0(f.2, g.3) @\"main.em\":2:2
  return t.4
}
fn wait(c.0: int, p.1: unit) -> tobj {
  let v.2: int = extern std.Atomic.load(c.0)
  switch v.2 { 0 -> b1, _ -> b2 }
b1:
  tail call wait(c.0, ())
b2:
  let n.3: tobj = box 1
  return n.3
}
fn set(c.0: int, p.1: unit) -> tobj {
  let u.2: unit = extern std.Atomic.store(1, c.0)
  let r.3: tobj = call raise_right(()) @\"main.em\":3:3
  return r.3
}
fn raise_right(p.0: unit) -> tobj {
  let m.1: obj = const \"right\"
  let r.2: tobj = extern core.Prelude.panic(m.1) @\"main.em\":4:4
  return r.2
}
",
    );
    let program = program(&text);
    for mode in [CompileMode::Debug, CompileMode::Release] {
        let config = RunConfig::new(Clock::virtual_time())
            .with_mode(mode)
            .with_control(Arc::new(Control::new(Limits {
                workers: 2,
                ..Limits::default()
            })));
        let error = execute(&program, &link(&program), &config, capture().into_ref())
            .expect_err("the right child's panic is not caught");
        let trace = error.backtrace().map(ToString::to_string);
        let expected = (mode == CompileMode::Debug).then(|| {
            [
                "  at raise_right (main.em:4:4)",
                "  at set (main.em:3:3)",
                "  ...",
                "  at body (main.em:2:2)",
                "  at main (main.em:1:1)",
            ]
            .join("\n")
        });
        assert_eq!(trace, expected, "{mode:?}");
    }
}

/// 子の`Panic`を親で上げるテストの補助の関数である。`try_message`は`f`を`Panic`のハンドラの下で呼び、捕まえたら
/// メッセージを返す。`after`と`first`は2つのworkerで右の子を取らせる形で、`first`が`Atomic`の数を1にしてから`f`を
/// 呼び、`after`はそれを待ってから`f`を呼ぶ。`after`を左の子にすると、右の子はworker 1が取るまで動かない。
const CARRY: &str = "\
fn try_message(f.0: tobj) -> tobj {
  let w.1: evv = prim evv_get()
  dup w.1
  let ev.2: ev lin = evidence core.Prelude.Panic((), w.1) [&message$entry]
  let w.4: evv = prim evv_enter(w.1, ev.2)
  let u.5: unit = prim evv_set(w.4)
  let x.6: tobj poly = yields apply f.0(()) prompt ev.2
  tail call prompt$state(ev.2, &return$, x.6)
}
clause core.Prelude.Panic.panicked fn message$entry(e.0: cev, m.1: obj) -> obj poly {
  let c.2: tobj = closure message$clause(m.1)
  let u.3: unit = prim yield_abort(e.0, c.2)
  let d.4: obj poly = prim dummy()
  return d.4
}
fn message$clause(m.0: obj, s.1: unit) -> tobj {
  return m.0
}
fn say(s.0: obj) -> unit {
  let u.1: unit = extern std.Prelude.println(s.0)
  return u.1
}
fn loud(p.0: unit) -> tobj {
  let s.1: obj = const \"ran\"
  let u.2: unit = extern std.Prelude.println(s.1)
  let n.3: tobj = box 2
  return n.3
}
fn left(p.0: unit) -> tobj {
  let m.1: obj = const \"left\"
  let r.2: tobj = extern core.Prelude.panic(m.1)
  return r.2
}
fn right(p.0: unit) -> tobj {
  let m.1: obj = const \"right\"
  let r.2: tobj = extern core.Prelude.panic(m.1)
  return r.2
}
fn divide(p.0: unit) -> tobj {
  let n.1: int = extern \"core.Prelude.Div Int./\"(1, 0)
  let b.2: tobj = box n.1
  return b.2
}
fn after(c.0: int, f.1: tobj, p.2: unit) -> tobj {
  let v.3: int = extern std.Atomic.load(c.0)
  switch v.3 { 0 -> b1, _ -> b2 }
b1:
  tail call after(c.0, f.1, ())
b2:
  let r.4: tobj = apply f.1(())
  return r.4
}
fn first(c.0: int, f.1: tobj, p.2: unit) -> tobj {
  let u.3: unit = extern std.Atomic.store(1, c.0)
  let r.4: tobj = apply f.1(())
  return r.4
}
";

/// `main`の後に`CARRY`を足したプログラムを、`workers`個のworkerで、検査モードと速いモードの両方で流す。2つのモードの
/// 出力と結果が同じことを確かめて、それを返す。検査モードのrunは、終わりにヒープに残った物体を誤りにする。
fn run_carried(main: &str, workers: usize) -> (String, Result<(), String>) {
    let program = program(&with_prelude(&format!("{main}{CARRY}")));
    let [checked, fast] = [CompileMode::Debug, CompileMode::Release].map(|mode| {
        let host = capture();
        let out = host.output();
        let config = RunConfig::new(Clock::virtual_time())
            .with_mode(mode)
            .with_control(Arc::new(Control::new(Limits {
                workers,
                ..Limits::default()
            })));
        let result = execute(&program, &link(&program), &config, host.into_ref());
        (
            out.contents(),
            result.map(|_| ()).map_err(|error| error.to_string()),
        )
    });
    assert_eq!(checked, fast, "the fast mode ended otherwise: {main}");
    checked
}

/// `try_message`の下で`body`を呼んで結果を表示する`main`。
const CAUGHT: &str = "\
fn main() -> unit {
  let r.0: tobj = call try_message(&body)
  tail call say(r.0)
}
";

/// `par`の左と右の子を`left`と`right`にする`body`。
fn in_place(left: &str, right: &str) -> String {
    format!(
        "entry main
{CAUGHT}\
fn body(p.0: unit) -> tobj {{
  let t.1: obj = par (,) #0(&{left}, &{right})
  return t.1
}}
"
    )
}

/// `in_place`と同じだが、右の子は2つのworkerのworker 1が取る。左の子は、右の子が動き始めてから`left`を呼ぶ。
fn taken(left: &str, right: &str) -> String {
    format!(
        "entry main
{CAUGHT}\
fn body(p.0: unit) -> tobj {{
  let c.1: int = extern std.Atomic.new(0)
  let f.2: tobj = closure after(c.1, &{left})
  let g.3: tobj = closure first(c.1, &{right})
  let t.4: obj = par (,) #0(f.2, g.3)
  return t.4
}}
"
    )
}

/// 子の捕まえない`Panic`は、その子だけを終える。もう一方の子は最後まで動き、`par`の文がpanicを親で上げ、親の
/// `try_panic`がメッセージを得る。右の子がその場で動いても、ほかのworkerに取られても同じである
/// (docs/spec/native.mdの「`par`」)。
#[test]
fn a_child_panic_is_raised_at_the_join() {
    for (main, workers) in [
        (in_place("left", "loud"), 1),
        (in_place("loud", "right"), 1),
        (taken("left", "loud"), 2),
        (taken("loud", "right"), 2),
    ] {
        let (out, result) = run_carried(&main, workers);
        assert_eq!(result, Ok(()), "{main}");
        let expected = if main.contains("&left") {
            "left"
        } else {
            "right"
        };
        assert_eq!(out, format!("ran\n{expected}\n"), "{main}");
    }
}

/// 両方の子がpanicしたら、左の子のpanicを上げ、右の子のメッセージは手放す。右の子が先に終わっても、ほかのworkerに
/// 取られても同じである。検査モードは、手放さなかったメッセージをrunの終わりの誤りにする。
#[test]
fn the_left_panic_wins() {
    for (main, workers) in [(in_place("left", "right"), 1), (taken("left", "right"), 2)] {
        assert_eq!(
            run_carried(&main, workers),
            ("left\n".to_string(), Ok(())),
            "{main}"
        );
    }
}

/// 入れ子の`par`の子のpanicは、いちばん近い境目で止まる。内の`par`の右の子が動いてから内の`par`の文がpanicを上げ、
/// それは外の`par`の左の子の底で止まる。外の右の子が動いてから、外の`par`の文がもう1度上げる。1つのworkerでは
/// 子は左から順に動く。2つのworkerでは、外の右の子をworker 1が取って書いた後で、外の左の子が内の`par`を始める。
/// だから、どちらでも出力の順が決まる。
#[test]
fn a_panic_in_a_nested_par_stops_at_the_nearest_boundary() {
    let nested = "\
fn inner(p.0: unit) -> tobj {
  let t.1: obj = par (,) #0(&left, &loud)
  return t.1
}
fn outer(c.0: int, p.1: unit) -> tobj {
  let s.2: obj = const \"outer\"
  let u.3: unit = extern std.Prelude.println(s.2)
  let v.4: unit = extern std.Atomic.store(1, c.0)
  let n.5: tobj = box 3
  return n.5
}
";
    let in_place = format!(
        "entry main
{CAUGHT}\
fn body(p.0: unit) -> tobj {{
  let c.1: int = extern std.Atomic.new(1)
  let f.2: tobj = closure outer(c.1)
  let t.3: obj = par (,) #0(&inner, f.2)
  return t.3
}}
{nested}"
    );
    let taken = format!(
        "entry main
{CAUGHT}\
fn body(p.0: unit) -> tobj {{
  let c.1: int = extern std.Atomic.new(0)
  let f.2: tobj = closure after(c.1, &inner)
  let g.3: tobj = closure outer(c.1)
  let t.4: obj = par (,) #0(f.2, g.3)
  return t.4
}}
{nested}"
    );
    assert_eq!(
        run_carried(&in_place, 1),
        ("ran\nouter\nleft\n".to_string(), Ok(()))
    );
    assert_eq!(
        run_carried(&taken, 2),
        ("outer\nran\nleft\n".to_string(), Ok(()))
    );
}

/// panicしなかった子の`Lin`の結果は、panicを置く前にちょうど1回手放す。手放さなければ検査モードのrunの終わりの
/// 検査が、2回手放せばヒープが誤りにする。右の子がほかのworkerに取られた形でも同じである。
#[test]
fn the_other_childs_lin_result_is_dropped() {
    let array = "\
fn body(p.0: unit) -> tobj {
  let z.1: tobj = box 3
  let a.2: obj lin = extern std.MutArray.make(2, z.1)
";
    let lin = "\
fn keep(a.0: obj lin, p.1: unit) -> tobj lin {
  return a.0
}
fn keep_first(c.0: int, a.1: obj lin, p.2: unit) -> tobj lin {
  let u.3: unit = extern std.Atomic.store(1, c.0)
  return a.1
}
fn keep_after(c.0: int, a.1: obj lin, p.2: unit) -> tobj lin {
  let v.3: int = extern std.Atomic.load(c.0)
  switch v.3 { 0 -> b1, _ -> b2 }
b1:
  tail call keep_after(c.0, a.1, ())
b2:
  return a.1
}
";
    let cases = [
        (
            "  let g.3: tobj lin = closure keep(a.2)
  let t.4: obj = par (,) #0(&left, g.3)
",
            1,
            "left",
        ),
        (
            "  let f.3: tobj lin = closure keep(a.2)
  let t.4: obj = par (,) #0(f.3, &right)
",
            1,
            "right",
        ),
        (
            "  let c.3: int = extern std.Atomic.new(0)
  let f.5: tobj = closure after(c.3, &left)
  let g.6: tobj lin = closure keep_first(c.3, a.2)
  let t.4: obj = par (,) #0(f.5, g.6)
",
            2,
            "left",
        ),
        (
            "  let c.3: int = extern std.Atomic.new(0)
  let f.5: tobj lin = closure keep_after(c.3, a.2)
  let g.6: tobj = closure first(c.3, &right)
  let t.4: obj = par (,) #0(f.5, g.6)
",
            2,
            "right",
        ),
    ];
    for (par, workers, expected) in cases {
        let main = format!("entry main\n{CAUGHT}{array}{par}  return t.4\n}}\n{lin}");
        assert_eq!(
            run_carried(&main, workers),
            (format!("{expected}\n"), Ok(())),
            "{main}"
        );
    }
}

/// メッセージを持たない失敗の`Panic`は、`try_panic`の節が受けるのと同じ文言で運ぶ。捕まえなければ、その文言の
/// panicとして、最初に上げた関数を名指す (docs/spec/native.mdの「`par`」)。文言の文字列は、その場で動いた子では
/// `eml_rt_left`か`eml_rt_join`が、2つのworkerでworker 1が取った右の子では仕事の項の底が作る。
#[test]
fn a_childs_arithmetic_panic_carries_its_text() {
    for (main, workers) in [
        (in_place("divide", "two"), 1),
        (in_place("one", "divide"), 1),
        (taken("one", "divide"), 2),
    ] {
        assert_eq!(
            run_carried(&main, workers),
            ("division by zero\n".to_string(), Ok(())),
            "{main}"
        );
    }
    let main = "\
entry main
fn main() -> unit {
  let t.0: obj = par (,) #0(&one, &divide)
  tail call show_pair(t.0)
}
";
    assert_eq!(
        run_carried(main, 1),
        (
            String::new(),
            Err("panicked: division by zero in `divide`".to_string())
        )
    );
}

/// 体が`par`の文だけの関数を、体があふれる閉包で、呼ぶ側の`try_panic`の下で呼ぶ。子のpanicはその関数の`par`の文で
/// 上がり、関数を抜けて呼ぶ側のハンドラに届く。stdの`par`がとる形である (docs/spec/stdlib.mdの「`std.Par`」)。
#[test]
fn a_std_shaped_par_reaches_the_callers_try_panic() {
    for workers in [1, 2] {
        for (left, right) in [("f.1", "&two"), ("&one", "f.1")] {
            let main = format!(
                "entry main
{CAUGHT}\
fn body(p.0: unit) -> tobj {{
  let f.1: tobj = closure overflow(9223372036854775807)
  let t.2: obj = call pair({left}, {right})
  return t.2
}}
fn pair(f.0: tobj, g.1: tobj) -> obj {{
  let t.2: obj = par (,) #0(f.0, g.1)
  return t.2
}}
fn overflow(n.0: int, p.1: unit) -> tobj {{
  let m.2: int = extern \"core.Prelude.Num Int.+\"(n.0, 1)
  let b.3: tobj = box m.2
  return b.3
}}
"
            );
            assert_eq!(
                run_carried(&main, workers),
                ("integer overflow\n".to_string(), Ok(())),
                "{main}, {workers}"
            );
        }
    }
}

/// 子の誤り。どれもrunを止める (docs/spec/scheduler.mdの「`par` の fork と join」)。
mod fatal {
    use super::*;

    /// 深さの上限で止まる2つの子と、表示してから値を返す子である。
    const DEEP: &str = "\
fn deep_left(p.0: unit) -> tobj {
  let t.1: tobj = call deep_left(())
  return t.1
}
fn deep_right(p.0: unit) -> tobj {
  let t.1: tobj = call deep_right(())
  return t.1
}
fn noisy(p.0: unit) -> tobj {
  let s.1: obj = const \"left\"
  let u.2: unit = extern std.Prelude.println(s.1)
  let n.3: tobj = box 1
  return n.3
}
";

    /// `main`の後に`DEEP`を足したプログラムを、workerのスタックが浅いrunで、検査モードと速いモードの両方で
    /// `sched`の方針で流す。2つのモードの出力と誤りの文が同じことを確かめて、それを返す。
    fn run_deep(main: &str, sched: Sched) -> (String, String) {
        let program = program(&with_prelude(&format!("{main}{DEEP}")));
        let [checked, fast] = [CompileMode::Debug, CompileMode::Release].map(|mode| {
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(mode)
                .with_sched(sched);
            let (out, result) = run_shallow(&program, &config);
            (out, error_text(result.map(|_| ())))
        });
        assert_eq!(checked, fast, "the fast mode ended otherwise");
        checked
    }

    /// 子の`evv`は空である。子が行う操作は親のhandlerに届かず、runはevidenceのない誤りで止まる。誤りはランタイムの
    /// エントリが報告するので、`<native code>`を名指す (docs/spec/scheduler.mdの「誤り、止めること、終わり」)。
    #[test]
    fn a_child_operation_finds_no_evidence_of_the_parents_handler() {
        for (left, right) in [("fail7", "two"), ("one", "fail7")] {
            let text = with_prelude(&format!(
                "\
entry main
fn main() -> unit {{
  let t.0: tobj = call with_outer(&body)
  tail call show_pair(t.0)
}}
fn body(p.0: unit) -> tobj {{
  let t.1: obj = par (,) #0(&{left}, &{right})
  return t.1
}}
"
            ));
            agree(&text);
            let (out, result) = native(&text);
            assert_eq!(out, "", "{left}, {right}");
            assert_eq!(
                result.unwrap_err(),
                "no evidence of the effect is in the evv in `<native code>`",
                "{left}, {right}"
            );
        }
    }

    /// どちらの子の深さの上限もrunを終わらせる。右の子の誤りでは、短い左の子が先に出力を終える。左の子の誤りはすぐに
    /// 評価を止めるので、右の子は走らない。右の子の中の`par`の左の子の誤りも、右の子が作った右の子を走らせずにrunを
    /// 終わらせる。両方の子が失敗するrunは、1つの誤りだけを報告する。workerが1つなら、ネイティブのコードは左の子を
    /// 先に動かすので、どの方針でもそれは左の子の誤りである (docs/spec/stdlib.mdの「`std.Par`」)。
    #[test]
    fn a_depth_error_in_either_child_ends_the_run() {
        let right_in_right = "\
entry main
fn main() -> unit {
  let t.0: obj = par (,) #0(&noisy, &right)
  tail call show_pair(t.0)
}
fn right(p.0: unit) -> tobj {
  let t.1: obj = par (,) #0(&deep_right, &spin_two)
  return t.1
}
";
        let pair = |left: &str, right: &str| {
            format!(
                "\
entry main
fn main() -> unit {{
  let t.0: obj = par (,) #0(&{left}, &{right})
  tail call show_pair(t.0)
}}
"
            )
        };
        let cases = [
            (pair("noisy", "deep_right"), "left\n", "deep_right"),
            (pair("deep_left", "two"), "", "deep_left"),
            (right_in_right.to_string(), "left\n", "deep_right"),
            (pair("deep_left", "deep_right"), "", "deep_left"),
        ];
        for (main, out, function) in cases {
            for sched in [Sched::InOrder, Sched::Seeded(1), Sched::Seeded(2026)] {
                assert_eq!(
                    run_deep(&main, sched),
                    (
                        out.to_string(),
                        format!("the call depth limit is exceeded in `{function}`")
                    ),
                    "{main}, {sched:?}"
                );
            }
        }
    }

    /// 右の子の深さはforkした親のスタックの上で数えるので、`par`を通る再帰はどちらの子の側でも深さの上限で止まる
    /// (docs/spec/stdlib.mdの「`std.Par`」)。
    #[test]
    fn recursion_through_par_stops_at_the_worker_stack() {
        for (left, right) in [("again", "two"), ("one", "again")] {
            let program = program(&with_prelude(&format!(
                "\
entry main
fn main() -> unit {{
  let t.0: tobj = call again(())
  tail call show_pair(t.0)
}}
fn again(p.0: unit) -> tobj {{
  let t.1: obj = par (,) #0(&{left}, &{right})
  return t.1
}}
{DEEP}"
            )));
            // 上限に当たる関数は、いちばん深い段で先に呼ばれる子とスタックの余裕で決まり、モードでもフレームの大きさが
            // 違うので、名前は決め打ちせず、2つのモードの一致も求めない
            for mode in [CompileMode::Debug, CompileMode::Release] {
                let config = RunConfig::new(Clock::virtual_time())
                    .with_mode(mode)
                    .with_sched(Sched::InOrder);
                let (out, result) = run_shallow(&program, &config);
                let error = error_text(result.map(|_| ()));
                assert_eq!(out, "", "{left}, {right}, {mode:?}");
                assert!(
                    [left, right]
                        .map(|function| format!("the call depth limit is exceeded in `{function}`"))
                        .contains(&error),
                    "{left}, {right}, {mode:?}: {error}"
                );
            }
        }
    }

    /// 子の実行時エラーは、呼んだ側の`try_panic`に届かない。左の子の`Panic`は`par`が起こし直すはずだが、右の子の
    /// 深さの上限がその前にrunを終える。`Async`のタスクの中でも、子は上限で`ResourceLimit`を起こさずにrunを終える
    /// (docs/spec/stdlib.mdの「`std.Par`」)。2つ目のプログラムは`par`をタスクの中で呼ぶ。
    #[test]
    fn a_childs_depth_error_escapes_the_callers_try_panic() {
        let head = "\
import std.Par
import std.Async
deep_right : Int -> <Panic> Int
deep_right n = 1 + deep_right (n + 1)
body : Unit -> <IO, Panic> Unit
body () =
  let r = try_panic (fn () -> Par.par (fn () -> (panic \"l\" : Int)) (fn () -> deep_right 0))
  println (show r)
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  println \"before\"
";
        for main in ["  body ()\n", "  Async.await (Async.start body)\n"] {
            let program = eml_test_support::lir(&format!("{head}{main}"));
            for mode in [CompileMode::Debug, CompileMode::Release] {
                let config = RunConfig::new(Clock::virtual_time()).with_mode(mode);
                let (out, result) = run_shallow(&program, &config);
                assert_eq!(out, "before\n", "{main}, {mode:?}");
                assert_eq!(
                    error_text(result.map(|_| ())),
                    "the call depth limit is exceeded in `deep_right`",
                    "{main}, {mode:?}"
                );
            }
        }
    }

    /// 右の子が手放し忘れた物体は、joinで右の子のIDを退かせるときに`TransferLeak`になり、runを止める
    /// (docs/spec/scheduler.mdの「`par`のforkとjoin」)。joinはランタイムのエントリなので、誤りは`<native code>`を名指す。
    /// 左の子は`spin_tail`で自分を`2 × BEAT`回末尾で呼ぶので、右の子は左が戻る前に昇格し、子のIDの下で動く
    /// (docs/spec/native.mdの「時計」)。verifierはこのIRを断るので、検査モードだけで流す。
    #[test]
    fn a_leak_in_a_child_fails_its_join_in_native_code() {
        let (out, result) = run_unverified(&with_prelude(
            "\
entry main
fn main() -> unit {
  let t.0: obj = par (,) #0(&long_one, &leaky)
  decref t.0
  return ()
}
fn long_one(p.0: unit) -> tobj {
  let u.1: unit = call spin_tail(8192)
  let n.2: tobj = box 1
  return n.2
}
fn spin_tail(n.0: int) -> unit {
  switch n.0 { 0 -> b1, _ -> b2 }
b1:
  return ()
b2:
  let m.1: int = extern \"core.Prelude.Num Int.-\"(n.0, 1)
  tail call spin_tail(m.1)
}
fn leaky(p.0: unit) -> tobj {
  let c.1: obj = con (,) #0(#1, #2)
  return ()
}
",
        ));
        assert_eq!(out, "");
        assert_eq!(
            result,
            Err(RuntimeError::Fault {
                fault: RunFault::Extern(Fault::Heap(HeapError::TransferLeak {
                    worker: 1,
                    live: 1
                })),
                function: "<native code>".to_string(),
                at: None,
                trace: None,
            })
        );
    }

    /// 子の中で捕まえられない`panic`はrunの実行時エラーで、子の関数の名前を持つ。
    #[test]
    fn an_uncaught_child_panic_is_a_runtime_error() {
        for (left, right) in [("boom", "two"), ("one", "boom")] {
            let (out, result) = run_par(&format!(
                "\
entry main
fn main() -> unit {{
  let t.0: obj = par (,) #0(&{left}, &{right})
  tail call show_pair(t.0)
}}
"
            ));
            assert_eq!(out, "", "{left}, {right}");
            assert_eq!(
                error_text(result),
                "panicked: boom in `boom`",
                "{left}, {right}"
            );
        }
    }

    /// 親がjoinで待つ間の割り込みは、待ちを止めてrunを止める。右の子は`Atomic`の数を1にしてから回り続けるので、
    /// worker 1が取ったまま終わらない。それを待つ左の子は表示で割り込みを立て、安全点を通らずに戻る。親の
    /// joinの待ちが止めるビットを見なければ、runは終わらない。worker 1は安全点で黙って抜ける。
    #[test]
    fn an_interrupt_stops_the_wait_for_a_taken_child() {
        let program = program(&with_prelude(
            "\
entry main
fn main() -> unit {
  let c.0: int = extern std.Atomic.new(0)
  let f.1: tobj = closure wait(c.0)
  let g.2: tobj = closure run_away(c.0)
  let t.3: obj = par (,) #0(f.1, g.2)
  tail call show_pair(t.3)
}
fn wait(c.0: int, p.1: unit) -> tobj {
  let v.2: int = extern std.Atomic.load(c.0)
  switch v.2 { 0 -> b1, _ -> b2 }
b1:
  tail call wait(c.0, ())
b2:
  let s.3: obj = const \"left\"
  let u.4: unit = extern std.Prelude.println(s.3)
  let n.5: tobj = box 1
  return n.5
}
fn run_away(c.0: int, p.1: unit) -> tobj {
  let u.2: unit = extern std.Atomic.store(1, c.0)
  tail call forever(0)
}
fn forever(n.0: int) -> tobj {
  tail call forever(n.0)
}
",
        ));
        for mode in [CompileMode::Debug, CompileMode::Release] {
            let control = Arc::new(Control::new(Limits {
                workers: 2,
                ..Limits::default()
            }));
            let (host, out) = interrupting_host(&control);
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(mode)
                .with_control(control);
            let result = execute(&program, &link(&program), &config, host);
            assert_eq!(
                result.map(|_| ()).map_err(|error| error.to_string()),
                Err("interrupted in `<native code>`".to_string()),
                "{mode:?}"
            );
            assert_eq!(out.lock().unwrap().as_slice(), b"left\n", "{mode:?}");
        }
    }

    /// 中断の途中で戻る子は、その場で動いても、ほかのworkerに取られても、同じ内部の誤りでrunを終える。`exit`の
    /// 中断も、runを終える`exit`にはならない。LIRはエフェクトに型を付けないので、子に`exit`を書ける。1つの
    /// workerでは、左の子の戻りを`eml_rt_left`が確かめ、表示する右の子を動かさない。右の子の戻りは`eml_rt_join`が
    /// 確かめる。最後のプログラムでは、右の子が
    /// `Atomic`の数を1にするまで左の子が待つので、右の子はworker 1が取る。
    #[test]
    fn a_child_returning_in_an_abort_is_an_internal_error() {
        let quit = "\
fn quit(p.0: unit) -> tobj {
  let z.1: unit = extern std.Prelude.exit(3)
  let n.2: tobj = box 2
  return n.2
}
fn loud(p.0: unit) -> tobj {
  let s.1: obj = const \"right\"
  let u.2: unit = extern std.Prelude.println(s.1)
  let n.3: tobj = box 2
  return n.3
}
";
        let par = |left: &str, right: &str| {
            format!(
                "\
entry main
fn main() -> unit {{
  let t.0: obj = par (,) #0(&{left}, &{right})
  tail call show_pair(t.0)
}}
{quit}"
            )
        };
        let taken = "\
entry main
fn main() -> unit {
  let c.0: int = extern std.Atomic.new(0)
  let f.1: tobj = closure wait(c.0)
  let g.2: tobj = closure quit(c.0)
  let t.3: obj = par (,) #0(f.1, g.2)
  tail call show_pair(t.3)
}
fn wait(c.0: int, p.1: unit) -> tobj {
  let v.2: int = extern std.Atomic.load(c.0)
  switch v.2 { 0 -> b1, _ -> b2 }
b1:
  tail call wait(c.0, ())
b2:
  let n.3: tobj = box 1
  return n.3
}
fn quit(c.0: int, p.1: unit) -> tobj {
  let u.2: unit = extern std.Atomic.store(1, c.0)
  let z.3: unit = extern std.Prelude.exit(3)
  let n.4: tobj = box 2
  return n.4
}
";
        let cases = [
            (par("quit", "loud"), 1),
            (par("one", "quit"), 1),
            (taken.to_string(), 2),
        ];
        for (text, workers) in cases {
            let program = program(&with_prelude(&text));
            for mode in [CompileMode::Debug, CompileMode::Release] {
                let host = capture();
                let out = host.output();
                let config = RunConfig::new(Clock::virtual_time())
                    .with_mode(mode)
                    .with_control(Arc::new(Control::new(Limits {
                        workers,
                        ..Limits::default()
                    })));
                let result = execute(&program, &link(&program), &config, host.into_ref());
                assert_eq!(out.contents(), "", "{text}, {mode:?}");
                assert_eq!(
                    result.map(|_| ()).map_err(|error| error.to_string()),
                    Err(
                        "internal error: an abort reached the boundary of a par child \
                         in `<native code>`"
                            .to_string()
                    ),
                    "{text}, {mode:?}"
                );
            }
        }
    }

    /// 割り込みは、forkするrunもすぐに止める。止めるビットはrunの始めから立っているので、ループはどの項もコードを
    /// 動かす前にそれを読み、右の子は何も表示しない (docs/spec/scheduler.mdの「workerのループ」)。
    #[test]
    fn an_interrupt_stops_the_run_before_the_right_child_runs() {
        let program = program(&with_prelude(
            "\
entry main
fn main() -> unit {
  let t.0: obj = par (,) #0(&one, &noisy)
  tail call show_pair(t.0)
}
fn noisy(p.0: unit) -> tobj {
  let s.1: obj = const \"right\"
  let u.2: unit = extern std.Prelude.println(s.1)
  let n.3: tobj = box 2
  return n.3
}
",
        ));
        for sched in [Sched::InOrder, Sched::Seeded(1), Sched::Seeded(2026)] {
            let control = Arc::new(Control::new(Limits::default()));
            control.interrupt();
            let host = capture();
            let out = host.output();
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(CompileMode::Debug)
                .with_control(control)
                .with_sched(sched);
            let result = execute(&program, &link(&program), &config, host.into_ref());
            assert_eq!(out.contents(), "", "{sched:?}");
            assert!(
                result.as_ref().is_err_and(RuntimeError::interrupted),
                "{sched:?}: {result:?}"
            );
        }
    }

    /// 割り込みは子の中でもすぐに実行を止める。forkの後で左の子の表示が割り込みを立て、右の子の関数の入口の安全点が
    /// それを読むので、右の子は出力せず、誤りは右の子の関数を名指す。
    #[test]
    fn an_interrupt_raised_in_the_left_child_stops_at_the_entry_of_the_right_child() {
        let program = program(&with_prelude(
            "\
entry main
fn main() -> unit {
  let t.0: obj = par (,) #0(&loud, &noisy)
  tail call show_pair(t.0)
}
fn loud(p.0: unit) -> tobj {
  let s.1: obj = const \"left\"
  let u.2: unit = extern std.Prelude.println(s.1)
  let n.3: tobj = box 1
  return n.3
}
fn noisy(p.0: unit) -> tobj {
  let s.1: obj = const \"right\"
  let u.2: unit = extern std.Prelude.println(s.1)
  let n.3: tobj = box 2
  return n.3
}
",
        ));
        for mode in [CompileMode::Debug, CompileMode::Release] {
            let control = Arc::new(Control::new(Limits::default()));
            let (host, out) = interrupting_host(&control);
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(mode)
                .with_control(control);
            let result = execute(&program, &link(&program), &config, host);
            assert_eq!(
                result.map(|_| ()).map_err(|error| error.to_string()),
                Err("interrupted in `noisy`".to_string()),
                "{mode:?}"
            );
            assert_eq!(out.lock().unwrap().as_slice(), b"left\n", "{mode:?}");
        }
    }
}

/// 昇格前のfork (docs/spec/native.mdの「`par`」、「時計」)。forkは記録を輪に入れるだけで、左の子の中の入口が
/// `BEAT`回を超えるか、左の子がCの関数を呼ぶときにだけ昇格する。検査モードの`RunStats.promotions`で昇格の数を見る。
/// 手書きのLIRでは入口の数が関数の数で決まるので、拍がどの入口に来るかを数えられる。
mod latent {
    use super::*;

    use crate::common::native::{run_lir_stats, run_source_stats};

    /// 自分を`n`回末尾で呼び、`n + 1`回の入口を数える関数と、それを`2 × BEAT`回呼んでから1を返す左の子である。
    const SPIN: &str = "\
fn spin_tail(n.0: int) -> unit {
  switch n.0 { 0 -> b1, _ -> b2 }
b1:
  return ()
b2:
  let m.1: int = extern \"core.Prelude.Num Int.-\"(n.0, 1)
  tail call spin_tail(m.1)
}
fn long_one(p.0: unit) -> tobj {
  let u.1: unit = call spin_tail(8192)
  let n.2: tobj = box 1
  return n.2
}
";

    /// `main`を`PRELUDE`と`SPIN`とともに流し、出力と検査モードの`RunStats`を返す。
    fn stats(main: &str) -> (String, eml_runtime::RunStats) {
        let (out, result) = run_lir_stats(&with_prelude(&format!("{main}{SPIN}")));
        (out, result.unwrap_or_else(|error| panic!("{error}")))
    }

    /// 周ごとに`par`を持ち、2つの道で自分を末尾で呼ぶループ。`par`の記録の枠は周ごとに使い直し、どのforkも次の周の前に
    /// joinする。奇数の周の左の子は`BEAT`回を超えて回るので、その周の右の子だけが昇格する。昇格の回数とworkerの数に
    /// よらない出力は、関数の入口で数えるときと同じである (docs/spec/native.mdの「時計」)。
    #[test]
    fn a_loop_that_forks_each_round_reuses_its_record() {
        let src = "\
import std.Par
spin : Int -> Int -> <Panic> Int
spin n acc = if n == 0 then acc else spin (n - 1) (acc + 1)
go : Int -> List Int -> <Panic> List Int
go n acc =
  if n == 0 then acc
  else
    let long = if n % 2 == 1 then 9000 else 3
    let (a, b) = Par.par (fn () -> spin long 0) (fn () -> spin 3 n)
    if n % 2 == 1 then go (n - 1) (a + b :: acc) else go (n - 1) acc
total : List Int -> Int -> <Panic> Int
total xs acc = match xs with
  | [] -> acc
  | x :: rest -> total rest (acc + x)
main : Unit -> <IO, Panic> Unit
main () = println (show (total (go 20 []) 0))
";
        let (out, result) = run_source_stats(src);
        assert_eq!(out, "90130\n");
        assert_eq!(result.unwrap().promotions, 10);
        let program = eml_test_support::lir(src);
        for workers in [2, 4] {
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(CompileMode::Debug)
                .with_control(Arc::new(Control::new(Limits {
                    workers,
                    ..Limits::default()
                })));
            let host = capture();
            let text = host.output();
            let finished = execute(&program, &link(&program), &config, host.into_ref());
            assert_eq!(finished.unwrap().stats.promotions, 10, "{workers}");
            assert_eq!(text.contents(), out, "{workers}");
        }
    }

    /// 左の子が`BEAT`回を超える入口を数えると、右の子は1回昇格する。短い左の子では昇格しない。
    #[test]
    fn a_long_left_child_promotes_once_and_a_short_one_never() {
        for (left, promotions) in [("long_one", 1), ("one", 0)] {
            let (out, stats) = stats(&format!(
                "\
entry main
fn main() -> unit {{
  let t.0: obj = par (,) #0(&{left}, &two)
  tail call show_pair(t.0)
}}
"
            ));
            assert_eq!(out, "1\n2\n", "{left}");
            assert_eq!(stats.promotions, promotions, "{left}");
        }
    }

    /// 昇格した右の子は空の輪で始まるので、その中の短いforkは昇格しない。
    #[test]
    fn a_short_fork_in_a_promoted_right_child_stays_latent() {
        let (out, stats) = stats(
            "\
entry main
fn main() -> unit {
  let t.0: obj = par (,) #0(&long_one, &inner)
  tail call show_pair(t.0)
}
fn inner(p.0: unit) -> tobj {
  let t.1: obj = par (,) #0(&one, &two)
  let (a.2: tobj, b.3: tobj) = unbox t.1 (,)
  let m.4: int = unbox a.2
  let n.5: int = unbox b.3
  decref t.1
  let s.6: int = extern \"core.Prelude.Num Int.+\"(m.4, n.5)
  let r.7: tobj = box s.6
  return r.7
}
",
        );
        assert_eq!(out, "1\n3\n");
        assert_eq!(stats.promotions, 1);
    }

    /// 長い左の子の中の3つの入れ子のforkは、拍ごとに古いものから1つずつ昇格する。どの右の子の閉包が届く物体の数も違う
    /// (外から1、3、7個と閉包) ので、`shared_objects`が、どのforkが昇格したかを表す。
    #[test]
    fn nested_latent_forks_are_promoted_oldest_first() {
        let program = |n: u32| {
            format!(
                "\
entry main
fn main() -> unit {{
  let x.0: obj = con (,) #0(#1, #2)
  let f.1: tobj = closure keep(x.0)
  let t.2: obj = par (,) #0(&middle, f.1)
  decref t.2
  return ()
}}
fn middle(p.0: unit) -> tobj {{
  let a.1: obj = con (,) #0(#1, #2)
  let b.2: obj = con (,) #0(#3, #4)
  let y.3: obj = con (,) #0(a.1, b.2)
  let f.4: tobj = closure keep(y.3)
  let t.5: obj = par (,) #0(&inner, f.4)
  decref t.5
  let n.6: tobj = box 1
  return n.6
}}
fn inner(p.0: unit) -> tobj {{
  let a.1: obj = con (,) #0(#1, #2)
  let b.2: obj = con (,) #0(#3, #4)
  let c.3: obj = con (,) #0(a.1, b.2)
  let d.4: obj = con (,) #0(#5, #6)
  let e.5: obj = con (,) #0(#7, #8)
  let g.6: obj = con (,) #0(d.4, e.5)
  let z.7: obj = con (,) #0(c.3, g.6)
  let f.8: tobj = closure keep(z.7)
  let t.9: obj = par (,) #0(&spun, f.8)
  decref t.9
  let n.10: tobj = box 1
  return n.10
}}
fn spun(p.0: unit) -> tobj {{
  let u.1: unit = call spin_tail({n})
  let n.2: tobj = box 1
  return n.2
}}
fn keep(x.0: obj, p.1: unit) -> tobj {{
  decref x.0
  let n.2: tobj = box 2
  return n.2
}}
"
            )
        };
        let seen = [6000, 10000, 14000].map(|n| {
            let (out, stats) = stats(&program(n));
            assert_eq!(out, "", "{n}");
            (stats.promotions, stats.shared_objects)
        });
        assert_eq!(seen, [(1, 2), (2, 6), (3, 14)]);
    }

    /// 拍が中断の途中の入口に来ると、昇格せずに時計を`BEAT`に戻す。左の子は`spin_tail(k)`の後に`try_panic`の下で
    /// panicし、捕まえる。中断が着地した後の`prompt$`の入口は、`abort`のバイトが立ったまま走るyieldの途中の入口である
    /// (docs/spec/native.mdの「巻き戻しの地点」)。forkの後の入口は、`catches`、`spin_tail`の`k + 1`回、`try_panic`、
    /// `boom`、`panicked$entry`、`prompt$`、`panicked$clause`の順である。`BEAT + 1`番目の入口が`prompt$`になる`k`
    /// (4091) では、拍は昇格せず、左の子は次の拍の前に戻るので、昇格は0回である。その前後の`k`では、拍はyieldの外の
    /// 入口に来て昇格する。4089では入口が`BEAT + 1`回に届かない (docs/spec/native.mdの「時計」)。
    #[test]
    fn a_beat_in_an_abort_promotes_nothing() {
        let seen: Vec<(u32, u64)> = (4089..=4092)
            .map(|k| {
                let (out, stats) = stats(&format!(
                    "\
entry main
fn main() -> unit {{
  let t.0: obj = par (,) #0(&catches, &two)
  tail call show_pair(t.0)
}}
fn catches(p.0: unit) -> tobj {{
  let u.1: unit = call spin_tail({k})
  let c.2: tobj = box 42
  tail call try_panic(&boom, c.2)
}}
"
                ));
                assert_eq!(out, "42\n2\n", "{k}");
                (k, stats.promotions)
            })
            .collect();
        assert_eq!(seen, [(4089, 0), (4090, 1), (4091, 0), (4092, 1)]);
    }

    /// 昇格前のforkがある長い左の子の中で`Gen`のhandlerがyieldしても、結果は変わらない。拍はyieldの外の入口でだけ
    /// 昇格するので、昇格は1回である。`hide`は、handlerの特殊化がyieldを消さないよう、生産者を箱に隠す。
    #[test]
    fn yields_in_a_long_left_child_keep_their_result() {
        let (out, result) = run_source_stats(
            "\
import std.Par
effect Gen where
  emit : Int -> Unit
count : Int -> <Gen, Panic> Unit
count n =
  if n == 0 then ()
  else
    emit n
    count (n - 1)
data Box a = | Box a
hide : Int -> a -> <Panic> Box a
hide n x = if n <= 0 then Box x else hide (n - 1) x
gather : (Unit -> <Gen, Panic> Unit) -> <Panic> List Int
gather producer =
  let Box p = hide 1 producer
  handle p () with
    | ctl emit x k -> x :: k ()
    | return _ -> []
sum : List Int -> <Panic> Int
sum xs = match xs with
  | [] -> 0
  | x :: rest -> x + sum rest
main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> sum (gather (fn () -> count 3000))) (fn () -> 2)
  println (show (a, b))
",
        );
        let stats = result.unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(out, "(4501500, 2)\n");
        assert!(stats.yields > 0, "{stats:?}");
        assert_eq!(stats.promotions, 1);
    }

    /// 左の子がCの関数を呼ぶ前に、輪のforkをすべて昇格する。左の子は短くても、昇格は1回である
    /// (docs/spec/native.mdの「Cの関数の呼び出し」)。
    #[test]
    fn a_c_call_in_the_left_child_promotes() {
        let (out, result) = run_source_stats(
            "\
link on linux \"libm.so.6\"
link on macos \"m\"
link on windows \"ucrtbase\"
import std.Par
import std.Float
extern \"C\" pure symbol \"cos\" ccos : Float -> Float
main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> Float.truncate (ccos 0.0)) (fn () -> 2)
  println (show (a, b))
",
        );
        let stats = result.unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(out, "(1, 2)\n");
        assert_eq!(stats.promotions, 1);
    }
}
