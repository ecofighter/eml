use std::collections::HashMap;

use eml_clink::{
    LinkError, Linker, candidates, check_override_keys, library_order, link_overrides, running_os,
};
use eml_extern::{CHandleId, CHandleType, CInt, CLibrary, CLink, CParam, CRet, Os};

use crate::common::{c_library, call_f64, call_i64, function, half};

const MISSING_LIBRARY: &str = "eml-missing-library";
const MISSING_SYMBOL: &str = "missing_symbol";

fn os() -> Os {
    running_os().unwrap()
}

fn named(os: Os, name: &str) -> CLink {
    CLink {
        os,
        library: CLibrary::Named(name.to_owned()),
    }
}

/// 動いている OS でない OS。その OS の `link` の item は開かない。
fn other_os() -> Os {
    if os() == Os::Linux {
        Os::Windows
    } else {
        Os::Linux
    }
}

/// C の標準ライブラリとは別の、どの CI の機械にもあるライブラリ。
fn second_library() -> CLink {
    named(
        os(),
        match os() {
            Os::Linux => "libm.so.6",
            Os::Macos => "libm.dylib",
            Os::Windows => "kernel32",
        },
    )
}

fn llabs(links: Vec<CLink>) -> eml_extern::CFunction {
    function(
        "Test.llabs",
        "llabs",
        links,
        vec![CParam::Int(CInt::I64)],
        CRet::Int(CInt::I64),
    )
}

fn missing(links: Vec<CLink>) -> eml_extern::CFunction {
    function(
        "Test.missing",
        MISSING_SYMBOL,
        links,
        vec![CParam::NoArg],
        CRet::Void,
    )
}

fn handle(dtor: Option<&str>, links: Vec<CLink>) -> CHandleType {
    CHandleType {
        name: "Test.Handle".to_owned(),
        dtor: dtor.map(str::to_owned),
        links,
    }
}

fn quoted(link: &CLink) -> String {
    format!("\"{}\"", link.library.written())
}

#[test]
fn a_registered_symbol_comes_first() {
    // SAFETY: `half` は `double f(double)` で、下の宣言も `Float -> Float` である
    let mut linker =
        unsafe { Linker::new(Vec::new()).with_symbols(&[("llabs", half as *const ())]) };
    let f = function(
        "Test.llabs",
        "llabs",
        vec![c_library()],
        vec![CParam::Float],
        CRet::Float,
    );
    let linked = linker.link(&[f], &[]).unwrap();
    assert_eq!(linked.callees()[0], half as *const ());
    assert_eq!(call_f64(linked.callees()[0], 9.0), 4.5);
}

#[test]
fn the_c_library_provides_a_symbol() {
    let mut linker = Linker::new(Vec::new());
    let linked = linker.link(&[llabs(vec![c_library()])], &[]).unwrap();
    assert_eq!(call_i64(linked.callees()[0], -5), 5);
}

#[test]
fn the_process_provides_a_symbol() {
    let mut linker = Linker::new(Vec::new());
    let linked = linker.link(&[llabs(Vec::new())], &[]).unwrap();
    assert_eq!(call_i64(linked.callees()[0], -6), 6);
}

#[test]
fn every_symbol_is_searched_in_the_links_of_the_whole_program() {
    let mut linker = Linker::new(Vec::new());
    // 別のOSのitemは開かない
    let elsewhere = named(other_os(), MISSING_LIBRARY);
    let linked = linker
        .link(
            &[llabs(vec![c_library()]), llabs(vec![elsewhere.clone()])],
            &[],
        )
        .unwrap();
    assert_eq!(linked.callees().len(), 2);
    // 名前空間はプログラムに1つなので、同じ記号はどの宣言からも同じ関数になる
    assert_eq!(linked.callees()[0], linked.callees()[1]);
    // 誤りは、プログラムの動いているOSの`link`をすべて、初めて現れた順に挙げる
    let error = linker
        .link(&[llabs(vec![c_library()]), missing(vec![elsewhere])], &[])
        .unwrap_err();
    assert_eq!(
        error,
        LinkError::Symbol {
            symbol: MISSING_SYMBOL.to_owned(),
            library: Some(quoted(&c_library())),
        }
    );
    let error = linker
        .link(
            &[llabs(vec![second_library()]), missing(vec![c_library()])],
            &[handle(None, vec![second_library()])],
        )
        .unwrap_err();
    assert_eq!(
        error,
        LinkError::Symbol {
            symbol: MISSING_SYMBOL.to_owned(),
            library: Some(format!(
                "{}, {}",
                quoted(&second_library()),
                quoted(&c_library())
            )),
        }
    );
}

