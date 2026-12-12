//! JITのホストのISAとmoduleのbuilder (docs/spec/native.mdの「`eml_enter`」)。フラグは`eml_native::abi::isa`が組み、
//! ここはCPUをこのプロセスから取って、領域を置く。

use cranelift_codegen::isa::OwnedTargetIsa;
use cranelift_jit::{ArenaMemoryProvider, JITBuilder};
use cranelift_module::default_libcall_names;
use eml_native::abi::{Imports, isa};

/// 1つのJITのmoduleのコードとデータをすべて置く領域の大きさ。aarch64の`bl`の届く範囲なので、moduleの中の呼び出しに
/// veneerは要らない。Windowsは予約の全体をコミットするので、これより大きくしない (docs/spec/native.mdの「`eml_enter`」)。
pub const JIT_REGION_BYTES: usize = 128 << 20;

/// emlのコードのJITのmoduleのbuilder。`host_isa`のISAと、`JIT_REGION_BYTES`の予約した領域1つを持つ。2つをここで
/// 一緒に作るので、`is_pic=false`のPC相対の参照は領域の中に収まる。機械のISAがないときと、予約が失敗したときは誤りを返す。
pub fn jit_builder() -> std::io::Result<JITBuilder> {
    let isa = host_isa().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "Cranelift does not support this machine",
        )
    })?;
    let region =
        ArenaMemoryProvider::new_with_size(JIT_REGION_BYTES).map_err(std::io::Error::other)?;
    let mut builder = JITBuilder::with_isa(isa, default_libcall_names());
    builder.memory_provider(Box::new(region));
    Ok(builder)
}

/// このプロセスのCPUの、JITのホストのISA。機械がCraneliftの対応する対象でなければ`None`である。
pub fn host_isa() -> Option<OwnedTargetIsa> {
    isa(cranelift_native::builder().ok()?, Imports::Absolute).ok()
}
