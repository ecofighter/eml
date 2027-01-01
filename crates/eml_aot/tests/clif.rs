//! `Linked`の下ろしのCLIF。importの呼び出し (エントリとCの関数) も`colocated`で、PC相対の`call`になる。ハンドルを作る
//! 呼び出しは、dtorの番地をデータの物`d:<記号>`から読む。橋渡しの関数は`blocking`の`CSignature`ごとに1つ、objectが
//! `Local`の関数として定義する (docs/spec/native.mdの「AOTのobject」「橋渡しの関数」)。
use object::{Object, ObjectSymbol, SymbolKind, SymbolScope};

use crate::common::{listed, program, symbol_name};
use crate::image::walk;

/// 対象の既定の呼び出し規約を`c`と書く。CLIFはそれだけが対象によって違う。
fn portable(clif: &str) -> String {
    ["system_v", "windows_fastcall", "apple_aarch64"]
        .iter()
        .fold(clif.to_string(), |clif, conv| {
            clif.replace(&format!(" {conv}"), " c")
        })
}

fn listing(text: &str) -> eml_aot::Listing {
    eml_aot::listing(&program(text)).unwrap_or_else(|error| panic!("{error:?}"))
}

#[test]
fn entry_c_and_handle_calls_are_colocated() {
    let text = "\
chandle \"M.H\" drop \"c_close\" link []
cfn \"M.make\" symbol \"c_make\" link [] (i64) -> handle \"M.H\"
cfn \"M.add\" symbol \"c_add\" pure link [] (i64) -> i64
entry entry$main
fn entry$main() -> unit {
  let a.0: int = extern M.add(2)
  let h.1: obj lin = extern M.make(a.0) @\"main.em\":2:3
  let u.2: unit = drop h.1
  let s.3: obj = const \"hello\"
  let u.4: unit = extern std.Prelude.println(s.3)
  return u.4
}
";
    let listing = listing(text);
    // どの関数のどの呼ぶ先も`colocated`である。moduleの外の記号 (エントリとCの関数) も含む
    for (name, clif) in &listing.clif {
        for line in clif.lines().map(str::trim) {
            if line.starts_with("fn") && line.contains(" = ") {
                assert!(line.contains("colocated"), "{name}: {line}");
            }
        }
    }
    let (_, clif) = listing
        .clif
        .iter()
        .find(|(name, _)| name == "f:entry$main")
        .expect("the entry is defined");
    insta::assert_snapshot!(portable(clif), @"
    function %f:entry$main(i64) -> i64 tail {
        gv0 = symbol colocated %s:M.make
        gv1 = symbol colocated %d:c_close
        gv2 = symbol colocated %s:hello
        sig0 = (i64) -> i64 tail
        sig1 = (i64, i64) c
        sig2 = (i64) c
        sig3 = (i64) -> i64 c
        sig4 = (i64) -> i64 c
        sig5 = (i64, i64, i64, i64) -> i64 c
        sig6 = (i64, i64, i64) -> i64 tail
        sig7 = (i64, i64) c
        sig8 = (i64, i64) -> i64 c
        fn0 = colocated %f:entry$main sig0
        fn1 = colocated %eml_rt_safepoint sig1
        fn2 = colocated %eml_rt_flush sig2
        fn3 = colocated %c_add sig3
        fn4 = colocated %c_make sig4
        fn5 = colocated %eml_x_c_handle_new sig5
        fn6 = colocated %eml$raise sig6
        fn7 = colocated %eml_rt_decref_slow sig7
        fn8 = colocated %eml_x_Println sig8

    block0(v0: i64):
        v1 = load.i64 notrap aligned v0+72
        v2 = iconst.i64 -1
        v3 = iadd v1, v2  ; v2 = -1
        store notrap aligned v3, v0+72
        v4 = iconst.i64 0
        v5 = icmp slt v3, v4  ; v4 = 0
        brif v5, block1, block3

    block3:
        v6 = load.i64 notrap aligned v0+40
        v7 = load.i32 notrap aligned volatile v6
        v8 = iconst.i32 0
        v9 = icmp ne v7, v8  ; v8 = 0
        brif v9, block1, block4

    block4:
        v10 = get_stack_pointer.i64 
        v11 = load.i64 notrap aligned v0+48
        v12 = icmp ult v10, v11
        brif v12, block1, block2

    block1 cold:
        v13 = func_addr.i64 fn0
        call fn1(v0, v13)
        jump block2

    block2:
        v14 = load.i64 notrap aligned v0+72
        v15 = iconst.i64 4096
        v16 = icmp sle v14, v15  ; v15 = 4096
        brif v16, block5, block6

    block5 cold:
        call fn2(v0)
        jump block6

    block6:
        v17 = iconst.i64 2
        v18 = call fn3(v17)  ; v17 = 2
        v19 = load.i64 notrap aligned v0+72
        v20 = iconst.i64 4096
        v21 = icmp sle v19, v20  ; v20 = 4096
        brif v21, block7, block8

    block7 cold:
        call fn2(v0)
        jump block8

    block8:
        v22 = call fn4(v18)
        v23 = symbol_value.i64 gv0
        v24 = load.i64 notrap aligned v23
        v25 = symbol_value.i64 gv1
        v26 = load.i64 notrap aligned v25
        v27 = call fn5(v0, v24, v26, v22)
        v28 = load.i64 notrap aligned v0+32
        brif v28, block10, block11

    block10 cold:
        v29 = func_addr.i64 fn0
        v30 = iconst.i64 2
        v31 = call fn6(v0, v29, v30)  ; v30 = 2
        jump block9

    block9 cold:
        jump block12

    block11:
        v32 = load.i32 notrap aligned v27
        v33 = iconst.i32 -2
        v34 = iadd v32, v33  ; v33 = -2
        v35 = iconst.i32 0x7fff_fffd
        v36 = icmp ult v34, v35  ; v35 = 0x7fff_fffd
        brif v36, block13, block14

    block13:
        v37 = iconst.i32 -1
        v38 = iadd.i32 v32, v37  ; v37 = -1
        store notrap aligned v38, v27
        jump block16

    block14:
        brif.i32 v32, block15, block16

    block15 cold:
        call fn7(v0, v27)
        jump block16

    block16:
        v39 = iconst.i64 1
        v40 = symbol_value.i64 gv2
        v41 = load.i64 notrap aligned v40
        v42 = call fn8(v0, v41)
        v43 = load.i64 notrap aligned v0+32
        brif v43, block17, block19

    block17 cold:
        v44 = func_addr.i64 fn0
        v45 = iconst.i64 10
        v46 = call fn6(v0, v44, v45)  ; v45 = 10
        jump block18

    block18 cold:
        jump block12

    block19:
        v47 = iconst.i64 1
        return v47  ; v47 = 1

    block12 cold:
        v48 = iconst.i64 1
        return v48  ; v48 = 1
    }
    ");
}

#[test]
fn two_blocking_functions_of_one_c_signature_define_one_bridge() {
    let text = "\
cfn \"M.one\" symbol \"c_one\" blocking link [] (i64) -> i64
cfn \"M.two\" symbol \"c_two\" blocking link [] (i64) -> i64
cfn \"M.three\" symbol \"c_three\" blocking link [] (f64) -> i64
entry entry$main
fn entry$main() -> unit {
  let a.0: int = extern submit M.one(1)
  let b.1: int = extern submit M.two(2)
  let c.2: int = extern submit M.three(3.0)
  return ()
}
";
    let listing = listing(text);
    let bridges: Vec<&str> = listing
        .clif
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| name.starts_with("eml$bridge$"))
        .collect();
    assert_eq!(bridges, ["eml$bridge$i$i", "eml$bridge$f$i"]);
    // objectは橋渡しを1つずつ、`Local`の関数として定義する
    let file = object::File::parse(&*listing.object.bytes).expect("the object parses");
    let mut defined: Vec<String> = file
        .symbols()
        .filter(|symbol| !symbol.is_undefined())
        .filter_map(|symbol| {
            let name = eml_native::names::name(&symbol_name(&file, &symbol))?;
            name.starts_with("eml$bridge$").then(|| {
                assert_eq!(symbol.kind(), SymbolKind::Text, "{name}");
                assert_eq!(symbol.scope(), SymbolScope::Compilation, "{name}");
                name
            })
        })
        .collect();
    defined.sort();
    assert_eq!(defined, ["eml$bridge$f$i", "eml$bridge$i$i"]);
    // 同じ署名の2つの行は、同じ橋渡しを指す
    let walked = walk(&listed(text));
    let rows: Vec<&str> = walked
        .lines()
        .filter(|line| line.starts_with("CRow.call.bridge"))
        .collect();
    assert_eq!(
        rows,
        [
            "CRow.call.bridge[0] -> eml$bridge$i$i+0",
            "CRow.call.bridge[1] -> eml$bridge$i$i+0",
            "CRow.call.bridge[2] -> eml$bridge$f$i+0",
        ]
    );
}

/// caseのない`switch`はscrutineeを読まずに`default`へ進むので、どの値でも下ろせる (docs/spec/lir.mdの「ブロックの列」)。
#[test]
fn a_switch_without_cases_takes_any_scrutinee() {
    for scrutinee in ["()", "1.5", "&g", "3", "#1", "x.0"] {
        let text = format!(
            "entry entry$main\nfn entry$main() -> unit {{\n  return ()\n}}\nfn g(x.0: tobj) -> tobj {{\n  switch {scrutinee} {{ _ -> b1 }}\nb1:\n  return x.0\n}}\n"
        );
        eml_aot::object(&program(&text)).unwrap_or_else(|error| panic!("{scrutinee}: {error:?}"));
    }
}
