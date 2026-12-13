//! ガードした行 (docs/spec/native.mdの「行の下ろし方」)。形ごとに速いCLIFと検査モードのCLIFを固定し、行ごとに両方の
//! モードの結果を比べ、見張りより前に読み込みが動いていないことを、写されていない番地の添字で確かめる
//! (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
#![cfg(not(miri))]

use eml_io::Clock;
use eml_jit::{Arg, NativeMachine};
use eml_native::rows::Elem;
use eml_runtime::RunConfig;

use crate::common::native::{self as common, agree, called_in_checked, clif, native};

/// `Length(Text)`の形。長さの語を読むだけで、見張りも遅い道もない。
#[test]
fn a_text_length() {
    let text = "\
fn f(borrowed s.0: obj) -> int {
  let n.1: int = extern Std.String.byte_length(s.0)
  return n.1
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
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
        v14 = load.i64 notrap aligned v1+8
        return v14
    }
    ");
    insta::assert_snapshot!(called_in_checked(text, "f", "eml_x_StrByteLength", 1), @"
    function %f:f(i64, i64) -> i64 tail {
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_x_StrByteLength sig3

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
        return v15
    }
    ");
}

/// `Length(Array)`の形。
#[test]
fn an_array_length() {
    let text = "\
fn f(borrowed a.0: obj) -> int {
  let n.1: int = extern Std.Array.length(a.0)
  return n.1
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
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
        v14 = load.i64 notrap aligned v1+8
        return v14
    }
    ");
    insta::assert_snapshot!(called_in_checked(text, "f", "eml_x_ArrayLength", 1), @"
    function %f:f(i64, i64) -> i64 tail {
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_x_ArrayLength sig3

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
        return v15
    }
    ");
}

/// `Length(Unboxed)`の形。
#[test]
fn an_unboxed_length() {
    let text = "\
fn f(borrowed a.0: obj) -> int {
  let n.1: int = extern Std.UnboxedArray.length(a.0)
  return n.1
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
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
        v14 = load.i64 notrap aligned v1+8
        return v14
    }
    ");
    insta::assert_snapshot!(called_in_checked(text, "f", "eml_x_UnboxedArrayLength", 1), @"
    function %f:f(i64, i64) -> i64 tail {
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_x_UnboxedArrayLength sig3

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
        return v15
    }
    ");
}

/// `Byte`の形。範囲の見張りが外れると冷たいブロックでエントリを呼び、faultの語を確かめて、結果は合流のブロックの引数で
/// 速い道の結果と合う。
#[test]
fn a_byte() {
    let text = "\
fn f(i.0: int, borrowed s.1: obj) -> int {
  let b.2: int = extern Std.String.byte_at(i.0, s.1) @\"main.em\":1:1
  return b.2
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_x_StrByteAt sig2

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v0+40
        v4 = load.i32 notrap aligned v3
        v5 = iconst.i32 0
        v6 = icmp ne v4, v5  ; v5 = 0
        v7 = get_stack_pointer.i64 
        v8 = load.i64 notrap aligned v0+48
        v9 = icmp ult v7, v8
        v10 = bor v6, v9
        brif v10, block1, block3

    block1 cold:
        v11 = func_addr.i64 fn0
        v12 = iconst.i64 -9223372036854775806
        v13 = call fn1(v0, v11, v12)  ; v12 = -9223372036854775806
        brif v13, block2, block3

    block2 cold:
        v14 = iconst.i64 0
        return v14  ; v14 = 0

    block3:
        v16 = load.i64 notrap aligned v2+8
        v17 = icmp.i64 uge v1, v16
        brif v17, block4, block6

    block6:
        v18 = iadd.i64 v2, v1
        v19 = uload8.i64 notrap aligned v18+16
        jump block5(v19)

    block4 cold:
        v20 = call fn2(v0, v1, v2)
        v21 = load.i64 notrap aligned v0+32
        brif v21, block7, block9

    block7 cold:
        v22 = func_addr.i64 fn0
        v23 = iconst.i64 1
        v24 = call fn1(v0, v22, v23)  ; v23 = 1
        jump block8

    block8 cold:
        v25 = iconst.i64 0
        return v25  ; v25 = 0

    block9 cold:
        jump block5(v20)

    block5(v15: i64):
        return v15
    }
    ");
    insta::assert_snapshot!(called_in_checked(text, "f", "eml_x_StrByteAt", 1), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_x_StrByteAt sig3

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v0+40
        v4 = load.i32 notrap aligned v3
        v5 = iconst.i32 0
        v6 = icmp ne v4, v5  ; v5 = 0
        v7 = get_stack_pointer.i64 
        v8 = load.i64 notrap aligned v0+48
        v9 = icmp ult v7, v8
        v10 = bor v6, v9
        brif v10, block1, block3

    block1 cold:
        v11 = func_addr.i64 fn0
        v12 = iconst.i64 -9223372036854775806
        v13 = call fn1(v0, v11, v12)  ; v12 = -9223372036854775806
        brif v13, block2, block3

    block2 cold:
        v14 = iconst.i64 2
        call fn2(v0, v14)  ; v14 = 2
        v15 = iconst.i64 0
        return v15  ; v15 = 0

    block3:
        v16 = call fn3(v0, v1, v2)
        v17 = load.i64 notrap aligned v0+32
        brif v17, block4, block6

    block4 cold:
        v18 = func_addr.i64 fn0
        v19 = iconst.i64 1
        v20 = call fn1(v0, v18, v19)  ; v19 = 1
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
}

/// `Char`の形。範囲の見張りの後に、読んだバイトがASCIIであることを見張る。どちらが外れても同じ冷たいブロックでエントリを
/// 呼ぶ。
#[test]
fn a_char() {
    let text = "\
fn f(i.0: int, borrowed s.1: obj) -> int {
  let c.2: int = extern Std.String.char_at(i.0, s.1) @\"main.em\":1:1
  return c.2
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_x_StrCharAt sig2

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v0+40
        v4 = load.i32 notrap aligned v3
        v5 = iconst.i32 0
        v6 = icmp ne v4, v5  ; v5 = 0
        v7 = get_stack_pointer.i64 
        v8 = load.i64 notrap aligned v0+48
        v9 = icmp ult v7, v8
        v10 = bor v6, v9
        brif v10, block1, block3

    block1 cold:
        v11 = func_addr.i64 fn0
        v12 = iconst.i64 -9223372036854775806
        v13 = call fn1(v0, v11, v12)  ; v12 = -9223372036854775806
        brif v13, block2, block3

    block2 cold:
        v14 = iconst.i64 0
        return v14  ; v14 = 0

    block3:
        v16 = load.i64 notrap aligned v2+8
        v17 = icmp.i64 uge v1, v16
        brif v17, block4, block6

    block6:
        v18 = iadd.i64 v2, v1
        v19 = uload8.i64 notrap aligned v18+16
        v20 = iconst.i64 128
        v21 = icmp uge v19, v20  ; v20 = 128
        brif v21, block4, block7

    block7:
        jump block5(v19)

    block4 cold:
        v22 = call fn2(v0, v1, v2)
        v23 = load.i64 notrap aligned v0+32
        brif v23, block8, block10

    block8 cold:
        v24 = func_addr.i64 fn0
        v25 = iconst.i64 1
        v26 = call fn1(v0, v24, v25)  ; v25 = 1
        jump block9

    block9 cold:
        v27 = iconst.i64 0
        return v27  ; v27 = 0

    block10 cold:
        jump block5(v22)

    block5(v15: i64):
        return v15
    }
    ");
    insta::assert_snapshot!(called_in_checked(text, "f", "eml_x_StrCharAt", 1), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_x_StrCharAt sig3

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v0+40
        v4 = load.i32 notrap aligned v3
        v5 = iconst.i32 0
        v6 = icmp ne v4, v5  ; v5 = 0
        v7 = get_stack_pointer.i64 
        v8 = load.i64 notrap aligned v0+48
        v9 = icmp ult v7, v8
        v10 = bor v6, v9
        brif v10, block1, block3

    block1 cold:
        v11 = func_addr.i64 fn0
        v12 = iconst.i64 -9223372036854775806
        v13 = call fn1(v0, v11, v12)  ; v12 = -9223372036854775806
        brif v13, block2, block3

    block2 cold:
        v14 = iconst.i64 2
        call fn2(v0, v14)  ; v14 = 2
        v15 = iconst.i64 0
        return v15  ; v15 = 0

    block3:
        v16 = call fn3(v0, v1, v2)
        v17 = load.i64 notrap aligned v0+32
        brif v17, block4, block6

    block4 cold:
        v18 = func_addr.i64 fn0
        v19 = iconst.i64 1
        v20 = call fn1(v0, v18, v19)  ; v19 = 1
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
}

