//! ガードした行 (docs/spec/native.mdの「行の下ろし方」)。形ごとに速いCLIFと検査モードのCLIFを固定し、行ごとに両方の
//! モードの結果を比べ、見張りより前に読み込みや書き込みが動いていないことを、写されていない番地の添字で確かめる
//! (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
#![cfg(not(miri))]

use eml_io::Clock;
use eml_jit::{Arg, NativeMachine};
use eml_native::rows::Elem;
use eml_runtime::CompileMode;
use eml_runtime::RunConfig;

use crate::common::native::{self as common, agree, called_in_checked, clif, native};

/// `Length(Text)`の形。長さの語を読むだけで、見張りも遅い道もない。
#[test]
fn a_text_length() {
    let text = "\
entry f
fn f(borrowed s.0: obj) -> int {
  let n.1: int = extern std.String.byte_length(s.0)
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
        v2 = load.i64 notrap aligned v0+72
        v3 = iconst.i64 -1
        v4 = iadd v2, v3  ; v3 = -1
        store notrap aligned v4, v0+72
        v5 = iconst.i64 0
        v6 = icmp slt v4, v5  ; v5 = 0
        brif v6, block1, block4

    block4:
        v7 = load.i64 notrap aligned v0+40
        v8 = load.i32 notrap aligned v7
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
        v17 = iconst.i64 0
        return v17  ; v17 = 0

    block3:
        v18 = load.i64 notrap aligned v1+8
        return v18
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
        v2 = load.i64 notrap aligned v0+72
        v3 = iconst.i64 -1
        v4 = iadd v2, v3  ; v3 = -1
        store notrap aligned v4, v0+72
        v5 = iconst.i64 0
        v6 = icmp slt v4, v5  ; v5 = 0
        brif v6, block1, block4

    block4:
        v7 = load.i64 notrap aligned v0+40
        v8 = load.i32 notrap aligned v7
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
        v17 = iconst.i64 2
        call fn2(v0, v17)  ; v17 = 2
        v18 = iconst.i64 0
        return v18  ; v18 = 0

    block3:
        v19 = call fn3(v0, v1)
        return v19
    }
    ");
}

/// `Length(Array)`の形。
#[test]
fn an_array_length() {
    let text = "\
entry f
fn f(borrowed a.0: obj) -> int {
  let n.1: int = extern std.Array.length(a.0)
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
        v2 = load.i64 notrap aligned v0+72
        v3 = iconst.i64 -1
        v4 = iadd v2, v3  ; v3 = -1
        store notrap aligned v4, v0+72
        v5 = iconst.i64 0
        v6 = icmp slt v4, v5  ; v5 = 0
        brif v6, block1, block4

    block4:
        v7 = load.i64 notrap aligned v0+40
        v8 = load.i32 notrap aligned v7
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
        v17 = iconst.i64 0
        return v17  ; v17 = 0

    block3:
        v18 = load.i64 notrap aligned v1+8
        return v18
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
        v2 = load.i64 notrap aligned v0+72
        v3 = iconst.i64 -1
        v4 = iadd v2, v3  ; v3 = -1
        store notrap aligned v4, v0+72
        v5 = iconst.i64 0
        v6 = icmp slt v4, v5  ; v5 = 0
        brif v6, block1, block4

    block4:
        v7 = load.i64 notrap aligned v0+40
        v8 = load.i32 notrap aligned v7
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
        v17 = iconst.i64 2
        call fn2(v0, v17)  ; v17 = 2
        v18 = iconst.i64 0
        return v18  ; v18 = 0

    block3:
        v19 = call fn3(v0, v1)
        return v19
    }
    ");
}

/// `Length(Unboxed)`の形。
#[test]
fn an_unboxed_length() {
    let text = "\
entry f
fn f(borrowed a.0: obj) -> int {
  let n.1: int = extern std.UnboxedArray.length(a.0)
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
        v2 = load.i64 notrap aligned v0+72
        v3 = iconst.i64 -1
        v4 = iadd v2, v3  ; v3 = -1
        store notrap aligned v4, v0+72
        v5 = iconst.i64 0
        v6 = icmp slt v4, v5  ; v5 = 0
        brif v6, block1, block4

    block4:
        v7 = load.i64 notrap aligned v0+40
        v8 = load.i32 notrap aligned v7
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
        v17 = iconst.i64 0
        return v17  ; v17 = 0

    block3:
        v18 = load.i64 notrap aligned v1+8
        return v18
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
        v2 = load.i64 notrap aligned v0+72
        v3 = iconst.i64 -1
        v4 = iadd v2, v3  ; v3 = -1
        store notrap aligned v4, v0+72
        v5 = iconst.i64 0
        v6 = icmp slt v4, v5  ; v5 = 0
        brif v6, block1, block4

    block4:
        v7 = load.i64 notrap aligned v0+40
        v8 = load.i32 notrap aligned v7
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
        v17 = iconst.i64 2
        call fn2(v0, v17)  ; v17 = 2
        v18 = iconst.i64 0
        return v18  ; v18 = 0

    block3:
        v19 = call fn3(v0, v1)
        return v19
    }
    ");
}

/// `Byte`の形。範囲の見張りが外れると冷たいブロックでエントリを呼び、faultの語を確かめて、結果は合流のブロックの引数で
/// 速い道の結果と合う。
#[test]
fn a_byte() {
    let text = "\
entry f
fn f(i.0: int, borrowed s.1: obj) -> int {
  let b.2: int = extern std.String.byte_at(i.0, s.1) @\"main.em\":1:1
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
        v3 = load.i64 notrap aligned v0+72
        v4 = iconst.i64 -1
        v5 = iadd v3, v4  ; v4 = -1
        store notrap aligned v5, v0+72
        v6 = iconst.i64 0
        v7 = icmp slt v5, v6  ; v6 = 0
        brif v7, block1, block4

    block4:
        v8 = load.i64 notrap aligned v0+40
        v9 = load.i32 notrap aligned v8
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
        v18 = iconst.i64 0
        return v18  ; v18 = 0

    block3:
        v20 = load.i64 notrap aligned v2+8
        v21 = icmp.i64 uge v1, v20
        brif v21, block6, block8

    block8:
        v22 = iadd.i64 v2, v1
        v23 = uload8.i64 notrap aligned v22+16
        jump block7(v23)

    block6 cold:
        v24 = call fn2(v0, v1, v2)
        v25 = load.i64 notrap aligned v0+32
        brif v25, block9, block11

    block9 cold:
        v26 = func_addr.i64 fn0
        v27 = iconst.i64 1
        v28 = call fn1(v0, v26, v27)  ; v27 = 1
        jump block10

    block10 cold:
        v29 = iconst.i64 0
        return v29  ; v29 = 0

    block11 cold:
        jump block7(v24)

    block7(v19: i64):
        return v19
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
        v3 = load.i64 notrap aligned v0+72
        v4 = iconst.i64 -1
        v5 = iadd v3, v4  ; v4 = -1
        store notrap aligned v5, v0+72
        v6 = iconst.i64 0
        v7 = icmp slt v5, v6  ; v6 = 0
        brif v7, block1, block4

    block4:
        v8 = load.i64 notrap aligned v0+40
        v9 = load.i32 notrap aligned v8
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
        v18 = iconst.i64 2
        call fn2(v0, v18)  ; v18 = 2
        v19 = iconst.i64 0
        return v19  ; v19 = 0

    block3:
        v20 = call fn3(v0, v1, v2)
        v21 = load.i64 notrap aligned v0+32
        brif v21, block6, block8

    block6 cold:
        v22 = func_addr.i64 fn0
        v23 = iconst.i64 1
        v24 = call fn1(v0, v22, v23)  ; v23 = 1
        jump block7

    block7 cold:
        v25 = iconst.i64 2
        call fn2(v0, v25)  ; v25 = 2
        v26 = iconst.i64 0
        return v26  ; v26 = 0

    block8:
        return v20
    }
    ");
}

