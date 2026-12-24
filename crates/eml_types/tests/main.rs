//! 結合テストは、リンクと初回の起動の時間を抑えるため1つのバイナリにまとめる。ここで宣言しないファイルは流れない
//! (docs/implementation/testing.md の「crate の中の置き方」)。

mod common;

mod check;
mod classes;
mod data;
mod effects;
mod exhaustive;
mod exhaustive_golden;
mod ffi;
mod heap;
mod instantiations;
mod kind_export;
mod kind_values;
mod linearity;
mod lists;
mod masks;
mod modules;
mod records;
mod rows;
mod scaling;
mod strings;
mod tuples;
mod uniform;
mod vars;
mod yields;