/// `Index`の形。物体を読まず、符号付きの比較2つを合わせた見張り1つの後に`UNIT`が結果である。
#[test]
fn an_index() {
    let text = "\
fn f(i.0: int, n.1: int) -> unit {
  let u.2: unit = extern Prelude.check_index(i.0, n.1) @\"main.em\":1:1
  return u.2
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_x_CheckIndex sig2

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v0+40
        v4 = load.i32 notrap aligned v3
        v5 = iconst.i32 0
        v6 = icmp ne v4, v5  ; v5 = 0
        v7 = get_stack_pointer.i64 
        v8 = load.i64 notrap aligned v0+48
        v9 = icmp ult v7, v8
        v10 = bor v6, v9
        brif v10, block1, block3

    block1 cold:
        v11 = func_addr.i64 fn0
        v12 = iconst.i64 -9223372036854775806
        v13 = call fn1(v0, v11, v12)  ; v12 = -9223372036854775806
        brif v13, block2, block3

    block2 cold:
        v14 = iconst.i64 1
        return v14  ; v14 = 1

    block3:
        v16 = iconst.i64 0
        v17 = icmp.i64 slt v1, v16  ; v16 = 0
        v18 = icmp.i64 sge v1, v2
        v19 = bor v17, v18
        brif v19, block4, block6

    block6:
        v20 = iconst.i64 1
        jump block5(v20)  ; v20 = 1

    block4 cold:
        v21 = call fn2(v0, v1, v2)
        v22 = load.i64 notrap aligned v0+32
        brif v22, block7, block9

    block7 cold:
        v23 = func_addr.i64 fn0
        v24 = iconst.i64 1
        v25 = call fn1(v0, v23, v24)  ; v24 = 1
        jump block8

    block8 cold:
        v26 = iconst.i64 1
        return v26  ; v26 = 1

    block9 cold:
        jump block5(v21)

    block5(v15: i64):
        return v15
    }
    ");
    insta::assert_snapshot!(called_in_checked(text, "f", "eml_x_CheckIndex", 1), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_x_CheckIndex sig3

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v0+40
        v4 = load.i32 notrap aligned v3
        v5 = iconst.i32 0
        v6 = icmp ne v4, v5  ; v5 = 0
        v7 = get_stack_pointer.i64 
        v8 = load.i64 notrap aligned v0+48
        v9 = icmp ult v7, v8
        v10 = bor v6, v9
        brif v10, block1, block3

    block1 cold:
        v11 = func_addr.i64 fn0
        v12 = iconst.i64 -9223372036854775806
        v13 = call fn1(v0, v11, v12)  ; v12 = -9223372036854775806
        brif v13, block2, block3

    block2 cold:
        v14 = iconst.i64 2
        call fn2(v0, v14)  ; v14 = 2
        v15 = iconst.i64 1
        return v15  ; v15 = 1

    block3:
        v16 = call fn3(v0, v1, v2)
        v17 = load.i64 notrap aligned v0+32
        brif v17, block4, block6

    block4 cold:
        v18 = func_addr.i64 fn0
        v19 = iconst.i64 1
        v20 = call fn1(v0, v18, v19)  ; v19 = 1
        jump block5

    block5 cold:
        v21 = iconst.i64 2
        call fn2(v0, v21)  ; v21 = 2
        v22 = iconst.i64 1
        return v22  ; v22 = 1

    block6:
        return v16
    }
    ");
}

/// `Get(Int)`の形。範囲の見張りの後に、数の語の後ろの`i`番目の語を読む。
#[test]
fn an_int_get() {
    let text = "\
fn f(borrowed a.0: obj, i.1: int) -> int {
  let x.2: int = extern \"Std.UnboxedArray.Unboxed Int.get\"(a.0, i.1) @\"main.em\":1:1
  return x.2
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_x_UnboxedArrayGetInt sig2

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v0+40
        v4 = load.i32 notrap aligned v3
        v5 = iconst.i32 0
        v6 = icmp ne v4, v5  ; v5 = 0
        v7 = get_stack_pointer.i64 
        v8 = load.i64 notrap aligned v0+48
        v9 = icmp ult v7, v8
        v10 = bor v6, v9
        brif v10, block1, block3

    block1 cold:
        v11 = func_addr.i64 fn0
        v12 = iconst.i64 -9223372036854775806
        v13 = call fn1(v0, v11, v12)  ; v12 = -9223372036854775806
        brif v13, block2, block3

    block2 cold:
        v14 = iconst.i64 0
        return v14  ; v14 = 0

    block3:
        v16 = load.i64 notrap aligned v1+8
        v17 = icmp.i64 uge v2, v16
        brif v17, block4, block6

    block6:
        v18 = iconst.i64 3
        v19 = ishl.i64 v2, v18  ; v18 = 3
        v20 = iadd.i64 v1, v19
        v21 = load.i64 notrap aligned v20+16
        jump block5(v21)

    block4 cold:
        v22 = call fn2(v0, v1, v2)
        v23 = load.i64 notrap aligned v0+32
        brif v23, block7, block9

    block7 cold:
        v24 = func_addr.i64 fn0
        v25 = iconst.i64 1
        v26 = call fn1(v0, v24, v25)  ; v25 = 1
        jump block8

    block8 cold:
        v27 = iconst.i64 0
        return v27  ; v27 = 0

    block9 cold:
        jump block5(v22)

    block5(v15: i64):
        return v15
    }
    ");
    insta::assert_snapshot!(called_in_checked(text, "f", "eml_x_UnboxedArrayGetInt", 1), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_x_UnboxedArrayGetInt sig3

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v0+40
        v4 = load.i32 notrap aligned v3
        v5 = iconst.i32 0
        v6 = icmp ne v4, v5  ; v5 = 0
        v7 = get_stack_pointer.i64 
        v8 = load.i64 notrap aligned v0+48
        v9 = icmp ult v7, v8
        v10 = bor v6, v9
        brif v10, block1, block3

    block1 cold:
        v11 = func_addr.i64 fn0
        v12 = iconst.i64 -9223372036854775806
        v13 = call fn1(v0, v11, v12)  ; v12 = -9223372036854775806
        brif v13, block2, block3

    block2 cold:
        v14 = iconst.i64 2
        call fn2(v0, v14)  ; v14 = 2
        v15 = iconst.i64 0
        return v15  ; v15 = 0

    block3:
        v16 = call fn3(v0, v1, v2)
        v17 = load.i64 notrap aligned v0+32
        brif v17, block4, block6

    block4 cold:
        v18 = func_addr.i64 fn0
        v19 = iconst.i64 1
        v20 = call fn1(v0, v18, v19)  ; v19 = 1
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
}

