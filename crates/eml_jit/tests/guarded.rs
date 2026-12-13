//! ガードした行 (docs/spec/native.mdの「行の下ろし方」)。形ごとに速いCLIFと検査モードのCLIFを固定し、行ごとに両方の
//! モードの結果を比べ、見張りより前に読み込みが動いていないことを、写されていない番地の添字で確かめる
//! (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
#![cfg(not(miri))]

use crate::common::native::{agree, called_in_checked, clif, native};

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
            Make::MutUnboxed(_) => {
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
            | Make::MutUnboxed(n) => n,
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
