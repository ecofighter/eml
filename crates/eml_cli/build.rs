//! `eml`のプロセスの最初のスレッドのスタックをリンクで決める。`eml.exe`は8 MiBを予約する。フロントエンドは最初の
//! スレッドで動き、そのスレッドはVMのrunの間メインのworkerなので、フロントエンドをほかのスレッドへ移さない。macOSの
//! `eml`は64 MiBを持つ。macOSではネイティブのrunも最初のスレッドに残り、メインのworkerの固定したタスクはそのスタックの
//! 上で動く (docs/implementation/architecture.mdの「CLI と lib API」)。1つのバイナリだけにリンクの
//! 引数を渡せるのはbuild scriptの`cargo:rustc-link-arg-bin=eml`だけで、`RUSTFLAGS`に書くとテストのバイナリを含む
//! すべてのバイナリに効く。CIのASanとTSanのjobも`RUSTFLAGS`を設定するので、cargoの設定の`[target]`のrustflagsは
//! 置き換わる。

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_FEATURE_RUN").is_none() {
        return;
    }
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc");
    let macos = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "macos");
    if msvc {
        println!("cargo:rustc-link-arg-bin=eml=/STACK:8388608");
    } else if macos {
        // ld64の`-stack_size`は16進の値を取る。0x4000000は64 MiBである
        println!("cargo:rustc-link-arg-bin=eml=-Wl,-stack_size,0x4000000");
    }
}