/// `Get(Float)`の形。読む語の型も合流のブロックの引数の型も`F64`である。最初の関数は入口で、1語を返さなければならない
/// ので、`main`を先に置く。
#[test]
fn a_float_get() {
    let text = "\
fn main() -> unit {
  return ()
}
fn f(borrowed a.0: obj, i.1: int) -> float {
  let x.2: float = extern \"Std.UnboxedArray.Unboxed Float.get\"(a.0, i.1) @\"main.em\":1:1
  return x.2
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64) -> f64 tail {
        sig0 = (i64, i64, i64) -> f64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64, i64) -> f64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_x_UnboxedArrayGetFloat sig2

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v0+40
        v4 = load.i32 notrap aligned v3
        v5 = iconst.i32 0
        v6 = icmp ne v4, v5  ; v5 = 0
        v7 = get_stack_pointer.i64 
        v8 = load.i64 notrap aligned v0+48
        v9 = icmp ult v7, v8
        v10 = bor v6, v9
        brif v10, block1, block3

    block1 cold:
        v11 = func_addr.i64 fn0
        v12 = iconst.i64 -9223372036854775806
        v13 = call fn1(v0, v11, v12)  ; v12 = -9223372036854775806
        brif v13, block2, block3

    block2 cold:
        v14 = f64const 0.0
        return v14  ; v14 = 0.0

    block3:
        v16 = load.i64 notrap aligned v1+8
        v17 = icmp.i64 uge v2, v16
        brif v17, block4, block6

    block6:
        v18 = iconst.i64 3
        v19 = ishl.i64 v2, v18  ; v18 = 3
        v20 = iadd.i64 v1, v19
        v21 = load.f64 notrap aligned v20+16
        jump block5(v21)

    block4 cold:
        v22 = call fn2(v0, v1, v2)
        v23 = load.i64 notrap aligned v0+32
        brif v23, block7, block9

    block7 cold:
        v24 = func_addr.i64 fn0
        v25 = iconst.i64 1
        v26 = call fn1(v0, v24, v25)  ; v25 = 1
        jump block8

    block8 cold:
        v27 = f64const 0.0
        return v27  ; v27 = 0.0

    block9 cold:
        jump block5(v22)

    block5(v15: f64):
        return v15
    }
    ");
    insta::assert_snapshot!(called_in_checked(text, "f", "eml_x_UnboxedArrayGetFloat", 1), @"
    function %f:f(i64, i64, i64) -> f64 tail {
        sig0 = (i64, i64, i64) -> f64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64) -> f64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_x_UnboxedArrayGetFloat sig3

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v0+40
        v4 = load.i32 notrap aligned v3
        v5 = iconst.i32 0
        v6 = icmp ne v4, v5  ; v5 = 0
        v7 = get_stack_pointer.i64 
        v8 = load.i64 notrap aligned v0+48
        v9 = icmp ult v7, v8
        v10 = bor v6, v9
        brif v10, block1, block3

    block1 cold:
        v11 = func_addr.i64 fn0
        v12 = iconst.i64 -9223372036854775806
        v13 = call fn1(v0, v11, v12)  ; v12 = -9223372036854775806
        brif v13, block2, block3

    block2 cold:
        v14 = iconst.i64 2
        call fn2(v0, v14)  ; v14 = 2
        v15 = f64const 0.0
        return v15  ; v15 = 0.0

    block3:
        v16 = call fn3(v0, v1, v2)
        v17 = load.i64 notrap aligned v0+32
        brif v17, block4, block6

    block4 cold:
        v18 = func_addr.i64 fn0
        v19 = iconst.i64 1
        v20 = call fn1(v0, v18, v19)  ; v19 = 1
        jump block5

    block5 cold:
        v21 = iconst.i64 2
        call fn2(v0, v21)  ; v21 = 2
        v22 = f64const 0.0
        return v22  ; v22 = 0.0

    block6:
        return v16
    }
    ");
}

/// `Get(Boxed)`の形。箱の配列の要素は数の語の後ろに並び、読んだ語は速い道の中でインラインの`dup`を受ける。
#[test]
fn a_boxed_get() {
    let text = "\
fn f(borrowed a.0: obj, i.1: int) -> tobj {
  let x.2: tobj = extern Std.Array.get(a.0, i.1) @\"main.em\":1:1
  return x.2
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_dup_slow sig2
        fn3 = %eml_x_ArrayGet sig3

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v0+40
        v4 = load.i32 notrap aligned v3
        v5 = iconst.i32 0
        v6 = icmp ne v4, v5  ; v5 = 0
        v7 = get_stack_pointer.i64 
        v8 = load.i64 notrap aligned v0+48
        v9 = icmp ult v7, v8
        v10 = bor v6, v9
        brif v10, block1, block3

    block1 cold:
        v11 = func_addr.i64 fn0
        v12 = iconst.i64 -9223372036854775806
        v13 = call fn1(v0, v11, v12)  ; v12 = -9223372036854775806
        brif v13, block2, block3

    block2 cold:
        v14 = iconst.i64 1
        return v14  ; v14 = 1

    block3:
        v16 = load.i64 notrap aligned v1+8
        v17 = icmp.i64 uge v2, v16
        brif v17, block4, block6

    block6:
        v18 = iconst.i64 3
        v19 = ishl.i64 v2, v18  ; v18 = 3
        v20 = iadd.i64 v1, v19
        v21 = load.i64 notrap aligned v20+16
        v22 = iconst.i64 1
        v23 = band v21, v22  ; v22 = 1
        brif v23, block10, block11

    block11:
        v24 = load.i32 notrap aligned v21
        v25 = iconst.i32 -1
        v26 = iadd v24, v25  ; v25 = -1
        v27 = iconst.i32 0x7fff_fffe
        v28 = icmp ult v26, v27  ; v27 = 0x7fff_fffe
        brif v28, block7, block8

    block7:
        v29 = iconst.i32 1
        v30 = iadd.i32 v24, v29  ; v29 = 1
        store notrap aligned v30, v21
        jump block10

    block8:
        brif.i32 v24, block9, block10

    block9 cold:
        call fn2(v0, v21)
        jump block10

    block10:
        jump block5(v21)

    block4 cold:
        v31 = call fn3(v0, v1, v2)
        v32 = load.i64 notrap aligned v0+32
        brif v32, block12, block14

    block12 cold:
        v33 = func_addr.i64 fn0
        v34 = iconst.i64 1
        v35 = call fn1(v0, v33, v34)  ; v34 = 1
        jump block13

    block13 cold:
        v36 = iconst.i64 1
        return v36  ; v36 = 1

    block14 cold:
        jump block5(v31)

    block5(v15: i64):
        return v15
    }
    ");
    insta::assert_snapshot!(called_in_checked(text, "f", "eml_x_ArrayGet", 1), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_x_ArrayGet sig3

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v0+40
        v4 = load.i32 notrap aligned v3
        v5 = iconst.i32 0
        v6 = icmp ne v4, v5  ; v5 = 0
        v7 = get_stack_pointer.i64 
        v8 = load.i64 notrap aligned v0+48
        v9 = icmp ult v7, v8
        v10 = bor v6, v9
        brif v10, block1, block3

    block1 cold:
        v11 = func_addr.i64 fn0
        v12 = iconst.i64 -9223372036854775806
        v13 = call fn1(v0, v11, v12)  ; v12 = -9223372036854775806
        brif v13, block2, block3

    block2 cold:
        v14 = iconst.i64 2
        call fn2(v0, v14)  ; v14 = 2
        v15 = iconst.i64 1
        return v15  ; v15 = 1

    block3:
        v16 = call fn3(v0, v1, v2)
        v17 = load.i64 notrap aligned v0+32
        brif v17, block4, block6

    block4 cold:
        v18 = func_addr.i64 fn0
        v19 = iconst.i64 1
        v20 = call fn1(v0, v18, v19)  ; v19 = 1
        jump block5

    block5 cold:
        v21 = iconst.i64 2
        call fn2(v0, v21)  ; v21 = 2
        v22 = iconst.i64 1
        return v22  ; v22 = 1

    block6:
        return v16
    }
    ");
}

