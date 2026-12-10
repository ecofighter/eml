//! ネイティブのコード生成器である。LIR から Cranelift で機械語を作り、JIT のホストで動かす。Cranelift のフラグを作る
//! 唯一の関数、シグネチャ、thunk もここにある (docs/spec/native.md の「`eml_enter`」)。C の関数をつなぐ道は
//! `eml_clink` の仕事で、ここには入らない (docs/implementation/architecture.md の「crate の依存関係」)。

#![deny(unsafe_code)]

pub mod abi;
mod jit;
mod lower;
mod mem;
mod origins;
mod session;
pub mod thunk;
#[cfg(test)]
mod trust;

pub use eml_runtime::image::Options;
/// この機械でネイティブのコードを走らせられるとき、つまり対象にエントリのstubがあるときに真である
/// (docs/spec/native.mdの「対象」)。
pub const SUPPORTED: bool = eml_runtime::SUPPORTED;
pub use jit::{Arg, LoadError, Loaded, NativeMachine, Symbol, execute, execute_with};
pub use lower::rows;
pub use mem::IoDriver;
pub use origins::{
    Callee, FnOrigins, Frame, Malformed, Origins, Point, Position, Role, Source, SourceKind,
    SourceSpan,
};
pub use session::NativeSession;
