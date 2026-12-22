//! CLIFの固定。生成したコードの速い道と冷たい道の形を、関数1つのコンパイルの前のCLIFで固定する
//! (docs/spec/native.md の「巻き戻しの地点」)。
#![cfg(not(miri))]
use std::ffi::c_void;

use eml_cabi::Linked;
use eml_runtime::image::ENTRY_AT;

use crate::common::native::twin;
use crate::common::native::{clif, clif_linked, machine, program};

#[test]
fn an_arith_row() {
    // 割り算の地点は`s.0`を持つ。0除算と桁あふれの冷たいブロックは、それぞれ失敗を置いて上げ、1つの後始末へ進む。後始末は
    // `s.0`を手放してから仮の値を返す
    let text = "\
entry f
fn f(s.0: obj, a.1: int, b.2: int) -> obj {
  let q.3: int = extern \"core.Prelude.Div Int./\"(a.1, b.2) @\"main.em\":1:1
  return s.0
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2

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
        v20 = iconst.i64 0
        v21 = icmp.i64 eq v3, v20  ; v20 = 0
        brif v21, block6, block7

    block7:
        v22 = iconst.i64 -9223372036854775808
        v23 = iconst.i64 -1
        v24 = icmp.i64 eq v2, v22  ; v22 = -9223372036854775808
        v25 = icmp.i64 eq v3, v23  ; v23 = -1
        v26 = band v24, v25
        brif v26, block8, block9

    block8 cold:
        v27 = func_addr.i64 fn0
        v28 = iconst.i64 4
        v29 = call fn1(v0, v27, v28)  ; v28 = 4
        jump block10

    block6 cold:
        v30 = func_addr.i64 fn0
        v31 = iconst.i64 3
        v32 = call fn1(v0, v30, v31)  ; v31 = 3
        jump block10

    block10 cold:
        call fn2(v0, v1)
        v33 = iconst.i64 1
        return v33  ; v33 = 1

    block9:
        v34 = sdiv.i64 v2, v3
        return v1
    }
    ");
}

#[test]
fn a_faulting_row() {
    // 1つ目の`println`の地点は`t.1`を持つので、後始末はそれを手放してから仮の値を返す
    let text = "\
entry f
fn f(s.0: obj, t.1: obj) -> unit {
  let u.2: unit = extern std.Prelude.println(s.0) @\"main.em\":1:1
  let v.3: unit = extern std.Prelude.println(t.1)
  return v.3
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_x_Println sig3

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
        call fn2(v0, v1)
        call fn2(v0, v2)
        v18 = iconst.i64 1
        return v18  ; v18 = 1

    block3:
        v19 = call fn3(v0, v1)
        v20 = load.i64 notrap aligned v0+32
        brif v20, block6, block8

    block6 cold:
        v21 = func_addr.i64 fn0
        v22 = iconst.i64 2
        v23 = call fn1(v0, v21, v22)  ; v22 = 2
        jump block7

    block7 cold:
        call fn2(v0, v2)
        v24 = iconst.i64 1
        return v24  ; v24 = 1

    block8:
        v25 = call fn3(v0, v2)
        v26 = load.i64 notrap aligned v0+32
        brif v26, block9, block11

    block9 cold:
        v27 = func_addr.i64 fn0
        v28 = iconst.i64 10
        v29 = call fn1(v0, v27, v28)  ; v28 = 10
        jump block10

    block10 cold:
        v30 = iconst.i64 1
        return v30  ; v30 = 1

    block11:
        return v25
    }
    ");
}

#[test]
fn a_row_that_does_not_fault() {
    let text = "\
entry f
fn f(n.0: int) -> obj {
  let s.1: obj = extern \"core.Prelude.Show Int.show\"(n.0)
  return s.1
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64) -> i64 tail {
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_x_IntShow sig2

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
        v17 = iconst.i64 1
        return v17  ; v17 = 1

    block3:
        v18 = call fn2(v0, v1)
        return v18
    }
    ");
}

#[test]
fn a_never_row() {
    // `exit`の後の続きは届かないブロックに下ろし、その変数には仮の値を置く
    let text = "\
entry f
fn f(s.0: obj) -> unit {
  let z.1: unit = extern std.Prelude.exit(3)
  let u.2: unit = extern std.Prelude.println(s.0)
  return z.1
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64) -> i64 tail {
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_x_Exit sig3
        fn4 = %eml_x_Println sig4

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
        call fn2(v0, v1)
        v17 = iconst.i64 1
        return v17  ; v17 = 1

    block3:
        v18 = iconst.i64 3
        call fn3(v0, v18)  ; v18 = 3
        jump block6

    block6 cold:
        call fn2(v0, v1)
        v19 = iconst.i64 1
        return v19  ; v19 = 1

    block7:
        v20 = iconst.i64 1
        v21 = call fn4(v0, v1)
        v22 = load.i64 notrap aligned v0+32
        brif v22, block8, block10

    block8 cold:
        v23 = func_addr.i64 fn0
        v24 = iconst.i64 2
        v25 = call fn1(v0, v23, v24)  ; v24 = 2
        jump block9

    block9 cold:
        v26 = iconst.i64 1
        return v26  ; v26 = 1

    block10:
        return v20  ; v20 = 1
    }
    ");
}

#[test]
fn a_call_and_its_unwind_check() {
    // 呼び出しの後で`abort`のバイトを確かめ、中断なら持っている`s.0`を手放して仮の値を返す。呼ぶ先はどれも
    // moduleの中の記号なので、`colocated`と出る
    let text = "\
entry g
fn g(n.0: int) -> int {
  return n.0
}
fn h(s.0: obj, n.1: int) -> unit {
  let u.2: unit = extern std.Prelude.println(s.0)
  return u.2
}
fn f(s.0: obj, n.1: int) -> unit {
  let m.2: int = call g(n.1)
  tail call h(s.0, m.2)
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) -> i64 tail
        sig4 = (i64, i64, i64) -> i64 tail
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = colocated %f:g sig3
        fn4 = colocated %f:h sig4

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
        call fn2(v0, v1)
        v18 = iconst.i64 1
        return v18  ; v18 = 1

    block3:
        v19 = call fn3(v0, v2)
        v20 = load.i8 notrap aligned v0+24
        brif v20, block6, block7

    block6 cold:
        call fn2(v0, v1)
        v21 = iconst.i64 1
        return v21  ; v21 = 1

    block7:
        return_call fn4(v0, v1, v19)
    }
    ");
}

#[test]
fn the_entry_safepoint() {
    // 入口のブロックは時計を数え、止める語と`stack_limit`を読み、どれかで冷たいサービスへ分かれる。サービスが続けさせなければ、
    // 入口の地点 (`ENTRY_SITE`、`PURITY_EFFECTFUL`) で置いた失敗を`eml$raise`で上げ、入口で持つ`s.0`を手放してから
    // 仮の値を返す
    let text = "\
entry entry$main
fn entry$main() -> unit {
  return ()
}
fn f(s.0: obj, x.1: float) -> (obj, float) {
  return (s.0, x.1)
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, f64) -> i64, f64 tail {
        sig0 = (i64, i64, f64) -> i64, f64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2

    block0(v0: i64, v1: i64, v2: f64):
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
        call fn2(v0, v1)
        v18 = iconst.i64 1
        v19 = f64const 0.0
        return v18, v19  ; v18 = 1, v19 = 0.0

    block3:
        return v1, v2
    }
    ");
}

/// 入口の冷たいブロックは本体へ戻る。そこで作る定数を本体も作ると、Craneliftはそれを1つの値にし、本体の呼び出しを
/// またいでレジスタに置きうる。だから冷たいブロックが作る定数は`ENTRY_AT`だけで、本体はこの値を作らない。
/// `eml$raise`の呼び出しの前に定義した値は、呼び出しの後のどこでも使わない。分岐が読むのは呼び出しの結果だけである
/// (docs/spec/native.mdの「安全点」)。最初のプログラムは、割り算、剰余、符号の反転の確認のために`i64::MIN`を作る。
#[test]
fn the_entry_raise_makes_only_entry_at() {
    let programs = [
        "\
fn f(s.0: obj, a.1: int, b.2: int) -> obj {
  let q.3: int = extern \"core.Prelude.Div Int./\"(a.1, b.2) @\"main.em\":1:1
  let r.4: int = extern \"core.Prelude.Div Int.%\"(a.1, b.2) @\"main.em\":2:1
  let n.5: int = extern \"core.Prelude.Num Int.negate\"(q.3) @\"main.em\":3:1
  return s.0
}
",
        "\
fn f(s.0: obj, x.1: float) -> (obj, float) {
  return (s.0, x.1)
}
",
        "\
fn f(n.0: int) -> int {
  let m.1: int = extern \"core.Prelude.Num Int.-\"(n.0, 1) @\"main.em\":1:1
  let r.2: int = call f(m.1)
  let s.3: int = call f(m.1)
  let t.4: int = extern \"core.Prelude.Num Int.+\"(r.2, s.3) @\"main.em\":1:1
  return t.4
}
",
    ];
    for text in programs {
        let clif = clif(
            &format!("entry entry$main\nfn entry$main() -> unit {{\n  return ()\n}}\n{text}"),
            "f",
        );
        // 注釈 (`; v13 = ..`) を除いた各行の語
        let lines: Vec<Vec<&str>> = clif
            .lines()
            .map(|line| line.split(';').next().unwrap_or(""))
            .map(|line| {
                line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '$' && c != '-')
                    .filter(|word| !word.is_empty())
                    .collect()
            })
            .collect();
        let raise = lines
            .iter()
            .find(|line| line.get(1) == Some(&"colocated") && line.get(2) == Some(&"eml$raise"))
            .unwrap_or_else(|| panic!("no `eml$raise` in\n{clif}"))[0];
        // 入口のブロックの`brif`の最初の行き先が冷たいブロックである
        let entry_end = lines
            .iter()
            .position(|line| line.first() == Some(&"brif"))
            .unwrap_or_else(|| panic!("no entry branch in\n{clif}"));
        let slow = lines[entry_end][2];
        let start = lines
            .iter()
            .position(|line| line.first() == Some(&slow))
            .unwrap_or_else(|| panic!("no `{slow}` in\n{clif}"));
        let end = (start + 1..lines.len())
            .find(|&i| lines[i].is_empty() || lines[i][0].starts_with("block"))
            .unwrap_or(lines.len());
        let block = &lines[start + 1..end];
        let at = block
            .iter()
            .position(|line| line.get(1..3) == Some(&["call", raise][..]))
            .unwrap_or_else(|| panic!("no `eml$raise` call in `{slow}`:\n{clif}"));
        let constants: Vec<&str> = block
            .iter()
            .filter(|line| line.get(1).is_some_and(|word| word.starts_with("iconst")))
            .map(|line| line[3])
            .collect();
        let entry_at = ENTRY_AT.to_string();
        assert_eq!(constants, [entry_at.as_str()], "{clif}");
        // 冷たいブロックの外の定数は、どれも`ENTRY_AT`と違う
        for line in lines[..start + 1].iter().chain(&lines[end..]) {
            if line.get(1).is_some_and(|word| word.starts_with("iconst")) {
                assert_ne!(line[3], entry_at, "the body makes `ENTRY_AT`:\n{clif}");
            }
        }
        let result = block[at][0];
        let before: Vec<&str> = block[..at].iter().map(|line| line[0]).collect();
        assert_eq!(block[at + 1..].len(), 1, "{clif}");
        assert_eq!(block[at + 1][..2], ["brif", result], "{clif}");
        for line in lines[..start + 1]
            .iter()
            .chain(&lines[start + 1 + at + 1..])
        {
            for word in line {
                assert!(
                    !before.contains(word),
                    "`{word}` of `{slow}` is used after the raise call:\n{clif}"
                );
            }
        }
    }
}

#[test]
fn inline_dup_and_decref() {
    // 速い道は、即値の確かめ (`tobj`の`y.1`だけで、`obj`の`x.0`にはない)、数のロード1つ、範囲の確かめ1つ、ストア1つで
    // ある。0の数 (不死) は何も呼ばず、ほかの数は遅い道のエントリを呼ぶ
    let text = "\
entry f
fn f(x.0: obj, borrowed y.1: tobj) -> tobj {
  decref x.0
  dup y.1
  return y.1
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_rt_decref_slow sig3
        fn4 = %eml_rt_dup_slow sig4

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
        call fn2(v0, v1)
        v18 = iconst.i64 1
        return v18  ; v18 = 1

    block3:
        v19 = load.i32 notrap aligned v1
        v20 = iconst.i32 -2
        v21 = iadd v19, v20  ; v20 = -2
        v22 = iconst.i32 0x7fff_fffd
        v23 = icmp ult v21, v22  ; v22 = 0x7fff_fffd
        brif v23, block6, block7

    block6:
        v24 = iconst.i32 -1
        v25 = iadd.i32 v19, v24  ; v24 = -1
        store notrap aligned v25, v1
        jump block9

    block7:
        brif.i32 v19, block8, block9

    block8 cold:
        call fn3(v0, v1)
        jump block9

    block9:
        v26 = iconst.i64 1
        v27 = band.i64 v2, v26  ; v26 = 1
        brif v27, block13, block14

    block14:
        v28 = load.i32 notrap aligned v2
        v29 = iconst.i32 -1
        v30 = iadd v28, v29  ; v29 = -1
        v31 = iconst.i32 0x7fff_fffe
        v32 = icmp ult v30, v31  ; v31 = 0x7fff_fffe
        brif v32, block10, block11

    block10:
        v33 = iconst.i32 1
        v34 = iadd.i32 v28, v33  ; v33 = 1
        store notrap aligned v34, v2
        jump block13

    block11:
        brif.i32 v28, block12, block13

    block12 cold:
        call fn4(v0, v2)
        jump block13

    block13:
        return v2
    }
    ");
}