#[test]
fn the_library_order_is_the_order_of_first_appearance() {
    let link = |os, name: &str| named(os, name);
    let functions = [
        llabs(vec![
            link(Os::Linux, "a"),
            link(Os::Macos, "b"),
            link(Os::Linux, "a"),
        ]),
        missing(vec![link(Os::Linux, "c"), link(Os::Windows, "a")]),
    ];
    let handles = [
        handle(None, vec![link(Os::Linux, "d"), link(Os::Linux, "c")]),
        handle(None, vec![link(Os::Macos, "b"), link(Os::Linux, "b")]),
    ];
    let none = HashMap::new();
    let library = |name: &str| CLibrary::Named(name.to_owned());
    assert_eq!(
        library_order(Os::Linux, &functions, &handles, &none),
        [library("a"), library("c"), library("d"), library("b")]
    );
    assert_eq!(
        library_order(Os::Macos, &functions, &handles, &none),
        [library("b")]
    );
    assert_eq!(library_order(Os::Windows, &[], &handles, &none), []);
    // 上書きは並べる前に当て、上書きした後に同じになったライブラリも1度だけ置く
    let overrides = HashMap::from([
        ("a".to_owned(), "x".to_owned()),
        ("d".to_owned(), "x".to_owned()),
    ]);
    assert_eq!(
        library_order(Os::Linux, &functions, &handles, &overrides),
        [library("x"), library("c"), library("b")]
    );
}

/// REPLでは、Cの記号の名前空間はセッションに1つである。前の入力がつないだ記号は、ライブラリから引いたものでも
/// プロセスの範囲から引いたものでも、後の入力がその記号を持つライブラリを書いても同じアドレスのままになる。glibcでは
/// `copysign`がlibmにもlibcにもあるので、Linuxだけで確かめる。
#[cfg(target_os = "linux")]
#[test]
fn a_session_keeps_the_address_a_symbol_got_first() {
    let libc = named(Os::Linux, "libc.so.6");
    let copysign = |links| {
        function(
            "A.copysign",
            "copysign",
            links,
            vec![CParam::Float, CParam::Float],
            CRet::Float,
        )
    };
    let mut linker = Linker::new(Vec::new());
    let libm = named(Os::Linux, "libm.so.6");
    let address = |linker: &mut Linker, links: Vec<CLink>| {
        linker.link(&[copysign(links)], &[]).unwrap().callees()[0]
    };
    // プロセスの範囲の`copysign`はプロセスが読み込んだ順で決まるので、それと違うアドレスを持つライブラリを後の
    // 入力に書く
    let in_process = address(&mut linker, Vec::new());
    let other = if address(&mut linker, vec![libc.clone()]) == in_process {
        libm.clone()
    } else {
        libc.clone()
    };
    for (earlier, later) in [(vec![libm.clone()], libc.clone()), (Vec::new(), other)] {
        let mut session = eml_clink::SessionSymbols::default();
        let first = linker
            .link_in(&mut session, &[copysign(earlier)], &[])
            .unwrap();
        let later = [llabs(vec![later.clone()]), copysign(vec![later])];
        let second = linker.link_in(&mut session, &later, &[]).unwrap();
        assert_eq!(first.callees()[0], second.callees()[1]);
        // セッションがなければ、同じプログラムは後に書いたライブラリの`copysign`につながる
        let alone = linker.link(&later, &[]).unwrap();
        assert_ne!(first.callees()[0], alone.callees()[1]);
    }
}

/// 同じKEYを2回以上書けば、後に書いたものが効く。
#[test]
fn the_last_override_of_a_key_wins() {
    let pairs = [("m", "first"), ("c", "libc"), ("m", "second")]
        .map(|(key, value)| (key.to_owned(), value.to_owned()));
    assert_eq!(
        link_overrides(pairs),
        HashMap::from([
            ("m".to_owned(), "second".to_owned()),
            ("c".to_owned(), "libc".to_owned()),
        ])
    );
}

#[test]
fn an_override_replaces_the_written_name() {
    let written = "eml-placeholder";
    let mut linker = Linker::new(vec![(
        written.to_owned(),
        c_library().library.written().to_owned(),
    )]);
    let linked = linker
        .link(&[llabs(vec![named(os(), written)])], &[])
        .unwrap();
    assert_eq!(call_i64(linked.callees()[0], -7), 7);
}