/// 番号の続く変数の名前を配る、LIRの関数の本体。
struct Body {
    lines: Vec<String>,
    next: u32,
}

impl Body {
    fn new() -> Body {
        Body {
            lines: Vec::new(),
            next: 0,
        }
    }

    fn var(&mut self, name: &str) -> String {
        let var = format!("{name}.{}", self.next);
        self.next += 1;
        var
    }

    fn push(&mut self, line: String) {
        self.lines.push(format!("  {line}"));
    }

    /// `let`の文を足し、その変数を返す。
    fn bind(&mut self, ty: &str, rhs: String) -> String {
        let var = self.var("x");
        self.push(format!("let {var}: {ty} = {rhs}"));
        var
    }
}

/// 長さか中身を持つ物体の作り方。
#[derive(Clone, Copy)]
enum Make {
    /// 読み込み時の値の文字列。不死である。
    Const(&'static str),
    /// `Bytes.make`の`n`バイトの`byte`。
    Bytes(i64, i64),
    /// `Bytes.make`のバイト列を`String.decode`した`n`バイトの文字列。`byte`はASCIIである。
    Decoded(i64, i64),
    /// `Array.make`の`n`個の箱の要素の配列。
    Array(i64),
    /// `MutArray.make`の`n`個の配列。手放す前に凍らせる。
    MutArray(i64),
    /// 空の`MutArray`の読み込み時の値 (`prim empty_mut_array()`)。不死である。
    EmptyMutArray,
    /// 生のIntの`n`個の配列。
    Unboxed(i64),
    /// 生のIntの`n`個の`MutUnboxedArray`。手放す前に凍らせる。
    MutUnboxed(i64),
    /// 生のFloatの`n`個の配列。
    UnboxedFloat(i64),
    /// 生のFloatの`n`個の`MutUnboxedArray`。手放す前に凍らせる。
    MutUnboxedFloat(i64),
}

impl Make {
    /// 物体を作り、その変数と型を返す。
    fn emit(self, body: &mut Body) -> (String, &'static str) {
        match self {
            Make::Const(text) => (body.bind("obj", format!("const \"{text}\"")), "obj"),
            Make::Bytes(n, byte) => (
                body.bind("obj", format!("extern Std.Bytes.make({n}, {byte})")),
                "obj",
            ),
            Make::Decoded(n, byte) => {
                let bytes = body.bind("obj", format!("extern Std.Bytes.make({n}, {byte})"));
                (
                    body.bind("obj", format!("extern Std.String.decode({bytes})")),
                    "obj",
                )
            }
            Make::Array(n) => {
                let z = body.bind("tobj", "box 7".to_string());
                (
                    body.bind("obj", format!("extern Std.Array.make({n}, {z})")),
                    "obj",
                )
            }
            Make::EmptyMutArray => (
                body.bind("obj lin", "prim empty_mut_array()".to_string()),
                "obj lin",
            ),
            Make::MutArray(n) => {
                let z = body.bind("tobj", "box 7".to_string());
                (
                    body.bind("obj lin", format!("extern Std.MutArray.make({n}, {z})")),
                    "obj lin",
                )
            }
            Make::Unboxed(n) => (
                body.bind(
                    "obj",
                    format!("extern \"Std.UnboxedArray.Unboxed Int.make\"({n}, 7)"),
                ),
                "obj",
            ),
            Make::MutUnboxed(n) => (
                body.bind(
                    "obj lin",
                    format!("extern \"Std.MutUnboxedArray.MutUnboxed Int.make\"({n}, 7)"),
                ),
                "obj lin",
            ),
            Make::UnboxedFloat(n) => (
                body.bind(
                    "obj",
                    format!("extern \"Std.UnboxedArray.Unboxed Float.make\"({n}, 7.5)"),
                ),
                "obj",
            ),
            Make::MutUnboxedFloat(n) => (
                body.bind(
                    "obj lin",
                    format!("extern \"Std.MutUnboxedArray.MutUnboxed Float.make\"({n}, 7.5)"),
                ),
                "obj lin",
            ),
        }
    }

    /// 物体`var`を手放す。ヒープの`lin`の配列は凍らせてから手放す。
    fn drop(self, body: &mut Body, var: &str) {
        if let Make::EmptyMutArray = self {
            // `lin`の値は`decref`できず、検査モードの`freeze`は一意でない配列を断る。`var`の配列の変数が残った状態を
            // 捨てるのと同じく`drop`で手放す
            body.bind("unit", format!("drop {var}"));
            return;
        }
        let var = match self {
            Make::MutArray(_) => body.bind("obj", format!("extern Std.MutArray.freeze({var})")),
            Make::MutUnboxed(_) | Make::MutUnboxedFloat(_) => {
                body.bind("obj", format!("extern Std.MutUnboxedArray.freeze({var})"))
            }
            _ => var.to_string(),
        };
        body.push(format!("decref {var}"));
    }
}

/// 行を1回呼ぶ所。物体`make`を作り、`shared`なら`par`の右の子に捕まえさせて共有の印を付け (読み込み時の値は不死なので、
/// `shared`はヒープの物体にだけ使う)、引数`index`で行`row`を呼んで
/// 結果を印字し、物体を手放す。`index`がなければ長さの行である。
#[derive(Clone, Copy)]
struct Case {
    make: Make,
    shared: bool,
    index: Option<i64>,
}

/// `row`を`cases`の順に呼ぶプログラム。
fn program_of(row: &str, cases: &[Case]) -> String {
    let mut body = Body::new();
    for case in cases {
        let (var, _) = case.make.emit(&mut body);
        if case.shared {
            assert!(
                !matches!(case.make, Make::Const(_) | Make::EmptyMutArray),
                "an immortal value is never shared"
            );
            // 親も持ち続ける値を右の子が捕まえるので、forkはそれに共有の印を付ける
            body.push(format!("dup {var}"));
            let g = body.bind("tobj", format!("closure keep({var})"));
            let t = body.bind("obj", format!("par (,) #0(&one, {g})"));
            body.push(format!("decref {t}"));
        }
        let result = match case.index {
            Some(i) => body.bind("int", format!("call at({i}, {var})")),
            None => body.bind("int", format!("extern {row}({var})")),
        };
        case.make.drop(&mut body, &var);
        body.bind("unit", format!("call p({result})"));
    }
    // 添字は`at`の引数で渡すので、見張りの比較は実行時の値に働き、Craneliftが定数に畳まない。長さの行は定数の
    // 引数を持たないので、`entry$main`で呼ぶ
    if cases.iter().all(|case| case.index.is_none()) {
        return program(&body, "");
    }
    let at = format!(
        "\
fn at(i.0: int, borrowed s.1: obj) -> int {{
  let r.2: int = extern {row}(i.0, s.1) @\"main.em\":1:1
  return r.2
}}
"
    );
    program(&body, &at)
}

