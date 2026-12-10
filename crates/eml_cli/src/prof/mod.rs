//! `eml run --prof`のプロファイルの記録 (docs/spec/profile.mdの「コマンド」)。`Load`の記録の中身はどのビルドにもある。
//! 記録するのはプロファイル用のビルドだけで、既定のビルドの`profile`は、プロファイル用のビルドを名指す使い方の誤りを
//! 返す。ビルドで変わるのはこの関数だけなので、`main.rs`はビルドを区別しない。

mod load;
#[cfg(eml_prof)]
mod record;

use std::io;
use std::path::PathBuf;

pub use load::{EntryRow, Load, MalformedLoad, Symbol, VERSION};
#[cfg(eml_prof)]
pub use record::{profile, record, refusal};

/// `--prof`と`--prof-hz`の値。
#[derive(Debug, Clone)]
pub struct Profile {
    /// プロファイルを書くファイル。
    pub file: PathBuf,
    /// 1秒あたりの採取の数。
    pub hz: u32,
}

/// 記録を始めなかった理由。`code`は終了コードで、`message`は`error: `の後に表示する。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub code: u8,
    pub message: String,
}

/// `profile`が動かしたrunの結果。`result`はrunのスレッドを始められなかったときに誤りで、`written`はプロファイルの
/// 書き込みの最初の誤りである。
#[derive(Debug)]
pub struct Profiled {
    pub result: io::Result<Result<crate::Finished, crate::RuntimeError>>,
    pub written: io::Result<()>,
}

/// 既定のビルドにはsamplerがないので、`--prof`は使い方の誤りである。ファイルは作らない。
#[cfg(not(eml_prof))]
pub fn profile(
    _profile: &Profile,
    _program: &eml_lir::Trusted,
    _linked: &crate::Linked,
    _config: &crate::RunConfig,
    _host: crate::HostRef,
    _options: crate::Options,
    _on_a_started_thread: bool,
) -> Result<Profiled, Refusal> {
    Err(Refusal {
        code: 2,
        message: "this eml is built without the profiler, and `--prof` needs the profiling build: \
                  `nix build .#eml-prof`, or \
                  `cargo build --release -p eml_cli --config .cargo/prof.toml --target-dir target/prof`"
            .to_string(),
    })
}