#[test]
fn an_override_to_a_missing_library_is_a_library_error() {
    let mut linker = Linker::new(vec![(
        c_library().library.written().to_owned(),
        MISSING_LIBRARY.to_owned(),
    )]);
    let error = linker.link(&[llabs(vec![c_library()])], &[]).unwrap_err();
    assert_eq!(
        error,
        LinkError::Library {
            name: MISSING_LIBRARY.to_owned(),
        }
    );
}

/// `--link`のKEYが正しいのは、プログラムが残したCの宣言(関数かハンドルの型)のどれかの`link`の項目が、そのKEYを
/// 書いたときだけである。宣言のない表では、どのKEYも書き誤りになる。OSの違う項目も数える。
#[test]
fn a_key_counts_only_when_a_kept_declaration_links_it() {
    let pair = |key: &str| vec![(key.to_owned(), "value".to_owned())];
    let functions = [llabs(vec![named(other_os(), "written_by_function")])];
    let handles = [handle(None, vec![named(os(), "written_by_handle")])];
    assert_eq!(
        check_override_keys(&pair("written_by_function"), &functions, &handles),
        Ok(())
    );
    assert_eq!(
        check_override_keys(&pair("written_by_handle"), &functions, &handles),
        Ok(())
    );
    for (key, functions, handles) in [
        ("not_written", &functions[..], &handles[..]),
        ("written_by_function", &[][..], &handles[..]),
        ("written_by_handle", &functions[..], &[][..]),
        ("written_by_function", &[][..], &[][..]),
    ] {
        assert_eq!(
            check_override_keys(&pair(key), functions, handles),
            Err(LinkError::UnknownOverride {
                key: key.to_owned()
            }),
            "{key}"
        );
    }
    // 先に書いた誤りのKEYを報告し、KEYがなければ確かめるものがない
    let pairs = vec![
        ("written_by_function".to_owned(), "a".to_owned()),
        ("second".to_owned(), "b".to_owned()),
        ("third".to_owned(), "c".to_owned()),
    ];
    assert_eq!(
        check_override_keys(&pairs, &functions, &handles),
        Err(LinkError::UnknownOverride {
            key: "second".to_owned()
        })
    );
    assert_eq!(check_override_keys(&[], &[], &[]), Ok(()));
}

#[test]
fn a_missing_library_is_a_link_error() {
    let mut linker = Linker::new(Vec::new());
    // 記号がほかのライブラリにあっても、動いている OS のライブラリはすべて開けなければならない
    let error = linker
        .link(
            &[llabs(vec![c_library(), named(os(), MISSING_LIBRARY)])],
            &[],
        )
        .unwrap_err();
    assert_eq!(
        error,
        LinkError::Library {
            name: MISSING_LIBRARY.to_owned(),
        }
    );
}

#[test]
fn a_missing_symbol_names_the_libraries() {
    let mut linker = Linker::new(Vec::new());
    let error = linker
        .link(&[missing(vec![c_library(), second_library()])], &[])
        .unwrap_err();
    assert_eq!(
        error,
        LinkError::Symbol {
            symbol: MISSING_SYMBOL.to_owned(),
            library: Some(format!(
                "{}, {}",
                quoted(&c_library()),
                quoted(&second_library())
            )),
        }
    );
}

#[test]
fn a_missing_symbol_without_libraries_names_none() {
    let mut linker = Linker::new(Vec::new());
    let error = linker.link(&[missing(Vec::new())], &[]).unwrap_err();
    assert_eq!(
        error,
        LinkError::Symbol {
            symbol: MISSING_SYMBOL.to_owned(),
            library: None,
        }
    );
}

extern "C" fn test_dtor(_: *mut core::ffi::c_void) {}

