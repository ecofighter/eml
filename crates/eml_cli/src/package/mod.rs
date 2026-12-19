//! パッケージを探して読む (docs/spec/modules.mdの「パッケージ」「manifest」「manifestの探し方」「パスの扱い」
//! 「ライブラリの検査」)。ディレクトリとmanifestを見るのはこのモジュールで、読み込みの段 (`eml_hir`) はディレクトリを
//! 見ない (docs/spec/modules.mdの「モジュール」)。

mod discover;
mod graph;
mod manifest;
mod paths;

use std::fmt;

pub use discover::{Entry, ManifestArg, Project, entry_name, for_entry, for_manifest};
pub use manifest::{DepEntry, MANIFEST, Manifest};

/// パッケージを読むときの、利用者への誤り。`Diagnostic`にはせず、CLIが`error: `を前に付けた行にして終了コード2で
/// 終わる。文は表示するパスだけを使い、OSの誤りの文はファイルを読めないときにだけ入る。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    message: String,
}

impl Error {
    fn new(message: String) -> Error {
        Error { message }
    }

    /// 書いたパスの要素`written`が、ディスクの上の名前`actual`と大文字と小文字で違う。`place`は書いた所である。
    fn case(place: &str, written: &str, actual: &str) -> Error {
        Error::new(format!(
            "{place}: `{written}` does not match `{actual}` on disk; paths match the case of file names exactly"
        ))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}