#[test]
fn a_tag_switch() {
    // `tobj`のタグは、即値ならその値、物体ならヘッダのタグで、その後`Switch`で分かれる。caseの欄は行き先の先頭で、決まった
    // ずれのロード1つで読む
    let text = "\
layout Opt { None, Some(int, float) }
entry f
fn f(borrowed o.0: tobj) -> int {
  switch o.0 Opt { #0 -> b1, #1(n.1: int, x.2: float) -> b2 }
b1:
  return 0
b2:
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
        v19 = iconst.i64 1
        v20 = band.i64 v1, v19  ; v19 = 1
        brif v20, block9, block10

    block9:
        v21 = iconst.i64 1
        v22 = sshr.i64 v1, v21  ; v21 = 1
        v23 = ireduce.i32 v22
        jump block11(v23)

    block10:
        v24 = load.i32 notrap aligned v1+4
        v25 = iconst.i32 0xffff
        v26 = band v24, v25  ; v25 = 0xffff
        jump block11(v26)

    block11(v18: i32):
        v27 = iconst.i32 0
        v28 = icmp eq v18, v27  ; v27 = 0
        brif v28, block6, block12

    block12:
        v29 = iconst.i32 1
        v30 = icmp.i32 eq v18, v29  ; v29 = 1
        brif v30, block7, block8

    block8 cold:
        trap user1

    block6:
        v31 = iconst.i64 0
        return v31  ; v31 = 0

    block7:
        v32 = load.i64 notrap aligned v1+8
        v33 = load.f64 notrap aligned v1+16
        return v32
    }
    ");
}

#[test]
fn an_int_switch_on_two_adjacent_keys() {
    // 隣り合う2つの鍵の`int`の`switch`は、`I64`の`icmp_imm`と分岐を鍵の順に2回出し、`default`の辺で終わる
    let text = "\
entry f
fn f(n.0: int) -> int {
  switch n.0 { 0 -> b1, 1 -> b2, _ -> b3 }
b1:
  return 1
b2:
  return 2
b3:
  return 9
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
        v18 = iconst.i64 0
        v19 = icmp.i64 eq v1, v18  ; v18 = 0
        brif v19, block6, block9

    block9:
        v20 = iconst.i64 1
        v21 = icmp.i64 eq v1, v20  ; v20 = 1
        brif v21, block7, block8

    block6:
        v22 = iconst.i64 1
        return v22  ; v22 = 1

    block7:
        v23 = iconst.i64 2
        return v23  ; v23 = 2

    block8:
        v24 = iconst.i64 9
        return v24  ; v24 = 9
    }
    ");
}

#[test]
fn a_switch_on_two_keys_apart() {
    // 離れた2つの鍵は`Switch`のままで、比較と分岐の組が鍵ごとに並ぶ
    let text = "\
entry f
fn f(n.0: int) -> int {
  switch n.0 { 0 -> b1, 2 -> b2, _ -> b3 }
b1:
  return 1
b2:
  return 2
b3:
  return 9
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
        v18 = iconst.i64 2
        v19 = icmp.i64 eq v1, v18  ; v18 = 2
        brif v19, block7, block9

    block9:
        brif.i64 v1, block8, block6

    block6:
        v20 = iconst.i64 1
        return v20  ; v20 = 1

    block7:
        v21 = iconst.i64 2
        return v21  ; v21 = 2

    block8:
        v22 = iconst.i64 9
        return v22  ; v22 = 9
    }
    ");
}

#[test]
fn a_switch_on_three_adjacent_keys() {
    // 3つの隣り合う鍵は`Switch`のままで、飛び先の表の分岐になる
    let text = "\
entry f
fn f(n.0: int) -> int {
  switch n.0 { 0 -> b1, 1 -> b2, 2 -> b3, _ -> b4 }
b1:
  return 1
b2:
  return 2
b3:
  return 3
b4:
  return 9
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
        v18 = iconst.i64 0xffff_ffff
        v19 = icmp.i64 ugt v1, v18  ; v18 = 0xffff_ffff
        brif v19, block9, block10

    block10:
        v20 = ireduce.i32 v1
        br_table v20, block9, [block6, block7, block8]

    block6:
        v21 = iconst.i64 1
        return v21  ; v21 = 1

    block7:
        v22 = iconst.i64 2
        return v22  ; v22 = 2

    block8:
        v23 = iconst.i64 3
        return v23  ; v23 = 3

    block9:
        v24 = iconst.i64 9
        return v24  ; v24 = 9
    }
    ");
}

#[test]
fn an_apply_site() {
    // 呼ぶ値のタグが引数の数と等しければ、コードの語を読んでそのエントリを間接に呼び、そうでなければ`eml$apply$1`を
    // 呼ぶ。2つの道は結果を持って合流し、そこで中断を確かめる。後始末は`apply`をまたいで持つ`s.0`を手放す
    let text = "\
entry f
fn f(s.0: obj, c.1: tobj, x.2: tobj) -> obj {
  let r.3: tobj = apply c.1(x.2)
  decref r.3
  return s.0
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64) -> i64 tail
        sig4 = (i64, i64, i64) -> i64 tail
        sig5 = (i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = colocated %eml$apply$1 sig4
        fn4 = %eml_rt_decref_slow sig5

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
        call fn2(v0, v2)
        call fn2(v0, v3)
        v19 = iconst.i64 1
        return v19  ; v19 = 1

    block3:
        v20 = load.i32 notrap aligned v2+4
        v21 = iconst.i32 0xffff
        v22 = band v20, v21  ; v21 = 0xffff
        v23 = iconst.i32 1
        v24 = icmp eq v22, v23  ; v23 = 1
        brif v24, block6, block7

    block6:
        v26 = iconst.i32 16
        v27 = ushr.i32 v20, v26  ; v26 = 16
        v28 = iconst.i32 255
        v29 = band v27, v28  ; v28 = 255
        v30 = iconst.i32 255
        v31 = icmp eq v29, v30  ; v30 = 255
        v32 = iconst.i64 8
        v33 = iconst.i64 16
        v34 = select v31, v33, v32  ; v33 = 16, v32 = 8
        v35 = iadd.i64 v2, v34
        v36 = load.i64 notrap aligned v35
        v37 = iconst.i64 1
        v38 = sshr v36, v37  ; v37 = 1
        v39 = call_indirect sig3, v38(v0, v2, v3)
        jump block8(v39)

    block7:
        v40 = call fn3(v0, v2, v3)
        jump block8(v40)

    block8(v25: i64):
        v41 = load.i8 notrap aligned v0+24
        brif v41, block9, block10

    block9 cold:
        call fn2(v0, v1)
        v42 = iconst.i64 1
        return v42  ; v42 = 1

    block10:
        v43 = iconst.i64 1
        v44 = band.i64 v25, v43  ; v43 = 1
        brif v44, block14, block15

    block15:
        v45 = load.i32 notrap aligned v25
        v46 = iconst.i32 -2
        v47 = iadd v45, v46  ; v46 = -2
        v48 = iconst.i32 0x7fff_fffd
        v49 = icmp ult v47, v48  ; v48 = 0x7fff_fffd
        brif v49, block11, block12

    block11:
        v50 = iconst.i32 -1
        v51 = iadd.i32 v45, v50  ; v50 = -1
        store notrap aligned v51, v25
        jump block14

    block12:
        brif.i32 v45, block13, block14

    block13 cold:
        call fn4(v0, v25)
        jump block14

    block14:
        return v1
    }
    ");
}

#[test]
fn an_over_application() {
    // `eml$apply$2`の`n < m`の腕は、内の適用の後で呼び出しの地点と同じく`abort`のバイトを確かめ、その冷たい
    // ブロックが最後の引数を手放す。熱い側では`yielding.target`をロードし、Unitでなければtrapする。1つの`apply`の
    // うちyieldしうるのは最後の部分だけだからである
    let text = "\
entry f
fn f(x.0: tobj) -> tobj {
  return x.0
}
fn g(a.0: tobj, b.1: tobj) -> tobj {
  tail apply &f(a.0, b.1)
}
";
    insta::assert_snapshot!(clif(text, "eml$apply$2"), @"
    function %eml$apply$2(i64, i64, i64, i64) -> i64 tail {
        ss0 = explicit_slot 16, align = 8
        sig0 = (i64, i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64, i64) -> i64 c
        sig2 = (i64, i64, i64, i64) -> i64 tail
        sig3 = (i64, i64) c
        sig4 = (i64, i64, i64) -> i64 tail
        sig5 = (i64, i64) c
        sig6 = (i64, i64, i64) -> i64 tail
        fn0 = %eml_rt_pap sig1
        fn1 = colocated %eml$apply$2 sig2
        fn2 = %eml_rt_safepoint sig3
        fn3 = colocated %eml$apply$1 sig4
        fn4 = %eml_rt_decref sig5
        fn5 = colocated %eml$apply$1 sig6

    block0(v0: i64, v1: i64, v2: i64, v3: i64):
        v4 = load.i32 notrap aligned v1+4
        v5 = iconst.i32 0xffff
        v6 = band v4, v5  ; v5 = 0xffff
        v7 = iconst.i32 2
        v8 = icmp eq v6, v7  ; v7 = 2
        brif v8, block1, block2

    block1:
        v9 = iconst.i32 16
        v10 = ushr.i32 v4, v9  ; v9 = 16
        v11 = iconst.i32 255
        v12 = band v10, v11  ; v11 = 255
        v13 = iconst.i32 255
        v14 = icmp eq v12, v13  ; v13 = 255
        v15 = iconst.i64 8
        v16 = iconst.i64 16
        v17 = select v14, v16, v15  ; v16 = 16, v15 = 8
        v18 = iadd.i64 v1, v17
        v19 = load.i64 notrap aligned v18
        v20 = iconst.i64 1
        v21 = sshr v19, v20  ; v20 = 1
        return_call_indirect sig0, v21(v0, v1, v2, v3)

    block2:
        v22 = iconst.i32 2
        v23 = icmp.i32 ugt v6, v22  ; v22 = 2
        brif v23, block3, block4

    block3:
        v24 = stack_addr.i64 ss0
        store.i64 notrap v2, v24
        v25 = stack_addr.i64 ss0+8
        store.i64 notrap v3, v25
        v26 = stack_addr.i64 ss0
        v27 = iconst.i64 2
        v28 = call fn0(v0, v1, v26, v27)  ; v27 = 2
        return v28

    block4:
        v29 = get_stack_pointer.i64 
        v30 = load.i64 notrap aligned v0+48
        v31 = icmp ult v29, v30
        brif v31, block5, block6

    block5 cold:
        v32 = func_addr.i64 fn1
        call fn2(v0, v32)
        jump block6

    block6:
        v33 = call fn3(v0, v1, v2)
        v34 = load.i8 notrap aligned v0+24
        brif v34, block7, block8

    block7 cold:
        call fn4(v0, v3)
        v35 = iconst.i64 1
        return v35  ; v35 = 1

    block8:
        v36 = load.i64 notrap aligned v0
        v37 = iconst.i64 1
        v38 = icmp ne v36, v37  ; v37 = 1
        brif v38, block9, block10

    block9 cold:
        trap user1

    block10:
        return_call fn5(v0, v33, v3)
    }
    ");
}

extern "C" fn test_c_pin(_n: i32, _text: *const u8) -> *mut c_void {
    std::ptr::null_mut()
}

extern "C" fn test_c_pin_free(_handle: *mut c_void) {}

#[test]
fn a_c_row() {
    // 範囲の確かめが冷たいブロックへ分岐した後で、文字列の中身の位置を借り、`int32_t`の引数を狭めてCの関数を直接呼ぶ。
    // ハンドルの結果はdtorのアドレスと一緒に`eml_x_c_handle_new`に渡し、そのすぐ後でfaultの語を確かめる。冷たい
    // ブロックは1つの後始末へ進む
    let text = "\
chandle \"M.H\" drop \"test_c_pin_free\" link []
cfn \"M.make\" symbol \"test_c_pin\" link [] (i32, text) -> handle \"M.H\"
entry f
fn f(n.0: int, borrowed s.1: obj) -> obj lin {
  let h.2: obj lin = extern M.make(n.0, s.1) @\"main.em\":1:1
  return h.2
}
";
    let program = program(text);
    // SAFETY: どちらの関数も、宣言の署名を持つ`extern "C" fn`で、プロセスの間ずっとある。CLIFを作るだけで呼ばない
    let mut linker = unsafe {
        eml_clink::Linker::new(Vec::new()).with_symbols(&[
            ("test_c_pin", test_c_pin as *const ()),
            ("test_c_pin_free", test_c_pin_free as *const ()),
        ])
    };
    let linked = linker
        .link(&program.c_functions, &program.c_handles)
        .unwrap_or_else(|error| panic!("{error}"));
    insta::assert_snapshot!(clif_linked(text, "f", &linked), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        gv0 = symbol colocated %s:M.make
        gv1 = symbol colocated %d:test_c_pin_free
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64) c
        sig3 = (i64, i64, i64, i64, i64) c
        sig4 = (i64, i64) -> i64 c
        sig5 = (i32, i64) -> i64 c
        sig6 = (i64, i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_flush sig2
        fn3 = %eml_x_c_narrow sig3
        fn4 = %eml_rt_text_payload sig4
        fn5 = %test_c_pin sig5
        fn6 = %eml_x_c_handle_new sig6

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
        v19 = load.i64 notrap aligned v0+72
        v20 = iconst.i64 4096
        v21 = icmp sle v19, v20  ; v20 = 4096
        brif v21, block6, block7

    block6 cold:
        call fn2(v0)
        jump block7

    block7:
        v22 = ireduce.i32 v1
        v23 = sextend.i64 v22
        v24 = icmp ne v23, v1
        brif v24, block9, block10

    block9 cold:
        v25 = symbol_value.i64 gv0
        v26 = load.i64 notrap aligned v25
        v27 = iconst.i64 1
        v28 = iconst.i64 1
        call fn3(v0, v26, v27, v28, v1)  ; v27 = 1, v28 = 1
        v29 = func_addr.i64 fn0
        v30 = iconst.i64 2
        v31 = call fn1(v0, v29, v30)  ; v30 = 2
        jump block8

    block8 cold:
        v32 = iconst.i64 1
        return v32  ; v32 = 1

    block10:
        v33 = call fn4(v0, v2)
        v34 = call fn5(v22, v33)
        v35 = symbol_value.i64 gv0
        v36 = load.i64 notrap aligned v35
        v37 = symbol_value.i64 gv1
        v38 = load.i64 notrap aligned v37
        v39 = call fn6(v0, v36, v38, v34)
        v40 = load.i64 notrap aligned v0+32
        brif v40, block11, block12

    block11 cold:
        v41 = func_addr.i64 fn0
        v42 = iconst.i64 2
        v43 = call fn1(v0, v41, v42)  ; v42 = 2
        jump block8

    block12:
        return v39
    }
    ");
}

#[test]
fn an_effect_lookup() {
    // 節の呼び出しは、エフェクトの番号をデータの物`e:Counter`からロード1つで読んで`ev_lookup`のエントリに渡す。
    // エフェクトの番号を持つ即値はない (docs/spec/native.mdの「エフェクト」)。`ev_clause`のエントリが読んだクロージャの
    // コードを、evidenceと操作の引数で呼ぶ (docs/spec/native.mdの「関数の値」)
    let text = "\
effect Counter { get(unit) -> tobj }
entry f
fn f() -> tobj {
  let r.0: tobj = clause Counter.get(())
  return r.0
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64) -> i64 tail {
        gv0 = symbol colocated %e:Counter
        sig0 = (i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) -> i64 c
        sig3 = (i64, i64, i64) -> i64 c
        sig4 = (i64, i64, i64, i64) -> i64 tail
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_ev_lookup sig2
        fn3 = %eml_rt_ev_clause sig3

    block0(v0: i64):
        v1 = load.i64 notrap aligned v0+72
        v2 = iconst.i64 -1
        v3 = iadd v1, v2  ; v2 = -1
        store notrap aligned v3, v0+72
        v4 = iconst.i64 0
        v5 = icmp slt v3, v4  ; v4 = 0
        brif v5, block1, block4

    block4:
        v6 = load.i64 notrap aligned v0+40
        v7 = load.i32 notrap aligned v6
        v8 = iconst.i32 0
        v9 = icmp ne v7, v8  ; v8 = 0
        brif v9, block1, block5

    block5:
        v10 = get_stack_pointer.i64 
        v11 = load.i64 notrap aligned v0+48
        v12 = icmp ult v10, v11
        brif v12, block1, block3

    block1 cold:
        v13 = func_addr.i64 fn0
        v14 = iconst.i64 -9223372036854775806
        v15 = call fn1(v0, v13, v14)  ; v14 = -9223372036854775806
        brif v15, block2, block3

    block2 cold:
        v16 = iconst.i64 1
        return v16  ; v16 = 1

    block3:
        v17 = symbol_value.i64 gv0
        v18 = load.i64 notrap aligned v17
        v19 = call fn2(v0, v18)
        v20 = iconst.i64 0
        v21 = call fn3(v0, v19, v20)  ; v20 = 0
        v22 = iconst.i64 1
        v23 = load.i32 notrap aligned v21+4
        v24 = iconst.i32 16
        v25 = ushr v23, v24  ; v24 = 16
        v26 = iconst.i32 255
        v27 = band v25, v26  ; v26 = 255
        v28 = iconst.i32 255
        v29 = icmp eq v27, v28  ; v28 = 255
        v30 = iconst.i64 8
        v31 = iconst.i64 16
        v32 = select v29, v31, v30  ; v31 = 16, v30 = 8
        v33 = iadd v21, v32
        v34 = load.i64 notrap aligned v33
        v35 = iconst.i64 1
        v36 = sshr v34, v35  ; v35 = 1
        v37 = call_indirect sig4, v36(v0, v21, v19, v22)  ; v22 = 1
        v38 = load.i8 notrap aligned v0+24
        brif v38, block6, block7

    block6 cold:
        v39 = iconst.i64 1
        return v39  ; v39 = 1

    block7:
        return v37
    }
    ");
}

#[test]
fn a_yield_point_call() {
    // yieldしうる関数の呼び出しの後は、`abort`のバイトだけを確かめる。オフセット24の8ビットのロード1つと分岐1つである。
    // 再開できるyieldは熱い道で戻り、LIR自身の`yielding`が`target` (オフセット0) をロードして遅い道へ進む
    let text = "\
entry g
yields fn g(x.0: tobj) -> tobj {
  return x.0
}
yields fn f(x.0: tobj) -> tobj {
  let r.1: tobj = call g(x.0)
  let y.2: int = prim yielding()
  switch y.2 { 0 -> b2, _ -> b1 }
b1:
  decref r.1
  return ()
b2:
  return r.1
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64) -> i64 tail {
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) -> i64 tail
        sig4 = (i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = colocated %f:g sig3
        fn4 = %eml_rt_decref_slow sig4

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
        call fn2(v0, v1)
        v17 = iconst.i64 1
        return v17  ; v17 = 1

    block3:
        v18 = call fn3(v0, v1)
        v19 = load.i8 notrap aligned v0+24
        brif v19, block8, block9

    block8 cold:
        v20 = iconst.i64 1
        return v20  ; v20 = 1

    block9:
        v21 = load.i64 notrap aligned v0
        v22 = iconst.i64 1
        v23 = icmp ne v21, v22  ; v22 = 1
        v24 = uextend.i64 v23
        brif v24, block6, block7

    block6:
        v25 = iconst.i64 1
        v26 = band.i64 v18, v25  ; v25 = 1
        brif v26, block13, block14

    block14:
        v27 = load.i32 notrap aligned v18
        v28 = iconst.i32 -2
        v29 = iadd v27, v28  ; v28 = -2
        v30 = iconst.i32 0x7fff_fffd
        v31 = icmp ult v29, v30  ; v30 = 0x7fff_fffd
        brif v31, block10, block11

    block10:
        v32 = iconst.i32 -1
        v33 = iadd.i32 v27, v32  ; v32 = -1
        store notrap aligned v33, v18
        jump block13

    block11:
        brif.i32 v27, block12, block13

    block12 cold:
        call fn4(v0, v18)
        jump block13

    block13:
        v34 = iconst.i64 1
        return v34  ; v34 = 1

    block7:
        return v18
    }
    ");
}

#[test]
fn a_landing_point() {
    // 着地の印を持つ`apply`の後、中断の確かめの冷たいブロックは`target`をロードして印`ev.0`と比べる。着地のブロックは
    // `eml_rt_landed`を呼び、そのダミーを結果として熱いブロックへ飛ぶ。もう一方のブロックは`eml_rt_ev_last_state`で
    // handlerの状態を取り出して手放し、フレームが持つものを手放して戻る。熱い道はほかの呼び出しと同じである
    let text = "\
effect Land { land(unit) -> tobj }
entry g
yields fn g(u.0: tobj) -> tobj {
  return u.0
}
yields fn prompt$(ev.0: ev lin, x.1: tobj) -> tobj {
  let u.2: unit = drop ev.0
  return x.1
}
fn f(w.4: evv, s.1: obj) -> obj {
  let ev.0: ev lin = evidence Land((), w.4) [&land$entry]
  let x.2: tobj = yields apply &g(()) prompt ev.0
  let r.3: tobj = call prompt$(ev.0, x.2)
  decref r.3
  return s.1
}
internal clause Land.land fn land$entry(e.0: cev, u.1: unit) -> tobj {
  decref e.0
  return ()
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        gv0 = symbol colocated %v:land$entry
        gv1 = symbol colocated %e:Land
        gv2 = symbol colocated %v:g
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64, i64, i64) -> i64 c
        sig4 = (i64, i64, i64, i64) c
        sig5 = (i64, i64, i64) -> i64 tail
        sig6 = (i64, i64, i64) -> i64 tail
        sig7 = (i64) -> i64 c
        sig8 = (i64, i64) -> i64 c
        sig9 = (i64, i64, i64) -> i64 tail
        sig10 = (i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_rt_ev_new sig3
        fn4 = %eml_rt_ev_set_clause sig4
        fn5 = colocated %eml$apply$1 sig6
        fn6 = %eml_rt_landed sig7
        fn7 = %eml_rt_ev_last_state sig8
        fn8 = colocated %f:prompt$ sig9
        fn9 = %eml_rt_decref_slow sig10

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
        call fn2(v0, v2)
        call fn2(v0, v1)
        v18 = iconst.i64 1
        return v18  ; v18 = 1

    block3:
        v19 = symbol_value.i64 gv0
        v20 = load.i64 notrap aligned v19
        v21 = iconst.i64 1
        v22 = symbol_value.i64 gv1
        v23 = load.i64 notrap aligned v22
        v24 = iconst.i64 1
        v25 = call fn3(v0, v23, v24, v21, v1)  ; v24 = 1, v21 = 1
        v26 = iconst.i64 0
        call fn4(v0, v25, v26, v20)  ; v26 = 0
        v27 = symbol_value.i64 gv2
        v28 = load.i64 notrap aligned v27
        v29 = iconst.i64 1
        v30 = load.i32 notrap aligned v28+4
        v31 = iconst.i32 0xffff
        v32 = band v30, v31  ; v31 = 0xffff
        v33 = iconst.i32 1
        v34 = icmp eq v32, v33  ; v33 = 1
        brif v34, block6, block7

    block6:
        v36 = iconst.i32 16
        v37 = ushr.i32 v30, v36  ; v36 = 16
        v38 = iconst.i32 255
        v39 = band v37, v38  ; v38 = 255
        v40 = iconst.i32 255
        v41 = icmp eq v39, v40  ; v40 = 255
        v42 = iconst.i64 8
        v43 = iconst.i64 16
        v44 = select v41, v43, v42  ; v43 = 16, v42 = 8
        v45 = iadd.i64 v28, v44
        v46 = load.i64 notrap aligned v45
        v47 = iconst.i64 1
        v48 = sshr v46, v47  ; v47 = 1
        v49 = call_indirect sig5, v48(v0, v28, v29)  ; v29 = 1
        jump block8(v49)

    block7:
        v50 = call fn5(v0, v28, v29)  ; v29 = 1
        jump block8(v50)

    block8(v35: i64):
        v51 = load.i8 notrap aligned v0+24
        brif v51, block9, block10(v35)

    block9 cold:
        v53 = load.i64 notrap aligned v0
        v54 = icmp eq v53, v25
        brif v54, block11, block12

    block11 cold:
        v55 = call fn6(v0)
        jump block10(v55)

    block12 cold:
        v56 = call fn7(v0, v25)
        call fn2(v0, v56)
        call fn2(v0, v25)
        call fn2(v0, v2)
        v57 = iconst.i64 1
        return v57  ; v57 = 1

    block10(v52: i64):
        v58 = call fn8(v0, v25, v52)
        v59 = load.i8 notrap aligned v0+24
        brif v59, block13, block14

    block13 cold:
        call fn2(v0, v2)
        v60 = iconst.i64 1
        return v60  ; v60 = 1

    block14:
        v61 = iconst.i64 1
        v62 = band.i64 v58, v61  ; v61 = 1
        brif v62, block18, block19

    block19:
        v63 = load.i32 notrap aligned v58
        v64 = iconst.i32 -2
        v65 = iadd v63, v64  ; v64 = -2
        v66 = iconst.i32 0x7fff_fffd
        v67 = icmp ult v65, v66  ; v66 = 0x7fff_fffd
        brif v67, block15, block16

    block15:
        v68 = iconst.i32 -1
        v69 = iadd.i32 v63, v68  ; v68 = -1
        store notrap aligned v69, v58
        jump block18

    block16:
        brif.i32 v63, block17, block18

    block17 cold:
        call fn9(v0, v58)
        jump block18

    block18:
        return v2
    }
    ");
}

/// `eml$raise`はプログラムによらない。サービスが`out`に書いた類で`Panic`か`IO`の節を決まったシグネチャで呼び、その後で
/// `abort`のバイトが立っていなければtrapする。ほかの類では何も呼ばずに戻る (docs/spec/native.mdの「externの失敗」)。
#[test]
fn the_raise_helper() {
    let text = "entry main\nfn main() -> unit {\n  return ()\n}\n";
    insta::assert_snapshot!(clif(text, "eml$raise"), @"
    function %eml$raise(i64, i64, i64) -> i64 tail {
        ss0 = explicit_slot 32, align = 8
        sig0 = (i64, i64, i64, i64) -> i64 c
        sig1 = (i64, i64, i64, i64) -> i64 tail
        sig2 = (i64, i64, i64, i64, i64) -> i64 tail
        fn0 = %eml_rt_failed sig0

    block0(v0: i64, v1: i64, v2: i64):
        v3 = stack_addr.i64 ss0
        v4 = call fn0(v0, v1, v2, v3)
        v5 = iconst.i64 1
        v6 = icmp eq v4, v5  ; v5 = 1
        brif v6, block3, block4

    block3:
        v7 = stack_addr.i64 ss0
        v8 = load.i64 notrap v7
        v9 = stack_addr.i64 ss0+8
        v10 = load.i64 notrap v9
        v11 = stack_addr.i64 ss0+16
        v12 = load.i64 notrap v11
        v13 = load.i32 notrap aligned v8+4
        v14 = iconst.i32 16
        v15 = ushr v13, v14  ; v14 = 16
        v16 = iconst.i32 255
        v17 = band v15, v16  ; v16 = 255
        v18 = iconst.i32 255
        v19 = icmp eq v17, v18  ; v18 = 255
        v20 = iconst.i64 8
        v21 = iconst.i64 16
        v22 = select v19, v21, v20  ; v21 = 16, v20 = 8
        v23 = iadd v8, v22
        v24 = load.i64 notrap aligned v23
        v25 = iconst.i64 1
        v26 = sshr v24, v25  ; v25 = 1
        v27 = call_indirect sig1, v26(v0, v8, v10, v12)
        v28 = load.i8 notrap aligned v0+24
        brif v28, block5, block6

    block5 cold:
        jump block1

    block6:
        jump block2

    block4:
        v29 = iconst.i64 2
        v30 = icmp.i64 eq v4, v29  ; v29 = 2
        brif v30, block7, block8

    block7:
        v31 = stack_addr.i64 ss0
        v32 = load.i64 notrap v31
        v33 = stack_addr.i64 ss0+8
        v34 = load.i64 notrap v33
        v35 = stack_addr.i64 ss0+16
        v36 = load.i64 notrap v35
        v37 = stack_addr.i64 ss0+24
        v38 = load.i64 notrap v37
        v39 = load.i32 notrap aligned v32+4
        v40 = iconst.i32 16
        v41 = ushr v39, v40  ; v40 = 16
        v42 = iconst.i32 255
        v43 = band v41, v42  ; v42 = 255
        v44 = iconst.i32 255
        v45 = icmp eq v43, v44  ; v44 = 255
        v46 = iconst.i64 8
        v47 = iconst.i64 16
        v48 = select v45, v47, v46  ; v47 = 16, v46 = 8
        v49 = iadd v32, v48
        v50 = load.i64 notrap aligned v49
        v51 = iconst.i64 1
        v52 = sshr v50, v51  ; v51 = 1
        v53 = call_indirect sig2, v52(v0, v32, v34, v36, v38)
        v54 = load.i8 notrap aligned v0+24
        brif v54, block9, block10

    block9 cold:
        jump block1

    block10:
        jump block2

    block8:
        jump block1

    block2 cold:
        trap user1

    block1:
        return v4
    }
    ");
}

/// 欄0を残し欄1を手放す`release`。`f`はtokenを作らない形で、`g`はtokenを作る形である。
const RELEASES: &str = "\
layout P { P(obj, obj, int) }
entry f
fn f(x.0: obj) -> obj {
  unpack x.0 P #0(a.1: obj, b.2: obj, n.3: int)
  release x.0 P #0(a.1, _, _)
  return a.1
}
fn g(x.0: obj) -> obj {
  unpack x.0 P #0(a.1: obj, b.2: obj, n.3: int)
  let r.4: token = release x.0 P #0(a.1, _, _)
  drop_token r.4
  return a.1
}
";

#[test]
fn a_release() {
    // 生成したコードは一意な道だけを持つ。数が1なら、残さない欄1をインラインの`decref`で手放し、箱を空けるか箱の語を
    // tokenにする。ほかの数では、冷たいブロックで`eml_rt_release(ctx, x, k:10, 2)`を1回呼び、tokenは空である
    // (docs/spec/native.md の「データ」)
    insta::assert_snapshot!(clif(RELEASES, "f"), @"
    function %f:f(i64, i64) -> i64 tail {
        gv0 = symbol colocated %k:10
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64) c
        sig5 = (i64, i64, i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_rt_decref_slow sig3
        fn4 = %eml_rt_free_block sig4
        fn5 = %eml_rt_release sig5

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
        call fn2(v0, v1)
        v17 = iconst.i64 1
        return v17  ; v17 = 1

    block3:
        v18 = load.i64 notrap aligned v1+8
        v19 = load.i64 notrap aligned v1+16
        v20 = load.i64 notrap aligned v1+24
        v21 = load.i32 notrap aligned v1
        v22 = iconst.i32 1
        v23 = icmp eq v21, v22  ; v22 = 1
        brif v23, block7, block8

    block7:
        v24 = load.i64 notrap aligned v1+16
        v25 = load.i32 notrap aligned v24
        v26 = iconst.i32 -2
        v27 = iadd v25, v26  ; v26 = -2
        v28 = iconst.i32 0x7fff_fffd
        v29 = icmp ult v27, v28  ; v28 = 0x7fff_fffd
        brif v29, block9, block10

    block9:
        v30 = iconst.i32 -1
        v31 = iadd.i32 v25, v30  ; v30 = -1
        store notrap aligned v31, v24
        jump block12

    block10:
        brif.i32 v25, block11, block12

    block11 cold:
        call fn3(v0, v24)
        jump block12

    block12:
        call fn4(v0, v1)
        jump block6

    block8 cold:
        v32 = symbol_value.i64 gv0
        v33 = iconst.i64 2
        call fn5(v0, v1, v32, v33)  ; v33 = 2
        jump block6

    block6:
        return v18
    }
    ");
    insta::assert_snapshot!(clif(RELEASES, "g"), @"
    function %f:g(i64, i64) -> i64 tail {
        gv0 = symbol colocated %k:10
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64, i64, i64) c
        sig5 = (i64, i64) c
        fn0 = colocated %f:g sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_rt_decref_slow sig3
        fn4 = %eml_rt_release sig4
        fn5 = %eml_rt_drop_token sig5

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
        call fn2(v0, v1)
        v17 = iconst.i64 1
        return v17  ; v17 = 1

    block3:
        v18 = load.i64 notrap aligned v1+8
        v19 = load.i64 notrap aligned v1+16
        v20 = load.i64 notrap aligned v1+24
        v22 = load.i32 notrap aligned v1
        v23 = iconst.i32 1
        v24 = icmp eq v22, v23  ; v23 = 1
        brif v24, block7, block8

    block7:
        v25 = load.i64 notrap aligned v1+16
        v26 = load.i32 notrap aligned v25
        v27 = iconst.i32 -2
        v28 = iadd v26, v27  ; v27 = -2
        v29 = iconst.i32 0x7fff_fffd
        v30 = icmp ult v28, v29  ; v29 = 0x7fff_fffd
        brif v30, block9, block10

    block9:
        v31 = iconst.i32 -1
        v32 = iadd.i32 v26, v31  ; v31 = -1
        store notrap aligned v32, v25
        jump block12

    block10:
        brif.i32 v26, block11, block12

    block11 cold:
        call fn3(v0, v25)
        jump block12

    block12:
        jump block6(v1)

    block8 cold:
        v33 = symbol_value.i64 gv0
        v34 = iconst.i64 2
        call fn4(v0, v1, v33, v34)  ; v34 = 2
        v35 = iconst.i64 0
        jump block6(v35)  ; v35 = 0

    block6(v21: i64):
        call fn5(v0, v21)
        return v18
    }
    ");
}

#[test]
fn an_exit_point_drops_its_live_token() {
    // `exit`の地点は、生きているtokenを通って巻き戻す。地点の冷たいブロックは、token `r.5`に`eml_rt_drop_token`を、
    // `x.3`と`y.4`に`eml_rt_decref`を呼ぶ (docs/spec/native.mdの「巻き戻しの地点」)。`exit`のrunは終わりの検査を
    // しないので、tokenを手放すことは、runでなくこの固定が確かめる
    let text = "\
layout P { P(obj, obj) }
entry main
fn main() -> unit {
  let a.0: obj = const \"1\"
  let b.1: obj = const \"2\"
  let p.2: obj = con P #0(a.0, b.1)
  unpack p.2 P #0(x.3: obj, y.4: obj)
  let r.5: token = release p.2 P #0(x.3, y.4)
  let z.6: unit = extern std.Prelude.exit(3)
  let q.7: obj = con P #0(y.4, x.3) reuse r.5
  decref q.7
  return z.6
}
";
    insta::assert_snapshot!(clif(text, "main"), @"
    function %f:main(i64) -> i64 tail {
        gv0 = symbol colocated %s:1
        gv1 = symbol colocated %s:2
        gv2 = symbol colocated %k:11
        sig0 = (i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64, i64, i64, i64) -> i64 c
        sig3 = (i64, i64, i64, i64) c
        sig4 = (i64, i64) c
        sig5 = (i64, i64) c
        sig6 = (i64, i64) c
        sig7 = (i64, i64, i64, i64, i64, i64) -> i64 c
        sig8 = (i64, i64) c
        fn0 = colocated %f:main sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_alloc_data sig2
        fn3 = %eml_rt_release sig3
        fn4 = %eml_x_Exit sig4
        fn5 = %eml_rt_decref sig5
        fn6 = %eml_rt_drop_token sig6
        fn7 = %eml_rt_con_at sig7
        fn8 = %eml_rt_decref_slow sig8

    block0(v0: i64):
        v1 = load.i64 notrap aligned v0+72
        v2 = iconst.i64 -1
        v3 = iadd v1, v2  ; v2 = -1
        store notrap aligned v3, v0+72
        v4 = iconst.i64 0
        v5 = icmp slt v3, v4  ; v4 = 0
        brif v5, block1, block4

    block4:
        v6 = load.i64 notrap aligned v0+40
        v7 = load.i32 notrap aligned v6
        v8 = iconst.i32 0
        v9 = icmp ne v7, v8  ; v8 = 0
        brif v9, block1, block5

    block5:
        v10 = get_stack_pointer.i64 
        v11 = load.i64 notrap aligned v0+48
        v12 = icmp ult v10, v11
        brif v12, block1, block3

    block1 cold:
        v13 = func_addr.i64 fn0
        v14 = iconst.i64 -9223372036854775806
        v15 = call fn1(v0, v13, v14)  ; v14 = -9223372036854775806
        brif v15, block2, block3

    block2 cold:
        v16 = iconst.i64 1
        return v16  ; v16 = 1

    block3:
        v17 = symbol_value.i64 gv0
        v18 = load.i64 notrap aligned v17
        v19 = symbol_value.i64 gv1
        v20 = load.i64 notrap aligned v19
        v21 = iconst.i64 0
        v22 = iconst.i64 2
        v23 = iconst.i64 0
        v24 = iconst.i64 0
        v25 = call fn2(v0, v21, v22, v23, v24)  ; v21 = 0, v22 = 2, v23 = 0, v24 = 0
        store notrap aligned v18, v25+8
        store notrap aligned v20, v25+16
        v26 = load.i64 notrap aligned v25+8
        v27 = load.i64 notrap aligned v25+16
        v29 = load.i32 notrap aligned v25
        v30 = iconst.i32 1
        v31 = icmp eq v29, v30  ; v30 = 1
        brif v31, block7, block8

    block7:
        jump block6(v25)

    block8 cold:
        v32 = symbol_value.i64 gv2
        v33 = iconst.i64 2
        call fn3(v0, v25, v32, v33)  ; v33 = 2
        v34 = iconst.i64 0
        jump block6(v34)  ; v34 = 0

    block6(v28: i64):
        v35 = iconst.i64 3
        call fn4(v0, v35)  ; v35 = 3
        jump block9

    block9 cold:
        call fn5(v0, v26)
        call fn5(v0, v27)
        call fn6(v0, v28)
        v36 = iconst.i64 1
        return v36  ; v36 = 1

    block10:
        v37 = iconst.i64 1
        v38 = iconst.i64 0
        v39 = iconst.i64 2
        v40 = iconst.i64 0
        v41 = iconst.i64 0
        brif.i64 v28, block12, block11

    block11:
        v43 = call fn2(v0, v38, v39, v40, v41)  ; v38 = 0, v39 = 2, v40 = 0, v41 = 0
        store.i64 notrap aligned v27, v43+8
        store.i64 notrap aligned v26, v43+16
        jump block13(v43)

    block12:
        v44 = call fn7(v0, v28, v38, v39, v40, v41)  ; v38 = 0, v39 = 2, v40 = 0, v41 = 0
        store.i64 notrap aligned v27, v44+8
        store.i64 notrap aligned v26, v44+16
        jump block13(v44)

    block13(v42: i64):
        v45 = load.i32 notrap aligned v42
        v46 = iconst.i32 -2
        v47 = iadd v45, v46  ; v46 = -2
        v48 = iconst.i32 0x7fff_fffd
        v49 = icmp ult v47, v48  ; v48 = 0x7fff_fffd
        brif v49, block14, block15

    block14:
        v50 = iconst.i32 -1
        v51 = iadd.i32 v45, v50  ; v50 = -1
        store notrap aligned v51, v42
        jump block17

    block15:
        brif.i32 v45, block16, block17

    block16 cold:
        call fn8(v0, v42)
        jump block17

    block17:
        return v37  ; v37 = 1
    }
    ");
}

#[test]
fn keep_bytes_are_read_only_and_not_loaded() {
    // `keep`のバイトは中身で名前を決めた読み取り専用の物で、ローダーは書かないので`Image.data`に行を持たない。物は0を
    // 足して8バイトの倍数かつ8バイト以上にする。生の欄だけの構築子のtokenを作る`release`は何も残さず、走査する語も
    // ないので、`k:`の8バイトの0を渡す。`f`と`g`は同じ並びなので、物`k:10`を1つ共有する (docs/spec/native.md の
    // 「値と定数」)
    let fields = ["obj"; 9].join(", ");
    let bound: Vec<String> = (0..9).map(|i| format!("a{i}.{}: obj", i + 1)).collect();
    let text = format!(
        "layout N {{ N({fields}) }}
layout S {{ S(int, int) }}
{RELEASES}fn h(x.0: obj) -> obj {{
  unpack x.0 N #0({bound})
  release x.0 N #0(a0.1, _, _, _, _, _, _, _, a8.9)
  decref a8.9
  return a0.1
}}
fn s(x.0: obj) -> int {{
  unpack x.0 S #0(n.1: int, m.2: int)
  let r.3: token = release x.0 S #0(_, _)
  drop_token r.3
  let c.4: obj = const \"c\"
  decref c.4
  return n.1
}}
",
        bound = bound.join(", ")
    );
    let mut m = machine();
    m.load(&program(&text), &Linked::default()).unwrap();
    let symbols = m.data_symbols();
    let mut keeps: Vec<(String, *const u8, Vec<u8>)> = symbols
        .iter()
        .filter(|(name, _, _)| name.starts_with("k:"))
        .map(|&(ref name, at, writable)| {
            assert!(!writable, "{name}");
            let size = if name.len() > 2 + 8 { 16 } else { 8 };
            // SAFETY: マシンが生きている間生きている、`size`バイトの物である
            let bytes = unsafe { std::slice::from_raw_parts(at, size) }.to_vec();
            (name.clone(), at, bytes)
        })
        .collect();
    keeps.sort_by(|a, b| a.0.cmp(&b.0));
    let mut nine = vec![0; 16];
    (nine[0], nine[8]) = (1, 1);
    assert_eq!(
        keeps
            .iter()
            .map(|(name, _, bytes)| (name.as_str(), bytes.clone()))
            .collect::<Vec<_>>(),
        [
            ("k:", vec![0; 8]),
            ("k:10", vec![1, 0, 0, 0, 0, 0, 0, 0]),
            ("k:100000001", nine)
        ]
    );
    let image = m.image().unwrap();
    // SAFETY: マシンが生きている間、`Image`の表は生きていて変わらない
    let data = unsafe { image.data.as_slice() };
    assert_eq!(data.len(), symbols.len() - keeps.len());
    for row in data {
        let slot = row.slot.cast_const().cast::<u8>();
        assert!(keeps.iter().all(|&(_, at, _)| slot != at));
    }
    m.close();
}

#[test]
fn a_con() {
    // `con`は`eml_rt_alloc_data`を呼び、各欄を決まったずれにインラインでストアする。生の`float`の欄はそのビット列で
    // ストアする。検査モードのコードは、各ストアの前に同じ語のストアの監査を置く
    let text = "\
layout P { P(obj, int, float) }
entry f
fn f(s.0: obj, n.1: int, x.2: float) -> obj {
  let p.3: obj = con P #0(s.0, n.1, x.2)
  return p.3
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64, f64) -> i64 tail {
        sig0 = (i64, i64, i64, f64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_rt_alloc_data sig3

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
        v20 = iconst.i64 0
        v21 = iconst.i64 1
        v22 = iconst.i64 2
        v23 = iconst.i64 0
        v24 = call fn3(v0, v20, v21, v22, v23)  ; v20 = 0, v21 = 1, v22 = 2, v23 = 0
        store.i64 notrap aligned v1, v24+8
        store.i64 notrap aligned v2, v24+16
        store.f64 notrap aligned v3, v24+24
        return v24
    }
    ");
    insta::assert_snapshot!(twin(text, "f"), @"
    function %f:f(i64, i64, i64, f64) -> i64 tail {
        sig0 = (i64, i64, i64, f64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64, i64, i64, i64) -> i64 c
        sig5 = (i64, i64, i64, i64) c
        sig6 = (i64, i64, i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_rt_decref sig3
        fn4 = %eml_rt_alloc_data sig4
        fn5 = %eml_rt_audit_store sig5
        fn6 = %eml_rt_audit_store_raw sig6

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
        v21 = iconst.i64 0
        v22 = iconst.i64 1
        v23 = iconst.i64 2
        v24 = iconst.i64 0
        v25 = call fn4(v0, v21, v22, v23, v24)  ; v21 = 0, v22 = 1, v23 = 2, v24 = 0
        v26 = iconst.i64 0
        call fn5(v0, v25, v26, v1)  ; v26 = 0
        store.i64 notrap aligned v1, v25+8
        v27 = iconst.i64 1
        call fn6(v0, v25, v27, v2)  ; v27 = 1
        store.i64 notrap aligned v2, v25+16
        v28 = iconst.i64 2
        v29 = bitcast.i64 v3
        call fn6(v0, v25, v28, v29)  ; v28 = 2
        store.f64 notrap aligned v3, v25+24
        return v25
    }
    ");
}

#[test]
fn a_reused_con() {
    // `f`はtokenをその場でreuseする。速いコードは箱の語をtokenに、tokenを箱にし、検査モードのコードは
    // `eml_rt_into_token`と`eml_rt_reuse_in_place`を呼ぶ。`g`は`eml_rt_con_at`でヘッダを書き直す。どちらも書かない印の
    // ない欄だけを書き、検査モードのコードはreuseした腕で`reuses`を数える
    let text = "\
layout P { P(obj, obj, int) }
layout T { A(obj, int), B(int, obj) }
entry f
fn f(x.0: obj, c.1: obj) -> obj {
  unpack x.0 P #0(a.2: obj, b.3: obj, n.4: int)
  let r.5: token = release x.0 P #0(a.2, _, _)
  let d.6: obj = con P #0(=a.2, c.1, =n.4) reuse r.5 in place
  return d.6
}
fn g(x.0: obj) -> obj {
  switch x.0 T { #0(a.1: obj, n.2: int) -> b1, #1(m.3: int, c.4: obj) -> b2 }
b1:
  let r.5: token = release x.0 T #0(a.1, _)
  let y.6: obj = con T #1(n.2, a.1) reuse r.5
  return y.6
b2:
  let r.7: token = release x.0 T #1(_, c.4)
  let y.8: obj = con T #0(c.4, m.3) reuse r.7
  return y.8
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        gv0 = symbol colocated %k:10
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64, i64, i64) c
        sig5 = (i64, i64, i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_rt_decref_slow sig3
        fn4 = %eml_rt_release sig4
        fn5 = %eml_rt_alloc_data sig5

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
        call fn2(v0, v1)
        call fn2(v0, v2)
        v18 = iconst.i64 1
        return v18  ; v18 = 1

    block3:
        v19 = load.i64 notrap aligned v1+8
        v20 = load.i64 notrap aligned v1+16
        v21 = load.i64 notrap aligned v1+24
        v23 = load.i32 notrap aligned v1
        v24 = iconst.i32 1
        v25 = icmp eq v23, v24  ; v24 = 1
        brif v25, block7, block8

    block7:
        v26 = load.i64 notrap aligned v1+16
        v27 = load.i32 notrap aligned v26
        v28 = iconst.i32 -2
        v29 = iadd v27, v28  ; v28 = -2
        v30 = iconst.i32 0x7fff_fffd
        v31 = icmp ult v29, v30  ; v30 = 0x7fff_fffd
        brif v31, block9, block10

    block9:
        v32 = iconst.i32 -1
        v33 = iadd.i32 v27, v32  ; v32 = -1
        store notrap aligned v33, v26
        jump block12

    block10:
        brif.i32 v27, block11, block12

    block11 cold:
        call fn3(v0, v26)
        jump block12

    block12:
        jump block6(v1)

    block8 cold:
        v34 = symbol_value.i64 gv0
        v35 = iconst.i64 2
        call fn4(v0, v1, v34, v35)  ; v35 = 2
        v36 = iconst.i64 0
        jump block6(v36)  ; v36 = 0

    block6(v22: i64):
        v37 = iconst.i64 0
        v38 = iconst.i64 2
        v39 = iconst.i64 1
        v40 = iconst.i64 0
        brif v22, block14, block13

    block13:
        v42 = call fn5(v0, v37, v38, v39, v40)  ; v37 = 0, v38 = 2, v39 = 1, v40 = 0
        store.i64 notrap aligned v19, v42+8
        store.i64 notrap aligned v2, v42+16
        store.i64 notrap aligned v21, v42+24
        jump block15(v42)

    block14:
        store.i64 notrap aligned v2, v22+16
        jump block15(v22)

    block15(v41: i64):
        return v41
    }
    ");
    insta::assert_snapshot!(twin(text, "f"), @"
    function %f:f(i64, i64, i64) -> i64 tail {
        gv0 = symbol colocated %k:10
        sig0 = (i64, i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64, i64, i64, i64) c
        sig5 = (i64, i64, i64) c
        sig6 = (i64, i64, i64) c
        sig7 = (i64, i64) c
        sig8 = (i64, i64) c
        sig9 = (i64, i64) c
        sig10 = (i64, i64) -> i64 c
        sig11 = (i64, i64, i64, i64) c
        sig12 = (i64, i64, i64, i64, i64) -> i64 c
        sig13 = (i64, i64, i64, i64) c
        sig14 = (i64, i64, i64, i64) c
        sig15 = (i64, i64, i64, i64, i64) -> i64 c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_rt_decref sig3
        fn4 = %eml_rt_audit_data sig4
        fn5 = %eml_rt_audit_field sig5
        fn6 = %eml_rt_audit_raw sig6
        fn7 = %eml_rt_audit_unique sig7
        fn8 = %eml_rt_decref_slow sig8
        fn9 = %eml_rt_audit_decref sig9
        fn10 = %eml_rt_into_token sig10
        fn11 = %eml_rt_release sig11
        fn12 = %eml_rt_alloc_data sig12
        fn13 = %eml_rt_audit_store sig13
        fn14 = %eml_rt_audit_store_raw sig14
        fn15 = %eml_rt_reuse_in_place sig15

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
        call fn3(v0, v1)
        call fn3(v0, v2)
        v19 = iconst.i64 1
        return v19  ; v19 = 1

    block3:
        v20 = iconst.i64 0
        v21 = iconst.i64 2
        v22 = iconst.i64 0
        call fn4(v0, v1, v20, v21, v22)  ; v20 = 0, v21 = 2, v22 = 0
        v23 = iconst.i64 0
        call fn5(v0, v1, v23)  ; v23 = 0
        v24 = load.i64 notrap aligned v1+8
        v25 = iconst.i64 1
        call fn5(v0, v1, v25)  ; v25 = 1
        v26 = load.i64 notrap aligned v1+16
        v27 = iconst.i64 2
        call fn6(v0, v1, v27)  ; v27 = 2
        v28 = load.i64 notrap aligned v1+24
        v30 = iconst.i64 0
        v31 = iconst.i64 2
        v32 = iconst.i64 2
        call fn4(v0, v1, v30, v31, v32)  ; v30 = 0, v31 = 2, v32 = 2
        call fn7(v0, v1)
        v33 = load.i32 notrap aligned v1
        v34 = iconst.i32 1
        v35 = icmp eq v33, v34  ; v34 = 1
        brif v35, block7, block8

    block7:
        v36 = iconst.i64 1
        call fn5(v0, v1, v36)  ; v36 = 1
        v37 = load.i64 notrap aligned v1+16
        call fn9(v0, v37)
        v38 = load.i32 notrap aligned v37
        v39 = iconst.i32 -2
        v40 = iadd v38, v39  ; v39 = -2
        v41 = iconst.i32 0x7fff_fffd
        v42 = icmp ult v40, v41  ; v41 = 0x7fff_fffd
        brif v42, block9, block10

    block9:
        v43 = iconst.i32 -1
        v44 = iadd.i32 v38, v43  ; v43 = -1
        store notrap aligned v44, v37
        jump block12

    block10:
        brif.i32 v38, block11, block12

    block11 cold:
        call fn8(v0, v37)
        jump block12

    block12:
        v45 = call fn10(v0, v1)
        jump block6(v45)

    block8 cold:
        v46 = symbol_value.i64 gv0
        v47 = iconst.i64 2
        call fn11(v0, v1, v46, v47)  ; v47 = 2
        v48 = iconst.i64 0
        jump block6(v48)  ; v48 = 0

    block6(v29: i64):
        v49 = iconst.i64 0
        v50 = iconst.i64 2
        v51 = iconst.i64 1
        v52 = iconst.i64 0
        brif v29, block14, block13

    block13:
        v54 = call fn12(v0, v49, v50, v51, v52)  ; v49 = 0, v50 = 2, v51 = 1, v52 = 0
        v55 = iconst.i64 0
        call fn13(v0, v54, v55, v24)  ; v55 = 0
        store.i64 notrap aligned v24, v54+8
        v56 = iconst.i64 1
        call fn13(v0, v54, v56, v2)  ; v56 = 1
        store.i64 notrap aligned v2, v54+16
        v57 = iconst.i64 2
        call fn14(v0, v54, v57, v28)  ; v57 = 2
        store.i64 notrap aligned v28, v54+24
        jump block15(v54)

    block14:
        v58 = iconst.i64 3
        call fn2(v0, v58)  ; v58 = 3
        v59 = call fn15(v0, v29, v49, v50, v52)  ; v49 = 0, v50 = 2, v52 = 0
        v60 = iconst.i64 1
        call fn13(v0, v59, v60, v2)  ; v60 = 1
        store.i64 notrap aligned v2, v59+16
        jump block15(v59)

    block15(v53: i64):
        return v53
    }
    ");
    insta::assert_snapshot!(clif(text, "g"), @"
    function %f:g(i64, i64) -> i64 tail {
        gv0 = symbol colocated %k:1
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64, i64) c
        sig4 = (i64, i64, i64, i64, i64) -> i64 c
        sig5 = (i64, i64, i64, i64, i64, i64) -> i64 c
        fn0 = colocated %f:g sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_rt_release sig3
        fn4 = %eml_rt_alloc_data sig4
        fn5 = %eml_rt_con_at sig5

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
        call fn2(v0, v1)
        v17 = iconst.i64 1
        return v17  ; v17 = 1

    block3:
        v18 = load.i32 notrap aligned v1+4
        v19 = iconst.i32 0xffff
        v20 = band v18, v19  ; v19 = 0xffff
        v21 = iconst.i32 0
        v22 = icmp eq v20, v21  ; v21 = 0
        brif v22, block6, block9

    block9:
        v23 = iconst.i32 1
        v24 = icmp.i32 eq v20, v23  ; v23 = 1
        brif v24, block7, block8

    block8 cold:
        trap user1

    block6:
        v25 = load.i64 notrap aligned v1+8
        v26 = load.i64 notrap aligned v1+16
        v28 = load.i32 notrap aligned v1
        v29 = iconst.i32 1
        v30 = icmp eq v28, v29  ; v29 = 1
        brif v30, block11, block12

    block11:
        jump block10(v1)

    block12 cold:
        v31 = symbol_value.i64 gv0
        v32 = iconst.i64 1
        call fn3(v0, v1, v31, v32)  ; v32 = 1
        v33 = iconst.i64 0
        jump block10(v33)  ; v33 = 0

    block10(v27: i64):
        v34 = iconst.i64 1
        v35 = iconst.i64 1
        v36 = iconst.i64 1
        v37 = iconst.i64 0
        brif v27, block14, block13

    block13:
        v39 = call fn4(v0, v34, v35, v36, v37)  ; v34 = 1, v35 = 1, v36 = 1, v37 = 0
        store.i64 notrap aligned v26, v39+16
        store.i64 notrap aligned v25, v39+8
        jump block15(v39)

    block14:
        v40 = call fn5(v0, v27, v34, v35, v36, v37)  ; v34 = 1, v35 = 1, v36 = 1, v37 = 0
        store.i64 notrap aligned v26, v40+16
        store.i64 notrap aligned v25, v40+8
        jump block15(v40)

    block15(v38: i64):
        return v38

    block7:
        v41 = load.i64 notrap aligned v1+16
        v42 = load.i64 notrap aligned v1+8
        v44 = load.i32 notrap aligned v1
        v45 = iconst.i32 1
        v46 = icmp eq v44, v45  ; v45 = 1
        brif v46, block17, block18

    block17:
        jump block16(v1)

    block18 cold:
        v47 = symbol_value.i64 gv0
        v48 = iconst.i64 1
        call fn3(v0, v1, v47, v48)  ; v48 = 1
        v49 = iconst.i64 0
        jump block16(v49)  ; v49 = 0

    block16(v43: i64):
        v50 = iconst.i64 0
        v51 = iconst.i64 1
        v52 = iconst.i64 1
        v53 = iconst.i64 0
        brif v43, block20, block19

    block19:
        v55 = call fn4(v0, v50, v51, v52, v53)  ; v50 = 0, v51 = 1, v52 = 1, v53 = 0
        store.i64 notrap aligned v42, v55+8
        store.i64 notrap aligned v41, v55+16
        jump block21(v55)

    block20:
        v56 = call fn5(v0, v43, v50, v51, v52, v53)  ; v50 = 0, v51 = 1, v52 = 1, v53 = 0
        store.i64 notrap aligned v42, v56+8
        store.i64 notrap aligned v41, v56+16
        jump block21(v56)

    block21(v54: i64):
        return v54
    }
    ");
    insta::assert_snapshot!(twin(text, "g"), @"
    function %f:g(i64, i64) -> i64 tail {
        gv0 = symbol colocated %k:1
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64) c
        sig5 = (i64, i64, i64, i64, i64) c
        sig6 = (i64, i64, i64) c
        sig7 = (i64, i64, i64) c
        sig8 = (i64, i64) c
        sig9 = (i64, i64) -> i64 c
        sig10 = (i64, i64, i64, i64) c
        sig11 = (i64, i64, i64, i64, i64) -> i64 c
        sig12 = (i64, i64, i64, i64) c
        sig13 = (i64, i64, i64, i64) c
        sig14 = (i64, i64, i64, i64, i64, i64) -> i64 c
        fn0 = colocated %f:g sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_rt_decref sig3
        fn4 = %eml_rt_audit_header sig4
        fn5 = %eml_rt_audit_data sig5
        fn6 = %eml_rt_audit_field sig6
        fn7 = %eml_rt_audit_raw sig7
        fn8 = %eml_rt_audit_unique sig8
        fn9 = %eml_rt_into_token sig9
        fn10 = %eml_rt_release sig10
        fn11 = %eml_rt_alloc_data sig11
        fn12 = %eml_rt_audit_store_raw sig12
        fn13 = %eml_rt_audit_store sig13
        fn14 = %eml_rt_con_at sig14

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
        call fn3(v0, v1)
        v18 = iconst.i64 1
        return v18  ; v18 = 1

    block3:
        call fn4(v0, v1)
        v19 = load.i32 notrap aligned v1+4
        v20 = iconst.i32 0xffff
        v21 = band v19, v20  ; v20 = 0xffff
        v22 = iconst.i32 0
        v23 = icmp eq v21, v22  ; v22 = 0
        brif v23, block6, block9

    block9:
        v24 = iconst.i32 1
        v25 = icmp.i32 eq v21, v24  ; v24 = 1
        brif v25, block7, block8

    block8 cold:
        trap user1

    block6:
        v26 = iconst.i64 0
        v27 = iconst.i64 1
        v28 = iconst.i64 1
        call fn5(v0, v1, v26, v27, v28)  ; v26 = 0, v27 = 1, v28 = 1
        v29 = iconst.i64 0
        call fn6(v0, v1, v29)  ; v29 = 0
        v30 = load.i64 notrap aligned v1+8
        v31 = iconst.i64 1
        call fn7(v0, v1, v31)  ; v31 = 1
        v32 = load.i64 notrap aligned v1+16
        v34 = iconst.i64 0
        v35 = iconst.i64 1
        v36 = iconst.i64 2
        call fn5(v0, v1, v34, v35, v36)  ; v34 = 0, v35 = 1, v36 = 2
        call fn8(v0, v1)
        v37 = load.i32 notrap aligned v1
        v38 = iconst.i32 1
        v39 = icmp eq v37, v38  ; v38 = 1
        brif v39, block11, block12

    block11:
        v40 = call fn9(v0, v1)
        jump block10(v40)

    block12 cold:
        v41 = symbol_value.i64 gv0
        v42 = iconst.i64 1
        call fn10(v0, v1, v41, v42)  ; v42 = 1
        v43 = iconst.i64 0
        jump block10(v43)  ; v43 = 0

    block10(v33: i64):
        v44 = iconst.i64 1
        v45 = iconst.i64 1
        v46 = iconst.i64 1
        v47 = iconst.i64 0
        brif v33, block14, block13

    block13:
        v49 = call fn11(v0, v44, v45, v46, v47)  ; v44 = 1, v45 = 1, v46 = 1, v47 = 0
        v50 = iconst.i64 1
        call fn12(v0, v49, v50, v32)  ; v50 = 1
        store.i64 notrap aligned v32, v49+16
        v51 = iconst.i64 0
        call fn13(v0, v49, v51, v30)  ; v51 = 0
        store.i64 notrap aligned v30, v49+8
        jump block15(v49)

    block14:
        v52 = iconst.i64 3
        call fn2(v0, v52)  ; v52 = 3
        v53 = call fn14(v0, v33, v44, v45, v46, v47)  ; v44 = 1, v45 = 1, v46 = 1, v47 = 0
        v54 = iconst.i64 1
        call fn12(v0, v53, v54, v32)  ; v54 = 1
        store.i64 notrap aligned v32, v53+16
        v55 = iconst.i64 0
        call fn13(v0, v53, v55, v30)  ; v55 = 0
        store.i64 notrap aligned v30, v53+8
        jump block15(v53)

    block15(v48: i64):
        return v48

    block7:
        v56 = iconst.i64 1
        v57 = iconst.i64 1
        v58 = iconst.i64 1
        call fn5(v0, v1, v56, v57, v58)  ; v56 = 1, v57 = 1, v58 = 1
        v59 = iconst.i64 1
        call fn7(v0, v1, v59)  ; v59 = 1
        v60 = load.i64 notrap aligned v1+16
        v61 = iconst.i64 0
        call fn6(v0, v1, v61)  ; v61 = 0
        v62 = load.i64 notrap aligned v1+8
        v64 = iconst.i64 1
        v65 = iconst.i64 1
        v66 = iconst.i64 2
        call fn5(v0, v1, v64, v65, v66)  ; v64 = 1, v65 = 1, v66 = 2
        call fn8(v0, v1)
        v67 = load.i32 notrap aligned v1
        v68 = iconst.i32 1
        v69 = icmp eq v67, v68  ; v68 = 1
        brif v69, block17, block18

    block17:
        v70 = call fn9(v0, v1)
        jump block16(v70)

    block18 cold:
        v71 = symbol_value.i64 gv0
        v72 = iconst.i64 1
        call fn10(v0, v1, v71, v72)  ; v72 = 1
        v73 = iconst.i64 0
        jump block16(v73)  ; v73 = 0

    block16(v63: i64):
        v74 = iconst.i64 0
        v75 = iconst.i64 1
        v76 = iconst.i64 1
        v77 = iconst.i64 0
        brif v63, block20, block19

    block19:
        v79 = call fn11(v0, v74, v75, v76, v77)  ; v74 = 0, v75 = 1, v76 = 1, v77 = 0
        v80 = iconst.i64 0
        call fn13(v0, v79, v80, v62)  ; v80 = 0
        store.i64 notrap aligned v62, v79+8
        v81 = iconst.i64 1
        call fn12(v0, v79, v81, v60)  ; v81 = 1
        store.i64 notrap aligned v60, v79+16
        jump block21(v79)

    block20:
        v82 = iconst.i64 3
        call fn2(v0, v82)  ; v82 = 3
        v83 = call fn14(v0, v63, v74, v75, v76, v77)  ; v74 = 0, v75 = 1, v76 = 1, v77 = 0
        v84 = iconst.i64 0
        call fn13(v0, v83, v84, v62)  ; v84 = 0
        store.i64 notrap aligned v62, v83+8
        v85 = iconst.i64 1
        call fn12(v0, v83, v85, v60)  ; v85 = 1
        store.i64 notrap aligned v60, v83+16
        jump block21(v83)

    block21(v78: i64):
        return v78
    }
    ");
}

#[test]
fn an_unpack() {
    // `unpack`は、各欄を決まったずれのロード1つで読む。検査モードのコードは、先にタグと走査する語の数を監査し、次に各欄を
    // 監査する
    let text = "\
layout P { P(obj, int) }
entry f
fn f(borrowed p.0: obj) -> int {
  unpack p.0 P #0(s.1: obj, n.2: int)
  return n.2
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
        v19 = load.i64 notrap aligned v1+16
        return v19
    }
    ");
    insta::assert_snapshot!(twin(text, "f"), @"
    function %f:f(i64, i64) -> i64 tail {
        sig0 = (i64, i64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64, i64, i64, i64) c
        sig4 = (i64, i64, i64) c
        sig5 = (i64, i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_rt_audit_data sig3
        fn4 = %eml_rt_audit_field sig4
        fn5 = %eml_rt_audit_raw sig5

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
        v19 = iconst.i64 0
        v20 = iconst.i64 1
        v21 = iconst.i64 0
        call fn3(v0, v1, v19, v20, v21)  ; v19 = 0, v20 = 1, v21 = 0
        v22 = iconst.i64 0
        call fn4(v0, v1, v22)  ; v22 = 0
        v23 = load.i64 notrap aligned v1+8
        v24 = iconst.i64 1
        call fn5(v0, v1, v24)  ; v24 = 1
        v25 = load.i64 notrap aligned v1+16
        return v25
    }
    ");
}

#[test]
fn a_box_and_an_unbox() {
    // 小さい`int`は即値に、`float`は`eml_rt_alloc_float`で箱にする。`int`の`unbox`は即値を確かめ、`BigInt`の箱をロード
    // する。`float`の`unbox`は箱をロードする。検査モードのコードは、各`box`と`unbox`をその頭で数え、箱のロードをそれぞれ
    // 監査する
    let text = "\
entry f
fn f(n.0: int, x.1: float) -> int {
  let a.2: tobj = box n.0
  let b.3: tobj = box x.1
  let m.4: int = unbox a.2
  let y.5: float = unbox b.3
  decref a.2
  decref b.3
  return m.4
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64, f64) -> i64 tail {
        sig0 = (i64, i64, f64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) -> i64 c
        sig3 = (i64, f64) -> i64 c
        sig4 = (i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_alloc_int sig2
        fn3 = %eml_rt_alloc_float sig3
        fn4 = %eml_rt_decref_slow sig4

    block0(v0: i64, v1: i64, v2: f64):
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
        v20 = iconst.i64 1
        v21 = ishl.i64 v1, v20  ; v20 = 1
        v22 = iconst.i64 1
        v23 = sshr v21, v22  ; v22 = 1
        v24 = icmp eq v23, v1
        brif v24, block6, block7

    block6:
        v25 = iconst.i64 1
        v26 = ishl.i64 v1, v25  ; v25 = 1
        v27 = iconst.i64 1
        v28 = bor v26, v27  ; v27 = 1
        jump block8(v28)

    block7:
        v29 = call fn2(v0, v1)
        jump block8(v29)

    block8(v19: i64):
        v30 = call fn3(v0, v2)
        v32 = iconst.i64 1
        v33 = band v19, v32  ; v32 = 1
        brif v33, block9, block10

    block9:
        v34 = iconst.i64 1
        v35 = sshr.i64 v19, v34  ; v34 = 1
        jump block11(v35)

    block10:
        v36 = load.i64 notrap aligned v19+8
        jump block11(v36)

    block11(v31: i64):
        v37 = load.f64 notrap aligned v30+8
        v38 = iconst.i64 1
        v39 = band.i64 v19, v38  ; v38 = 1
        brif v39, block15, block16

    block16:
        v40 = load.i32 notrap aligned v19
        v41 = iconst.i32 -2
        v42 = iadd v40, v41  ; v41 = -2
        v43 = iconst.i32 0x7fff_fffd
        v44 = icmp ult v42, v43  ; v43 = 0x7fff_fffd
        brif v44, block12, block13

    block12:
        v45 = iconst.i32 -1
        v46 = iadd.i32 v40, v45  ; v45 = -1
        store notrap aligned v46, v19
        jump block15

    block13:
        brif.i32 v40, block14, block15

    block14 cold:
        call fn4(v0, v19)
        jump block15

    block15:
        v47 = iconst.i64 1
        v48 = band.i64 v30, v47  ; v47 = 1
        brif v48, block20, block21

    block21:
        v49 = load.i32 notrap aligned v30
        v50 = iconst.i32 -2
        v51 = iadd v49, v50  ; v50 = -2
        v52 = iconst.i32 0x7fff_fffd
        v53 = icmp ult v51, v52  ; v52 = 0x7fff_fffd
        brif v53, block17, block18

    block17:
        v54 = iconst.i32 -1
        v55 = iadd.i32 v49, v54  ; v54 = -1
        store notrap aligned v55, v30
        jump block20

    block18:
        brif.i32 v49, block19, block20

    block19 cold:
        call fn4(v0, v30)
        jump block20

    block20:
        return v31
    }
    ");
    insta::assert_snapshot!(twin(text, "f"), @"
    function %f:f(i64, i64, f64) -> i64 tail {
        sig0 = (i64, i64, f64) -> i64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) -> i64 c
        sig4 = (i64, f64) -> i64 c
        sig5 = (i64, i64, i64) c
        sig6 = (i64, i64) c
        sig7 = (i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_rt_alloc_int sig3
        fn4 = %eml_rt_alloc_float sig4
        fn5 = %eml_rt_audit_box sig5
        fn6 = %eml_rt_decref_slow sig6
        fn7 = %eml_rt_audit_decref sig7

    block0(v0: i64, v1: i64, v2: f64):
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
        v20 = iconst.i64 0
        call fn2(v0, v20)  ; v20 = 0
        v22 = iconst.i64 1
        v23 = ishl.i64 v1, v22  ; v22 = 1
        v24 = iconst.i64 1
        v25 = sshr v23, v24  ; v24 = 1
        v26 = icmp eq v25, v1
        brif v26, block6, block7

    block6:
        v27 = iconst.i64 1
        v28 = ishl.i64 v1, v27  ; v27 = 1
        v29 = iconst.i64 1
        v30 = bor v28, v29  ; v29 = 1
        jump block8(v30)

    block7:
        v31 = call fn3(v0, v1)
        jump block8(v31)

    block8(v21: i64):
        v32 = iconst.i64 0
        call fn2(v0, v32)  ; v32 = 0
        v33 = call fn4(v0, v2)
        v34 = iconst.i64 1
        call fn2(v0, v34)  ; v34 = 1
        v36 = iconst.i64 1
        v37 = band v21, v36  ; v36 = 1
        brif v37, block9, block10

    block9:
        v38 = iconst.i64 1
        v39 = sshr.i64 v21, v38  ; v38 = 1
        jump block11(v39)

    block10:
        v40 = iconst.i64 0
        call fn5(v0, v21, v40)  ; v40 = 0
        v41 = load.i64 notrap aligned v21+8
        jump block11(v41)

    block11(v35: i64):
        v42 = iconst.i64 1
        call fn2(v0, v42)  ; v42 = 1
        v43 = iconst.i64 1
        call fn5(v0, v33, v43)  ; v43 = 1
        v44 = load.f64 notrap aligned v33+8
        v45 = iconst.i64 1
        v46 = band.i64 v21, v45  ; v45 = 1
        brif v46, block15, block16

    block16:
        call fn7(v0, v21)
        v47 = load.i32 notrap aligned v21
        v48 = iconst.i32 -2
        v49 = iadd v47, v48  ; v48 = -2
        v50 = iconst.i32 0x7fff_fffd
        v51 = icmp ult v49, v50  ; v50 = 0x7fff_fffd
        brif v51, block12, block13

    block12:
        v52 = iconst.i32 -1
        v53 = iadd.i32 v47, v52  ; v52 = -1
        store notrap aligned v53, v21
        jump block15

    block13:
        brif.i32 v47, block14, block15

    block14 cold:
        call fn6(v0, v21)
        jump block15

    block15:
        v54 = iconst.i64 1
        v55 = band.i64 v33, v54  ; v54 = 1
        brif v55, block20, block21

    block21:
        call fn7(v0, v33)
        v56 = load.i32 notrap aligned v33
        v57 = iconst.i32 -2
        v58 = iadd v56, v57  ; v57 = -2
        v59 = iconst.i32 0x7fff_fffd
        v60 = icmp ult v58, v59  ; v59 = 0x7fff_fffd
        brif v60, block17, block18

    block17:
        v61 = iconst.i32 -1
        v62 = iadd.i32 v56, v61  ; v61 = -1
        store notrap aligned v62, v33
        jump block20

    block18:
        brif.i32 v56, block19, block20

    block19 cold:
        call fn6(v0, v33)
        jump block20

    block20:
        return v35
    }
    ");
}

#[test]
fn a_struct_unbox() {
    // 構造体の`unbox`はダミーを確かめ (`is_big_int`)、物体の葉をロードする。`release unboxed`はもう一度ダミーを確かめる。
    // 検査モードのコードは、ダミーの確かめの前にヘッダを、葉の前に形を監査する
    let text = "\
layout Named { Named(obj, float) }
entry main
fn main() -> unit {
  return ()
}
fn f(p.2: tobj) -> float {
  let (p.0.4: obj, p.1.5: float) = unbox p.2 Named
  release unboxed p.2 Named #0(p.0.4, _)
  decref p.0.4
  return p.1.5
}
";
    insta::assert_snapshot!(clif(text, "f"), @"
    function %f:f(i64, i64) -> f64 tail {
        gv0 = symbol colocated %k:1
        sig0 = (i64, i64) -> f64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64, i64, i64) c
        sig5 = (i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_decref sig2
        fn3 = %eml_rt_free_block sig3
        fn4 = %eml_rt_release sig4
        fn5 = %eml_rt_decref_slow sig5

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
        call fn2(v0, v1)
        v17 = f64const 0.0
        return v17  ; v17 = 0.0

    block3:
        v20 = load.i32 notrap aligned v1+4
        v21 = iconst.i32 0x0f00_0000
        v22 = band v20, v21  ; v21 = 0x0f00_0000
        v23 = iconst.i32 0x0100_0000
        v24 = icmp eq v22, v23  ; v23 = 0x0100_0000
        brif v24, block6, block7

    block6 cold:
        v25 = f64const 0.0
        jump block8(v1, v25)  ; v25 = 0.0

    block7:
        v26 = load.i64 notrap aligned v1+8
        v27 = load.f64 notrap aligned v1+16
        jump block8(v26, v27)

    block8(v18: i64, v19: f64):
        v28 = load.i32 notrap aligned v1+4
        v29 = iconst.i32 0x0f00_0000
        v30 = band v28, v29  ; v29 = 0x0f00_0000
        v31 = iconst.i32 0x0100_0000
        v32 = icmp eq v30, v31  ; v31 = 0x0100_0000
        brif v32, block10, block11

    block10 cold:
        jump block9

    block11:
        v33 = load.i32 notrap aligned v1
        v34 = iconst.i32 1
        v35 = icmp eq v33, v34  ; v34 = 1
        brif v35, block12, block13

    block12:
        call fn3(v0, v1)
        jump block9

    block13 cold:
        v36 = symbol_value.i64 gv0
        v37 = iconst.i64 1
        call fn4(v0, v1, v36, v37)  ; v37 = 1
        jump block9

    block9:
        v38 = load.i32 notrap aligned v18
        v39 = iconst.i32 -2
        v40 = iadd v38, v39  ; v39 = -2
        v41 = iconst.i32 0x7fff_fffd
        v42 = icmp ult v40, v41  ; v41 = 0x7fff_fffd
        brif v42, block14, block15

    block14:
        v43 = iconst.i32 -1
        v44 = iadd.i32 v38, v43  ; v43 = -1
        store notrap aligned v44, v18
        jump block17

    block15:
        brif.i32 v38, block16, block17

    block16 cold:
        call fn5(v0, v18)
        jump block17

    block17:
        return v19
    }
    ");
    insta::assert_snapshot!(twin(text, "f"), @"
    function %f:f(i64, i64) -> f64 tail {
        gv0 = symbol colocated %k:1
        sig0 = (i64, i64) -> f64 tail
        sig1 = (i64, i64, i64) -> i64 tail
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64) c
        sig5 = (i64, i64, i64, i64, i64) c
        sig6 = (i64, i64, i64) c
        sig7 = (i64, i64, i64) c
        sig8 = (i64, i64) c
        sig9 = (i64, i64) c
        sig10 = (i64, i64, i64, i64) c
        sig11 = (i64, i64) c
        sig12 = (i64, i64) c
        fn0 = colocated %f:f sig0
        fn1 = colocated %eml$raise sig1
        fn2 = %eml_rt_audit_count sig2
        fn3 = %eml_rt_decref sig3
        fn4 = %eml_rt_audit_header sig4
        fn5 = %eml_rt_audit_data sig5
        fn6 = %eml_rt_audit_field sig6
        fn7 = %eml_rt_audit_raw sig7
        fn8 = %eml_rt_audit_unique sig8
        fn9 = %eml_rt_free_block sig9
        fn10 = %eml_rt_release sig10
        fn11 = %eml_rt_decref_slow sig11
        fn12 = %eml_rt_audit_decref sig12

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
        call fn3(v0, v1)
        v18 = f64const 0.0
        return v18  ; v18 = 0.0

    block3:
        call fn4(v0, v1)
        v21 = load.i32 notrap aligned v1+4
        v22 = iconst.i32 0x0f00_0000
        v23 = band v21, v22  ; v22 = 0x0f00_0000
        v24 = iconst.i32 0x0100_0000
        v25 = icmp eq v23, v24  ; v24 = 0x0100_0000
        brif v25, block6, block7

    block6 cold:
        v26 = f64const 0.0
        jump block8(v1, v26)  ; v26 = 0.0

    block7:
        v27 = iconst.i64 0
        v28 = iconst.i64 1
        v29 = iconst.i64 3
        call fn5(v0, v1, v27, v28, v29)  ; v27 = 0, v28 = 1, v29 = 3
        v30 = iconst.i64 0
        call fn6(v0, v1, v30)  ; v30 = 0
        v31 = load.i64 notrap aligned v1+8
        v32 = iconst.i64 1
        call fn7(v0, v1, v32)  ; v32 = 1
        v33 = load.f64 notrap aligned v1+16
        jump block8(v31, v33)

    block8(v19: i64, v20: f64):
        call fn4(v0, v1)
        v34 = load.i32 notrap aligned v1+4
        v35 = iconst.i32 0x0f00_0000
        v36 = band v34, v35  ; v35 = 0x0f00_0000
        v37 = iconst.i32 0x0100_0000
        v38 = icmp eq v36, v37  ; v37 = 0x0100_0000
        brif v38, block10, block11

    block10 cold:
        jump block9

    block11:
        v39 = iconst.i64 0
        v40 = iconst.i64 1
        v41 = iconst.i64 2
        call fn5(v0, v1, v39, v40, v41)  ; v39 = 0, v40 = 1, v41 = 2
        call fn8(v0, v1)
        v42 = load.i32 notrap aligned v1
        v43 = iconst.i32 1
        v44 = icmp eq v42, v43  ; v43 = 1
        brif v44, block12, block13

    block12:
        call fn9(v0, v1)
        jump block9

    block13 cold:
        v45 = symbol_value.i64 gv0
        v46 = iconst.i64 1
        call fn10(v0, v1, v45, v46)  ; v46 = 1
        jump block9

    block9:
        call fn12(v0, v19)
        v47 = load.i32 notrap aligned v19
        v48 = iconst.i32 -2
        v49 = iadd v47, v48  ; v48 = -2
        v50 = iconst.i32 0x7fff_fffd
        v51 = icmp ult v49, v50  ; v50 = 0x7fff_fffd
        brif v51, block14, block15

    block14:
        v52 = iconst.i32 -1
        v53 = iadd.i32 v47, v52  ; v52 = -1
        store notrap aligned v53, v19
        jump block17

    block15:
        brif.i32 v47, block16, block17

    block16 cold:
        call fn11(v0, v19)
        jump block17

    block17:
        return v20
    }
    ");
}

#[test]
fn a_closure_entry_and_a_pap_adapter() {
    // クロージャのエントリ`c2:k`は捕獲をロードし、箱を手放し (`release_box`)、`k`を末尾で呼ぶ。PAPのアダプタ`eml$pap$1`は
    // 呼ぶ値と引数をロードし、箱を手放して、呼ぶ値のコードを末尾で間接に呼ぶ。検査モードのコードは、どのロードも一意かの
    // 確かめも監査し、共有の腕のインラインの数の操作の前に数の監査を置き、呼ぶ値のコードを呼び出しの署名で監査する
    let text = "\
entry k
fn k(s.0: obj, n.1: int, a.2: tobj, b.3: tobj) -> tobj {
  decref s.0
  decref a.2
  return b.3
}
fn f(s.0: obj, n.1: int) -> tobj {
  let c.2: tobj = closure k(s.0, n.1)
  return c.2
}
";
    insta::assert_snapshot!(clif(text, "c2:k"), @"
    function %c2:k(i64, i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64) -> i64 c
        sig1 = (i64, i64) c
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64, i64, i64, i64) -> i64 tail
        fn0 = %eml_rt_is_last sig0
        fn1 = %eml_rt_free_block sig1
        fn2 = %eml_rt_dup_slow sig2
        fn3 = %eml_rt_decref_slow sig3
        fn4 = colocated %f:k sig4

    block0(v0: i64, v1: i64, v2: i64, v3: i64):
        v4 = load.i64 notrap aligned v1+16
        v5 = load.i64 notrap aligned v1+24
        v6 = load.i32 notrap aligned v1
        v7 = iconst.i32 1
        v8 = icmp eq v6, v7  ; v7 = 1
        brif v8, block1, block2

    block2 cold:
        v9 = call fn0(v0, v1)
        brif v9, block1, block3

    block1:
        call fn1(v0, v1)
        jump block4

    block3:
        v10 = load.i32 notrap aligned v4
        v11 = iconst.i32 -1
        v12 = iadd v10, v11  ; v11 = -1
        v13 = iconst.i32 0x7fff_fffe
        v14 = icmp ult v12, v13  ; v13 = 0x7fff_fffe
        brif v14, block5, block6

    block5:
        v15 = iconst.i32 1
        v16 = iadd.i32 v10, v15  ; v15 = 1
        store notrap aligned v16, v4
        jump block8

    block6:
        brif.i32 v10, block7, block8

    block7 cold:
        call fn2(v0, v4)
        jump block8

    block8:
        v17 = load.i32 notrap aligned v1
        v18 = iconst.i32 -2
        v19 = iadd v17, v18  ; v18 = -2
        v20 = iconst.i32 0x7fff_fffd
        v21 = icmp ult v19, v20  ; v20 = 0x7fff_fffd
        brif v21, block9, block10

    block9:
        v22 = iconst.i32 -1
        v23 = iadd.i32 v17, v22  ; v22 = -1
        store notrap aligned v23, v1
        jump block12

    block10:
        brif.i32 v17, block11, block12

    block11 cold:
        call fn3(v0, v1)
        jump block12

    block12:
        jump block4

    block4:
        return_call fn4(v0, v4, v5, v2, v3)
    }
    ");
    insta::assert_snapshot!(twin(text, "c2:k"), @"
    function %c2:k(i64, i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) c
        sig1 = (i64, i64, i64) c
        sig2 = (i64, i64) -> i64 c
        sig3 = (i64, i64) c
        sig4 = (i64, i64) c
        sig5 = (i64, i64) c
        sig6 = (i64, i64) c
        sig7 = (i64, i64) c
        sig8 = (i64, i64) c
        sig9 = (i64, i64, i64, i64, i64) -> i64 tail
        fn0 = %eml_rt_audit_field sig0
        fn1 = %eml_rt_audit_raw sig1
        fn2 = %eml_rt_is_last sig2
        fn3 = %eml_rt_free_block sig3
        fn4 = %eml_rt_dup_slow sig4
        fn5 = %eml_rt_decref_slow sig5
        fn6 = %eml_rt_audit_dup sig6
        fn7 = %eml_rt_audit_decref sig7
        fn8 = %eml_rt_audit_unique sig8
        fn9 = colocated %f:k sig9

    block0(v0: i64, v1: i64, v2: i64, v3: i64):
        v4 = iconst.i64 1
        call fn0(v0, v1, v4)  ; v4 = 1
        v5 = load.i64 notrap aligned v1+16
        v6 = iconst.i64 2
        call fn1(v0, v1, v6)  ; v6 = 2
        v7 = load.i64 notrap aligned v1+24
        call fn8(v0, v1)
        v8 = load.i32 notrap aligned v1
        v9 = iconst.i32 1
        v10 = icmp eq v8, v9  ; v9 = 1
        brif v10, block1, block2

    block2 cold:
        v11 = call fn2(v0, v1)
        brif v11, block1, block3

    block1:
        call fn3(v0, v1)
        jump block4

    block3:
        call fn6(v0, v5)
        v12 = load.i32 notrap aligned v5
        v13 = iconst.i32 -1
        v14 = iadd v12, v13  ; v13 = -1
        v15 = iconst.i32 0x7fff_fffe
        v16 = icmp ult v14, v15  ; v15 = 0x7fff_fffe
        brif v16, block5, block6

    block5:
        v17 = iconst.i32 1
        v18 = iadd.i32 v12, v17  ; v17 = 1
        store notrap aligned v18, v5
        jump block8

    block6:
        brif.i32 v12, block7, block8

    block7 cold:
        call fn4(v0, v5)
        jump block8

    block8:
        call fn7(v0, v1)
        v19 = load.i32 notrap aligned v1
        v20 = iconst.i32 -2
        v21 = iadd v19, v20  ; v20 = -2
        v22 = iconst.i32 0x7fff_fffd
        v23 = icmp ult v21, v22  ; v22 = 0x7fff_fffd
        brif v23, block9, block10

    block9:
        v24 = iconst.i32 -1
        v25 = iadd.i32 v19, v24  ; v24 = -1
        store notrap aligned v25, v1
        jump block12

    block10:
        brif.i32 v19, block11, block12

    block11 cold:
        call fn5(v0, v1)
        jump block12

    block12:
        jump block4

    block4:
        return_call fn9(v0, v5, v7, v2, v3)
    }
    ");
    insta::assert_snapshot!(clif(text, "eml$pap$1"), @"
    function %eml$pap$1(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64) -> i64 c
        sig1 = (i64, i64) c
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64, i64, i64) -> i64 tail
        fn0 = %eml_rt_is_last sig0
        fn1 = %eml_rt_free_block sig1
        fn2 = %eml_rt_dup_slow sig2
        fn3 = %eml_rt_decref_slow sig3

    block0(v0: i64, v1: i64, v2: i64):
        v3 = load.i64 notrap aligned v1+16
        v4 = load.i64 notrap aligned v1+24
        v5 = load.i32 notrap aligned v1
        v6 = iconst.i32 1
        v7 = icmp eq v5, v6  ; v6 = 1
        brif v7, block1, block2

    block2 cold:
        v8 = call fn0(v0, v1)
        brif v8, block1, block3

    block1:
        call fn1(v0, v1)
        jump block4

    block3:
        v9 = load.i32 notrap aligned v3
        v10 = iconst.i32 -1
        v11 = iadd v9, v10  ; v10 = -1
        v12 = iconst.i32 0x7fff_fffe
        v13 = icmp ult v11, v12  ; v12 = 0x7fff_fffe
        brif v13, block5, block6

    block5:
        v14 = iconst.i32 1
        v15 = iadd.i32 v9, v14  ; v14 = 1
        store notrap aligned v15, v3
        jump block8

    block6:
        brif.i32 v9, block7, block8

    block7 cold:
        call fn2(v0, v3)
        jump block8

    block8:
        v16 = iconst.i64 1
        v17 = band.i64 v4, v16  ; v16 = 1
        brif v17, block12, block13

    block13:
        v18 = load.i32 notrap aligned v4
        v19 = iconst.i32 -1
        v20 = iadd v18, v19  ; v19 = -1
        v21 = iconst.i32 0x7fff_fffe
        v22 = icmp ult v20, v21  ; v21 = 0x7fff_fffe
        brif v22, block9, block10

    block9:
        v23 = iconst.i32 1
        v24 = iadd.i32 v18, v23  ; v23 = 1
        store notrap aligned v24, v4
        jump block12

    block10:
        brif.i32 v18, block11, block12

    block11 cold:
        call fn2(v0, v4)
        jump block12

    block12:
        v25 = load.i32 notrap aligned v1
        v26 = iconst.i32 -2
        v27 = iadd v25, v26  ; v26 = -2
        v28 = iconst.i32 0x7fff_fffd
        v29 = icmp ult v27, v28  ; v28 = 0x7fff_fffd
        brif v29, block14, block15

    block14:
        v30 = iconst.i32 -1
        v31 = iadd.i32 v25, v30  ; v30 = -1
        store notrap aligned v31, v1
        jump block17

    block15:
        brif.i32 v25, block16, block17

    block16 cold:
        call fn3(v0, v1)
        jump block17

    block17:
        jump block4

    block4:
        v32 = load.i32 notrap aligned v3+4
        v33 = iconst.i32 16
        v34 = ushr v32, v33  ; v33 = 16
        v35 = iconst.i32 255
        v36 = band v34, v35  ; v35 = 255
        v37 = iconst.i32 255
        v38 = icmp eq v36, v37  ; v37 = 255
        v39 = iconst.i64 8
        v40 = iconst.i64 16
        v41 = select v38, v40, v39  ; v40 = 16, v39 = 8
        v42 = iadd.i64 v3, v41
        v43 = load.i64 notrap aligned v42
        v44 = iconst.i64 1
        v45 = sshr v43, v44  ; v44 = 1
        return_call_indirect sig4, v45(v0, v3, v4, v2)
    }
    ");
    insta::assert_snapshot!(twin(text, "eml$pap$1"), @"
    function %eml$pap$1(i64, i64, i64) -> i64 tail {
        sig0 = (i64, i64, i64) c
        sig1 = (i64, i64) -> i64 c
        sig2 = (i64, i64) c
        sig3 = (i64, i64) c
        sig4 = (i64, i64) c
        sig5 = (i64, i64) c
        sig6 = (i64, i64) c
        sig7 = (i64, i64) c
        sig8 = (i64, i64, i64) c
        sig9 = (i64, i64, i64, i64) -> i64 tail
        fn0 = %eml_rt_audit_field sig0
        fn1 = %eml_rt_is_last sig1
        fn2 = %eml_rt_free_block sig2
        fn3 = %eml_rt_dup_slow sig3
        fn4 = %eml_rt_decref_slow sig4
        fn5 = %eml_rt_audit_dup sig5
        fn6 = %eml_rt_audit_decref sig6
        fn7 = %eml_rt_audit_unique sig7
        fn8 = %eml_rt_audit_code sig8

    block0(v0: i64, v1: i64, v2: i64):
        v3 = iconst.i64 1
        call fn0(v0, v1, v3)  ; v3 = 1
        v4 = load.i64 notrap aligned v1+16
        v5 = iconst.i64 2
        call fn0(v0, v1, v5)  ; v5 = 2
        v6 = load.i64 notrap aligned v1+24
        call fn7(v0, v1)
        v7 = load.i32 notrap aligned v1
        v8 = iconst.i32 1
        v9 = icmp eq v7, v8  ; v8 = 1
        brif v9, block1, block2

    block2 cold:
        v10 = call fn1(v0, v1)
        brif v10, block1, block3

    block1:
        call fn2(v0, v1)
        jump block4

    block3:
        call fn5(v0, v4)
        v11 = load.i32 notrap aligned v4
        v12 = iconst.i32 -1
        v13 = iadd v11, v12  ; v12 = -1
        v14 = iconst.i32 0x7fff_fffe
        v15 = icmp ult v13, v14  ; v14 = 0x7fff_fffe
        brif v15, block5, block6

    block5:
        v16 = iconst.i32 1
        v17 = iadd.i32 v11, v16  ; v16 = 1
        store notrap aligned v17, v4
        jump block8

    block6:
        brif.i32 v11, block7, block8

    block7 cold:
        call fn3(v0, v4)
        jump block8

    block8:
        v18 = iconst.i64 1
        v19 = band.i64 v6, v18  ; v18 = 1
        brif v19, block12, block13

    block13:
        call fn5(v0, v6)
        v20 = load.i32 notrap aligned v6
        v21 = iconst.i32 -1
        v22 = iadd v20, v21  ; v21 = -1
        v23 = iconst.i32 0x7fff_fffe
        v24 = icmp ult v22, v23  ; v23 = 0x7fff_fffe
        brif v24, block9, block10

    block9:
        v25 = iconst.i32 1
        v26 = iadd.i32 v20, v25  ; v25 = 1
        store notrap aligned v26, v6
        jump block12

    block10:
        brif.i32 v20, block11, block12

    block11 cold:
        call fn3(v0, v6)
        jump block12

    block12:
        call fn6(v0, v1)
        v27 = load.i32 notrap aligned v1
        v28 = iconst.i32 -2
        v29 = iadd v27, v28  ; v28 = -2
        v30 = iconst.i32 0x7fff_fffd
        v31 = icmp ult v29, v30  ; v30 = 0x7fff_fffd
        brif v31, block14, block15

    block14:
        v32 = iconst.i32 -1
        v33 = iadd.i32 v27, v32  ; v32 = -1
        store notrap aligned v33, v1
        jump block17

    block15:
        brif.i32 v27, block16, block17

    block16 cold:
        call fn4(v0, v1)
        jump block17

    block17:
        jump block4

    block4:
        v34 = iconst.i64 2
        call fn8(v0, v4, v34)  ; v34 = 2
        v35 = load.i32 notrap aligned v4+4
        v36 = iconst.i32 16
        v37 = ushr v35, v36  ; v36 = 16
        v38 = iconst.i32 255
        v39 = band v37, v38  ; v38 = 255
        v40 = iconst.i32 255
        v41 = icmp eq v39, v40  ; v40 = 255
        v42 = iconst.i64 8
        v43 = iconst.i64 16
        v44 = select v41, v43, v42  ; v43 = 16, v42 = 8
        v45 = iadd.i64 v4, v44
        v46 = load.i64 notrap aligned v45
        v47 = iconst.i64 1
        v48 = sshr v46, v47  ; v47 = 1
        return_call_indirect sig9, v48(v0, v4, v6, v2)
    }
    ");
}

/// 上の固定のうち、関数がヒープの物体をインラインで読み書きするものの、検査モードの双子。どの固定も検査モードのCLIFで、
/// `twin`がそれを、速いCLIFに監査を足したものだと確かめる (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
mod checked {
    use super::RELEASES;
    use crate::common::native::{clif, clif_checked, twin};

    #[test]
    fn inline_dup_and_decref() {
        let text = "\
entry f
fn f(x.0: obj, borrowed y.1: tobj) -> tobj {
  decref x.0
  dup y.1
  return y.1
}
";

        insta::assert_snapshot!(twin(text, "f"), @"
        function %f:f(i64, i64, i64) -> i64 tail {
            sig0 = (i64, i64, i64) -> i64 tail
            sig1 = (i64, i64, i64) -> i64 tail
            sig2 = (i64, i64) c
            sig3 = (i64, i64) c
            sig4 = (i64, i64) c
            sig5 = (i64, i64) c
            sig6 = (i64, i64) c
            sig7 = (i64, i64) c
            fn0 = colocated %f:f sig0
            fn1 = colocated %eml$raise sig1
            fn2 = %eml_rt_audit_count sig2
            fn3 = %eml_rt_decref sig3
            fn4 = %eml_rt_decref_slow sig4
            fn5 = %eml_rt_audit_decref sig5
            fn6 = %eml_rt_dup_slow sig6
            fn7 = %eml_rt_audit_dup sig7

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
            call fn3(v0, v1)
            v19 = iconst.i64 1
            return v19  ; v19 = 1

        block3:
            call fn5(v0, v1)
            v20 = load.i32 notrap aligned v1
            v21 = iconst.i32 -2
            v22 = iadd v20, v21  ; v21 = -2
            v23 = iconst.i32 0x7fff_fffd
            v24 = icmp ult v22, v23  ; v23 = 0x7fff_fffd
            brif v24, block6, block7

        block6:
            v25 = iconst.i32 -1
            v26 = iadd.i32 v20, v25  ; v25 = -1
            store notrap aligned v26, v1
            jump block9

        block7:
            brif.i32 v20, block8, block9

        block8 cold:
            call fn4(v0, v1)
            jump block9

        block9:
            v27 = iconst.i64 1
            v28 = band.i64 v2, v27  ; v27 = 1
            brif v28, block13, block14

        block14:
            call fn7(v0, v2)
            v29 = load.i32 notrap aligned v2
            v30 = iconst.i32 -1
            v31 = iadd v29, v30  ; v30 = -1
            v32 = iconst.i32 0x7fff_fffe
            v33 = icmp ult v31, v32  ; v32 = 0x7fff_fffe
            brif v33, block10, block11

        block10:
            v34 = iconst.i32 1
            v35 = iadd.i32 v29, v34  ; v34 = 1
            store notrap aligned v35, v2
            jump block13

        block11:
            brif.i32 v29, block12, block13

        block12 cold:
            call fn6(v0, v2)
            jump block13

        block13:
            return v2
        }
        ");
    }

    #[test]
    fn a_tag_switch() {
        let text = "\
layout Opt { None, Some(int, float) }
entry f
fn f(borrowed o.0: tobj) -> int {
  switch o.0 Opt { #0 -> b1, #1(n.1: int, x.2: float) -> b2 }
b1:
  return 0
b2:
  return n.1
}
";

        insta::assert_snapshot!(twin(text, "f"), @"
        function %f:f(i64, i64) -> i64 tail {
            sig0 = (i64, i64) -> i64 tail
            sig1 = (i64, i64, i64) -> i64 tail
            sig2 = (i64, i64) c
            sig3 = (i64, i64) c
            sig4 = (i64, i64, i64, i64, i64) c
            sig5 = (i64, i64, i64) c
            fn0 = colocated %f:f sig0
            fn1 = colocated %eml$raise sig1
            fn2 = %eml_rt_audit_count sig2
            fn3 = %eml_rt_audit_header sig3
            fn4 = %eml_rt_audit_data sig4
            fn5 = %eml_rt_audit_raw sig5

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
            v20 = iconst.i64 1
            v21 = band.i64 v1, v20  ; v20 = 1
            brif v21, block9, block10

        block9:
            v22 = iconst.i64 1
            v23 = sshr.i64 v1, v22  ; v22 = 1
            v24 = ireduce.i32 v23
            jump block11(v24)

        block10:
            call fn3(v0, v1)
            v25 = load.i32 notrap aligned v1+4
            v26 = iconst.i32 0xffff
            v27 = band v25, v26  ; v26 = 0xffff
            jump block11(v27)

        block11(v19: i32):
            v28 = iconst.i32 0
            v29 = icmp eq v19, v28  ; v28 = 0
            brif v29, block6, block12

        block12:
            v30 = iconst.i32 1
            v31 = icmp.i32 eq v19, v30  ; v30 = 1
            brif v31, block7, block8

        block8 cold:
            trap user1

        block6:
            v32 = iconst.i64 0
            return v32  ; v32 = 0

        block7:
            v33 = iconst.i64 1
            v34 = iconst.i64 0
            v35 = iconst.i64 1
            call fn4(v0, v1, v33, v34, v35)  ; v33 = 1, v34 = 0, v35 = 1
            v36 = iconst.i64 0
            call fn5(v0, v1, v36)  ; v36 = 0
            v37 = load.i64 notrap aligned v1+8
            v38 = iconst.i64 1
            call fn5(v0, v1, v38)  ; v38 = 1
            v39 = load.f64 notrap aligned v1+16
            return v37
        }
        ");
    }

    #[test]
    fn an_apply_site() {
        let text = "\
entry f
fn f(s.0: obj, c.1: tobj, x.2: tobj) -> obj {
  let r.3: tobj = apply c.1(x.2)
  decref r.3
  return s.0
}
";

        insta::assert_snapshot!(twin(text, "f"), @"
        function %f:f(i64, i64, i64, i64) -> i64 tail {
            sig0 = (i64, i64, i64, i64) -> i64 tail
            sig1 = (i64, i64, i64) -> i64 tail
            sig2 = (i64, i64) c
            sig3 = (i64, i64) c
            sig4 = (i64, i64, i64) c
            sig5 = (i64, i64, i64) -> i64 tail
            sig6 = (i64, i64, i64) -> i64 tail
            sig7 = (i64, i64) c
            sig8 = (i64, i64) c
            fn0 = colocated %f:f sig0
            fn1 = colocated %eml$raise sig1
            fn2 = %eml_rt_audit_count sig2
            fn3 = %eml_rt_decref sig3
            fn4 = %eml_rt_audit_code sig4
            fn5 = colocated %eml$apply$1 sig6
            fn6 = %eml_rt_decref_slow sig7
            fn7 = %eml_rt_audit_decref sig8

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
            call fn3(v0, v2)
            call fn3(v0, v3)
            v20 = iconst.i64 1
            return v20  ; v20 = 1

        block3:
            v21 = iconst.i64 -1
            call fn4(v0, v2, v21)  ; v21 = -1
            v22 = load.i32 notrap aligned v2+4
            v23 = iconst.i32 0xffff
            v24 = band v22, v23  ; v23 = 0xffff
            v25 = iconst.i32 1
            v26 = icmp eq v24, v25  ; v25 = 1
            brif v26, block6, block7

        block6:
            v28 = iconst.i32 16
            v29 = ushr.i32 v22, v28  ; v28 = 16
            v30 = iconst.i32 255
            v31 = band v29, v30  ; v30 = 255
            v32 = iconst.i32 255
            v33 = icmp eq v31, v32  ; v32 = 255
            v34 = iconst.i64 8
            v35 = iconst.i64 16
            v36 = select v33, v35, v34  ; v35 = 16, v34 = 8
            v37 = iadd.i64 v2, v36
            v38 = load.i64 notrap aligned v37
            v39 = iconst.i64 1
            v40 = sshr v38, v39  ; v39 = 1
            v41 = call_indirect sig5, v40(v0, v2, v3)
            jump block8(v41)

        block7:
            v42 = call fn5(v0, v2, v3)
            jump block8(v42)

        block8(v27: i64):
            v43 = load.i8 notrap aligned v0+24
            brif v43, block9, block10

        block9 cold:
            v44 = iconst.i64 2
            call fn2(v0, v44)  ; v44 = 2
            call fn3(v0, v1)
            v45 = iconst.i64 1
            return v45  ; v45 = 1

        block10:
            v46 = iconst.i64 1
            v47 = band.i64 v27, v46  ; v46 = 1
            brif v47, block14, block15

        block15:
            call fn7(v0, v27)
            v48 = load.i32 notrap aligned v27
            v49 = iconst.i32 -2
            v50 = iadd v48, v49  ; v49 = -2
            v51 = iconst.i32 0x7fff_fffd
            v52 = icmp ult v50, v51  ; v51 = 0x7fff_fffd
            brif v52, block11, block12

        block11:
            v53 = iconst.i32 -1
            v54 = iadd.i32 v48, v53  ; v53 = -1
            store notrap aligned v54, v27
            jump block14

        block12:
            brif.i32 v48, block13, block14

        block13 cold:
            call fn6(v0, v27)
            jump block14

        block14:
            return v1
        }
        ");
    }

    #[test]
    fn an_over_application() {
        let text = "\
entry f
fn f(x.0: tobj) -> tobj {
  return x.0
}
fn g(a.0: tobj, b.1: tobj) -> tobj {
  tail apply &f(a.0, b.1)
}
";

        insta::assert_snapshot!(twin(text, "eml$apply$2"), @"
        function %eml$apply$2(i64, i64, i64, i64) -> i64 tail {
            ss0 = explicit_slot 16, align = 8
            sig0 = (i64, i64, i64) c
            sig1 = (i64, i64, i64, i64) -> i64 tail
            sig2 = (i64, i64, i64, i64) -> i64 c
            sig3 = (i64, i64, i64, i64) -> i64 tail
            sig4 = (i64, i64) c
            sig5 = (i64, i64, i64) -> i64 tail
            sig6 = (i64, i64) c
            sig7 = (i64, i64) c
            sig8 = (i64, i64, i64) -> i64 tail
            fn0 = %eml_rt_audit_code sig0
            fn1 = %eml_rt_pap sig2
            fn2 = colocated %eml$apply$2 sig3
            fn3 = %eml_rt_safepoint sig4
            fn4 = colocated %eml$apply$1 sig5
            fn5 = %eml_rt_audit_count sig6
            fn6 = %eml_rt_decref sig7
            fn7 = colocated %eml$apply$1 sig8

        block0(v0: i64, v1: i64, v2: i64, v3: i64):
            v4 = iconst.i64 -1
            call fn0(v0, v1, v4)  ; v4 = -1
            v5 = load.i32 notrap aligned v1+4
            v6 = iconst.i32 0xffff
            v7 = band v5, v6  ; v6 = 0xffff
            v8 = iconst.i32 2
            v9 = icmp eq v7, v8  ; v8 = 2
            brif v9, block1, block2

        block1:
            v10 = iconst.i32 16
            v11 = ushr.i32 v5, v10  ; v10 = 16
            v12 = iconst.i32 255
            v13 = band v11, v12  ; v12 = 255
            v14 = iconst.i32 255
            v15 = icmp eq v13, v14  ; v14 = 255
            v16 = iconst.i64 8
            v17 = iconst.i64 16
            v18 = select v15, v17, v16  ; v17 = 16, v16 = 8
            v19 = iadd.i64 v1, v18
            v20 = load.i64 notrap aligned v19
            v21 = iconst.i64 1
            v22 = sshr v20, v21  ; v21 = 1
            return_call_indirect sig1, v22(v0, v1, v2, v3)

        block2:
            v23 = iconst.i32 2
            v24 = icmp.i32 ugt v7, v23  ; v23 = 2
            brif v24, block3, block4

        block3:
            v25 = stack_addr.i64 ss0
            store.i64 notrap v2, v25
            v26 = stack_addr.i64 ss0+8
            store.i64 notrap v3, v26
            v27 = stack_addr.i64 ss0
            v28 = iconst.i64 2
            v29 = call fn1(v0, v1, v27, v28)  ; v28 = 2
            return v29

        block4:
            v30 = get_stack_pointer.i64 
            v31 = load.i64 notrap aligned v0+48
            v32 = icmp ult v30, v31
            brif v32, block5, block6

        block5 cold:
            v33 = func_addr.i64 fn2
            call fn3(v0, v33)
            jump block6

        block6:
            v34 = call fn4(v0, v1, v2)
            v35 = load.i8 notrap aligned v0+24
            brif v35, block7, block8

        block7 cold:
            v36 = iconst.i64 2
            call fn5(v0, v36)  ; v36 = 2
            call fn6(v0, v3)
            v37 = iconst.i64 1
            return v37  ; v37 = 1

        block8:
            v38 = load.i64 notrap aligned v0
            v39 = iconst.i64 1
            v40 = icmp ne v38, v39  ; v39 = 1
            brif v40, block9, block10

        block9 cold:
            trap user1

        block10:
            return_call fn7(v0, v34, v3)
        }
        ");
    }

    #[test]
    fn a_landing_point() {
        let text = "\
effect Land { land(unit) -> tobj }
entry g
yields fn g(u.0: tobj) -> tobj {
  return u.0
}
yields fn prompt$(ev.0: ev lin, x.1: tobj) -> tobj {
  let u.2: unit = drop ev.0
  return x.1
}
fn f(w.4: evv, s.1: obj) -> obj {
  let ev.0: ev lin = evidence Land((), w.4) [&land$entry]
  let x.2: tobj = yields apply &g(()) prompt ev.0
  let r.3: tobj = call prompt$(ev.0, x.2)
  decref r.3
  return s.1
}
internal clause Land.land fn land$entry(e.0: cev, u.1: unit) -> tobj {
  decref e.0
  return ()
}
";

        insta::assert_snapshot!(twin(text, "f"), @"
        function %f:f(i64, i64, i64) -> i64 tail {
            gv0 = symbol colocated %v:land$entry
            gv1 = symbol colocated %e:Land
            gv2 = symbol colocated %v:g
            sig0 = (i64, i64, i64) -> i64 tail
            sig1 = (i64, i64, i64) -> i64 tail
            sig2 = (i64, i64) c
            sig3 = (i64, i64) c
            sig4 = (i64, i64, i64, i64, i64) -> i64 c
            sig5 = (i64, i64, i64, i64) c
            sig6 = (i64, i64, i64) c
            sig7 = (i64, i64, i64) -> i64 tail
            sig8 = (i64, i64, i64) -> i64 tail
            sig9 = (i64) -> i64 c
            sig10 = (i64, i64) -> i64 c
            sig11 = (i64, i64, i64) -> i64 tail
            sig12 = (i64, i64) c
            sig13 = (i64, i64) c
            fn0 = colocated %f:f sig0
            fn1 = colocated %eml$raise sig1
            fn2 = %eml_rt_audit_count sig2
            fn3 = %eml_rt_decref sig3
            fn4 = %eml_rt_ev_new sig4
            fn5 = %eml_rt_ev_set_clause sig5
            fn6 = %eml_rt_audit_code sig6
            fn7 = colocated %eml$apply$1 sig8
            fn8 = %eml_rt_landed sig9
            fn9 = %eml_rt_ev_last_state sig10
            fn10 = colocated %f:prompt$ sig11
            fn11 = %eml_rt_decref_slow sig12
            fn12 = %eml_rt_audit_decref sig13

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
            call fn3(v0, v2)
            call fn3(v0, v1)
            v19 = iconst.i64 1
            return v19  ; v19 = 1

        block3:
            v20 = symbol_value.i64 gv0
            v21 = load.i64 notrap aligned v20
            v22 = iconst.i64 1
            v23 = symbol_value.i64 gv1
            v24 = load.i64 notrap aligned v23
            v25 = iconst.i64 1
            v26 = call fn4(v0, v24, v25, v22, v1)  ; v25 = 1, v22 = 1
            v27 = iconst.i64 0
            call fn5(v0, v26, v27, v21)  ; v27 = 0
            v28 = symbol_value.i64 gv2
            v29 = load.i64 notrap aligned v28
            v30 = iconst.i64 1
            v31 = iconst.i64 -1
            call fn6(v0, v29, v31)  ; v31 = -1
            v32 = load.i32 notrap aligned v29+4
            v33 = iconst.i32 0xffff
            v34 = band v32, v33  ; v33 = 0xffff
            v35 = iconst.i32 1
            v36 = icmp eq v34, v35  ; v35 = 1
            brif v36, block6, block7

        block6:
            v38 = iconst.i32 16
            v39 = ushr.i32 v32, v38  ; v38 = 16
            v40 = iconst.i32 255
            v41 = band v39, v40  ; v40 = 255
            v42 = iconst.i32 255
            v43 = icmp eq v41, v42  ; v42 = 255
            v44 = iconst.i64 8
            v45 = iconst.i64 16
            v46 = select v43, v45, v44  ; v45 = 16, v44 = 8
            v47 = iadd.i64 v29, v46
            v48 = load.i64 notrap aligned v47
            v49 = iconst.i64 1
            v50 = sshr v48, v49  ; v49 = 1
            v51 = call_indirect sig7, v50(v0, v29, v30)  ; v30 = 1
            jump block8(v51)

        block7:
            v52 = call fn7(v0, v29, v30)  ; v30 = 1
            jump block8(v52)

        block8(v37: i64):
            v53 = load.i8 notrap aligned v0+24
            brif v53, block9, block10(v37)

        block9 cold:
            v55 = load.i64 notrap aligned v0
            v56 = icmp eq v55, v26
            brif v56, block11, block12

        block11 cold:
            v57 = call fn8(v0)
            jump block10(v57)

        block12 cold:
            v58 = call fn9(v0, v26)
            call fn3(v0, v58)
            v59 = iconst.i64 2
            call fn2(v0, v59)  ; v59 = 2
            call fn3(v0, v26)
            call fn3(v0, v2)
            v60 = iconst.i64 1
            return v60  ; v60 = 1

        block10(v54: i64):
            v61 = call fn10(v0, v26, v54)
            v62 = load.i8 notrap aligned v0+24
            brif v62, block13, block14

        block13 cold:
            v63 = iconst.i64 2
            call fn2(v0, v63)  ; v63 = 2
            call fn3(v0, v2)
            v64 = iconst.i64 1
            return v64  ; v64 = 1

        block14:
            v65 = iconst.i64 1
            v66 = band.i64 v61, v65  ; v65 = 1
            brif v66, block18, block19

        block19:
            call fn12(v0, v61)
            v67 = load.i32 notrap aligned v61
            v68 = iconst.i32 -2
            v69 = iadd v67, v68  ; v68 = -2
            v70 = iconst.i32 0x7fff_fffd
            v71 = icmp ult v69, v70  ; v70 = 0x7fff_fffd
            brif v71, block15, block16

        block15:
            v72 = iconst.i32 -1
            v73 = iadd.i32 v67, v72  ; v72 = -1
            store notrap aligned v73, v61
            jump block18

        block16:
            brif.i32 v67, block17, block18

        block17 cold:
            call fn11(v0, v61)
            jump block18

        block18:
            return v2
        }
        ");
    }

    #[test]
    fn a_yield_point_call() {
        let text = "\
entry g
yields fn g(x.0: tobj) -> tobj {
  return x.0
}
yields fn f(x.0: tobj) -> tobj {
  let r.1: tobj = call g(x.0)
  let y.2: int = prim yielding()
  switch y.2 { 0 -> b2, _ -> b1 }
b1:
  decref r.1
  return ()
b2:
  return r.1
}
";

        insta::assert_snapshot!(twin(text, "f"), @"
        function %f:f(i64, i64) -> i64 tail {
            sig0 = (i64, i64) -> i64 tail
            sig1 = (i64, i64, i64) -> i64 tail
            sig2 = (i64, i64) c
            sig3 = (i64, i64) c
            sig4 = (i64, i64) -> i64 tail
            sig5 = (i64, i64) c
            sig6 = (i64, i64) c
            fn0 = colocated %f:f sig0
            fn1 = colocated %eml$raise sig1
            fn2 = %eml_rt_audit_count sig2
            fn3 = %eml_rt_decref sig3
            fn4 = colocated %f:g sig4
            fn5 = %eml_rt_decref_slow sig5
            fn6 = %eml_rt_audit_decref sig6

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
            call fn3(v0, v1)
            v18 = iconst.i64 1
            return v18  ; v18 = 1

        block3:
            v19 = call fn4(v0, v1)
            v20 = load.i8 notrap aligned v0+24
            brif v20, block8, block9

        block8 cold:
            v21 = iconst.i64 2
            call fn2(v0, v21)  ; v21 = 2
            v22 = iconst.i64 1
            return v22  ; v22 = 1

        block9:
            v23 = load.i64 notrap aligned v0
            v24 = iconst.i64 1
            v25 = icmp ne v23, v24  ; v24 = 1
            v26 = uextend.i64 v25
            brif v26, block6, block7

        block6:
            v27 = iconst.i64 1
            v28 = band.i64 v19, v27  ; v27 = 1
            brif v28, block13, block14

        block14:
            call fn6(v0, v19)
            v29 = load.i32 notrap aligned v19
            v30 = iconst.i32 -2
            v31 = iadd v29, v30  ; v30 = -2
            v32 = iconst.i32 0x7fff_fffd
            v33 = icmp ult v31, v32  ; v32 = 0x7fff_fffd
            brif v33, block10, block11

        block10:
            v34 = iconst.i32 -1
            v35 = iadd.i32 v29, v34  ; v34 = -1
            store notrap aligned v35, v19
            jump block13

        block11:
            brif.i32 v29, block12, block13

        block12 cold:
            call fn5(v0, v19)
            jump block13

        block13:
            v36 = iconst.i64 1
            return v36  ; v36 = 1

        block7:
            return v19
        }
        ");
    }

    #[test]
    fn the_raise_helper() {
        let text = "entry main\nfn main() -> unit {\n  return ()\n}\n";

        insta::assert_snapshot!(twin(text, "eml$raise"), @"
        function %eml$raise(i64, i64, i64) -> i64 tail {
            ss0 = explicit_slot 32, align = 8
            sig0 = (i64, i64, i64, i64) -> i64 c
            sig1 = (i64, i64, i64) c
            sig2 = (i64, i64, i64, i64) -> i64 tail
            sig3 = (i64, i64, i64, i64, i64) -> i64 tail
            fn0 = %eml_rt_failed sig0
            fn1 = %eml_rt_audit_code sig1

        block0(v0: i64, v1: i64, v2: i64):
            v3 = stack_addr.i64 ss0
            v4 = get_frame_pointer.i64 
            v5 = stack_addr.i64 ss0
            store notrap v4, v5
            v6 = call fn0(v0, v1, v2, v3)
            v7 = iconst.i64 1
            v8 = icmp eq v6, v7  ; v7 = 1
            brif v8, block3, block4

        block3:
            v9 = stack_addr.i64 ss0
            v10 = load.i64 notrap v9
            v11 = stack_addr.i64 ss0+8
            v12 = load.i64 notrap v11
            v13 = stack_addr.i64 ss0+16
            v14 = load.i64 notrap v13
            v15 = iconst.i64 2
            call fn1(v0, v10, v15)  ; v15 = 2
            v16 = load.i32 notrap aligned v10+4
            v17 = iconst.i32 16
            v18 = ushr v16, v17  ; v17 = 16
            v19 = iconst.i32 255
            v20 = band v18, v19  ; v19 = 255
            v21 = iconst.i32 255
            v22 = icmp eq v20, v21  ; v21 = 255
            v23 = iconst.i64 8
            v24 = iconst.i64 16
            v25 = select v22, v24, v23  ; v24 = 16, v23 = 8
            v26 = iadd v10, v25
            v27 = load.i64 notrap aligned v26
            v28 = iconst.i64 1
            v29 = sshr v27, v28  ; v28 = 1
            v30 = call_indirect sig2, v29(v0, v10, v12, v14)
            v31 = load.i8 notrap aligned v0+24
            brif v31, block5, block6

        block5 cold:
            jump block1

        block6:
            jump block2

        block4:
            v32 = iconst.i64 2
            v33 = icmp.i64 eq v6, v32  ; v32 = 2
            brif v33, block7, block8

        block7:
            v34 = stack_addr.i64 ss0
            v35 = load.i64 notrap v34
            v36 = stack_addr.i64 ss0+8
            v37 = load.i64 notrap v36
            v38 = stack_addr.i64 ss0+16
            v39 = load.i64 notrap v38
            v40 = stack_addr.i64 ss0+24
            v41 = load.i64 notrap v40
            v42 = iconst.i64 3
            call fn1(v0, v35, v42)  ; v42 = 3
            v43 = load.i32 notrap aligned v35+4
            v44 = iconst.i32 16
            v45 = ushr v43, v44  ; v44 = 16
            v46 = iconst.i32 255
            v47 = band v45, v46  ; v46 = 255
            v48 = iconst.i32 255
            v49 = icmp eq v47, v48  ; v48 = 255
            v50 = iconst.i64 8
            v51 = iconst.i64 16
            v52 = select v49, v51, v50  ; v51 = 16, v50 = 8
            v53 = iadd v35, v52
            v54 = load.i64 notrap aligned v53
            v55 = iconst.i64 1
            v56 = sshr v54, v55  ; v55 = 1
            v57 = call_indirect sig3, v56(v0, v35, v37, v39, v41)
            v58 = load.i8 notrap aligned v0+24
            brif v58, block9, block10

        block9 cold:
            jump block1

        block10:
            jump block2

        block8:
            jump block1

        block2 cold:
            trap user1

        block1:
            return v6
        }
        ");
    }

    #[test]
    fn a_release() {
        insta::assert_snapshot!(twin(RELEASES, "f"), @"
        function %f:f(i64, i64) -> i64 tail {
            gv0 = symbol colocated %k:10
            sig0 = (i64, i64) -> i64 tail
            sig1 = (i64, i64, i64) -> i64 tail
            sig2 = (i64, i64) c
            sig3 = (i64, i64) c
            sig4 = (i64, i64, i64, i64, i64) c
            sig5 = (i64, i64, i64) c
            sig6 = (i64, i64, i64) c
            sig7 = (i64, i64) c
            sig8 = (i64, i64) c
            sig9 = (i64, i64) c
            sig10 = (i64, i64) c
            sig11 = (i64, i64, i64, i64) c
            fn0 = colocated %f:f sig0
            fn1 = colocated %eml$raise sig1
            fn2 = %eml_rt_audit_count sig2
            fn3 = %eml_rt_decref sig3
            fn4 = %eml_rt_audit_data sig4
            fn5 = %eml_rt_audit_field sig5
            fn6 = %eml_rt_audit_raw sig6
            fn7 = %eml_rt_audit_unique sig7
            fn8 = %eml_rt_decref_slow sig8
            fn9 = %eml_rt_audit_decref sig9
            fn10 = %eml_rt_free_block sig10
            fn11 = %eml_rt_release sig11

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
            call fn3(v0, v1)
            v18 = iconst.i64 1
            return v18  ; v18 = 1

        block3:
            v19 = iconst.i64 0
            v20 = iconst.i64 2
            v21 = iconst.i64 0
            call fn4(v0, v1, v19, v20, v21)  ; v19 = 0, v20 = 2, v21 = 0
            v22 = iconst.i64 0
            call fn5(v0, v1, v22)  ; v22 = 0
            v23 = load.i64 notrap aligned v1+8
            v24 = iconst.i64 1
            call fn5(v0, v1, v24)  ; v24 = 1
            v25 = load.i64 notrap aligned v1+16
            v26 = iconst.i64 2
            call fn6(v0, v1, v26)  ; v26 = 2
            v27 = load.i64 notrap aligned v1+24
            v28 = iconst.i64 0
            v29 = iconst.i64 2
            v30 = iconst.i64 2
            call fn4(v0, v1, v28, v29, v30)  ; v28 = 0, v29 = 2, v30 = 2
            call fn7(v0, v1)
            v31 = load.i32 notrap aligned v1
            v32 = iconst.i32 1
            v33 = icmp eq v31, v32  ; v32 = 1
            brif v33, block7, block8

        block7:
            v34 = iconst.i64 1
            call fn5(v0, v1, v34)  ; v34 = 1
            v35 = load.i64 notrap aligned v1+16
            call fn9(v0, v35)
            v36 = load.i32 notrap aligned v35
            v37 = iconst.i32 -2
            v38 = iadd v36, v37  ; v37 = -2
            v39 = iconst.i32 0x7fff_fffd
            v40 = icmp ult v38, v39  ; v39 = 0x7fff_fffd
            brif v40, block9, block10

        block9:
            v41 = iconst.i32 -1
            v42 = iadd.i32 v36, v41  ; v41 = -1
            store notrap aligned v42, v35
            jump block12

        block10:
            brif.i32 v36, block11, block12

        block11 cold:
            call fn8(v0, v35)
            jump block12

        block12:
            call fn10(v0, v1)
            jump block6

        block8 cold:
            v43 = symbol_value.i64 gv0
            v44 = iconst.i64 2
            call fn11(v0, v1, v43, v44)  ; v44 = 2
            jump block6

        block6:
            return v23
        }
        ");
        insta::assert_snapshot!(twin(RELEASES, "g"), @"
        function %f:g(i64, i64) -> i64 tail {
            gv0 = symbol colocated %k:10
            sig0 = (i64, i64) -> i64 tail
            sig1 = (i64, i64, i64) -> i64 tail
            sig2 = (i64, i64) c
            sig3 = (i64, i64) c
            sig4 = (i64, i64, i64, i64, i64) c
            sig5 = (i64, i64, i64) c
            sig6 = (i64, i64, i64) c
            sig7 = (i64, i64) c
            sig8 = (i64, i64) c
            sig9 = (i64, i64) c
            sig10 = (i64, i64) -> i64 c
            sig11 = (i64, i64, i64, i64) c
            sig12 = (i64, i64) c
            fn0 = colocated %f:g sig0
            fn1 = colocated %eml$raise sig1
            fn2 = %eml_rt_audit_count sig2
            fn3 = %eml_rt_decref sig3
            fn4 = %eml_rt_audit_data sig4
            fn5 = %eml_rt_audit_field sig5
            fn6 = %eml_rt_audit_raw sig6
            fn7 = %eml_rt_audit_unique sig7
            fn8 = %eml_rt_decref_slow sig8
            fn9 = %eml_rt_audit_decref sig9
            fn10 = %eml_rt_into_token sig10
            fn11 = %eml_rt_release sig11
            fn12 = %eml_rt_drop_token sig12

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
            call fn3(v0, v1)
            v18 = iconst.i64 1
            return v18  ; v18 = 1

        block3:
            v19 = iconst.i64 0
            v20 = iconst.i64 2
            v21 = iconst.i64 0
            call fn4(v0, v1, v19, v20, v21)  ; v19 = 0, v20 = 2, v21 = 0
            v22 = iconst.i64 0
            call fn5(v0, v1, v22)  ; v22 = 0
            v23 = load.i64 notrap aligned v1+8
            v24 = iconst.i64 1
            call fn5(v0, v1, v24)  ; v24 = 1
            v25 = load.i64 notrap aligned v1+16
            v26 = iconst.i64 2
            call fn6(v0, v1, v26)  ; v26 = 2
            v27 = load.i64 notrap aligned v1+24
            v29 = iconst.i64 0
            v30 = iconst.i64 2
            v31 = iconst.i64 2
            call fn4(v0, v1, v29, v30, v31)  ; v29 = 0, v30 = 2, v31 = 2
            call fn7(v0, v1)
            v32 = load.i32 notrap aligned v1
            v33 = iconst.i32 1
            v34 = icmp eq v32, v33  ; v33 = 1
            brif v34, block7, block8

        block7:
            v35 = iconst.i64 1
            call fn5(v0, v1, v35)  ; v35 = 1
            v36 = load.i64 notrap aligned v1+16
            call fn9(v0, v36)
            v37 = load.i32 notrap aligned v36
            v38 = iconst.i32 -2
            v39 = iadd v37, v38  ; v38 = -2
            v40 = iconst.i32 0x7fff_fffd
            v41 = icmp ult v39, v40  ; v40 = 0x7fff_fffd
            brif v41, block9, block10

        block9:
            v42 = iconst.i32 -1
            v43 = iadd.i32 v37, v42  ; v42 = -1
            store notrap aligned v43, v36
            jump block12

        block10:
            brif.i32 v37, block11, block12

        block11 cold:
            call fn8(v0, v36)
            jump block12

        block12:
            v44 = call fn10(v0, v1)
            jump block6(v44)

        block8 cold:
            v45 = symbol_value.i64 gv0
            v46 = iconst.i64 2
            call fn11(v0, v1, v45, v46)  ; v46 = 2
            v47 = iconst.i64 0
            jump block6(v47)  ; v47 = 0

        block6(v28: i64):
            call fn12(v0, v28)
            return v23
        }
        ");
    }

    #[test]
    fn an_effect_lookup() {
        let text = "\
effect Counter { get(unit) -> tobj }
entry f
fn f() -> tobj {
  let r.0: tobj = clause Counter.get(())
  return r.0
}
";

        insta::assert_snapshot!(twin(text, "f"), @"
        function %f:f(i64) -> i64 tail {
            gv0 = symbol colocated %e:Counter
            sig0 = (i64) -> i64 tail
            sig1 = (i64, i64, i64) -> i64 tail
            sig2 = (i64, i64) c
            sig3 = (i64, i64) -> i64 c
            sig4 = (i64, i64, i64) -> i64 c
            sig5 = (i64, i64, i64) c
            sig6 = (i64, i64, i64, i64) -> i64 tail
            fn0 = colocated %f:f sig0
            fn1 = colocated %eml$raise sig1
            fn2 = %eml_rt_audit_count sig2
            fn3 = %eml_rt_ev_lookup sig3
            fn4 = %eml_rt_ev_clause sig4
            fn5 = %eml_rt_audit_code sig5

        block0(v0: i64):
            v1 = load.i64 notrap aligned v0+72
            v2 = iconst.i64 -1
            v3 = iadd v1, v2  ; v2 = -1
            store notrap aligned v3, v0+72
            v4 = iconst.i64 0
            v5 = icmp slt v3, v4  ; v4 = 0
            brif v5, block1, block4

        block4:
            v6 = load.i64 notrap aligned v0+40
            v7 = load.i32 notrap aligned v6
            v8 = iconst.i32 0
            v9 = icmp ne v7, v8  ; v8 = 0
            brif v9, block1, block5

        block5:
            v10 = get_stack_pointer.i64 
            v11 = load.i64 notrap aligned v0+48
            v12 = icmp ult v10, v11
            brif v12, block1, block3

        block1 cold:
            v13 = func_addr.i64 fn0
            v14 = iconst.i64 -9223372036854775806
            v15 = call fn1(v0, v13, v14)  ; v14 = -9223372036854775806
            brif v15, block2, block3

        block2 cold:
            v16 = iconst.i64 2
            call fn2(v0, v16)  ; v16 = 2
            v17 = iconst.i64 1
            return v17  ; v17 = 1

        block3:
            v18 = symbol_value.i64 gv0
            v19 = load.i64 notrap aligned v18
            v20 = call fn3(v0, v19)
            v21 = iconst.i64 0
            v22 = call fn4(v0, v20, v21)  ; v21 = 0
            v23 = iconst.i64 1
            v24 = iconst.i64 2
            call fn5(v0, v22, v24)  ; v24 = 2
            v25 = load.i32 notrap aligned v22+4
            v26 = iconst.i32 16
            v27 = ushr v25, v26  ; v26 = 16
            v28 = iconst.i32 255
            v29 = band v27, v28  ; v28 = 255
            v30 = iconst.i32 255
            v31 = icmp eq v29, v30  ; v30 = 255
            v32 = iconst.i64 8
            v33 = iconst.i64 16
            v34 = select v31, v33, v32  ; v33 = 16, v32 = 8
            v35 = iadd v22, v34
            v36 = load.i64 notrap aligned v35
            v37 = iconst.i64 1
            v38 = sshr v36, v37  ; v37 = 1
            v39 = call_indirect sig6, v38(v0, v22, v20, v23)  ; v23 = 1
            v40 = load.i8 notrap aligned v0+24
            brif v40, block6, block7

        block6 cold:
            v41 = iconst.i64 2
            call fn2(v0, v41)  ; v41 = 2
            v42 = iconst.i64 1
            return v42  ; v42 = 1

        block7:
            return v39
        }
        ");
    }

    #[test]
    fn a_wide_clause_call() {
        // `sig_word`が書けない署名の節の呼び出しは、検査モードのコードでは、その語を署名のデータの物`w:`からロードする。
        // 速いコードには監査も`w:`の記号もない。ロードが1つ増えるので`twin`ではなく、2つのCLIFを別に確かめる
        let params: Vec<String> = (1..=47).map(|i| format!("a.{i}: int")).collect();
        let args: Vec<String> = (1..=47).map(|i| format!("a.{i}")).collect();
        let text = format!(
            "\
effect Wide {{ op({}, float) -> tobj }}
entry f
fn f({}, x.48: float) -> tobj {{
  let r.49: tobj = clause Wide.op({}, x.48)
  return r.49
}}
",
            vec!["int"; 47].join(", "),
            params.join(", "),
            args.join(", "),
        );
        assert!(!clif(&text, "f").contains("w:"));
        insta::assert_snapshot!(clif_checked(&text, "f"), @"
        function %f:f(i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, f64) -> i64 tail {
            gv0 = symbol colocated %e:Wide
            gv1 = symbol colocated %w:iiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiiif$i
            sig0 = (i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, f64) -> i64 tail
            sig1 = (i64, i64, i64) -> i64 tail
            sig2 = (i64, i64) c
            sig3 = (i64, i64) -> i64 c
            sig4 = (i64, i64, i64) -> i64 c
            sig5 = (i64, i64, i64) c
            sig6 = (i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, f64) -> i64 tail
            fn0 = colocated %f:f sig0
            fn1 = colocated %eml$raise sig1
            fn2 = %eml_rt_audit_count sig2
            fn3 = %eml_rt_ev_lookup sig3
            fn4 = %eml_rt_ev_clause sig4
            fn5 = %eml_rt_audit_code sig5

        block0(v0: i64, v1: i64, v2: i64, v3: i64, v4: i64, v5: i64, v6: i64, v7: i64, v8: i64, v9: i64, v10: i64, v11: i64, v12: i64, v13: i64, v14: i64, v15: i64, v16: i64, v17: i64, v18: i64, v19: i64, v20: i64, v21: i64, v22: i64, v23: i64, v24: i64, v25: i64, v26: i64, v27: i64, v28: i64, v29: i64, v30: i64, v31: i64, v32: i64, v33: i64, v34: i64, v35: i64, v36: i64, v37: i64, v38: i64, v39: i64, v40: i64, v41: i64, v42: i64, v43: i64, v44: i64, v45: i64, v46: i64, v47: i64, v48: f64):
            v49 = load.i64 notrap aligned v0+72
            v50 = iconst.i64 -1
            v51 = iadd v49, v50  ; v50 = -1
            store notrap aligned v51, v0+72
            v52 = iconst.i64 0
            v53 = icmp slt v51, v52  ; v52 = 0
            brif v53, block1, block4

        block4:
            v54 = load.i64 notrap aligned v0+40
            v55 = load.i32 notrap aligned v54
            v56 = iconst.i32 0
            v57 = icmp ne v55, v56  ; v56 = 0
            brif v57, block1, block5

        block5:
            v58 = get_stack_pointer.i64 
            v59 = load.i64 notrap aligned v0+48
            v60 = icmp ult v58, v59
            brif v60, block1, block3

        block1 cold:
            v61 = func_addr.i64 fn0
            v62 = iconst.i64 -9223372036854775806
            v63 = call fn1(v0, v61, v62)  ; v62 = -9223372036854775806
            brif v63, block2, block3

        block2 cold:
            v64 = iconst.i64 2
            call fn2(v0, v64)  ; v64 = 2
            v65 = iconst.i64 1
            return v65  ; v65 = 1

        block3:
            v66 = symbol_value.i64 gv0
            v67 = load.i64 notrap aligned v66
            v68 = call fn3(v0, v67)
            v69 = iconst.i64 0
            v70 = call fn4(v0, v68, v69)  ; v69 = 0
            v71 = symbol_value.i64 gv1
            v72 = load.i64 notrap aligned v71
            call fn5(v0, v70, v72)
            v73 = load.i32 notrap aligned v70+4
            v74 = iconst.i32 16
            v75 = ushr v73, v74  ; v74 = 16
            v76 = iconst.i32 255
            v77 = band v75, v76  ; v76 = 255
            v78 = iconst.i32 255
            v79 = icmp eq v77, v78  ; v78 = 255
            v80 = iconst.i64 8
            v81 = iconst.i64 16
            v82 = select v79, v81, v80  ; v81 = 16, v80 = 8
            v83 = iadd v70, v82
            v84 = load.i64 notrap aligned v83
            v85 = iconst.i64 1
            v86 = sshr v84, v85  ; v85 = 1
            v87 = call_indirect sig6, v86(v0, v70, v68, v1, v2, v3, v4, v5, v6, v7, v8, v9, v10, v11, v12, v13, v14, v15, v16, v17, v18, v19, v20, v21, v22, v23, v24, v25, v26, v27, v28, v29, v30, v31, v32, v33, v34, v35, v36, v37, v38, v39, v40, v41, v42, v43, v44, v45, v46, v47, v48)
            v88 = load.i8 notrap aligned v0+24
            brif v88, block6, block7

        block6 cold:
            v89 = iconst.i64 2
            call fn2(v0, v89)  ; v89 = 2
            v90 = iconst.i64 1
            return v90  ; v90 = 1

        block7:
            return v87
        }
        ");
    }
}
