//! 利用者のCの関数をつなぐ (docs/spec/native.mdの「Cの関数の呼び出し」)。記号をプログラムのすべての`link`を
//! 合わせた並び (`library_order`) から解決して、`eml_cabi::Linked`を返す。呼び手はプログラムを読み込む前につなぎ、
//! 結果の値だけを実行系に渡す。コードは作らない。橋渡しの関数はコード生成器 (`eml_native`) が作る
//! (docs/implementation/architecture.mdの「`eml_clink`の内部」)。

#![deny(unsafe_code)]

mod error;
mod library;
mod linker;
#[cfg(test)]
mod trust;

pub use eml_cabi::Linked;
// `library_order`のシグネチャの型。AOTのリンク (`eml_cli::build`) は、これで`link`の項目を引数にする
pub use eml_extern::{CFunction, CHandleType, CLibrary, Os};
pub use error::LinkError;
pub use library::{candidates, running_os};
pub use linker::{Linker, SessionSymbols, check_override_keys, library_order, link_overrides};
