//! `eml build`が組める4つの対象。`plan`は`Target`の値を受け取るので、どの機械でも4つの対象のリンクの引数を
//! 計算できる。コンパイラ自身の対象をコンパイルの条件で選ぶのは`eml_aot`の対象の表だけで、ここは`eml_aot::TRIPLE`を読む
//! (docs/spec/build.mdの「リンクの引数」)。
use eml_clink::Os;

/// 組んだアプリの対象。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    X86_64Linux,
    Aarch64Linux,
    Aarch64Macos,
    X86_64Windows,
}

impl Target {
    /// 4つの対象。
    pub const ALL: [Target; 4] = [
        Target::X86_64Linux,
        Target::Aarch64Linux,
        Target::Aarch64Macos,
        Target::X86_64Windows,
    ];

    /// このコンパイラの対象。`eml build`はこの対象のアプリだけを組む。表にない機械では`None`である。
    pub const HOST: Option<Target> = Target::of(eml_aot::TRIPLE);

    /// rustcの三つ組。実行系のライブラリのmanifestの`target`の値である。
    pub const fn triple(self) -> &'static str {
        match self {
            Target::X86_64Linux => "x86_64-unknown-linux-gnu",
            Target::Aarch64Linux => "aarch64-unknown-linux-gnu",
            Target::Aarch64Macos => "aarch64-apple-darwin",
            Target::X86_64Windows => "x86_64-pc-windows-msvc",
        }
    }

    /// 三つ組の対象。4つのどれでもなければ`None`である。
    pub const fn of(triple: Option<&str>) -> Option<Target> {
        let Some(triple) = triple else {
            return None;
        };
        let mut index = 0;
        while index < Target::ALL.len() {
            let target = Target::ALL[index];
            if same(target.triple().as_bytes(), triple.as_bytes()) {
                return Some(target);
            }
            index += 1;
        }
        None
    }

    /// `link`の項目を選ぶOS。
    pub fn os(self) -> Os {
        match self {
            Target::X86_64Linux | Target::Aarch64Linux => Os::Linux,
            Target::Aarch64Macos => Os::Macos,
            Target::X86_64Windows => Os::Windows,
        }
    }
}

// `str`の`==`は定数の文脈で呼べないので、`HOST`を定数にするためにバイトで比べる
const fn same(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut index = 0;
    while index < a.len() {
        if a[index] != b[index] {
            return false;
        }
        index += 1;
    }
    true
}