/// 本体`body`の`entry$main`と、それが使う関数と`functions`のプログラム。
fn program(body: &Body, functions: &str) -> String {
    format!(
        "\
layout (,) {{ (,)(tobj, tobj) }}
{functions}
fn entry$main() -> unit {{
{}
  return ()
}}
fn p(n.0: int) -> unit {{
  let s.1: obj = extern \"Prelude.Show Int.show\"(n.0)
  let u.2: unit = extern Prelude.println(s.1)
  return u.2
}}
fn one(p.0: unit) -> tobj {{
  let n.1: tobj = box 1
  return n.1
}}
fn keep(s.0: obj, p.1: unit) -> tobj {{
  decref s.0
  let n.2: tobj = box 1
  return n.2
}}
",
        body.lines.join("\n")
    )
}

impl Make {
    /// 作る物体の長さか数。
    fn length(self) -> i64 {
        match self {
            Make::Const(text) => text.len() as i64,
            Make::EmptyMutArray => 0,
            Make::Bytes(n, _)
            | Make::Decoded(n, _)
            | Make::Array(n)
            | Make::MutArray(n)
            | Make::Unboxed(n)
            | Make::MutUnboxed(n)
            | Make::UnboxedFloat(n)
            | Make::MutUnboxedFloat(n) => n,
        }
    }

    /// 作る文字列の`i`番目のバイトから始まる文字。
    fn char(self, i: i64) -> i64 {
        let i = i as usize;
        match self {
            Make::Const(text) => {
                i64::from(u32::from(text[i..].chars().next().expect("a character")))
            }
            Make::Decoded(_, byte) => byte,
            _ => unreachable!("only strings have characters"),
        }
    }

    /// 作る物体の`i`番目のバイト。
    fn byte(self, i: i64) -> i64 {
        match self {
            Make::Const(text) => i64::from(text.as_bytes()[i as usize]),
            Make::Bytes(_, byte) | Make::Decoded(_, byte) => byte,
            _ => unreachable!("only texts have bytes"),
        }
    }
}

/// 長さの行`row`を、`makes`の物体それぞれで1回ずつ呼ぶ。両方のモードの出力が等しく、それぞれの長さである。
fn lengths_agree(row: &str, makes: &[Make]) {
    let cases: Vec<Case> = makes
        .iter()
        .map(|&make| Case {
            make,
            shared: false,
            index: None,
        })
        .collect();
    let text = program_of(row, &cases);
    agree(&text);
    let expected: String = makes
        .iter()
        .map(|make| format!("{}\n", make.length()))
        .collect();
    assert_eq!(native(&text), (expected, Ok(None)));
}

#[test]
fn str_byte_length_agrees() {
    lengths_agree(
        "Std.String.byte_length",
        &[Make::Const(""), Make::Const("a"), Make::Decoded(1000, 65)],
    );
}

#[test]
fn bytes_length_agrees() {
    lengths_agree(
        "Std.Bytes.length",
        &[Make::Bytes(0, 0), Make::Bytes(1, 0), Make::Bytes(1000, 0)],
    );
}

#[test]
fn show_bytes_length_agrees() {
    lengths_agree(
        "Prelude.bytes_length",
        &[Make::Bytes(0, 0), Make::Bytes(1, 0), Make::Bytes(1000, 0)],
    );
}

#[test]
fn array_length_agrees() {
    lengths_agree(
        "Std.Array.length",
        &[Make::Array(0), Make::Array(1), Make::Array(1000)],
    );
}

#[test]
fn mut_array_length_agrees() {
    lengths_agree(
        "Std.MutArray.length",
        &[
            Make::MutArray(0),
            Make::EmptyMutArray,
            Make::MutArray(1),
            Make::MutArray(1000),
        ],
    );
}

#[test]
fn unboxed_array_length_agrees() {
    lengths_agree(
        "Std.UnboxedArray.length",
        &[Make::Unboxed(0), Make::Unboxed(1), Make::Unboxed(1000)],
    );
}

#[test]
fn mut_unboxed_array_length_agrees() {
    lengths_agree(
        "Std.MutUnboxedArray.length",
        &[
            Make::MutUnboxed(0),
            Make::MutUnboxed(1),
            Make::MutUnboxed(1000),
        ],
    );
}

/// バイトの行の物体。長さ0、1、1000と、ASCIIでないバイトを持つ短い物体である。
struct Texts {
    empty: Make,
    one: Make,
    mixed: Make,
    long: Make,
}

/// 範囲の外の添字で行を呼ぶと、runは`Index`のpanicで終わる。
fn ends_with_an_index_panic(text: &str) {
    ends_with_a_panic(text, "is out of range for length");
}

/// runは何も印字せず、`message`を含むpanicで終わる。
fn ends_with_a_panic(text: &str, message: &str) {
    let (out, result) = native(text);
    assert_eq!(out, "");
    let error = result.expect_err("the run panics");
    assert!(error.contains(message), "{error}");
}

/// バイトの行`row`を、範囲の中の添字で1つのプログラムで、範囲の外の添字でそれぞれ別のプログラムで呼ぶ。範囲の外の添字は
/// runを終えるからである。どのプログラムも両方のモードで同じ出力と結果になる。
fn bytes_agree(row: &str, texts: &Texts) {
    let case = |make: Make, shared: bool, index: i64| Case {
        make,
        shared,
        index: Some(index),
    };
    let last = texts.long.length() - 1;
    let inside = [
        case(texts.one, false, 0),
        case(texts.mixed, false, 0),
        case(texts.mixed, false, 2),
        case(texts.mixed, false, texts.mixed.length() - 1),
        case(texts.long, true, 0),
        case(texts.long, false, 0),
        case(texts.long, false, last),
        case(texts.long, true, last),
    ];
    let text = program_of(row, &inside);
    agree(&text);
    let expected: String = inside
        .iter()
        .map(|case| format!("{}\n", case.make.byte(case.index.expect("an index"))))
        .collect();
    assert_eq!(native(&text), (expected, Ok(None)));
    for outside in [
        case(texts.long, false, -1),
        case(texts.long, false, last + 1),
        case(texts.empty, false, 0),
        case(texts.one, false, i64::MIN),
        case(texts.long, true, i64::MAX),
    ] {
        let text = program_of(row, &[outside]);
        agree(&text);
        ends_with_an_index_panic(&text);
    }
}

