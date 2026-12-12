unsafe extern "C" {
    static eml_app: eml_runtime::image::App;
}

/// 組んだアプリのCの`main`。`eml build`のobjectが定める`eml_app`を、`process::start`に渡すだけである
/// (docs/spec/native.mdの「アプリの始まり」と「実行系のライブラリ」)。
///
/// # Safety
/// Cのruntimeだけが、プロセスで1回、最初のスレッドで、自分の`argc`と`argv`を渡して呼ぶ。リンクした`eml_app`は、
/// この実行系のABIのために`eml build`が書いたobjectのものである。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn main(
    argc: core::ffi::c_int,
    argv: *const *const core::ffi::c_char,
) -> core::ffi::c_int {
    // SAFETY: docs/spec/native.mdの「アプリの始まり」のリンクの約束。objectは`eml build`がこの実行系のABIのために
    // 書いたもので (リンカが`eml_abi_<ID>`を解決した)、Cのruntimeが`main`を最初のスレッドで1回、自分の`argc`と
    // `argv`で呼ぶ
    unsafe { eml_runtime::process::start(&eml_app, argc, argv) }
}
