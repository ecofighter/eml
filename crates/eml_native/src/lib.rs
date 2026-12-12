//! ネイティブのコード生成器である。LIRをCraneliftで、ホストの渡す`Module`に下ろす。Craneliftのフラグを作る唯一の
//! 関数、シグネチャ、thunk、Cの関数の橋渡しもここにある (docs/spec/native.mdの「`eml_enter`」)。コードを動かすのは
//! ホストの仕事で、JITのホストは`eml_jit`である。Cのライブラリと記号の解決は`eml_clink`の仕事で、ここには入らない
//! (docs/implementation/architecture.mdの「crateの依存関係」)。`unsafe`を持たない (docs/spec/lir.mdの「エンジンの約束」)。

#![forbid(unsafe_code)]

pub mod abi;
pub mod bridge;
mod image;
mod lower;
mod mem;
mod origins;
pub mod thunk;

pub use image::{Readback, Site, Text, Value, Written};
pub use lower::{
    Defined, Failure, Lowered, Lowering, State, check, lower_thunk, names, params, program, rets,
    rows,
};
pub use origins::{
    Callee, FnOrigins, Frame, Malformed, OriginTable, Origins, OriginsBuilder, Point, Position,
    Role, Source, SourceKind, SourceSpan,
};