const STRINGS: Texts = Texts {
    empty: Make::Const(""),
    one: Make::Const("a"),
    mixed: Make::Const("h\u{e9}llo"),
    long: Make::Decoded(1000, 65),
};

/// `Bytes`は読み込み時の値を持たないので、どれも`make`で作る。0x80は続きのバイトである。
const BYTES: Texts = Texts {
    empty: Make::Bytes(0, 0),
    one: Make::Bytes(1, 0x80),
    mixed: Make::Bytes(6, 0xe9),
    long: Make::Bytes(1000, 0xc3),
};

#[test]
fn str_byte_at_agrees() {
    bytes_agree("Std.String.byte_at", &STRINGS);
}

#[test]
fn bytes_get_agrees() {
    bytes_agree("Std.Bytes.get", &BYTES);
}

#[test]
fn show_bytes_get_agrees() {
    bytes_agree("Prelude.bytes_get", &BYTES);
}

/// 1、2、3、4バイトの文字を1つずつ持つ文字列。0、1、3、6バイト目が文字の始まりで、2、4、5、7、8、9バイト目は続きの
/// バイトである。
const CHARS: Make = Make::Const("a\u{e9}\u{20ac}\u{1f600}");

/// `Char`の行`Std.String.char_at`。範囲の中の添字はASCIIの文字と、先頭のバイトのどの種類の文字も1つのプログラムで読み、
/// 範囲の外の添字と続きのバイトの添字は、それぞれ別のプログラムで失敗する。どのプログラムも両方のモードで同じ出力と
/// 結果になる。
#[test]
fn str_char_at_agrees() {
    let row = "Std.String.char_at";
    let case = |make: Make, shared: bool, index: i64| Case {
        make,
        shared,
        index: Some(index),
    };
    let last = STRINGS.long.length() - 1;
    let inside = [
        case(STRINGS.one, false, 0),
        case(CHARS, false, 0),
        case(CHARS, false, 1),
        case(CHARS, false, 3),
        case(CHARS, false, 6),
        case(STRINGS.long, true, 0),
        case(STRINGS.long, false, 0),
        case(STRINGS.long, false, last),
        case(STRINGS.long, true, last),
    ];
    let text = program_of(row, &inside);
    agree(&text);
    let expected: String = inside
        .iter()
        .map(|case| format!("{}\n", case.make.char(case.index.expect("an index"))))
        .collect();
    assert_eq!(native(&text), (expected, Ok(None)));
    for (outside, message) in [
        (
            case(STRINGS.long, false, -1),
            "string index -1 is out of range",
        ),
        (
            case(STRINGS.long, false, last + 1),
            "string index 1000 is out of range",
        ),
        (
            case(STRINGS.empty, false, 0),
            "string index 0 is out of range",
        ),
        (
            case(STRINGS.one, false, i64::MIN),
            "string index -9223372036854775808 is out of range",
        ),
        (
            case(STRINGS.long, true, i64::MAX),
            "string index 9223372036854775807 is out of range",
        ),
        (
            case(CHARS, false, 2),
            "string index 2 is not on a character boundary",
        ),
        (
            case(CHARS, false, 9),
            "string index 9 is not on a character boundary",
        ),
    ] {
        let text = program_of(row, &[outside]);
        agree(&text);
        ends_with_a_panic(&text, message);
    }
}

/// `check_index`を`(index, len)`の組それぞれで呼び、通ったら結果の`unit`と`index`を印字するプログラム。組は`check`の
/// 引数で渡すので、見張りの比較は実行時の値に働き、Craneliftが定数に畳まない。`unit`は命令なしで`tobj`の仮引数に
/// 渡せるので、`show_unit`はその語を箱の`Int`として読む。`()`の語は`0`の箱と同じなので`0`を印字し、ほかの語なら出力が
/// 変わる。
fn index_program(pairs: &[(i64, i64)]) -> String {
    let mut body = Body::new();
    for &(index, len) in pairs {
        let unit = body.bind("unit", format!("call check({index}, {len})"));
        body.bind("unit", format!("call show_unit({unit})"));
        body.bind("unit", format!("call p({index})"));
    }
    program(
        &body,
        "\
fn check(i.0: int, n.1: int) -> unit {
  let u.2: unit = extern Prelude.check_index(i.0, n.1) @\"main.em\":1:1
  return u.2
}
fn show_unit(u.0: tobj) -> unit {
  let n.1: int = unbox u.0
  decref u.0
  let r.2: unit = call p(n.1)
  return r.2
}
",
    )
}

/// `Index`の行`Prelude.check_index`。範囲の中の組は1つのプログラムで通り、範囲の外の組 (負の長さを含む) はそれぞれ
/// 別のプログラムで失敗する。どのプログラムも両方のモードで同じ出力と結果になる。
#[test]
fn check_index_agrees() {
    let inside = [(0, 1), (999, 1000), (0, i64::MAX), (i64::MAX - 1, i64::MAX)];
    let text = index_program(&inside);
    agree(&text);
    let expected: String = inside
        .iter()
        .map(|(index, _)| format!("0\n{index}\n"))
        .collect();
    assert_eq!(native(&text), (expected, Ok(None)));
    for (index, len) in [
        (-1, 1000),
        (1000, 1000),
        (0, 0),
        (5, -1),
        (0, i64::MIN),
        (i64::MIN, 1),
        (i64::MAX, 2),
    ] {
        let text = index_program(&[(index, len)]);
        agree(&text);
        ends_with_a_panic(
            &text,
            &format!("array index {index} is out of range for length {len}"),
        );
    }
}

/// 写されていない番地の添字`1 << 50`。見張りより前に読み込みが動いていれば、速いコードはそこを読んでプロセスごと落ちる
/// (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
#[test]
fn an_unmapped_index_takes_the_slow_path() {
    for (row, make) in [
        ("Std.String.byte_at", STRINGS.mixed),
        ("Std.Bytes.get", BYTES.mixed),
        ("Prelude.bytes_get", BYTES.mixed),
        ("Std.String.char_at", CHARS),
    ] {
        let text = program_of(
            row,
            &[Case {
                make,
                shared: false,
                index: Some(1 << 50),
            }],
        );
        ends_with_an_index_panic(&text);
    }
}

/// 配列の要素を読む行。`lin`なら`MutArray`か`MutUnboxedArray`の行で、配列は`obj lin`である。
struct GetRow {
    name: &'static str,
    elem: Elem,
    lin: bool,
}

