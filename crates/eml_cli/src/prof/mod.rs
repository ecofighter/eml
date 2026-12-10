//! `eml run --prof`のプロファイルの記録と、それを読む`eml prof` (docs/spec/profile.mdの「コマンド」、「道具の表示」)。
//! `Load`の記録の中身と`eml prof`はどのビルドにもある。
//! 記録するのはプロファイル用のビルドだけで、既定のビルドの`usable`と`profile`は、プロファイル用のビルドを名指す
//! 使い方の誤りを返す。ビルドで変わるのはこの2つの関数だけなので、`main.rs`はビルドを区別しない。

mod account;
mod export;
mod folded;
mod load;
mod read;
#[cfg(eml_prof)]
mod record;
mod report;

use std::io;
use std::path::PathBuf;

pub use account::{Accounting, Weighed, WorkerTime, account};
pub use export::{PROCESSED_PROFILE_VERSION, export};
pub use folded::{FoldedOptions, folded};
pub use load::{EntryRow, Load, MalformedLoad, Symbol, VERSION};
pub use read::{Code, Event, EventKind, Recorded, Registration, Unreadable, read};
#[cfg(eml_prof)]
pub use record::{profile, record, refusal};
pub use report::{
    Attribution, Attributor, By, Category, FnRow, Frame, Leaf, Options, Place, Rows, report,
};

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

/// `--prof`をこのビルドで使えるか。`main.rs`はフラグを読んだすぐ後に呼ぶ。だから既定のビルドは、コンパイルと
/// リンクの前に断り、`link`のライブラリを開かない。
#[cfg(eml_prof)]
pub fn usable() -> Result<(), Refusal> {
    Ok(())
}

/// 既定のビルドにはsamplerがないので、`--prof`は使い方の誤りである。
#[cfg(not(eml_prof))]
pub fn usable() -> Result<(), Refusal> {
    Err(without_the_profiler())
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
    Err(without_the_profiler())
}

#[cfg(not(eml_prof))]
fn without_the_profiler() -> Refusal {
    Refusal {
        code: 2,
        message: "this eml is built without the profiler, and `--prof` needs the profiling build: \
                  `nix build .#eml-prof`, or \
                  `cargo build --release -p eml_cli --config .cargo/prof.toml --target-dir target/prof`"
            .to_string(),
    }
}
