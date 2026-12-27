//! 結合テストは、リンクと初回の起動の時間を抑えるため1つのバイナリにまとめる。ここで宣言しないファイルは流れない
//! (docs/implementation/testing.md の「crate の中の置き方」)。

mod common;

mod borrow;
mod boxing;
mod contract;
mod dispatch;
mod flatten;
mod origins;
mod perceus;
mod reuse;
mod shape;
mod text;
mod trusted;
mod unwind;
mod verify;
