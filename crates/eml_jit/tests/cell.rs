//! `std.Arena`のセルの行の下ろし方の固定 (docs/spec/native.mdの「行の下ろし方」)。速いコードの`get`、`set`、`swap`は
//! エントリを呼ばずに、`Ref`の語の指すslotをインラインで読み書きする。`get`のロードから`dup`の終わりまでに呼ぶのは
//! `dup`の遅い道だけである。検査モードのコードは、ほかの呼ぶ行と同じくエントリを1回呼び、slotに触らない。
#![cfg(not(miri))]
use crate::common::native::{clif, clif_checked};

const GET: &str = "\
entry f
fn f(r.0: int) -> tobj {
  let v.1: tobj = extern std.Arena.get(r.0)
  return v.1
}
";

const SET: &str = "\
entry f
fn f(r.0: int, x.1: tobj) -> unit {
  let u.2: unit = extern std.Arena.set(r.0, x.1)
  return u.2
}
";

const SWAP: &str = "\
entry f
fn f(r.0: int, x.1: tobj) -> tobj {
  let v.2: tobj = extern std.Arena.swap(r.0, x.1)
  return v.2
}
";

/// `get`を値として使うときに、変換が作る包む関数の形。型`Ref h Int -> Int`の参照なので、結果を`unbox`する
/// (docs/spec/core-ir.mdの「変換の規則」)。
const GET_VALUE: &str = "\
entry main$extern0
fn main$extern0(p.0: int) -> int {
  let t.1: tobj = extern std.Arena.get(p.0)
  let n.2: int = unbox t.1
  decref t.1
  return n.2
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

/// 最初の引数`v1` (`Ref`の語) が指すslotのロードとストアの数。
fn slot_accesses(clif: &str) -> (usize, usize) {
    let lines = || clif.lines().map(str::trim);
    let loads = lines()
        .filter(|line| line.ends_with(" = load.i64 notrap aligned v1"))
        .count();
    let stores = lines()
        .filter(|line| line.starts_with("store") && line.ends_with(", v1"))
        .count();
    (loads, stores)
}

#[test]
fn a_fast_get_is_a_load_and_a_dup() {
    let fast = clif(GET, "f");
    assert_eq!(slot_accesses(&fast), (1, 0), "{fast}");
    // ロードと`dup`の間に、`dup`の遅い道のほかの呼び出しはない
    assert_eq!(calls(&fast), 1, "{fast}");
    assert_eq!(calls_to(&fast, "eml_rt_dup_slow"), 1, "{fast}");
    assert_eq!(lines_with(&fast, "eml_x_"), 0, "{fast}");
    insta::assert_snapshot!(fast, @"
    function %f:f(i64, i64) -> i64 tail {
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_dup_slow sig2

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
        jump block6

    block3:
        v17 = load.i64 notrap aligned v1
        v18 = iconst.i64 1
        v19 = band v17, v18  ; v18 = 1
        brif v19, block10, block11

    block11:
        v20 = load.i32 notrap aligned v17
        v21 = iconst.i32 -1
        v22 = iadd v20, v21  ; v21 = -1
        v23 = iconst.i32 0x7fff_fffe
        v24 = icmp ult v22, v23  ; v23 = 0x7fff_fffe
        brif v24, block7, block8

    block7:
        v25 = iconst.i32 1
        v26 = iadd.i32 v20, v25  ; v25 = 1
        store notrap aligned v26, v17
        jump block10

    block8:
        brif.i32 v20, block9, block10

    block9 cold:
        call fn2(v0, v17)
        jump block10

    block10:
        return v17

    block6 cold:
        v27 = iconst.i64 1
        return v27  ; v27 = 1
    }
    ");
}

#[test]
fn a_fast_set_stores_and_releases_the_old_value() {
    let fast = clif(SET, "f");
    assert_eq!(slot_accesses(&fast), (1, 1), "{fast}");
    assert_eq!(calls_to(&fast, "eml_rt_decref_slow"), 1, "{fast}");
    assert_eq!(lines_with(&fast, "eml_x_"), 0, "{fast}");
    insta::assert_snapshot!(fast, @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_rt_decref_slow sig3

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v0+72
        v4 = iconst.i64 -1
        v5 = iadd v3, v4  ; v4 = -1
        store notrap aligned v5, v0+72
        v6 = iconst.i64 0
        v7 = icmp slt v5, v6  ; v6 = 0
        brif v7, block1, block4

    block4:
        v8 = load.i64 notrap aligned v0+40
        v9 = load.i32 notrap aligned volatile v8
        v10 = iconst.i32 0
        v11 = icmp ne v9, v10  ; v10 = 0
        brif v11, block1, block5

    block5:
        v12 = get_stack_pointer.i64 
        v13 = load.i64 notrap aligned v0+48
        v14 = icmp ult v12, v13
        brif v14, block1, block3

    block1 cold:
        v15 = func_addr.i64 fn0
        v16 = iconst.i64 -9223372036854775806
        v17 = call fn1(v0, v15, v16)  ; v16 = -9223372036854775806
        brif v17, block2, block3

    block2 cold:
        call fn2(v0, v2)
        jump block6

    block3:
        v18 = load.i64 notrap aligned v1
        store.i64 notrap aligned v2, v1
        v19 = iconst.i64 1
        v20 = band v18, v19  ; v19 = 1
        brif v20, block10, block11

    block11:
        v21 = load.i32 notrap aligned v18
        v22 = iconst.i32 -2
        v23 = iadd v21, v22  ; v22 = -2
        v24 = iconst.i32 0x7fff_fffd
        v25 = icmp ult v23, v24  ; v24 = 0x7fff_fffd
        brif v25, block7, block8

    block7:
        v26 = iconst.i32 -1
        v27 = iadd.i32 v21, v26  ; v26 = -1
        store notrap aligned v27, v18
        jump block10

    block8:
        brif.i32 v21, block9, block10

    block9 cold:
        call fn3(v0, v18)
        jump block10

    block10:
        v28 = iconst.i64 1
        v29 = iconst.i64 1
        return v29  ; v29 = 1

    block6 cold:
        v30 = iconst.i64 1
        return v30  ; v30 = 1
    }
    ");
}

#[test]
fn a_fast_swap_touches_no_count() {
    let fast = clif(SWAP, "f");
    assert_eq!(slot_accesses(&fast), (1, 1), "{fast}");
    assert_eq!(calls_to(&fast, "eml_rt_dup_slow"), 0, "{fast}");
    assert_eq!(calls_to(&fast, "eml_rt_decref_slow"), 0, "{fast}");
    assert_eq!(lines_with(&fast, "eml_x_"), 0, "{fast}");
    insta::assert_snapshot!(fast, @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v0+72
        v4 = iconst.i64 -1
        v5 = iadd v3, v4  ; v4 = -1
        store notrap aligned v5, v0+72
        v6 = iconst.i64 0
        v7 = icmp slt v5, v6  ; v6 = 0
        brif v7, block1, block4

    block4:
        v8 = load.i64 notrap aligned v0+40
        v9 = load.i32 notrap aligned volatile v8
        v10 = iconst.i32 0
        v11 = icmp ne v9, v10  ; v10 = 0
        brif v11, block1, block5

    block5:
        v12 = get_stack_pointer.i64 
        v13 = load.i64 notrap aligned v0+48
        v14 = icmp ult v12, v13
        brif v14, block1, block3

    block1 cold:
        v15 = func_addr.i64 fn0
        v16 = iconst.i64 -9223372036854775806
        v17 = call fn1(v0, v15, v16)  ; v16 = -9223372036854775806
        brif v17, block2, block3

    block2 cold:
        call fn2(v0, v2)
        jump block6

    block3:
        v18 = load.i64 notrap aligned v1
        store.i64 notrap aligned v2, v1
        return v18

    block6 cold:
        v19 = iconst.i64 1
        return v19  ; v19 = 1
    }
    ");
}

/// 値として使う`get`の包む関数も、エントリを呼ばない (docs/spec/native.mdの「行の下ろし方」)。
#[test]
fn a_get_used_as_a_value_is_inline() {
    let fast = clif(GET_VALUE, "main$extern0");
    assert_eq!(slot_accesses(&fast), (1, 0), "{fast}");
    assert_eq!(lines_with(&fast, "eml_x_"), 0, "{fast}");
    assert_eq!(calls_to(&fast, "eml_rt_dup_slow"), 1, "{fast}");
    insta::assert_snapshot!(fast, @"
    function %f:main$extern0(i64, i64) -> i64 tail {
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        fn0 = colocated %f:main$extern0 sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_dup_slow sig2
        fn3 = %eml_rt_decref_slow sig3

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
        jump block6

    block3:
        v17 = load.i64 notrap aligned v1
        v18 = iconst.i64 1
        v19 = band v17, v18  ; v18 = 1
        brif v19, block10, block11

    block11:
        v20 = load.i32 notrap aligned v17
        v21 = iconst.i32 -1
        v22 = iadd v20, v21  ; v21 = -1
        v23 = iconst.i32 0x7fff_fffe
        v24 = icmp ult v22, v23  ; v23 = 0x7fff_fffe
        brif v24, block7, block8

    block7:
        v25 = iconst.i32 1
        v26 = iadd.i32 v20, v25  ; v25 = 1
        store notrap aligned v26, v17
        jump block10

    block8:
        brif.i32 v20, block9, block10

    block9 cold:
        call fn2(v0, v17)
        jump block10

    block10:
        v28 = iconst.i64 1
        v29 = band.i64 v17, v28  ; v28 = 1
        brif v29, block12, block13

    block12:
        v30 = iconst.i64 1
        v31 = sshr.i64 v17, v30  ; v30 = 1
        jump block14(v31)

    block13:
        v32 = load.i64 notrap aligned v17+8
        jump block14(v32)

    block14(v27: i64):
        v33 = iconst.i64 1
        v34 = band.i64 v17, v33  ; v33 = 1
        brif v34, block18, block19

    block19:
        v35 = load.i32 notrap aligned v17
        v36 = iconst.i32 -2
        v37 = iadd v35, v36  ; v36 = -2
        v38 = iconst.i32 0x7fff_fffd
        v39 = icmp ult v37, v38  ; v38 = 0x7fff_fffd
        brif v39, block15, block16

    block15:
        v40 = iconst.i32 -1
        v41 = iadd.i32 v35, v40  ; v40 = -1
        store notrap aligned v41, v17
        jump block18

    block16:
        brif.i32 v35, block17, block18

    block17 cold:
        call fn3(v0, v17)
        jump block18

    block18:
        return v27

    block6 cold:
        v42 = iconst.i64 0
        return v42  ; v42 = 0
    }
    ");
}

#[test]
fn checked_calls_the_entries() {
    for (text, symbol) in [
        (GET, "eml_x_HeapGet"),
        (SET, "eml_x_HeapSet"),
        (SWAP, "eml_x_HeapSwap"),
    ] {
        let checked = clif_checked(text, "f");
        assert_eq!(calls_to(&checked, symbol), 1, "{checked}");
        assert_eq!(slot_accesses(&checked), (0, 0), "{checked}");
        assert_eq!(calls_to(&checked, "eml_rt_dup_slow"), 0, "{checked}");
        assert_eq!(calls_to(&checked, "eml_rt_decref_slow"), 0, "{checked}");
    }
    insta::assert_snapshot!(clif_checked(SET, "f"), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64) -> i64 c
        sig4 = (i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_x_HeapSet sig3
        fn4 = %eml_rt_audit_count sig4

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v0+72
        v4 = iconst.i64 -1
        v5 = iadd v3, v4  ; v4 = -1
        store notrap aligned v5, v0+72
        v6 = iconst.i64 0
        v7 = icmp slt v5, v6  ; v6 = 0
        brif v7, block1, block4

    block4:
        v8 = load.i64 notrap aligned v0+40
        v9 = load.i32 notrap aligned volatile v8
        v10 = iconst.i32 0
        v11 = icmp ne v9, v10  ; v10 = 0
        brif v11, block1, block5

    block5:
        v12 = get_stack_pointer.i64 
        v13 = load.i64 notrap aligned v0+48
        v14 = icmp ult v12, v13
        brif v14, block1, block3

    block1 cold:
        v15 = func_addr.i64 fn0
        v16 = iconst.i64 -9223372036854775806
        v17 = call fn1(v0, v15, v16)  ; v16 = -9223372036854775806
        brif v17, block2, block3

    block2 cold:
        call fn2(v0, v2)
        jump block6

    block3:
        v18 = call fn3(v0, v1, v2)
        v19 = iconst.i64 1
        return v19  ; v19 = 1

    block6 cold:
        v20 = iconst.i64 2
        call fn4(v0, v20)  ; v20 = 2
        v21 = iconst.i64 1
        return v21  ; v21 = 1
    }
    ");
}

/// ソースで値として使う`get`も、速いコードではエントリを呼ばない。`List.map get refs`はoptimizeが`map`を写して
/// `get`を直接呼ぶ形にし、箱に隠した`get`は変換が作る包む関数`main$extern0`を通る。どちらの関数の速いCLIFも
/// `eml_x_`のエントリを呼ばず、検査モードのCLIFはエントリを呼ぶ (docs/spec/native.mdの「行の下ろし方」)。
#[test]
fn a_get_used_as_a_value_calls_no_entry() {
    let source = "import std.Arena (Heap, Ref, NewArena (..), finish, ref, get)
import std.List

data Box a = | Box a

hide : Int -> a -> <Panic> Box a
hide n x = if n <= 0 then Box x else hide (n - 1) x

main : Unit -> <IO, Panic> Unit
main () =
  let New own = Arena.new ()
  let total = finish own (fn rg ->
    let refs = [ref rg 1, ref rg 2, ref rg 3]
    let Box read = hide 1 get
    let direct = List.fold (fn a b -> a + b) 0 (List.map get refs)
    List.fold (fn a b -> a + b) direct (List.map read refs))
  println (show total)
";
    let text = eml_lir::text::write(&eml_test_support::erase_origins(&eml_test_support::lir(
        source,
    )));
    let getters: Vec<&str> = text
        .split("\n}\n")
        .filter(|function| function.contains("extern std.Arena.get("))
        .filter_map(|function| {
            let header = function.lines().find(|line| line.contains("fn "))?;
            let name = header.split("fn ").nth(1)?.split('(').next()?;
            Some(name.trim_matches('"'))
        })
        .collect();
    assert_eq!(getters.len(), 2, "{text}");
    assert!(getters.contains(&"main$extern0"), "{getters:?}");
    for name in getters {
        let fast = clif(&text, name);
        assert_eq!(lines_with(&fast, "eml_x_"), 0, "{name}\n{fast}");
        let checked = clif_checked(&text, name);
        assert_eq!(calls_to(&checked, "eml_x_HeapGet"), 1, "{name}\n{checked}");
    }
    let wrapper = clif(&text, "main$extern0");
    assert_eq!(slot_accesses(&wrapper), (1, 0), "{wrapper}");
    assert_eq!(calls(&wrapper), 2, "{wrapper}");
}