impl Make {
    /// 長さが0でない配列`var`の最後の要素を、作ったときの要素と違う値に書き換え、書き換えた配列を返す。範囲の中の添字の
    /// 読みが、隣の語でなくその語を読むことを、出力で見分けるためである。箱の要素の値は即値に収まらず、`big`が実行時に
    /// 箱にするので、読み込み時の不死の値でなくヒープの箱になり、読んだ要素の`dup`は物体の数を動かす。
    fn mark(self, body: &mut Body, var: String) -> String {
        let last = self.length() - 1;
        if last < 0 {
            return var;
        }
        let (ty, row, x) = match self {
            Make::Unboxed(_) => ("obj", "\"Std.UnboxedArray.Unboxed Int.set\"", "-9"),
            Make::MutUnboxed(_) => (
                "obj lin",
                "\"Std.MutUnboxedArray.MutUnboxed Int.write\"",
                "-9",
            ),
            Make::UnboxedFloat(_) => ("obj", "\"Std.UnboxedArray.Unboxed Float.set\"", "-0.5"),
            Make::MutUnboxedFloat(_) => (
                "obj lin",
                "\"Std.MutUnboxedArray.MutUnboxed Float.write\"",
                "-0.5",
            ),
            Make::Array(_) | Make::MutArray(_) => {
                let x = body.bind("tobj", format!("call big({})", i64::MAX));
                let (ty, row) = match self {
                    Make::Array(_) => ("obj", "Std.Array.set"),
                    _ => ("obj lin", "Std.MutArray.write"),
                };
                return body.bind(ty, format!("extern {row}({var}, {last}, {x})"));
            }
            _ => unreachable!("only arrays have elements"),
        };
        body.bind(ty, format!("extern {row}({var}, {last}, {x})"))
    }

    /// `mark`の後の配列の`i`番目の要素の印字。
    fn element(self, i: i64) -> String {
        let last = i == self.length() - 1;
        match self {
            Make::Unboxed(_) | Make::MutUnboxed(_) => if last { "-9" } else { "7" }.to_string(),
            Make::UnboxedFloat(_) | Make::MutUnboxedFloat(_) => {
                if last { "-0.5" } else { "7.5" }.to_string()
            }
            Make::Array(_) | Make::MutArray(_) => if last { i64::MAX } else { 7 }.to_string(),
            _ => unreachable!("only arrays have elements"),
        }
    }
}

/// 行`row`を`cases`の順に呼ぶプログラム。配列は`mark`で最後の要素を書き換えてから使う。配列と添字は`at`の引数で渡すので、
/// 見張りの比較は実行時の値に働き、Craneliftが定数に畳まない。`lin`の配列は`at`が手放す。箱の要素は配列を手放した
/// 後に`pt`が開く。`pt`はその前に箱を1つ確保するので、読みが要素を`dup`していなければ、配列が要素を解放し、確保が
/// その記憶を使い直して、印字が変わる。
fn get_program(row: &GetRow, cases: &[Case]) -> String {
    let mut body = Body::new();
    for case in cases {
        let (var, _) = case.make.emit(&mut body);
        let var = case.make.mark(&mut body, var);
        if case.shared {
            body.push(format!("dup {var}"));
            let g = body.bind("tobj", format!("closure keep({var})"));
            let t = body.bind("obj", format!("par (,) #0(&one, {g})"));
            body.push(format!("decref {t}"));
        }
        let index = case.index.expect("a get has an index");
        let (ty, show) = match row.elem {
            Elem::Int => ("int", "p"),
            Elem::Float => ("float", "pf"),
            Elem::Boxed => ("tobj", "pt"),
        };
        let result = body.bind(ty, format!("call at({var}, {index})"));
        if !row.lin {
            case.make.drop(&mut body, &var);
        }
        body.bind("unit", format!("call {show}({result})"));
    }
    // `lin`の仮引数は借りられないので、`lin`の配列は`at`が受け取り、読んだ後で`drop`で手放す
    let (array, release) = if row.lin {
        ("a.0: obj lin", "  let u.4: unit = drop a.0\n")
    } else {
        ("borrowed a.0: obj", "")
    };
    let read = match row.elem {
        Elem::Int => format!(
            "  let x.2: int = extern ROW(a.0, i.1) @\"main.em\":1:1\n{release}  return x.2\n"
        ),
        Elem::Float => format!(
            "  let x.2: float = extern ROW(a.0, i.1) @\"main.em\":1:1\n{release}  return x.2\n"
        ),
        Elem::Boxed => format!(
            "  let x.2: tobj = extern ROW(a.0, i.1) @\"main.em\":1:1\n{release}  return x.2\n"
        ),
    };
    let functions = format!(
        "\
fn at({array}, i.1: int) -> {ret} {{
{read}}}
fn pf(x.0: float) -> unit {{
  let s.1: obj = extern \"Prelude.Show Float.show\"(x.0)
  let u.2: unit = extern Prelude.println(s.1)
  return u.2
}}
fn big(n.0: int) -> tobj {{
  let b.1: tobj = box n.0
  return b.1
}}
fn pt(x.0: tobj) -> unit {{
  let f.1: tobj = call big({filler})
  let n.2: int = unbox x.0
  decref x.0
  decref f.1
  let u.3: unit = call p(n.2)
  return u.3
}}
",
        ret = match row.elem {
            Elem::Int => "int",
            Elem::Float => "float",
            Elem::Boxed => "tobj",
        },
        filler = i64::MIN,
        read = read.replace("ROW", row.name),
    );
    program(&body, &functions)
}

/// 行`row`の配列。長さ0、1、1000の配列と、`shared`なら共有の印の付いた配列、`immortal`なら不死の空の配列である。
struct Arrays {
    empty: Make,
    one: Make,
    long: Make,
    shared: bool,
    immortal: Option<Make>,
}

/// `Get`の行`row`を、範囲の中の添字で1つのプログラムで、範囲の外の添字でそれぞれ別のプログラムで呼ぶ。範囲の外の添字は
/// runを終えるからである。どのプログラムも両方のモードで同じ出力と結果になる。
fn elements_agree(row: &GetRow, arrays: &Arrays) {
    let case = |make: Make, shared: bool, index: i64| Case {
        make,
        shared,
        index: Some(index),
    };
    let last = arrays.long.length() - 1;
    let mut inside = vec![
        case(arrays.one, false, 0),
        case(arrays.long, false, 0),
        case(arrays.long, false, last),
    ];
    if arrays.shared {
        inside.extend([case(arrays.long, true, 0), case(arrays.long, true, last)]);
    }
    let text = get_program(row, &inside);
    agree(&text);
    let expected: String = inside
        .iter()
        .map(|case| format!("{}\n", case.make.element(case.index.expect("an index"))))
        .collect();
    assert_eq!(native(&text), (expected, Ok(None)));
    let mut outside = vec![
        case(arrays.long, false, -1),
        case(arrays.long, false, last + 1),
        case(arrays.empty, false, 0),
        case(arrays.one, false, i64::MIN),
        case(arrays.long, arrays.shared, i64::MAX),
    ];
    if let Some(immortal) = arrays.immortal {
        outside.extend([case(immortal, false, 0), case(immortal, false, i64::MAX)]);
    }
    for outside in outside {
        let text = get_program(row, &[outside]);
        agree(&text);
        ends_with_an_index_panic(&text);
    }
}

#[test]
fn unboxed_array_get_int_agrees() {
    elements_agree(
        &GetRow {
            name: "\"Std.UnboxedArray.Unboxed Int.get\"",
            elem: Elem::Int,
            lin: false,
        },
        &Arrays {
            empty: Make::Unboxed(0),
            one: Make::Unboxed(1),
            long: Make::Unboxed(1000),
            shared: true,
            immortal: None,
        },
    );
}

