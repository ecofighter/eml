//! パッケージを探して読む (docs/spec/modules.mdの「パッケージ」「manifest」「manifestの探し方」「パスの扱い」
//! 「ライブラリの検査」)。ディレクトリとmanifestを見るのはこのモジュールで、読み込みの段 (`eml_hir`) はディレクトリを
//! 見ない (docs/spec/modules.mdの「モジュール」)。

mod discover;
mod graph;
mod manifest;
mod paths;

use std::fmt;

use eml_hir::{ModulePath, PackageId};

pub use discover::{Entry, ManifestArg, Project, entry_name, for_entry, for_manifest};
pub use manifest::{DepEntry, MANIFEST, Manifest};

/// ソースに問う鍵。(パッケージの番号、モジュールのパス)の順に並ぶ。`ModulePath`の順は
/// docs/spec/modules.mdの「モジュール」のモジュールのパスの順である。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key {
    pub package: PackageId,
    pub path: ModulePath,
}

/// パッケージを読むときの、利用者への誤り。`Diagnostic`にはせず、CLIが`error: `を前に付けた行にして終了コード2で
/// 終わる。文は表示するパスだけを使い、OSの誤りの文はファイルを読めないときにだけ入る。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    message: String,
    /// 1つのファイルの形を勧める助けを付けるか。付けるなら、どこで`--manifest none`を渡すか。
    hint: Hint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hint {
    None,
    /// 今のコマンドに`--manifest none`を渡す。
    Command,
    /// REPLを`--manifest none`で始め直す。`--manifest`は起動時に決まり、`:load`では変えられないためである
    /// (docs/spec/repl.mdの「ファイルの読み込み」)。
    Repl,
}

impl Error {
    fn new(message: String) -> Error {
        Error {
            message,
            hint: Hint::None,
        }
    }

    /// エントリがパッケージのターゲットでない。文の後に、1つのファイルの形を勧める助けを付ける。
    fn not_an_entry(message: String) -> Error {
        Error {
            message,
            hint: Hint::Command,
        }
    }

    /// REPLの`:load`と`:reload`の誤りにする。1つのファイルの形の助けは、REPLを始め直すことを勧める。
    pub fn in_repl(self) -> Error {
        let hint = match self.hint {
            Hint::Command => Hint::Repl,
            hint => hint,
        };
        Error { hint, ..self }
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
        f.write_str(&self.message)?;
        match self.hint {
            Hint::None => Ok(()),
            Hint::Command => f.write_str("; pass `--manifest none` to use it as a single file"),
            Hint::Repl => {
                f.write_str("; start `eml repl` with `--manifest none` to load it as a single file")
            }
        }
    }
}

impl std::error::Error for Error {}
