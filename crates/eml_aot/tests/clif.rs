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
fn entry$main() -> unit {
  let a.0: int = extern M.add(2)
  let h.1: obj lin = extern M.make(a.0) @\"main.em\":2:3
  let u.2: unit = drop h.1
  let s.3: obj = const \"hello\"
  let u.4: unit = extern Prelude.println(s.3)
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
        sig2 = (i64) -> i64 c
        sig3 = (i64) -> i64 c
        sig4 = (i64, i64, i64, i64) -> i64 c
        sig5 = (i64, i64, i64) -> i64 tail
        sig6 = (i64, i64) c
        sig7 = (i64, i64) -> i64 c
        fn0 = colocated %f:entry$main sig0
        fn1 = colocated %eml_rt_safepoint sig1
        fn2 = colocated %c_add sig2
        fn3 = colocated %c_make sig3
        fn4 = colocated %eml_x_c_handle_new sig4
        fn5 = colocated %eml$raise sig5
        fn6 = colocated %eml_rt_decref_slow sig6
        fn7 = colocated %eml_x_Println sig7

    block0(v0: i64):
        v1 = load.i64 notrap aligned v0+40
        v2 = load.i32 notrap aligned v1
        v3 = iconst.i32 0
        v4 = icmp ne v2, v3  ; v3 = 0
        v5 = get_stack_pointer.i64 
        v6 = load.i64 notrap aligned v0+48
        v7 = icmp ult v5, v6
        v8 = bor v4, v7
        brif v8, block1, block2

    block1 cold:
        v9 = func_addr.i64 fn0
        call fn1(v0, v9)
        jump block2

    block2:
        v10 = iconst.i64 2
        v11 = call fn2(v10)  ; v10 = 2
        v12 = call fn3(v11)
        v13 = symbol_value.i64 gv0
        v14 = load.i64 notrap aligned v13
        v15 = symbol_value.i64 gv1
        v16 = load.i64 notrap aligned v15
        v17 = call fn4(v0, v14, v16, v12)
        v18 = load.i64 notrap aligned v0+32
        brif v18, block4, block5

    block4 cold:
        v19 = func_addr.i64 fn0
        v20 = iconst.i64 2
        v21 = call fn5(v0, v19, v20)  ; v20 = 2
        jump block3

    block3 cold:
        v22 = iconst.i64 1
        return v22  ; v22 = 1

    block5:
        v23 = load.i32 notrap aligned v17
        v24 = iconst.i32 -2
        v25 = iadd v23, v24  ; v24 = -2
        v26 = iconst.i32 0x7fff_fffd
        v27 = icmp ult v25, v26  ; v26 = 0x7fff_fffd
        brif v27, block6, block7

    block6:
        v28 = iconst.i32 -1
        v29 = iadd.i32 v23, v28  ; v28 = -1
        store notrap aligned v29, v17
        jump block9

    block7:
        brif.i32 v23, block8, block9

    block8 cold:
        call fn6(v0, v17)
        jump block9

    block9:
        v30 = iconst.i64 1
        v31 = symbol_value.i64 gv2
        v32 = load.i64 notrap aligned v31
        v33 = call fn7(v0, v32)
        v34 = load.i64 notrap aligned v0+32
        brif v34, block10, block12

    block10 cold:
        v35 = func_addr.i64 fn0
        v36 = iconst.i64 10
        v37 = call fn5(v0, v35, v36)  ; v36 = 10
        jump block11

    block11 cold:
        v38 = iconst.i64 1
        return v38  ; v38 = 1

    block12:
        return v33
    }
    ");
}

#[test]
fn two_blocking_functions_of_one_c_signature_define_one_bridge() {
    let text = "\
cfn \"M.one\" symbol \"c_one\" blocking link [] (i64) -> i64
cfn \"M.two\" symbol \"c_two\" blocking link [] (i64) -> i64
cfn \"M.three\" symbol \"c_three\" blocking link [] (f64) -> i64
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
