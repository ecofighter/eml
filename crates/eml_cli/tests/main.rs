//! 結合テストは、リンクと初回の起動の時間を抑えるため1つのバイナリにまとめる。ここで宣言しないファイルは流れない
//! (docs/implementation/testing.md の「crate の中の置き方」)。

mod common;

mod aot;
mod api;
mod bench;
mod build;
mod citations;
mod cli;
mod depth;
mod determinism;
mod front;
mod front_corpus;
mod lines;
mod masks;
mod origins;
mod packages;
mod pretty;
#[cfg(feature = "run")]
mod prof;
mod region_helps;
mod region_order;
mod repl;
mod runner;
mod scaling;
mod seam;
mod spawns;
mod std_invariants;
mod surface;
mod terminal;
#[cfg(feature = "tls")]
mod tls;
mod ui;
mod unoptimized;
