//! 時間のプロファイラ。どのビルドにもあるのは、プロファイルのファイルの記録 (`record`) と2つの定数だけである。
//! samplerは`cfg(eml_prof)`のとき、つまりプロファイル用のビルドでだけ組む。だから既定のビルドには、ハンドラも登録の
//! 表もこのcrateの`unsafe`もない (docs/spec/profile.md、docs/implementation/architecture.mdの「`eml_prof`の内部」)。
#![deny(unsafe_code)]
// 鎖のたどり、ハンドラの引き方、輪の書き手を使うのはハンドラだけで、ハンドラはsamplerを持つtargetにだけある
#![cfg_attr(
    all(
        eml_prof,
        not(all(
            any(target_os = "linux", target_os = "macos"),
            any(target_arch = "x86_64", target_arch = "aarch64"),
            not(miri)
        ))
    ),
    allow(dead_code)
)]

pub mod record;

/// 採取する状態の番号。
pub const RUN: u8 = 0;

/// 1秒あたりの採取の数の上限。
pub const MAX_HZ: u32 = 1000;

#[cfg(eml_prof)]
mod maps;
#[cfg(eml_prof)]
mod ring;
#[cfg(eml_prof)]
mod sampler;
#[cfg(eml_prof)]
mod sys;
#[cfg(eml_prof)]
mod table;
#[cfg(eml_prof)]
mod walk;

#[cfg(eml_prof)]
pub use sampler::{Recording, Refused, Sampler};