/// `Char`の形。範囲の見張りの後に、読んだバイトがASCIIであることを見張る。どちらが外れても同じ冷たいブロックでエントリを
/// 呼ぶ。
#[test]
fn a_char() {
    let text = "\
entry f
fn f(i.0: int, borrowed s.1: obj) -> int {
  let c.2: int = extern std.String.char_at(i.0, s.1) @\"main.em\":1:1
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
        v3 = load.i64 notrap aligned v0+72
        v4 = iconst.i64 -1
        v5 = iadd v3, v4  ; v4 = -1
        store notrap aligned v5, v0+72
        v6 = iconst.i64 0
        v7 = icmp slt v5, v6  ; v6 = 0
        brif v7, block1, block4

    block4:
        v8 = load.i64 notrap aligned v0+40
        v9 = load.i32 notrap aligned v8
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
        v18 = iconst.i64 0
        return v18  ; v18 = 0

    block3:
        v20 = load.i64 notrap aligned v2+8
        v21 = icmp.i64 uge v1, v20
        brif v21, block6, block8

    block8:
        v22 = iadd.i64 v2, v1
        v23 = uload8.i64 notrap aligned v22+16
        v24 = iconst.i64 128
        v25 = icmp uge v23, v24  ; v24 = 128
        brif v25, block6, block9

    block9:
        jump block7(v23)

    block6 cold:
        v26 = call fn2(v0, v1, v2)
        v27 = load.i64 notrap aligned v0+32
        brif v27, block10, block12

    block10 cold:
        v28 = func_addr.i64 fn0
        v29 = iconst.i64 1
        v30 = call fn1(v0, v28, v29)  ; v29 = 1
        jump block11

    block11 cold:
        v31 = iconst.i64 0
        return v31  ; v31 = 0

    block12 cold:
        jump block7(v26)

    block7(v19: i64):
        return v19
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
        v3 = load.i64 notrap aligned v0+72
        v4 = iconst.i64 -1
        v5 = iadd v3, v4  ; v4 = -1
        store notrap aligned v5, v0+72
        v6 = iconst.i64 0
        v7 = icmp slt v5, v6  ; v6 = 0
        brif v7, block1, block4

    block4:
        v8 = load.i64 notrap aligned v0+40
        v9 = load.i32 notrap aligned v8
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
        v18 = iconst.i64 2
        call fn2(v0, v18)  ; v18 = 2
        v19 = iconst.i64 0
        return v19  ; v19 = 0

    block3:
        v20 = call fn3(v0, v1, v2)
        v21 = load.i64 notrap aligned v0+32
        brif v21, block6, block8

    block6 cold:
        v22 = func_addr.i64 fn0
        v23 = iconst.i64 1
        v24 = call fn1(v0, v22, v23)  ; v23 = 1
        jump block7

    block7 cold:
        v25 = iconst.i64 2
        call fn2(v0, v25)  ; v25 = 2
        v26 = iconst.i64 0
        return v26  ; v26 = 0

    block8:
        return v20
    }
    ");
}

/// `Index`の形。物体を読まず、符号付きの比較2つを合わせた見張り1つの後に`UNIT`が結果である。
#[test]
fn an_index() {
    let text = "\
entry f
fn f(i.0: int, n.1: int) -> unit {
  let u.2: unit = extern core.Prelude.check_index(i.0, n.1) @\"main.em\":1:1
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
        v3 = load.i64 notrap aligned v0+72
        v4 = iconst.i64 -1
        v5 = iadd v3, v4  ; v4 = -1
        store notrap aligned v5, v0+72
        v6 = iconst.i64 0
        v7 = icmp slt v5, v6  ; v6 = 0
        brif v7, block1, block4

    block4:
        v8 = load.i64 notrap aligned v0+40
        v9 = load.i32 notrap aligned v8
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
        v18 = iconst.i64 1
        return v18  ; v18 = 1

    block3:
        v20 = iconst.i64 0
        v21 = icmp.i64 slt v1, v20  ; v20 = 0
        v22 = icmp.i64 sge v1, v2
        v23 = bor v21, v22
        brif v23, block6, block8

    block8:
        v24 = iconst.i64 1
        jump block7(v24)  ; v24 = 1

    block6 cold:
        v25 = call fn2(v0, v1, v2)
        v26 = load.i64 notrap aligned v0+32
        brif v26, block9, block11

    block9 cold:
        v27 = func_addr.i64 fn0
        v28 = iconst.i64 1
        v29 = call fn1(v0, v27, v28)  ; v28 = 1
        jump block10

    block10 cold:
        v30 = iconst.i64 1
        return v30  ; v30 = 1

    block11 cold:
        jump block7(v25)

    block7(v19: i64):
        return v19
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
        v3 = load.i64 notrap aligned v0+72
        v4 = iconst.i64 -1
        v5 = iadd v3, v4  ; v4 = -1
        store notrap aligned v5, v0+72
        v6 = iconst.i64 0
        v7 = icmp slt v5, v6  ; v6 = 0
        brif v7, block1, block4

    block4:
        v8 = load.i64 notrap aligned v0+40
        v9 = load.i32 notrap aligned v8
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
        v18 = iconst.i64 2
        call fn2(v0, v18)  ; v18 = 2
        v19 = iconst.i64 1
        return v19  ; v19 = 1

    block3:
        v20 = call fn3(v0, v1, v2)
        v21 = load.i64 notrap aligned v0+32
        brif v21, block6, block8

    block6 cold:
        v22 = func_addr.i64 fn0
        v23 = iconst.i64 1
        v24 = call fn1(v0, v22, v23)  ; v23 = 1
        jump block7

    block7 cold:
        v25 = iconst.i64 2
        call fn2(v0, v25)  ; v25 = 2
        v26 = iconst.i64 1
        return v26  ; v26 = 1

    block8:
        return v20
    }
    ");
}

/// `Get(Int)`の形。範囲の見張りの後に、数の語の後ろの`i`番目の語を読む。
#[test]
fn an_int_get() {
    let text = "\
entry f
fn f(borrowed a.0: obj, i.1: int) -> int {
  let x.2: int = extern \"std.UnboxedArray.Unboxed Int.get\"(a.0, i.1) @\"main.em\":1:1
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
        v3 = load.i64 notrap aligned v0+72
        v4 = iconst.i64 -1
        v5 = iadd v3, v4  ; v4 = -1
        store notrap aligned v5, v0+72
        v6 = iconst.i64 0
        v7 = icmp slt v5, v6  ; v6 = 0
        brif v7, block1, block4

    block4:
        v8 = load.i64 notrap aligned v0+40
        v9 = load.i32 notrap aligned v8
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
        v18 = iconst.i64 0
        return v18  ; v18 = 0

    block3:
        v20 = load.i64 notrap aligned v1+8
        v21 = icmp.i64 uge v2, v20
        brif v21, block6, block8

    block8:
        v22 = iconst.i64 3
        v23 = ishl.i64 v2, v22  ; v22 = 3
        v24 = iadd.i64 v1, v23
        v25 = load.i64 notrap aligned v24+16
        jump block7(v25)

    block6 cold:
        v26 = call fn2(v0, v1, v2)
        v27 = load.i64 notrap aligned v0+32
        brif v27, block9, block11

    block9 cold:
        v28 = func_addr.i64 fn0
        v29 = iconst.i64 1
        v30 = call fn1(v0, v28, v29)  ; v29 = 1
        jump block10

    block10 cold:
        v31 = iconst.i64 0
        return v31  ; v31 = 0

    block11 cold:
        jump block7(v26)

    block7(v19: i64):
        return v19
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
        v3 = load.i64 notrap aligned v0+72
        v4 = iconst.i64 -1
        v5 = iadd v3, v4  ; v4 = -1
        store notrap aligned v5, v0+72
        v6 = iconst.i64 0
        v7 = icmp slt v5, v6  ; v6 = 0
        brif v7, block1, block4

    block4:
        v8 = load.i64 notrap aligned v0+40
        v9 = load.i32 notrap aligned v8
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
        v18 = iconst.i64 2
        call fn2(v0, v18)  ; v18 = 2
        v19 = iconst.i64 0
        return v19  ; v19 = 0

    block3:
        v20 = call fn3(v0, v1, v2)
        v21 = load.i64 notrap aligned v0+32
        brif v21, block6, block8

    block6 cold:
        v22 = func_addr.i64 fn0
        v23 = iconst.i64 1
        v24 = call fn1(v0, v22, v23)  ; v23 = 1
        jump block7

    block7 cold:
        v25 = iconst.i64 2
        call fn2(v0, v25)  ; v25 = 2
        v26 = iconst.i64 0
        return v26  ; v26 = 0

    block8:
        return v20
    }
    ");
}

