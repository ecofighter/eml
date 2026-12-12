//! `eml build`の部品 (docs/spec/build.md)。リンクの引数はデータとして計算し (`plan`)、実行系のライブラリは
//! 実行系のディレクトリのmanifestで選んで確かめる (`runtime`)。安全でない操作も、プロファイル用のビルドだけの
//! コードも持たない。OSで分かれるコンパイルの条件は`tool`だけにある。

mod plan;
mod runtime;
mod stack;
mod target;
mod tool;

use std::fmt;
use std::io;
use std::path::PathBuf;

pub use plan::{LinkPlan, Request, library_args, plan};
pub use runtime::{Manifest, Runtime, runtime_dir};
pub use target::Target;
pub use tool::resolve;

/// アプリの種類。`Gui`のアプリはtoolkitを持つ変種をリンクし、Windowsではコンソールを持たない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Console,
    Gui,
}

/// 実行系のライブラリの変種。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Variant {
    pub tls: bool,
    pub gui: bool,
}

impl Variant {
    /// 実行系のディレクトリの中の、変種のディレクトリの名前。Rustのコードで変種の名前を書くのはここだけで、
    /// スクリプトは`nix/variants.sh`だけに書く (docs/spec/build.mdの「プロファイルと変種」)。
    pub fn name(self) -> &'static str {
        match (self.tls, self.gui) {
            (false, false) => "base",
            (true, false) => "tls",
            (false, true) => "gui",
            (true, true) => "tls+gui",
        }
    }
}

/// アプリがリンクする変種。`modules`はプログラムが読み込んだモジュールの名前で、importでたどれるものだけが並ぶ
/// (`Session::module_names`)。変種を決めるのはこの関数だけである (docs/spec/build.mdの「プロファイルと変種」)。
pub fn variant<'a>(
    profile: Profile,
    modules: impl IntoIterator<Item = &'a str>,
) -> Result<Variant, Error> {
    let mut tls = false;
    let mut gui = false;
    for module in modules {
        match module {
            "Std.Tls" => tls = true,
            "Std.Gui" => gui = true,
            _ => {}
        }
    }
    if gui && profile == Profile::Console {
        return Err(Error::GuiNeedsProfile);
    }
    Ok(Variant {
        tls,
        gui: profile == Profile::Gui,
    })
}

/// `eml build`を止める誤り。`Display`はstderrに書く1行そのもので、どれも終了コード2で終わる
/// (docs/spec/build.md)。
#[derive(Debug)]
pub enum Error {
    /// `Std.Gui`を読むプログラムを`console`で組もうとした。
    GuiNeedsProfile,
    /// このコンパイラの対象が、`eml build`の組める対象でない。
    Unsupported,
    /// 実行系のディレクトリに、変種のディレクトリか、manifestか、manifestの名指すアーカイブがない。`dir`は実行系の
    /// ディレクトリである。
    NoRuntime { variant: Variant, dir: PathBuf },
    /// manifestの値が、このemlの値と違う。`dir`は変種のディレクトリである。
    Mismatch {
        dir: PathBuf,
        key: &'static str,
        found: String,
        expected: String,
    },
    /// manifestの形が違う。`line`は1から数える。
    Malformed { path: PathBuf, line: usize },
    /// manifestがあるのに読めない。
    Read { path: PathBuf, error: io::Error },
    /// 実行系のディレクトリを決めるのに要る、このemlの実行ファイルの場所が分からない。
    CurrentExe(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::GuiNeedsProfile => {
                f.write_str("error: `Std.Gui` needs the gui profile (eml build --profile gui)")
            }
            Error::Unsupported => f.write_str("error: eml build is not supported on this machine"),
            Error::NoRuntime { variant, dir } => write!(
                f,
                "error: no `{}` runtime library at `{}` (EML_RUNTIME_DIR names the directory)",
                variant.name(),
                dir.display()
            ),
            Error::Mismatch {
                dir,
                key,
                found,
                expected,
            } => write!(
                f,
                "error: the runtime library at `{}` does not match this eml: {key} is `{found}`, expected `{expected}`",
                dir.display()
            ),
            Error::Malformed { path, line } => write!(
                f,
                "error: the runtime library manifest `{}` is malformed at line {line}",
                path.display()
            ),
            Error::Read { path, error } => {
                write!(f, "error: cannot read `{}`: {error}", path.display())
            }
            Error::CurrentExe(error) => {
                write!(f, "error: cannot find the eml executable: {error}")
            }
        }
    }
}

impl std::error::Error for Error {}
