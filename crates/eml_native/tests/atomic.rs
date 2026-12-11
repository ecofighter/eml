//! `Std.Atomic`の行の下ろし方の固定 (docs/spec/native.mdの「行の下ろし方」)。速いコードの`add`、`load`、`store`は
//! 呼び出しのないアトミックな命令1つである。検査モードのコードは、ほかの呼ぶ行と同じくエントリを1回呼び、アトミックな
//! 命令を持たない。コンパイルしたコードを、`eml_x_AtomicNew`のエントリが作った語で動かすテストもここに置く。
#![cfg(not(miri))]
use std::sync::Arc;

use eml_heap::{Control, Ctx, Fast, Limits};
use eml_io::Clock;
use eml_native::{Arg, NativeMachine};
use eml_runtime::{Kind, RunConfig};

use crate::common::native::{clif, clif_checked, host, options, program};

const ADD: &str = "\
fn f(c.0: int) -> int {
  let r.1: int = extern Std.Atomic.add(3, c.0)
  return r.1
}
";

const LOAD_AND_STORE: &str = "\
fn f(c.0: int) -> int {
  let v.1: int = extern Std.Atomic.load(c.0)
  let u.2: unit = extern Std.Atomic.store(v.1, c.0)
  return v.1
}
";

/// CLIFの中で`pattern`を持つ行の数。
fn lines_with(clif: &str, pattern: &str) -> usize {
    clif.lines().filter(|line| line.contains(pattern)).count()
}

/// 記号`symbol`の関数を呼ぶ行の数。
fn calls_to(clif: &str, symbol: &str) -> usize {
    let declared = format!("%{symbol} ");
    clif.lines()
        .find_map(|line| {
            let (name, rest) = line.trim().split_once(" = ")?;
            rest.contains(&declared).then(|| format!("call {name}("))
        })
        .map_or(0, |call| lines_with(clif, &call))
}

/// 入口の冷たい道の`eml$raise`のほかに、関数が呼ぶものの数。
fn calls(clif: &str) -> usize {
    lines_with(clif, "call fn") - calls_to(clif, "eml$raise")
}

