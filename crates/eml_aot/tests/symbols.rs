//! objectの記号。名前で定義するデータの物は`eml_app`だけで、ほかの物は名前を持たない。objectが名指すmoduleの外の記号は、
//! 呼ぶエントリ、ABIの印、宣言したCの記号と、Craneliftのlibcallの名前だけである。何もexportせず、リンカへの指示も
//! 持たない (docs/spec/native.mdの「AOTのobject」)。
use std::collections::BTreeSet;

use cranelift_codegen::ir::LibCall;
use cranelift_module::default_libcall_names;
use object::{Object, ObjectSection, ObjectSymbol, SectionKind, SymbolKind, SymbolScope};

use crate::common::{SHAPES, program, symbol_name, wide};

/// `text`のobjectの記号を確かめ、objectが定義しない記号を返す。`hashed`は、ハッシュの形の記号の数である。
fn undefined(text: &str, hashed_names: usize) -> String {
    let trusted = program(text);
    let bytes = eml_aot::object(&trusted)
        .unwrap_or_else(|error| panic!("{error:?}"))
        .bytes;
    let file = object::File::parse(&*bytes).expect("the object parses");
    let mut undefined = BTreeSet::new();
    let mut hashed = 0;
    for symbol in file.symbols() {
        let name = symbol_name(&file, &symbol);
        if symbol.is_undefined() {
            undefined.insert(name);
            continue;
        }
        if matches!(symbol.kind(), SymbolKind::Section | SymbolKind::File) {
            continue;
        }
        // 何もexportしない。LIRの関数と`eml_app`はimageの中だけで見え、ほかは局所の記号である
        assert_ne!(symbol.scope(), SymbolScope::Dynamic, "{name} is exported");
        if name == eml_native::names::APP {
            assert_eq!(symbol.kind(), SymbolKind::Data, "{name}");
            assert_eq!(symbol.scope(), SymbolScope::Linkage, "{name} is not hidden");
            continue;
        }
        match name.strip_prefix("eml$") {
            Some(rest) => {
                assert_eq!(symbol.kind(), SymbolKind::Text, "{name} is not a function");
                // 記号は1対1の形で名前に戻るか、ハッシュの形である
                match rest.starts_with("$$") {
                    true => hashed += 1,
                    false => assert!(eml_native::names::name(&name).is_some(), "{name}"),
                }
            }
            // ほかの定義はどれも、名前のないデータの物の、Craneliftが付ける局所の記号である
            None => {
                assert_eq!(symbol.kind(), SymbolKind::Data, "{name}");
                assert!(name.starts_with(".Ldata"), "{name} is a named data object");
                assert_eq!(symbol.scope(), SymbolScope::Compilation, "{name}");
            }
        }
    }
    assert_eq!(
        hashed, hashed_names,
        "the long names take the hashed symbol"
    );
    assert!(
        file.symbols().any(
            |symbol| symbol_name(&file, &symbol) == eml_native::names::APP
                && !symbol.is_undefined()
        ),
        "eml_app is defined"
    );
    for section in file.sections() {
        let name = section.name().unwrap_or_default();
        assert_ne!(section.kind(), SectionKind::Linker, "{name}");
        assert!(
            ![".drectve", ".linker-options", ".deplibs"].contains(&name),
            "{name} is a linker directive"
        );
    }
    // 呼ぶエントリは監査でない行のもの、Cの記号は宣言とdtorのもの、ほかはABIの印とlibcallである
    let entries: BTreeSet<&str> = eml_runtime::entries::<eml_runtime::mode::Fast>()
        .filter(|entry| !entry.symbol.starts_with("eml_rt_audit_"))
        .map(|entry| entry.symbol)
        .collect();
    let c: BTreeSet<&str> = trusted
        .c_functions
        .iter()
        .map(|function| function.symbol.as_str())
        .chain(
            trusted
                .c_handles
                .iter()
                .filter_map(|handle| handle.dtor.as_deref()),
        )
        .collect();
    let libcalls: BTreeSet<String> = LibCall::all_libcalls()
        .iter()
        .map(|&libcall| default_libcall_names()(libcall))
        .collect();
    for name in &undefined {
        assert!(
            entries.contains(name.as_str())
                || name == eml_runtime::abi::SYMBOL
                || c.contains(name.as_str())
                || libcalls.contains(name),
            "{name} is not an entry, the mark, a C symbol or a libcall"
        );
    }
    assert!(undefined.contains(eml_runtime::abi::SYMBOL));
    for name in &c {
        assert!(undefined.contains(*name), "{name} is not named");
    }
    let undefined: Vec<String> = undefined
        .into_iter()
        .map(|name| name.replace(eml_runtime::abi::ID, "<ID>"))
        .collect();
    undefined.join("\n")
}

#[test]
fn the_object_names_only_the_runtime_its_c_symbols_and_eml_app() {
    // libcallの名前は今は1つもない
    insta::assert_snapshot!(undefined(&wide(), 1), @"
    c_add
    c_close
    c_make
    c_open
    eml_abi_<ID>
    eml_rt_decref
    eml_rt_decref_slow
    eml_rt_failed
    eml_rt_flush
    eml_rt_misplaced_yield
    eml_rt_pap
    eml_rt_safepoint
    eml_x_Println
    eml_x_c_handle_new
    eml_x_c_submit
    ");
}

/// 浮動小数点の定数、関数の値、部分適用、`par`、アトミックな加算も、libcallの名前を持ち込まない。
#[test]
fn the_shapes_name_no_libcall() {
    insta::assert_snapshot!(undefined(SHAPES, 0), @"
    eml_abi_<ID>
    eml_rt_alloc_data
    eml_rt_decref
    eml_rt_decref_slow
    eml_rt_dup_slow
    eml_rt_failed
    eml_rt_fork
    eml_rt_free_block
    eml_rt_is_last
    eml_rt_join
    eml_rt_left
    eml_rt_pap
    eml_rt_safepoint
    ");
}

/// 合うcaseも`default`もない`switch`は、どの形でもエントリ`eml_rt_no_case`を呼ぶ。caseがすべてのコンストラクタを持つ
/// タグの`switch`だけはtrapで止まり、エントリを名指さない(docs/spec/native.mdの「関数の形」)。
#[test]
fn a_switch_without_a_case_for_its_value_calls_the_stop_entry() {
    let names = |param: &str, switch: &str| {
        let text = format!(
            "layout C {{ A, B, D }}\nlayout E {{ X, Y }}\nentry f\nfn f({param}) -> int {{\n  {switch}\nb1:\n  return 1\nb2:\n  return 2\n}}\n"
        );
        undefined(&text, 0)
            .lines()
            .any(|name| name == "eml_rt_no_case")
    };
    for (param, switch) in [
        ("n.0: int", "switch n.0 { 0 | 1 -> b1, 3 -> b2 }"),
        (
            "borrowed s.0: obj",
            "switch s.0 { \"a\" | \"b\" -> b1, \"c\" -> b2 }",
        ),
        ("c.0: enum", "switch c.0 C { #0 -> b1, #1 -> b2 }"),
        ("n.0: int", "switch 5 { 0 | 1 -> b1, 3 -> b2 }"),
    ] {
        assert!(names(param, switch), "{switch}");
    }
    assert!(!names("c.0: enum", "switch c.0 E { #0 -> b1, #1 -> b2 }"));
    assert!(!names(
        "c.0: enum",
        "switch c.0 C { #0 | #2 -> b1, #1 -> b2 }"
    ));
}
