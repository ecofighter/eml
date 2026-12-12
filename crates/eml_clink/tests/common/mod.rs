//! テストの記述と、Cの関数として呼ぶRustの関数。

use eml_extern::{CFunction, CLibrary, CLink, CParam, CRet, Os};

pub fn function(
    name: &str,
    symbol: &str,
    links: Vec<CLink>,
    params: Vec<CParam>,
    ret: CRet,
) -> CFunction {
    CFunction::new(
        name.to_owned(),
        symbol.to_owned(),
        links,
        false,
        false,
        params,
        ret,
    )
}

/// 動いているOSのCの標準ライブラリ。何も入れずにどのCIの機械にもある。
pub fn c_library() -> CLink {
    let (os, name) = if cfg!(target_os = "linux") {
        (Os::Linux, "libc.so.6")
    } else if cfg!(target_os = "macos") {
        (Os::Macos, "libSystem.dylib")
    } else {
        (Os::Windows, "ucrtbase")
    };
    CLink {
        os,
        library: CLibrary::Named(name.to_owned()),
    }
}

/// 解決した`int64_t f(int64_t)`の関数を呼ぶ。
pub fn call_i64(callee: *const (), x: i64) -> i64 {
    // SAFETY: テストは`int64_t f(int64_t)`と宣言した関数の呼ぶ先だけを渡す
    let f = unsafe { std::mem::transmute::<*const (), extern "C" fn(i64) -> i64>(callee) };
    f(x)
}

/// 解決した`double f(double)`の関数を呼ぶ。
pub fn call_f64(callee: *const (), x: f64) -> f64 {
    // SAFETY: テストは`double f(double)`と宣言した関数の呼ぶ先だけを渡す
    let f = unsafe { std::mem::transmute::<*const (), extern "C" fn(f64) -> f64>(callee) };
    f(x)
}

pub extern "C" fn half(x: f64) -> f64 {
    x / 2.0
}