#[test]
fn a_dtor_resolves_like_a_function() {
    // SAFETY: `test_dtor` は `void f(void*)` で、dtor としてだけ引く
    let mut linker =
        unsafe { Linker::new(Vec::new()).with_symbols(&[("test_dtor", test_dtor as *const ())]) };
    let handles = [
        handle(Some("test_dtor"), Vec::new()),
        handle(None, vec![c_library()]),
        handle(Some("free"), vec![c_library()]),
    ];
    let linked = linker.link(&[], &handles).unwrap();
    assert!(linked.callees().is_empty());
    assert_eq!(
        linked.dtors()[0].map(|dtor| dtor as usize),
        Some(test_dtor as *const () as usize)
    );
    assert!(linked.dtors()[1].is_none());
    assert!(linked.dtors()[2].is_some());
    // 関数とハンドルを一緒につなぐと、それぞれの表に並びをそろえる
    let f = function(
        "Test.make",
        "llabs",
        vec![c_library()],
        vec![CParam::Int(CInt::I64)],
        CRet::Handle(CHandleId(0)),
    );
    let linked = linker.link(&[f], &handles[..1]).unwrap();
    assert_eq!((linked.callees().len(), linked.dtors().len()), (1, 1));
}

#[test]
fn a_missing_dtor_is_a_symbol_error() {
    let mut linker = Linker::new(Vec::new());
    let error = linker
        .link(&[], &[handle(Some(MISSING_SYMBOL), vec![c_library()])])
        .unwrap_err();
    assert_eq!(
        error,
        LinkError::Symbol {
            symbol: MISSING_SYMBOL.to_owned(),
            library: Some(quoted(&c_library())),
        }
    );
}

#[test]
fn names_are_adorned_per_os() {
    let name = |s: &str| CLibrary::Named(s.to_owned());
    assert_eq!(candidates(Os::Linux, &name("m")), ["libm.so"]);
    assert_eq!(candidates(Os::Macos, &name("m")), ["libm.dylib"]);
    assert_eq!(candidates(Os::Windows, &name("m")), ["m.dll"]);
    for written in ["libc.so.6", "lib/x", "C:\\x", "./y"] {
        for os in [Os::Linux, Os::Macos, Os::Windows] {
            assert_eq!(candidates(os, &name(written)), [written]);
        }
    }
}

#[test]
fn a_framework_tries_the_system_folder_first() {
    assert_eq!(
        candidates(Os::Macos, &CLibrary::Framework("Accelerate".to_owned())),
        [
            "/System/Library/Frameworks/Accelerate.framework/Accelerate",
            "/Library/Frameworks/Accelerate.framework/Accelerate",
        ]
    );
}

#[test]
fn link_error_texts() {
    let texts = [
        LinkError::Library {
            name: "blas".to_owned(),
        },
        LinkError::Symbol {
            symbol: "f".to_owned(),
            library: None,
        },
        LinkError::Symbol {
            symbol: "f".to_owned(),
            library: Some("\"a\", \"b\"".to_owned()),
        },
        LinkError::UnknownOverride {
            key: "blas".to_owned(),
        },
        LinkError::Unsupported {
            reason: "no JIT".to_owned(),
        },
    ]
    .map(|error| error.to_string());
    assert_eq!(
        texts,
        [
            "library \"blas\" was not found",
            "symbol \"f\" was not found",
            "symbol \"f\" was not found in \"a\", \"b\"",
            "--link names no library \"blas\" linked by a C declaration the compiled program keeps",
            "C functions cannot be called on this machine: no JIT",
        ]
    );
}

#[test]
fn the_linker_is_send() {
    fn assert_send<T: Send>() {}
    assert_send::<Linker>();
}

#[cfg(target_os = "macos")]
#[test]
fn accelerate_loads_as_a_framework() {
    let accelerate = CLink {
        os: Os::Macos,
        library: CLibrary::Framework("Accelerate".to_owned()),
    };
    let ddot = function(
        "Test.ddot",
        "cblas_ddot",
        vec![accelerate],
        vec![
            CParam::Int(CInt::I32),
            CParam::UnboxedArray,
            CParam::Int(CInt::I32),
            CParam::UnboxedArray,
            CParam::Int(CInt::I32),
        ],
        CRet::Float,
    );
    let linked = Linker::new(Vec::new()).link(&[ddot], &[]).unwrap();
    let x = [1.0f64, 2.0, 3.0];
    let y = [4.0f64, 5.0, 6.0];
    // SAFETY: `cblas_ddot`は`double f(int, const double *, int, const double *, int)`で、上の宣言もそうである
    let ddot = unsafe {
        std::mem::transmute::<*const (), extern "C" fn(i32, *const f64, i32, *const f64, i32) -> f64>(
            linked.callees()[0],
        )
    };
    assert_eq!(ddot(3, x.as_ptr(), 1, y.as_ptr(), 1), 32.0);
}