#[test]
fn add_is_one_instruction() {
    let fast = clif(ADD, "f");
    assert_eq!(lines_with(&fast, "atomic_rmw.i64 "), 1, "{fast}");
    assert_eq!(lines_with(&fast, "atomic_"), 1, "{fast}");
    assert_eq!(calls(&fast), 0, "{fast}");
    insta::assert_snapshot!(fast, @"
    function %f:f(i64, i64) -> i64 tail {
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1

    block0(v0: i64, v1: i64):
        v2 = load.i64 notrap aligned v0+40
        v3 = load.i32 notrap aligned v2
        v4 = iconst.i32 0
        v5 = icmp ne v3, v4  ; v4 = 0
        v6 = get_stack_pointer.i64 
        v7 = load.i64 notrap aligned v0+48
        v8 = icmp ult v6, v7
        v9 = bor v5, v8
        brif v9, block1, block3

    block1 cold:
        v10 = func_addr.i64 fn0
        v11 = iconst.i64 -9223372036854775806
        v12 = call fn1(v0, v10, v11)  ; v11 = -9223372036854775806
        brif v12, block2, block3

    block2 cold:
        v13 = iconst.i64 0
        return v13  ; v13 = 0

    block3:
        v14 = iconst.i64 3
        v15 = atomic_rmw.i64 notrap aligned add v1, v14  ; v14 = 3
        v16 = iadd v15, v14  ; v14 = 3
        return v16
    }
    ");
}

#[test]
fn load_and_store_are_one_instruction() {
    let fast = clif(LOAD_AND_STORE, "f");
    assert_eq!(lines_with(&fast, "atomic_load.i64 "), 1, "{fast}");
    assert_eq!(lines_with(&fast, "atomic_store "), 1, "{fast}");
    assert_eq!(lines_with(&fast, "atomic_"), 2, "{fast}");
    assert_eq!(calls(&fast), 0, "{fast}");
    insta::assert_snapshot!(fast, @"
    function %f:f(i64, i64) -> i64 tail {
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1

    block0(v0: i64, v1: i64):
        v2 = load.i64 notrap aligned v0+40
        v3 = load.i32 notrap aligned v2
        v4 = iconst.i32 0
        v5 = icmp ne v3, v4  ; v4 = 0
        v6 = get_stack_pointer.i64 
        v7 = load.i64 notrap aligned v0+48
        v8 = icmp ult v6, v7
        v9 = bor v5, v8
        brif v9, block1, block3

    block1 cold:
        v10 = func_addr.i64 fn0
        v11 = iconst.i64 -9223372036854775806
        v12 = call fn1(v0, v10, v11)  ; v11 = -9223372036854775806
        brif v12, block2, block3

    block2 cold:
        v13 = iconst.i64 0
        return v13  ; v13 = 0

    block3:
        v14 = atomic_load.i64 notrap aligned v1
        atomic_store notrap aligned v14, v1
        v15 = iconst.i64 1
        return v14
    }
    ");
}

#[test]
fn checked_calls_the_entry() {
    let add = clif_checked(ADD, "f");
    assert_eq!(lines_with(&add, "atomic_"), 0, "{add}");
    assert_eq!(calls_to(&add, "eml_x_AtomicAdd"), 1, "{add}");
    let both = clif_checked(LOAD_AND_STORE, "f");
    assert_eq!(lines_with(&both, "atomic_"), 0, "{both}");
    assert_eq!(calls_to(&both, "eml_x_AtomicLoad"), 1, "{both}");
    assert_eq!(calls_to(&both, "eml_x_AtomicStore"), 1, "{both}");
    insta::assert_snapshot!(add, @"
    function %f:f(i64, i64) -> i64 tail {
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_x_AtomicAdd sig3

    block0(v0: i64, v1: i64):
        v2 = load.i64 notrap aligned v0+40
        v3 = load.i32 notrap aligned v2
        v4 = iconst.i32 0
        v5 = icmp ne v3, v4  ; v4 = 0
        v6 = get_stack_pointer.i64 
        v7 = load.i64 notrap aligned v0+48
        v8 = icmp ult v6, v7
        v9 = bor v5, v8
        brif v9, block1, block3

    block1 cold:
        v10 = func_addr.i64 fn0
        v11 = iconst.i64 -9223372036854775806
        v12 = call fn1(v0, v10, v11)  ; v11 = -9223372036854775806
        brif v12, block2, block3

    block2 cold:
        v13 = iconst.i64 2
        call fn2(v0, v13)  ; v13 = 2
        v14 = iconst.i64 0
        return v14  ; v14 = 0

    block3:
        v15 = iconst.i64 3
        v16 = call fn3(v0, v15, v1)  ; v15 = 3
        v17 = load.i64 notrap aligned v0+32
        brif v17, block4, block6

    block4 cold:
        v18 = func_addr.i64 fn0
        v19 = iconst.i64 2
        v20 = call fn1(v0, v18, v19)  ; v19 = 2
        jump block5

    block5 cold:
        v21 = iconst.i64 2
        call fn2(v0, v21)  ; v21 = 2
        v22 = iconst.i64 0
        return v22  ; v22 = 0

    block6:
        return v16
    }
    ");
    insta::assert_snapshot!(both, @"
    function %f:f(i64, i64) -> i64 tail {
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) -> i64 c
        sig4 = (i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_x_AtomicLoad sig3
        fn4 = %eml_x_AtomicStore sig4

    block0(v0: i64, v1: i64):
        v2 = load.i64 notrap aligned v0+40
        v3 = load.i32 notrap aligned v2
        v4 = iconst.i32 0
        v5 = icmp ne v3, v4  ; v4 = 0
        v6 = get_stack_pointer.i64 
        v7 = load.i64 notrap aligned v0+48
        v8 = icmp ult v6, v7
        v9 = bor v5, v8
        brif v9, block1, block3

    block1 cold:
        v10 = func_addr.i64 fn0
        v11 = iconst.i64 -9223372036854775806
        v12 = call fn1(v0, v10, v11)  ; v11 = -9223372036854775806
        brif v12, block2, block3

    block2 cold:
        v13 = iconst.i64 2
        call fn2(v0, v13)  ; v13 = 2
        v14 = iconst.i64 0
        return v14  ; v14 = 0

    block3:
        v15 = call fn3(v0, v1)
        v16 = load.i64 notrap aligned v0+32
        brif v16, block4, block6

    block4 cold:
        v17 = func_addr.i64 fn0
        v18 = iconst.i64 2
        v19 = call fn1(v0, v17, v18)  ; v18 = 2
        jump block5

    block5 cold:
        v20 = iconst.i64 2
        call fn2(v0, v20)  ; v20 = 2
        v21 = iconst.i64 0
        return v21  ; v21 = 0

    block6:
        v22 = call fn4(v0, v15, v1)
        v23 = load.i64 notrap aligned v0+32
        brif v23, block7, block9

    block7 cold:
        v24 = func_addr.i64 fn0
        v25 = iconst.i64 10
        v26 = call fn1(v0, v24, v25)  ; v25 = 10
        jump block8

    block8 cold:
        v27 = iconst.i64 2
        call fn2(v0, v27)  ; v27 = 2
        v28 = iconst.i64 0
        return v28  ; v28 = 0

    block9:
        return v15
    }
    ");
}

/// 3つの行をそれぞれ1つずつ持つ関数。`store`の関数は書いた後の欄を読まずに0を返すので、書いた値はRustのエントリで読む。
const RUN: &str = "\
fn add(n.0: int, c.1: int) -> int {
  let r.2: int = extern Std.Atomic.add(n.0, c.1)
  return r.2
}
fn load(c.0: int) -> int {
  let v.1: int = extern Std.Atomic.load(c.0)
  return v.1
}
fn store(n.0: int, c.1: int) -> int {
  let u.2: unit = extern Std.Atomic.store(n.0, c.1)
  return 0
}
";

/// 記号`symbol`のエントリを速いモードの記述子から取る。呼ぶ側はそれを`ctx`と`int`を1つ取って`int`を返す関数として
/// 呼ぶので、記述子がその型を述べることを先に確かめる。
fn entry(symbol: &str) -> *const u8 {
    let entry = eml_runtime::entries::<Fast>()
        .find(|entry| entry.symbol == symbol)
        .unwrap_or_else(|| panic!("no entry {symbol}"));
    assert_eq!(
        (entry.params, entry.result),
        (&[Kind::I64][..], Some(Kind::I64)),
        "{symbol}"
    );
    (entry.address)()
}

/// エントリ`eml_x_AtomicNew`で`n`を持つ欄を作り、その語を返す。`new`の行はまだ下ろさないので、語はRustから作る。
fn new_counter(n: i64) -> i64 {
    let mut ctx = Ctx::<Fast>::new(Arc::new(Control::new(Limits::default())), host());
    // SAFETY: 記述子の行は`ctx`と`int`を1つ取って`int`を返す。表が満ちていなければエントリは`ctx.runtime()`を読まない
    unsafe {
        let new = std::mem::transmute::<*const u8, unsafe extern "C" fn(*mut Ctx<Fast>, i64) -> i64>(
            entry("eml_x_AtomicNew"),
        );
        new(&mut ctx, n)
    }
}

/// エントリ`eml_x_AtomicLoad`で、語`c`の欄の値をRustから読む。
fn read(c: i64) -> i64 {
    let mut ctx = Ctx::<Fast>::new(Arc::new(Control::new(Limits::default())), host());
    // SAFETY: 記述子の行は`ctx`と`int`を1つ取って`int`を返す。`c`は`new_counter`が返した語なので、エントリは
    // `ctx.runtime()`を読まない
    unsafe {
        let load = std::mem::transmute::<*const u8, unsafe extern "C" fn(*mut Ctx<Fast>, i64) -> i64>(
            entry("eml_x_AtomicLoad"),
        );
        load(&mut ctx, c)
    }
}

/// `config`のマシンに`RUN`を読み込み、関数を順に呼ぶ。`mode`は落ちたときにどちらのモードかを示す。runは呼び出しごとに新しいが、欄はプロセスの表にあるので残る。
fn runs_on(mode: &str, config: &RunConfig) {
    let program = program(RUN);
    let mut machine = NativeMachine::new(config, host());
    machine
        .load(&program, &eml_test_support::link(&program))
        .unwrap_or_else(|error| panic!("{error:?}"));
    let mut call = |name: &str, args: &[i64]| -> i64 {
        let args: Vec<Arg> = args.iter().map(|&n| Arg::I64(n)).collect();
        // SAFETY: R-5: 関数は空の`evv`で前提を満たし、`Counter`の位置の引数はどれも`new_counter`が返した語である
        let results = unsafe { machine.call(name, &args, options()) }
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let [Arg::I64(n)] = results[..] else {
            panic!("{name} returns {results:?}");
        };
        n
    };
    let c = new_counter(40);
    let d = new_counter(-1);
    // `add`は足した後の値を返し、引数の順は数、語である
    assert_eq!(call("add", &[2, c]), 42, "{mode}");
    assert_eq!(call("add", &[-50, c]), -8, "{mode}");
    assert_eq!(call("load", &[c]), -8, "{mode}");
    assert_eq!(read(c), -8, "{mode}");
    assert_eq!(call("store", &[i64::MAX, c]), 0, "{mode}");
    assert_eq!(read(c), i64::MAX, "{mode}");
    assert_eq!(call("load", &[c]), i64::MAX, "{mode}");
    // 64ビットで巻き戻る
    assert_eq!(call("add", &[1, c]), i64::MIN, "{mode}");
    // ほかの欄は変わらない
    assert_eq!(call("load", &[d]), -1, "{mode}");
    machine.close();
}

#[test]
fn the_rows_run_on_a_word_of_new() {
    runs_on("fast", &RunConfig::new(Clock::virtual_time()));
    runs_on(
        "checked",
        &RunConfig::new(Clock::virtual_time()).with_debug_heap(true),
    );
}
