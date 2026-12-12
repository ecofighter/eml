//! 組んだアプリの対象の表。コンパイラ自身の対象の行だけを`cfg`で選び、ビルドするマシンのCPUは調べない。どの行も
//! Craneliftの基準のCPUに、表に書いた機能だけを足す。Linuxの行はglibcの環境だけで、muslなどほかの環境は表にない
//! (docs/spec/native.mdの「AOTのobject」)。
use cranelift_codegen::isa::{self, LookupError};
use cranelift_codegen::settings::Configurable;

use crate::BuildError;

/// 対象の表の1行。
struct Row {
    /// rustcの三つ組。
    triple: &'static str,
    /// Craneliftに渡す三つ組。macOSは版を持ち、objectの`LC_BUILD_VERSION`の最小の版がそれになる。
    lookup: &'static str,
    /// 基準のCPUに足すISAの機能。
    enables: &'static [&'static str],
    /// 関数ごとに節を分けるか。aarch64のLinuxでは、直接の呼び出しが届かないときにリンカが中継を節の間に置けるように
    /// 分ける。
    sections: bool,
}

#[cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]
const ROW: Option<Row> = Some(Row {
    triple: "x86_64-unknown-linux-gnu",
    lookup: "x86_64-unknown-linux-gnu",
    enables: &[],
    sections: false,
});

#[cfg(all(target_os = "linux", target_arch = "aarch64", target_env = "gnu"))]
const ROW: Option<Row> = Some(Row {
    triple: "aarch64-unknown-linux-gnu",
    lookup: "aarch64-unknown-linux-gnu",
    enables: &[],
    sections: true,
});

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const ROW: Option<Row> = Some(Row {
    triple: "aarch64-apple-darwin",
    lookup: "aarch64-apple-macosx11.0.0",
    enables: &["has_lse"],
    sections: false,
});

#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
const ROW: Option<Row> = Some(Row {
    triple: "x86_64-pc-windows-msvc",
    lookup: "x86_64-pc-windows-msvc",
    enables: &[],
    sections: false,
});

#[cfg(not(any(
    all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"),
    all(target_os = "linux", target_arch = "aarch64", target_env = "gnu"),
    all(target_os = "macos", target_arch = "aarch64"),
    all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"),
)))]
const ROW: Option<Row> = None;

/// コンパイラの対象の行の三つ組。表にない対象では`None`で、`object`は`BuildError::Unsupported`を返す。
pub const TRIPLE: Option<&str> = match ROW {
    Some(Row { triple, .. }) => Some(triple),
    None => None,
};

/// 関数ごとに節を分けるか。
pub(crate) fn sections() -> bool {
    ROW.as_ref().is_some_and(|row| row.sections)
}

/// 対象の行のCPU。Craneliftの基準のCPUに、行の機能を足したものである。
pub(crate) fn cpu() -> Result<isa::Builder, BuildError> {
    let row = ROW.as_ref().ok_or(BuildError::Unsupported)?;
    let mut cpu = isa::lookup_by_name(row.lookup).map_err(|error| match error {
        LookupError::SupportDisabled | LookupError::Unsupported => BuildError::Unsupported,
    })?;
    for &enable in row.enables {
        cpu.enable(enable)
            .map_err(|error| BuildError::Module(format!("{enable}: {error}")))?;
    }
    Ok(cpu)
}