/// `Get(Float)`の形。読む語の型も合流のブロックの引数の型も`F64`である。最初の関数は入口で、1語を返さなければならない
/// ので、`main`を先に置く。
#[test]
fn a_float_get() {
    let text = "\
entry main
fn main() -> unit {
  return ()
}
fn f(borrowed a.0: obj, i.1: int) -> float {
  let x.2: float = extern \"std.UnboxedArray.Unboxed Float.get\"(a.0, i.1) @\"main.em\":1:1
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
        v3 = load.i64 notrap aligned v0+72
        v4 = iconst.i64 -1
        v5 = iadd v3, v4  ; v4 = -1
        store notrap aligned v5, v0+72
        v6 = iconst.i64 0
        v7 = icmp slt v5, v6  ; v6 = 0
        brif v7, block1, block4

    block4:
        v8 = load.i64 notrap aligned v0+40
        v9 = load.i32 notrap aligned v8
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
        v18 = f64const 0.0
        return v18  ; v18 = 0.0

    block3:
        v20 = load.i64 notrap aligned v1+8
        v21 = icmp.i64 uge v2, v20
        brif v21, block6, block8

    block8:
        v22 = iconst.i64 3
        v23 = ishl.i64 v2, v22  ; v22 = 3
        v24 = iadd.i64 v1, v23
        v25 = load.f64 notrap aligned v24+16
        jump block7(v25)

    block6 cold:
        v26 = call fn2(v0, v1, v2)
        v27 = load.i64 notrap aligned v0+32
        brif v27, block9, block11

    block9 cold:
        v28 = func_addr.i64 fn0
        v29 = iconst.i64 1
        v30 = call fn1(v0, v28, v29)  ; v29 = 1
        jump block10

    block10 cold:
        v31 = f64const 0.0
        return v31  ; v31 = 0.0

    block11 cold:
        jump block7(v26)

    block7(v19: f64):
        return v19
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
        v3 = load.i64 notrap aligned v0+72
        v4 = iconst.i64 -1
        v5 = iadd v3, v4  ; v4 = -1
        store notrap aligned v5, v0+72
        v6 = iconst.i64 0
        v7 = icmp slt v5, v6  ; v6 = 0
        brif v7, block1, block4

    block4:
        v8 = load.i64 notrap aligned v0+40
        v9 = load.i32 notrap aligned v8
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
        v18 = iconst.i64 2
        call fn2(v0, v18)  ; v18 = 2
        v19 = f64const 0.0
        return v19  ; v19 = 0.0

    block3:
        v20 = call fn3(v0, v1, v2)
        v21 = load.i64 notrap aligned v0+32
        brif v21, block6, block8

    block6 cold:
        v22 = func_addr.i64 fn0
        v23 = iconst.i64 1
        v24 = call fn1(v0, v22, v23)  ; v23 = 1
        jump block7

    block7 cold:
        v25 = iconst.i64 2
        call fn2(v0, v25)  ; v25 = 2
        v26 = f64const 0.0
        return v26  ; v26 = 0.0

    block8:
        return v20
    }
    ");
}

/// `Get(Boxed)`の形。箱の配列の要素は数の語の後ろに並び、読んだ語は速い道の中でインラインの`dup`を受ける。
#[test]
fn a_boxed_get() {
    let text = "\
entry f
fn f(borrowed a.0: obj, i.1: int) -> tobj {
  let x.2: tobj = extern std.Array.get(a.0, i.1) @\"main.em\":1:1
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
        v3 = load.i64 notrap aligned v0+72
        v4 = iconst.i64 -1
        v5 = iadd v3, v4  ; v4 = -1
        store notrap aligned v5, v0+72
        v6 = iconst.i64 0
        v7 = icmp slt v5, v6  ; v6 = 0
        brif v7, block1, block4

    block4:
        v8 = load.i64 notrap aligned v0+40
        v9 = load.i32 notrap aligned v8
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
        v18 = iconst.i64 1
        return v18  ; v18 = 1

    block3:
        v20 = load.i64 notrap aligned v1+8
        v21 = icmp.i64 uge v2, v20
        brif v21, block6, block8

    block8:
        v22 = iconst.i64 3
        v23 = ishl.i64 v2, v22  ; v22 = 3
        v24 = iadd.i64 v1, v23
        v25 = load.i64 notrap aligned v24+16
        v26 = iconst.i64 1
        v27 = band v25, v26  ; v26 = 1
        brif v27, block12, block13

    block13:
        v28 = load.i32 notrap aligned v25
        v29 = iconst.i32 -1
        v30 = iadd v28, v29  ; v29 = -1
        v31 = iconst.i32 0x7fff_fffe
        v32 = icmp ult v30, v31  ; v31 = 0x7fff_fffe
        brif v32, block9, block10

    block9:
        v33 = iconst.i32 1
        v34 = iadd.i32 v28, v33  ; v33 = 1
        store notrap aligned v34, v25
        jump block12

    block10:
        brif.i32 v28, block11, block12

    block11 cold:
        call fn2(v0, v25)
        jump block12

    block12:
        jump block7(v25)

    block6 cold:
        v35 = call fn3(v0, v1, v2)
        v36 = load.i64 notrap aligned v0+32
        brif v36, block14, block16

    block14 cold:
        v37 = func_addr.i64 fn0
        v38 = iconst.i64 1
        v39 = call fn1(v0, v37, v38)  ; v38 = 1
        jump block15

    block15 cold:
        v40 = iconst.i64 1
        return v40  ; v40 = 1

    block16 cold:
        jump block7(v35)

    block7(v19: i64):
        return v19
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
        v3 = load.i64 notrap aligned v0+72
        v4 = iconst.i64 -1
        v5 = iadd v3, v4  ; v4 = -1
        store notrap aligned v5, v0+72
        v6 = iconst.i64 0
        v7 = icmp slt v5, v6  ; v6 = 0
        brif v7, block1, block4

    block4:
        v8 = load.i64 notrap aligned v0+40
        v9 = load.i32 notrap aligned v8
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
        v18 = iconst.i64 2
        call fn2(v0, v18)  ; v18 = 2
        v19 = iconst.i64 1
        return v19  ; v19 = 1

    block3:
        v20 = call fn3(v0, v1, v2)
        v21 = load.i64 notrap aligned v0+32
        brif v21, block6, block8

    block6 cold:
        v22 = func_addr.i64 fn0
        v23 = iconst.i64 1
        v24 = call fn1(v0, v22, v23)  ; v23 = 1
        jump block7

    block7 cold:
        v25 = iconst.i64 2
        call fn2(v0, v25)  ; v25 = 2
        v26 = iconst.i64 1
        return v26  ; v26 = 1

    block8:
        return v20
    }
    ");
}

