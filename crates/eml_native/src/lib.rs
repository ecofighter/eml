//! ネイティブのコード生成器である。LIRからCraneliftで機械語を作り、JITのホストで動かす。Craneliftのフラグを作る
//! 唯一の関数、シグネチャ、thunk、Cの関数の橋渡しもここにある (docs/spec/native.mdの「`eml_enter`」)。Cのライブラリと
//! 記号の解決は`eml_clink`の仕事で、ここには入らない (docs/implementation/architecture.mdの「crate の依存関係」)。

#![deny(unsafe_code)]

pub mod abi;
pub mod bridge;
mod bridges;
mod image;
mod jit;
mod lower;
mod mem;
mod origins;
mod session;
pub mod thunk;
#[cfg(test)]
mod trust;
mod walk;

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
