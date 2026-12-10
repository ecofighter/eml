//! 結合テストは、リンクと初回の起動の時間を抑えるため1つのバイナリにまとめる。ここで宣言しないファイルは流れない
//! (docs/implementation/testing.md の「crate の中の置き方」)。

#[cfg(feature = "run")]
mod hosts;
#[cfg(all(feature = "run", eml_prof))]
mod sampled;
mod support;