/// `Set(Elem::Int)`の形。範囲の見張りの後で、配列の数を32ビットで読んで1と比べ、要素の語を`store`で書く。
#[test]
fn an_int_set() {
    let text = "\
entry f
fn f(a.0: obj, i.1: int, x.2: int) -> obj {
  let b.3: obj = extern \"std.UnboxedArray.Unboxed Int.set\"(a.0, i.1, x.2) @\"main.em\":1:1
  return b.3
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_x_UnboxedArraySetInt sig3

    block0(v0: i64, v1: i64, v2: i64, v3: i64):
        v4 = load.i64 notrap aligned v0+72
        v5 = iconst.i64 -1
        v6 = iadd v4, v5  ; v5 = -1
        store notrap aligned v6, v0+72
        v7 = iconst.i64 0
        v8 = icmp slt v6, v7  ; v7 = 0
        brif v8, block1, block4

    block4:
        v9 = load.i64 notrap aligned v0+40
        v10 = load.i32 notrap aligned v9
        v11 = iconst.i32 0
        v12 = icmp ne v10, v11  ; v11 = 0
        brif v12, block1, block5

    block5:
        v13 = get_stack_pointer.i64 
        v14 = load.i64 notrap aligned v0+48
        v15 = icmp ult v13, v14
        brif v15, block1, block3

    block1 cold:
        v16 = func_addr.i64 fn0
        v17 = iconst.i64 -9223372036854775806
        v18 = call fn1(v0, v16, v17)  ; v17 = -9223372036854775806
        brif v18, block2, block3

    block2 cold:
        call fn2(v0, v1)
        v19 = iconst.i64 1
        return v19  ; v19 = 1

    block3:
        v21 = load.i64 notrap aligned v1+8
        v22 = icmp.i64 uge v2, v21
        brif v22, block6, block8

    block8:
        v23 = load.i32 notrap aligned v1
        v24 = iconst.i32 1
        v25 = icmp eq v23, v24  ; v24 = 1
        brif v25, block9, block6

    block9:
        v26 = iconst.i64 3
        v27 = ishl.i64 v2, v26  ; v26 = 3
        v28 = iadd.i64 v1, v27
        store.i64 notrap aligned v3, v28+16
        jump block7(v1)

    block6 cold:
        v29 = call fn3(v0, v1, v2, v3)
        v30 = load.i64 notrap aligned v0+32
        brif v30, block10, block12

    block10 cold:
        v31 = func_addr.i64 fn0
        v32 = iconst.i64 1
        v33 = call fn1(v0, v31, v32)  ; v32 = 1
        jump block11

    block11 cold:
        v34 = iconst.i64 1
        return v34  ; v34 = 1

    block12 cold:
        jump block7(v29)

    block7(v20: i64):
        return v20
    }
    ");
    insta::assert_snapshot!(called_in_checked(text, "f", "eml_x_UnboxedArraySetInt", 1), @"
    function %f:f(i64, i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_rt_decref sig3
        fn4 = %eml_x_UnboxedArraySetInt sig4

    block0(v0: i64, v1: i64, v2: i64, v3: i64):
        v4 = load.i64 notrap aligned v0+72
        v5 = iconst.i64 -1
        v6 = iadd v4, v5  ; v5 = -1
        store notrap aligned v6, v0+72
        v7 = iconst.i64 0
        v8 = icmp slt v6, v7  ; v7 = 0
        brif v8, block1, block4

    block4:
        v9 = load.i64 notrap aligned v0+40
        v10 = load.i32 notrap aligned v9
        v11 = iconst.i32 0
        v12 = icmp ne v10, v11  ; v11 = 0
        brif v12, block1, block5

    block5:
        v13 = get_stack_pointer.i64 
        v14 = load.i64 notrap aligned v0+48
        v15 = icmp ult v13, v14
        brif v15, block1, block3

    block1 cold:
        v16 = func_addr.i64 fn0
        v17 = iconst.i64 -9223372036854775806
        v18 = call fn1(v0, v16, v17)  ; v17 = -9223372036854775806
        brif v18, block2, block3

    block2 cold:
        v19 = iconst.i64 2
        call fn2(v0, v19)  ; v19 = 2
        call fn3(v0, v1)
        v20 = iconst.i64 1
        return v20  ; v20 = 1

    block3:
        v21 = call fn4(v0, v1, v2, v3)
        v22 = load.i64 notrap aligned v0+32
        brif v22, block6, block8

    block6 cold:
        v23 = func_addr.i64 fn0
        v24 = iconst.i64 1
        v25 = call fn1(v0, v23, v24)  ; v24 = 1
        jump block7

    block7 cold:
        v26 = iconst.i64 2
        call fn2(v0, v26)  ; v26 = 2
        v27 = iconst.i64 1
        return v27  ; v27 = 1

    block8:
        return v21
    }
    ");
}

/// `Set(Elem::Float)`の形。書く語は`F64`のままで、ビットを変えない。
#[test]
fn a_float_set() {
    let text = "\
entry f
fn f(a.0: obj, i.1: int, x.2: float) -> obj {
  let b.3: obj = extern \"std.UnboxedArray.Unboxed Float.set\"(a.0, i.1, x.2) @\"main.em\":1:1
  return b.3
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64, f64) -> i64 tail {
        sig0 = (i64, i64, i64, f64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64, f64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_x_UnboxedArraySetFloat sig3

    block0(v0: i64, v1: i64, v2: i64, v3: f64):
        v4 = load.i64 notrap aligned v0+72
        v5 = iconst.i64 -1
        v6 = iadd v4, v5  ; v5 = -1
        store notrap aligned v6, v0+72
        v7 = iconst.i64 0
        v8 = icmp slt v6, v7  ; v7 = 0
        brif v8, block1, block4

    block4:
        v9 = load.i64 notrap aligned v0+40
        v10 = load.i32 notrap aligned v9
        v11 = iconst.i32 0
        v12 = icmp ne v10, v11  ; v11 = 0
        brif v12, block1, block5

    block5:
        v13 = get_stack_pointer.i64 
        v14 = load.i64 notrap aligned v0+48
        v15 = icmp ult v13, v14
        brif v15, block1, block3

    block1 cold:
        v16 = func_addr.i64 fn0
        v17 = iconst.i64 -9223372036854775806
        v18 = call fn1(v0, v16, v17)  ; v17 = -9223372036854775806
        brif v18, block2, block3

    block2 cold:
        call fn2(v0, v1)
        v19 = iconst.i64 1
        return v19  ; v19 = 1

    block3:
        v21 = load.i64 notrap aligned v1+8
        v22 = icmp.i64 uge v2, v21
        brif v22, block6, block8

    block8:
        v23 = load.i32 notrap aligned v1
        v24 = iconst.i32 1
        v25 = icmp eq v23, v24  ; v24 = 1
        brif v25, block9, block6

    block9:
        v26 = iconst.i64 3
        v27 = ishl.i64 v2, v26  ; v26 = 3
        v28 = iadd.i64 v1, v27
        store.f64 notrap aligned v3, v28+16
        jump block7(v1)

    block6 cold:
        v29 = call fn3(v0, v1, v2, v3)
        v30 = load.i64 notrap aligned v0+32
        brif v30, block10, block12

    block10 cold:
        v31 = func_addr.i64 fn0
        v32 = iconst.i64 1
        v33 = call fn1(v0, v31, v32)  ; v32 = 1
        jump block11

    block11 cold:
        v34 = iconst.i64 1
        return v34  ; v34 = 1

    block12 cold:
        jump block7(v29)

    block7(v20: i64):
        return v20
    }
    ");
    insta::assert_snapshot!(called_in_checked(text, "f", "eml_x_UnboxedArraySetFloat", 1), @"
    function %f:f(i64, i64, i64, f64) -> i64 tail {
        sig0 = (i64, i64, i64, f64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64, i64, f64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_rt_decref sig3
        fn4 = %eml_x_UnboxedArraySetFloat sig4

    block0(v0: i64, v1: i64, v2: i64, v3: f64):
        v4 = load.i64 notrap aligned v0+72
        v5 = iconst.i64 -1
        v6 = iadd v4, v5  ; v5 = -1
        store notrap aligned v6, v0+72
        v7 = iconst.i64 0
        v8 = icmp slt v6, v7  ; v7 = 0
        brif v8, block1, block4

    block4:
        v9 = load.i64 notrap aligned v0+40
        v10 = load.i32 notrap aligned v9
        v11 = iconst.i32 0
        v12 = icmp ne v10, v11  ; v11 = 0
        brif v12, block1, block5

    block5:
        v13 = get_stack_pointer.i64 
        v14 = load.i64 notrap aligned v0+48
        v15 = icmp ult v13, v14
        brif v15, block1, block3

    block1 cold:
        v16 = func_addr.i64 fn0
        v17 = iconst.i64 -9223372036854775806
        v18 = call fn1(v0, v16, v17)  ; v17 = -9223372036854775806
        brif v18, block2, block3

    block2 cold:
        v19 = iconst.i64 2
        call fn2(v0, v19)  ; v19 = 2
        call fn3(v0, v1)
        v20 = iconst.i64 1
        return v20  ; v20 = 1

    block3:
        v21 = call fn4(v0, v1, v2, v3)
        v22 = load.i64 notrap aligned v0+32
        brif v22, block6, block8

    block6 cold:
        v23 = func_addr.i64 fn0
        v24 = iconst.i64 1
        v25 = call fn1(v0, v23, v24)  ; v24 = 1
        jump block7

    block7 cold:
        v26 = iconst.i64 2
        call fn2(v0, v26)  ; v26 = 2
        v27 = iconst.i64 1
        return v27  ; v27 = 1

    block8:
        return v21
    }
    ");
}

/// `Set(Elem::Boxed)`の形。上書きする要素の語を読み、`x`を書き、読んだ語を`decref`する。
#[test]
fn a_boxed_set() {
    let text = "\
entry f
fn f(a.0: obj, i.1: int, x.2: tobj) -> obj {
  let b.3: obj = extern std.Array.set(a.0, i.1, x.2) @\"main.em\":1:1
  return b.3
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_rt_decref_slow sig3
        fn4 = %eml_x_ArraySet sig4

    block0(v0: i64, v1: i64, v2: i64, v3: i64):
        v4 = load.i64 notrap aligned v0+72
        v5 = iconst.i64 -1
        v6 = iadd v4, v5  ; v5 = -1
        store notrap aligned v6, v0+72
        v7 = iconst.i64 0
        v8 = icmp slt v6, v7  ; v7 = 0
        brif v8, block1, block4

    block4:
        v9 = load.i64 notrap aligned v0+40
        v10 = load.i32 notrap aligned v9
        v11 = iconst.i32 0
        v12 = icmp ne v10, v11  ; v11 = 0
        brif v12, block1, block5

    block5:
        v13 = get_stack_pointer.i64 
        v14 = load.i64 notrap aligned v0+48
        v15 = icmp ult v13, v14
        brif v15, block1, block3

    block1 cold:
        v16 = func_addr.i64 fn0
        v17 = iconst.i64 -9223372036854775806
        v18 = call fn1(v0, v16, v17)  ; v17 = -9223372036854775806
        brif v18, block2, block3

    block2 cold:
        call fn2(v0, v1)
        call fn2(v0, v3)
        v19 = iconst.i64 1
        return v19  ; v19 = 1

    block3:
        v21 = load.i64 notrap aligned v1+8
        v22 = icmp.i64 uge v2, v21
        brif v22, block6, block8

    block8:
        v23 = load.i32 notrap aligned v1
        v24 = iconst.i32 1
        v25 = icmp eq v23, v24  ; v24 = 1
        brif v25, block9, block6

    block9:
        v26 = iconst.i64 3
        v27 = ishl.i64 v2, v26  ; v26 = 3
        v28 = iadd.i64 v1, v27
        v29 = load.i64 notrap aligned v28+16
        v30 = iconst.i64 3
        v31 = ishl.i64 v2, v30  ; v30 = 3
        v32 = iadd.i64 v1, v31
        store.i64 notrap aligned v3, v32+16
        v33 = iconst.i64 1
        v34 = band v29, v33  ; v33 = 1
        brif v34, block13, block14

    block14:
        v35 = load.i32 notrap aligned v29
        v36 = iconst.i32 -2
        v37 = iadd v35, v36  ; v36 = -2
        v38 = iconst.i32 0x7fff_fffd
        v39 = icmp ult v37, v38  ; v38 = 0x7fff_fffd
        brif v39, block10, block11

    block10:
        v40 = iconst.i32 -1
        v41 = iadd.i32 v35, v40  ; v40 = -1
        store notrap aligned v41, v29
        jump block13

    block11:
        brif.i32 v35, block12, block13

    block12 cold:
        call fn3(v0, v29)
        jump block13

    block13:
        jump block7(v1)

    block6 cold:
        v42 = call fn4(v0, v1, v2, v3)
        v43 = load.i64 notrap aligned v0+32
        brif v43, block15, block17

    block15 cold:
        v44 = func_addr.i64 fn0
        v45 = iconst.i64 1
        v46 = call fn1(v0, v44, v45)  ; v45 = 1
        jump block16

    block16 cold:
        v47 = iconst.i64 1
        return v47  ; v47 = 1

    block17 cold:
        jump block7(v42)

    block7(v20: i64):
        return v20
    }
    ");
    insta::assert_snapshot!(called_in_checked(text, "f", "eml_x_ArraySet", 1), @"
    function %f:f(i64, i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_rt_decref sig3
        fn4 = %eml_x_ArraySet sig4

    block0(v0: i64, v1: i64, v2: i64, v3: i64):
        v4 = load.i64 notrap aligned v0+72
        v5 = iconst.i64 -1
        v6 = iadd v4, v5  ; v5 = -1
        store notrap aligned v6, v0+72
        v7 = iconst.i64 0
        v8 = icmp slt v6, v7  ; v7 = 0
        brif v8, block1, block4

    block4:
        v9 = load.i64 notrap aligned v0+40
        v10 = load.i32 notrap aligned v9
        v11 = iconst.i32 0
        v12 = icmp ne v10, v11  ; v11 = 0
        brif v12, block1, block5

    block5:
        v13 = get_stack_pointer.i64 
        v14 = load.i64 notrap aligned v0+48
        v15 = icmp ult v13, v14
        brif v15, block1, block3

    block1 cold:
        v16 = func_addr.i64 fn0
        v17 = iconst.i64 -9223372036854775806
        v18 = call fn1(v0, v16, v17)  ; v17 = -9223372036854775806
        brif v18, block2, block3

    block2 cold:
        v19 = iconst.i64 2
        call fn2(v0, v19)  ; v19 = 2
        call fn3(v0, v1)
        call fn3(v0, v3)
        v20 = iconst.i64 1
        return v20  ; v20 = 1

    block3:
        v21 = call fn4(v0, v1, v2, v3)
        v22 = load.i64 notrap aligned v0+32
        brif v22, block6, block8

    block6 cold:
        v23 = func_addr.i64 fn0
        v24 = iconst.i64 1
        v25 = call fn1(v0, v23, v24)  ; v24 = 1
        jump block7

    block7 cold:
        v26 = iconst.i64 2
        call fn2(v0, v26)  ; v26 = 2
        v27 = iconst.i64 1
        return v27  ; v27 = 1

    block8:
        return v21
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
                body.bind("obj", format!("extern std.Bytes.make({n}, {byte})")),
                "obj",
            ),
            Make::Decoded(n, byte) => {
                let bytes = body.bind("obj", format!("extern std.Bytes.make({n}, {byte})"));
                (
                    body.bind("obj", format!("extern std.String.decode({bytes})")),
                    "obj",
                )
            }
            Make::Array(n) => {
                let z = body.bind("tobj", "box 7".to_string());
                (
                    body.bind("obj", format!("extern std.Array.make({n}, {z})")),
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
                    body.bind("obj lin", format!("extern std.MutArray.make({n}, {z})")),
                    "obj lin",
                )
            }
            Make::Unboxed(n) => (
                body.bind(
                    "obj",
                    format!("extern \"std.UnboxedArray.Unboxed Int.make\"({n}, 7)"),
                ),
                "obj",
            ),
            Make::MutUnboxed(n) => (
                body.bind(
                    "obj lin",
                    format!("extern \"std.MutUnboxedArray.MutUnboxed Int.make\"({n}, 7)"),
                ),
                "obj lin",
            ),
            Make::UnboxedFloat(n) => (
                body.bind(
                    "obj",
                    format!("extern \"std.UnboxedArray.Unboxed Float.make\"({n}, 7.5)"),
                ),
                "obj",
            ),
            Make::MutUnboxedFloat(n) => (
                body.bind(
                    "obj lin",
                    format!("extern \"std.MutUnboxedArray.MutUnboxed Float.make\"({n}, 7.5)"),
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
            Make::MutArray(_) => body.bind("obj", format!("extern std.MutArray.freeze({var})")),
            Make::MutUnboxed(_) | Make::MutUnboxedFloat(_) => {
                body.bind("obj", format!("extern std.MutUnboxedArray.freeze({var})"))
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
entry entry$main
{functions}
fn entry$main() -> unit {{
{}
  return ()
}}
fn p(n.0: int) -> unit {{
  let s.1: obj = extern \"core.Prelude.Show Int.show\"(n.0)
  let u.2: unit = extern std.Prelude.println(s.1)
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
        "std.String.byte_length",
        &[Make::Const(""), Make::Const("a"), Make::Decoded(1000, 65)],
    );
}

#[test]
fn bytes_length_agrees() {
    lengths_agree(
        "std.Bytes.length",
        &[Make::Bytes(0, 0), Make::Bytes(1, 0), Make::Bytes(1000, 0)],
    );
}

#[test]
fn show_bytes_length_agrees() {
    lengths_agree(
        "core.Prelude.bytes_length",
        &[Make::Bytes(0, 0), Make::Bytes(1, 0), Make::Bytes(1000, 0)],
    );
}

#[test]
fn array_length_agrees() {
    lengths_agree(
        "std.Array.length",
        &[Make::Array(0), Make::Array(1), Make::Array(1000)],
    );
}

#[test]
fn mut_array_length_agrees() {
    lengths_agree(
        "std.MutArray.length",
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
        "std.UnboxedArray.length",
        &[Make::Unboxed(0), Make::Unboxed(1), Make::Unboxed(1000)],
    );
}

#[test]
fn mut_unboxed_array_length_agrees() {
    lengths_agree(
        "std.MutUnboxedArray.length",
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
    bytes_agree("std.String.byte_at", &STRINGS);
}

#[test]
fn bytes_get_agrees() {
    bytes_agree("std.Bytes.get", &BYTES);
}

#[test]
fn show_bytes_get_agrees() {
    bytes_agree("core.Prelude.bytes_get", &BYTES);
}

/// 1、2、3、4バイトの文字を1つずつ持つ文字列。0、1、3、6バイト目が文字の始まりで、2、4、5、7、8、9バイト目は続きの
/// バイトである。
const CHARS: Make = Make::Const("a\u{e9}\u{20ac}\u{1f600}");

/// `Char`の行`std.String.char_at`。範囲の中の添字はASCIIの文字と、先頭のバイトのどの種類の文字も1つのプログラムで読み、
/// 範囲の外の添字と続きのバイトの添字は、それぞれ別のプログラムで失敗する。どのプログラムも両方のモードで同じ出力と
/// 結果になる。
#[test]
fn str_char_at_agrees() {
    let row = "std.String.char_at";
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
  let u.2: unit = extern core.Prelude.check_index(i.0, n.1) @\"main.em\":1:1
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

/// `Index`の行`core.Prelude.check_index`。範囲の中の組は1つのプログラムで通り、範囲の外の組 (負の長さを含む) はそれぞれ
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
        ("std.String.byte_at", STRINGS.mixed),
        ("std.Bytes.get", BYTES.mixed),
        ("core.Prelude.bytes_get", BYTES.mixed),
        ("std.String.char_at", CHARS),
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

/// 凍らせた配列の要素を読む行と書く行と、溶かす行。
struct FrozenRows {
    get: &'static str,
    set: &'static str,
    thaw: &'static str,
}

/// 配列の要素を読む行。`lin`なら`MutArray`か`MutUnboxedArray`の行で、配列は`obj lin`である。
struct GetRow {
    name: &'static str,
    elem: Elem,
    lin: bool,
}

impl Make {
    /// 長さが0でない配列`var`の最後の要素を、作ったときの要素と違う値に書き換え、書き換えた配列を返す。範囲の中の添字の
    /// 読みが、隣の語でなくその語を読むことを、出力で見分けるためである。書き換えは、2つ目の参照を持ったまま呼ぶので、
    /// 一意でない配列としてエントリが写した配列に書く。インラインの`Set`の書き込みと読みは同じずれを使うので、ずれが
    /// 違っても打ち消し合うが、エントリが書いた語をインラインの読みが読めば、ずれの誤りは出力に出る。`lin`の配列は
    /// 凍らせてから書き換え、溶かして返す。箱の要素の値は即値に収まらず、`big`が実行時に箱にするので、読み込み時の
    /// 不死の値でなくヒープの箱になり、読んだ要素の`dup`は物体の数を動かす。
    fn mark(self, body: &mut Body, var: String) -> String {
        let last = self.length() - 1;
        if last < 0 {
            return var;
        }
        let var = self.freeze(body, &var);
        let x = match self {
            Make::Unboxed(_) | Make::MutUnboxed(_) => "-9".to_string(),
            Make::UnboxedFloat(_) | Make::MutUnboxedFloat(_) => "-0.5".to_string(),
            Make::Array(_) | Make::MutArray(_) => {
                body.bind("tobj", format!("call big({})", i64::MAX))
            }
            _ => unreachable!("only arrays have elements"),
        };
        body.push(format!("dup {var}"));
        let marked = body.bind(
            "obj",
            format!("extern {}({var}, {last}, {x})", self.rows().set),
        );
        body.push(format!("decref {var}"));
        if self.lin() {
            body.bind("obj lin", format!("extern {}({marked})", self.rows().thaw))
        } else {
            marked
        }
    }

    /// `lin`の配列か。
    fn lin(self) -> bool {
        matches!(
            self,
            Make::MutArray(_)
                | Make::MutUnboxed(_)
                | Make::MutUnboxedFloat(_)
                | Make::EmptyMutArray
        )
    }

    /// `lin`の配列`var`を凍らせた配列。ほかの物体は`var`のままである。
    fn freeze(self, body: &mut Body, var: &str) -> String {
        match self {
            Make::MutArray(_) | Make::EmptyMutArray => {
                body.bind("obj", format!("extern std.MutArray.freeze({var})"))
            }
            Make::MutUnboxed(_) | Make::MutUnboxedFloat(_) => {
                body.bind("obj", format!("extern std.MutUnboxedArray.freeze({var})"))
            }
            _ => var.to_string(),
        }
    }

    /// 凍らせた配列の行。
    fn rows(self) -> FrozenRows {
        match self {
            Make::Unboxed(_) | Make::MutUnboxed(_) => FrozenRows {
                get: "\"std.UnboxedArray.Unboxed Int.get\"",
                set: "\"std.UnboxedArray.Unboxed Int.set\"",
                thaw: "std.UnboxedArray.thaw",
            },
            Make::UnboxedFloat(_) | Make::MutUnboxedFloat(_) => FrozenRows {
                get: "\"std.UnboxedArray.Unboxed Float.get\"",
                set: "\"std.UnboxedArray.Unboxed Float.set\"",
                thaw: "std.UnboxedArray.thaw",
            },
            Make::Array(_) | Make::MutArray(_) | Make::EmptyMutArray => FrozenRows {
                get: "std.Array.get",
                set: "std.Array.set",
                thaw: "std.Array.thaw",
            },
            _ => unreachable!("only arrays have elements"),
        }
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
{elements}",
        ret = element_type(row.elem),
        read = read.replace("ROW", row.name),
        elements = element_functions(),
    );
    program(&body, &functions)
}

/// 要素の種類`elem`のLIRの型。
fn element_type(elem: Elem) -> &'static str {
    match elem {
        Elem::Int => "int",
        Elem::Float => "float",
        Elem::Boxed => "tobj",
    }
}

/// 要素を印字する`pf`と`pt`と、実行時に箱を作る`big`。`pt`は箱を開く前に箱を1つ確保するので、開く箱がもう解放されて
/// いれば、確保がその記憶を使い直して、印字が変わる。
fn element_functions() -> String {
    format!(
        "\
fn pf(x.0: float) -> unit {{
  let s.1: obj = extern \"core.Prelude.Show Float.show\"(x.0)
  let u.2: unit = extern std.Prelude.println(s.1)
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
        filler = i64::MIN,
    )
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
            name: "\"std.UnboxedArray.Unboxed Int.get\"",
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
            name: "\"std.MutUnboxedArray.MutUnboxed Int.read\"",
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
            name: "\"std.UnboxedArray.Unboxed Float.get\"",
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
            name: "\"std.MutUnboxedArray.MutUnboxed Float.read\"",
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
            name: "std.Array.get",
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
            name: "std.MutArray.read",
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

/// 関数`name`を`args`で、`mode`のマシンで呼ぶ。
fn call_in(mode: CompileMode, text: &str, name: &str, args: &[Arg]) -> Vec<Arg> {
    let program = common::program(text);
    let config = RunConfig::new(Clock::virtual_time()).with_mode(mode);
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
entry main
fn main() -> unit {
  return ()
}
fn get(x.0: float, i.1: int) -> float {
  let a.2: obj = extern \"std.UnboxedArray.Unboxed Float.make\"(2, x.0)
  let r.3: float = extern \"std.UnboxedArray.Unboxed Float.get\"(a.2, i.1) @\"main.em\":1:1
  decref a.2
  return r.3
}
fn read(x.0: float, i.1: int) -> float {
  let a.2: obj lin = extern \"std.MutUnboxedArray.MutUnboxed Float.make\"(2, x.0)
  let r.3: float = extern \"std.MutUnboxedArray.MutUnboxed Float.read\"(a.2, i.1) @\"main.em\":1:1
  let f.4: obj = extern std.MutUnboxedArray.freeze(a.2)
  decref f.4
  return r.3
}
";
    for bits in [0x7ff8_0000_dead_beef_u64, 0xfff8_0000_0000_1234] {
        for name in ["get", "read"] {
            for mode in [CompileMode::Release, CompileMode::Debug] {
                let args = [Arg::F64(f64::from_bits(bits)), Arg::I64(1)];
                let got = call_in(mode, text, name, &args);
                let [Arg::F64(x)] = got[..] else {
                    panic!("`{name}` returns one float: {got:?}");
                };
                assert_eq!(x.to_bits(), bits, "`{name}`, {mode:?}");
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
                name: "\"std.UnboxedArray.Unboxed Int.get\"",
                elem: Elem::Int,
                lin: false,
            },
            Make::Unboxed(6),
        ),
        (
            GetRow {
                name: "\"std.MutUnboxedArray.MutUnboxed Int.read\"",
                elem: Elem::Int,
                lin: true,
            },
            Make::MutUnboxed(6),
        ),
        (
            GetRow {
                name: "\"std.UnboxedArray.Unboxed Float.get\"",
                elem: Elem::Float,
                lin: false,
            },
            Make::UnboxedFloat(6),
        ),
        (
            GetRow {
                name: "\"std.MutUnboxedArray.MutUnboxed Float.read\"",
                elem: Elem::Float,
                lin: true,
            },
            Make::MutUnboxedFloat(6),
        ),
        (
            GetRow {
                name: "std.Array.get",
                elem: Elem::Boxed,
                lin: false,
            },
            Make::Array(6),
        ),
        (
            GetRow {
                name: "std.MutArray.read",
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
        name: "std.Array.get",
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
    for mode in [CompileMode::Release, CompileMode::Debug] {
        let config = RunConfig::new(Clock::virtual_time())
            .with_mode(mode)
            .with_origins(true);
        let mut machine = NativeMachine::new(&config, common::host());
        machine
            .load(&program, &eml_test_support::link(&program))
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(machine.origins().len(), 1);
        machine.close();
    }
}

/// 配列の要素を書く行。`lin`なら`MutArray`か`MutUnboxedArray`の行で、配列は`obj lin`である。
struct SetRow {
    name: &'static str,
    elem: Elem,
    lin: bool,
}

/// 書く前の配列の参照。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Refs {
    /// ただ1つの局所の参照。
    One,
    /// 局所の参照が2つ。1つを行に渡し、もう1つで書く前の要素を読む。
    Two,
    /// `par`の右の子にも捕まえさせた共有の参照が2つ。子が自分の参照を手放した後も数は負のままで、1つを行に渡し、
    /// もう1つで書く前の要素を読む。負の数を一意と取り違える見張りは、その場で書いて、この読みを変える。
    Shared,
}

/// `Set`の行を1回呼ぶ所。
#[derive(Clone, Copy)]
struct SetCase {
    make: Make,
    refs: Refs,
    index: i64,
}

impl SetRow {
    /// 書く値の印字。作ったときの要素とも`mark`の値とも違う。
    fn value(&self) -> String {
        match self.elem {
            Elem::Int => "-5".to_string(),
            Elem::Float => "2.25".to_string(),
            Elem::Boxed => (i64::MAX - 1).to_string(),
        }
    }
}

/// 行`row`を`cases`の順に呼ぶプログラム。配列は`mark`で最後の要素を書き換えてから使う。配列と添字と値は`at`の引数で
/// 渡すので、見張りの比較は実行時の値に働き、Craneliftが定数に畳まない。箱の値は`big`が実行時に作る箱で、`mark`の
/// 箱もそうなので、最後の要素に書く行が上書きした箱を手放さなければ、箱が残り、速いモードのrunも終わりに漏れを
/// 報告する。行が返した配列は凍らせてから、書いた添字と最後の添字の要素を印字する。参照が2つなら、残したもう1つの
/// 参照で、書いた添字の要素も印字する。
fn set_program(row: &SetRow, cases: &[SetCase]) -> String {
    let mut body = Body::new();
    for case in cases {
        let (var, _) = case.make.emit(&mut body);
        let var = case.make.mark(&mut body, var);
        match case.refs {
            Refs::One => {}
            Refs::Two => body.push(format!("dup {var}")),
            Refs::Shared => {
                body.push(format!("dup {var}"));
                body.push(format!("dup {var}"));
                let g = body.bind("tobj", format!("closure keep({var})"));
                let t = body.bind("obj", format!("par (,) #0(&one, {g})"));
                body.push(format!("decref {t}"));
            }
        }
        let x = match row.elem {
            Elem::Boxed => body.bind("tobj", format!("call big({})", row.value())),
            _ => row.value(),
        };
        let ty = if row.lin { "obj lin" } else { "obj" };
        let r = body.bind(ty, format!("call at({var}, {}, {x})", case.index));
        let r = case.make.freeze(&mut body, &r);
        let mut shown = vec![(r.clone(), case.index), (r.clone(), case.make.length() - 1)];
        if case.refs != Refs::One {
            shown.push((var.clone(), case.index));
        }
        for (array, k) in shown {
            let e = body.bind(
                element_type(row.elem),
                format!("extern {}({array}, {k})", case.make.rows().get),
            );
            let show = match row.elem {
                Elem::Int => "p",
                Elem::Float => "pf",
                Elem::Boxed => "pt",
            };
            body.bind("unit", format!("call {show}({e})"));
        }
        body.push(format!("decref {r}"));
        if case.refs != Refs::One {
            body.push(format!("decref {var}"));
        }
    }
    let ty = if row.lin { "obj lin" } else { "obj" };
    let functions = format!(
        "\
fn at(a.0: {ty}, i.1: int, x.2: {elem}) -> {ty} {{
  let r.3: {ty} = extern {name}(a.0, i.1, x.2) @\"main.em\":1:1
  return r.3
}}
{elements}",
        elem = element_type(row.elem),
        name = row.name,
        elements = element_functions(),
    );
    program(&body, &functions)
}

/// `set_program`の範囲の中の`case`の印字。
fn set_output(row: &SetRow, case: &SetCase) -> String {
    let after = |k: i64| {
        if k == case.index {
            row.value()
        } else {
            case.make.element(k)
        }
    };
    let mut out = format!("{}\n{}\n", after(case.index), after(case.make.length() - 1));
    if case.refs != Refs::One {
        out += &format!("{}\n", case.make.element(case.index));
    }
    out
}

/// `Set`の行`row`を、範囲の中の添字で1つのプログラムで、範囲の外の添字でそれぞれ別のプログラムで呼ぶ。範囲の外の
/// 添字はrunを終えるからである。`lin`でない行は、参照が2つの配列と共有の配列にも書く。どのプログラムも両方のモードで
/// 同じ出力と結果になる。
fn writes_agree(row: &SetRow, arrays: &Arrays) {
    let case = |make: Make, refs: Refs, index: i64| SetCase { make, refs, index };
    let last = arrays.long.length() - 1;
    let mut inside = vec![
        case(arrays.one, Refs::One, 0),
        case(arrays.long, Refs::One, 0),
        case(arrays.long, Refs::One, last),
    ];
    if !row.lin {
        inside.extend([
            case(arrays.long, Refs::Two, 0),
            case(arrays.long, Refs::Two, last),
            case(arrays.long, Refs::Shared, 0),
            case(arrays.long, Refs::Shared, last),
        ]);
    }
    let text = set_program(row, &inside);
    agree(&text);
    let expected: String = inside.iter().map(|case| set_output(row, case)).collect();
    assert_eq!(native(&text), (expected, Ok(None)));
    let refs = if row.lin { Refs::One } else { Refs::Shared };
    let mut outside = vec![
        case(arrays.long, Refs::One, -1),
        case(arrays.long, Refs::One, last + 1),
        case(arrays.empty, Refs::One, 0),
        case(arrays.one, Refs::One, i64::MIN),
        case(arrays.long, refs, i64::MAX),
    ];
    if let Some(immortal) = arrays.immortal {
        outside.extend([
            case(immortal, Refs::One, 0),
            case(immortal, Refs::One, i64::MAX),
        ]);
    }
    for outside in outside {
        let text = set_program(row, &[outside]);
        agree(&text);
        ends_with_an_index_panic(&text);
    }
}

#[test]
fn unboxed_array_set_int_agrees() {
    writes_agree(
        &SetRow {
            name: "\"std.UnboxedArray.Unboxed Int.set\"",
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
fn mut_unboxed_array_write_int_agrees() {
    writes_agree(
        &SetRow {
            name: "\"std.MutUnboxedArray.MutUnboxed Int.write\"",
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
fn unboxed_array_set_float_agrees() {
    writes_agree(
        &SetRow {
            name: "\"std.UnboxedArray.Unboxed Float.set\"",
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
fn mut_unboxed_array_write_float_agrees() {
    writes_agree(
        &SetRow {
            name: "\"std.MutUnboxedArray.MutUnboxed Float.write\"",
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
fn array_set_agrees() {
    writes_agree(
        &SetRow {
            name: "std.Array.set",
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
fn mut_array_write_agrees() {
    writes_agree(
        &SetRow {
            name: "std.MutArray.write",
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

/// 参照が2つの配列に1つの参照で書いても、もう1つの参照は書く前の要素を読む。数の見張りが外れて、エントリが配列を
/// 写すからである。速いモードで流す (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
#[test]
fn a_set_through_one_of_two_references_keeps_the_other() {
    for row in [
        SetRow {
            name: "\"std.UnboxedArray.Unboxed Int.set\"",
            elem: Elem::Int,
            lin: false,
        },
        SetRow {
            name: "\"std.UnboxedArray.Unboxed Float.set\"",
            elem: Elem::Float,
            lin: false,
        },
        SetRow {
            name: "std.Array.set",
            elem: Elem::Boxed,
            lin: false,
        },
    ] {
        let make = match row.elem {
            Elem::Int => Make::Unboxed(6),
            Elem::Float => Make::UnboxedFloat(6),
            Elem::Boxed => Make::Array(6),
        };
        let case = SetCase {
            make,
            refs: Refs::Two,
            index: 2,
        };
        let text = set_program(&row, &[case]);
        assert_eq!(native(&text), (set_output(&row, &case), Ok(None)));
    }
}

/// `Float`の行はNaNの中身を変えない。値は`call`の引数で渡し、書いて読み戻した`F64`のビットを両方のモードで比べる。
/// `set`と`write`は、`0.5`の2つの要素の配列の`i`番目に`x`を書き、その要素を読む。
#[test]
fn float_sets_keep_nan_payloads() {
    let text = "\
entry main
fn main() -> unit {
  return ()
}
fn set(x.0: float, i.1: int) -> float {
  let a.2: obj = extern \"std.UnboxedArray.Unboxed Float.make\"(2, 0.5)
  let b.3: obj = extern \"std.UnboxedArray.Unboxed Float.set\"(a.2, i.1, x.0) @\"main.em\":1:1
  let r.4: float = extern \"std.UnboxedArray.Unboxed Float.get\"(b.3, i.1)
  decref b.3
  return r.4
}
fn write(x.0: float, i.1: int) -> float {
  let a.2: obj lin = extern \"std.MutUnboxedArray.MutUnboxed Float.make\"(2, 0.5)
  let b.3: obj lin = extern \"std.MutUnboxedArray.MutUnboxed Float.write\"(a.2, i.1, x.0) @\"main.em\":1:1
  let f.4: obj = extern std.MutUnboxedArray.freeze(b.3)
  let r.5: float = extern \"std.UnboxedArray.Unboxed Float.get\"(f.4, i.1)
  decref f.4
  return r.5
}
";
    for bits in [0x7ff8_0000_dead_beef_u64, 0xfff8_0000_0000_1234] {
        for name in ["set", "write"] {
            for mode in [CompileMode::Release, CompileMode::Debug] {
                let args = [Arg::F64(f64::from_bits(bits)), Arg::I64(1)];
                let got = call_in(mode, text, name, &args);
                let [Arg::F64(x)] = got[..] else {
                    panic!("`{name}` returns one float: {got:?}");
                };
                assert_eq!(x.to_bits(), bits, "`{name}`, {mode:?}");
            }
        }
    }
}

/// 写されていない番地の添字`1 << 47`。要素の語のずれは`1 << 50`なので、見張りより前に読み込みか書き込みが動いて
/// いれば、速いコードはそこに触れてプロセスごと落ちる (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
#[test]
fn an_unmapped_element_index_takes_the_slow_path_of_a_set() {
    for (row, make) in [
        (
            SetRow {
                name: "\"std.UnboxedArray.Unboxed Int.set\"",
                elem: Elem::Int,
                lin: false,
            },
            Make::Unboxed(6),
        ),
        (
            SetRow {
                name: "\"std.MutUnboxedArray.MutUnboxed Int.write\"",
                elem: Elem::Int,
                lin: true,
            },
            Make::MutUnboxed(6),
        ),
        (
            SetRow {
                name: "\"std.UnboxedArray.Unboxed Float.set\"",
                elem: Elem::Float,
                lin: false,
            },
            Make::UnboxedFloat(6),
        ),
        (
            SetRow {
                name: "\"std.MutUnboxedArray.MutUnboxed Float.write\"",
                elem: Elem::Float,
                lin: true,
            },
            Make::MutUnboxedFloat(6),
        ),
        (
            SetRow {
                name: "std.Array.set",
                elem: Elem::Boxed,
                lin: false,
            },
            Make::Array(6),
        ),
        (
            SetRow {
                name: "std.MutArray.write",
                elem: Elem::Boxed,
                lin: true,
            },
            Make::MutArray(6),
        ),
    ] {
        let text = set_program(
            &row,
            &[SetCase {
                make,
                refs: Refs::One,
                index: 1 << 47,
            }],
        );
        ends_with_an_index_panic(&text);
    }
}
