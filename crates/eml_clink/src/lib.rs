//! 利用者のCの関数をつなぐ (docs/spec/native.mdの「Cの関数の呼び出し」)。`CSignature`ごとの橋渡しの関数を
//! Craneliftで作り、記号をプログラムのすべての`link`を合わせた並び (`library_order`) から解決して、
//! `eml_cabi::Linked`を返す。呼び手はプログラムを読み込む前につなぎ、結果の値だけを実行系に渡す。ネイティブのコード生成器 (`eml_native`) とは別のcrateで、
//! Craneliftのフラグも自分で作る (docs/implementation/architecture.mdの「`eml_clink`の内部」)。

#![deny(unsafe_code)]

mod bridge;
mod error;
mod library;
mod linker;
mod signature;
#[cfg(test)]
mod trust;

pub use bridge::Bridges;
pub use eml_cabi::Linked;
pub use error::LinkError;
pub use library::{candidates, running_os};
pub use linker::{Linker, SessionSymbols, library_order, link_overrides};
pub use signature::c_signature;
