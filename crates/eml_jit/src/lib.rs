//! JITのホストである。`eml_native`がLIRを下ろしたコードをこのプロセスに置いて動かす。`NativeMachine`、
//! `NativeSession`、`execute`がその入口で、どれも`&Trusted`を取る (docs/spec/lir.mdの「エンジンの約束」)。
//! `unsafe`を書いてよいファイルは`trust.rs`の一覧が固定する (docs/implementation/architecture.mdの「`eml_jit`の内部」)。

#![deny(unsafe_code)]

mod bridges;
mod isa;
mod jit;
mod session;
mod trace;
#[cfg(test)]
mod trust;
mod walk;

pub use eml_runtime::image::Options;
pub use isa::{JIT_REGION_BYTES, host_isa, jit_builder};
pub use jit::{Arg, LoadError, Loaded, NativeMachine, Symbol, execute, execute_with};
pub use session::NativeSession;

/// この機械でネイティブのコードを走らせられるとき、つまり対象にエントリのstubがあるときに真である
/// (docs/spec/native.mdの「対象」)。
pub const SUPPORTED: bool = eml_runtime::SUPPORTED;