#[test]
fn mut_unboxed_array_read_int_agrees() {
    elements_agree(
        &GetRow {
            name: "\"Std.MutUnboxedArray.MutUnboxed Int.read\"",
            elem: Elem::Int,
            lin: true,
        },
        &Arrays {
            empty: Make::MutUnboxed(0),
            one: Make::MutUnboxed(1),
            long: Make::MutUnboxed(1000),
            shared: false,
            immortal: None,
        },
    );
}

#[test]
fn unboxed_array_get_float_agrees() {
    elements_agree(
        &GetRow {
            name: "\"Std.UnboxedArray.Unboxed Float.get\"",
            elem: Elem::Float,
            lin: false,
        },
        &Arrays {
            empty: Make::UnboxedFloat(0),
            one: Make::UnboxedFloat(1),
            long: Make::UnboxedFloat(1000),
            shared: true,
            immortal: None,
        },
    );
}

#[test]
fn mut_unboxed_array_read_float_agrees() {
    elements_agree(
        &GetRow {
            name: "\"Std.MutUnboxedArray.MutUnboxed Float.read\"",
            elem: Elem::Float,
            lin: true,
        },
        &Arrays {
            empty: Make::MutUnboxedFloat(0),
            one: Make::MutUnboxedFloat(1),
            long: Make::MutUnboxedFloat(1000),
            shared: false,
            immortal: None,
        },
    );
}

#[test]
fn array_get_agrees() {
    elements_agree(
        &GetRow {
            name: "Std.Array.get",
            elem: Elem::Boxed,
            lin: false,
        },
        &Arrays {
            empty: Make::Array(0),
            one: Make::Array(1),
            long: Make::Array(1000),
            shared: true,
            immortal: None,
        },
    );
}

#[test]
fn mut_array_read_agrees() {
    elements_agree(
        &GetRow {
            name: "Std.MutArray.read",
            elem: Elem::Boxed,
            lin: true,
        },
        &Arrays {
            empty: Make::MutArray(0),
            one: Make::MutArray(1),
            long: Make::MutArray(1000),
            shared: false,
            immortal: Some(Make::EmptyMutArray),
        },
    );
}

/// 関数`name`を`args`で、`checked`なら検査モードの、そうでなければ速いモードのマシンで呼ぶ。
fn call_in(checked: bool, text: &str, name: &str, args: &[Arg]) -> Vec<Arg> {
    let program = common::program(text);
    let config = RunConfig::new(Clock::virtual_time()).with_debug_heap(checked);
    let mut machine = NativeMachine::new(&config, common::host());
    machine
        .load(&program, &eml_test_support::link(&program))
        .unwrap_or_else(|error| panic!("{error:?}"));
    // SAFETY: R-5: 呼ぶ関数は`float`と`int`を取り、自分で作った配列だけを読むので、どの引数でも前提を満たす
    let results = unsafe { machine.call(name, args, common::options()) }
        .unwrap_or_else(|error| panic!("{error}"));
    machine.close();
    results
}

/// `Float`の行はNaNの中身を変えない。値は`call`の引数で渡し、結果の`F64`のビットを両方のモードで比べる。NaNの
/// ビットを出すexternはないからである。`get`と`read`は、`x`の2つの要素の配列を作り、`i`番目を読む。
#[test]
fn float_gets_keep_nan_payloads() {
    let text = "\
fn main() -> unit {
  return ()
}
fn get(x.0: float, i.1: int) -> float {
  let a.2: obj = extern \"Std.UnboxedArray.Unboxed Float.make\"(2, x.0)
  let r.3: float = extern \"Std.UnboxedArray.Unboxed Float.get\"(a.2, i.1) @\"main.em\":1:1
  decref a.2
  return r.3
}
fn read(x.0: float, i.1: int) -> float {
  let a.2: obj lin = extern \"Std.MutUnboxedArray.MutUnboxed Float.make\"(2, x.0)
  let r.3: float = extern \"Std.MutUnboxedArray.MutUnboxed Float.read\"(a.2, i.1) @\"main.em\":1:1
  let f.4: obj = extern Std.MutUnboxedArray.freeze(a.2)
  decref f.4
  return r.3
}
";
    for bits in [0x7ff8_0000_dead_beef_u64, 0xfff8_0000_0000_1234] {
        for name in ["get", "read"] {
            for checked in [false, true] {
                let args = [Arg::F64(f64::from_bits(bits)), Arg::I64(1)];
                let got = call_in(checked, text, name, &args);
                let [Arg::F64(x)] = got[..] else {
                    panic!("`{name}` returns one float: {got:?}");
                };
                assert_eq!(x.to_bits(), bits, "`{name}`, checked: {checked}");
            }
        }
    }
}

/// 写されていない番地の添字`1 << 47`。要素の語のずれは`8 * (1 << 47) = 1 << 50`なので、見張りより前に読み込みが
/// 動いていれば、速いコードはそこを読んでプロセスごと落ちる (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
#[test]
fn an_unmapped_element_index_takes_the_slow_path() {
    for (row, make) in [
        (
            GetRow {
                name: "\"Std.UnboxedArray.Unboxed Int.get\"",
                elem: Elem::Int,
                lin: false,
            },
            Make::Unboxed(6),
        ),
        (
            GetRow {
                name: "\"Std.MutUnboxedArray.MutUnboxed Int.read\"",
                elem: Elem::Int,
                lin: true,
            },
            Make::MutUnboxed(6),
        ),
        (
            GetRow {
                name: "\"Std.UnboxedArray.Unboxed Float.get\"",
                elem: Elem::Float,
                lin: false,
            },
            Make::UnboxedFloat(6),
        ),
        (
            GetRow {
                name: "\"Std.MutUnboxedArray.MutUnboxed Float.read\"",
                elem: Elem::Float,
                lin: true,
            },
            Make::MutUnboxedFloat(6),
        ),
        (
            GetRow {
                name: "Std.Array.get",
                elem: Elem::Boxed,
                lin: false,
            },
            Make::Array(6),
        ),
        (
            GetRow {
                name: "Std.MutArray.read",
                elem: Elem::Boxed,
                lin: true,
            },
            Make::MutArray(6),
        ),
    ] {
        let text = get_program(
            &row,
            &[Case {
                make,
                shared: false,
                index: Some(1 << 47),
            }],
        );
        ends_with_an_index_panic(&text);
    }
}

/// 速い道の`dup`の遅い道の呼び出しは入る先を名指すので、出どころの表を作る読み込みは、呼び出しの地点の確かめを通る
/// (docs/spec/native.mdの「出どころの表」)。
#[test]
fn a_boxed_get_passes_the_origin_check() {
    let row = GetRow {
        name: "Std.Array.get",
        elem: Elem::Boxed,
        lin: false,
    };
    let text = get_program(
        &row,
        &[Case {
            make: Make::Array(2),
            shared: false,
            index: Some(1),
        }],
    );
    let program = common::program(&text);
    for checked in [false, true] {
        let config = RunConfig::new(Clock::virtual_time())
            .with_debug_heap(checked)
            .with_origins(true);
        let mut machine = NativeMachine::new(&config, common::host());
        machine
            .load(&program, &eml_test_support::link(&program))
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(machine.origins().len(), 1);
        machine.close();
    }
}
