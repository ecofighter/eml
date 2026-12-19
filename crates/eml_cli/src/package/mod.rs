//! パッケージのmanifestを読む (docs/spec/modules.mdの「manifest」)。ディレクトリとmanifestを見るのはこのモジュールで、
//! 読み込みの段 (`eml_hir`) はディレクトリを見ない (docs/spec/modules.mdの「モジュール」)。

mod manifest;

use std::fmt;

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
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}
