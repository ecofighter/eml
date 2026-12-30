//! 結合テストは、リンクと初回の起動の時間を抑えるため1つのバイナリにまとめる。ここで宣言しないファイルは流れない
//! (docs/implementation/testing.md の「crate の中の置き方」)。

mod common;

mod r#async;
mod boxing;
mod c_functions;
mod canonical;
mod census;
mod contract;
mod evidence;
mod externs;
mod instances;
mod local_functions;
mod lowering;
mod optimize;
mod origins;
mod perceus;
mod reads;
mod session;
mod text;
mod translate;
mod verify;
