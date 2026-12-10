//! 時間のプロファイラ。どのビルドにもあるのは、プロファイルのファイルの記録 (`record`) と2つの定数だけである。
//! samplerは`cfg(eml_prof)`のとき、つまりプロファイル用のビルドでだけ組む。だから既定のビルドには、ハンドラも登録の
//! 表もこのcrateの`unsafe`もない (docs/implementation/architecture.mdの「`eml_prof`の内部」)。
#![deny(unsafe_code)]

pub mod record;

/// 採取する状態の番号。
pub const RUN: u8 = 0;

/// 1秒あたりの採取の数の上限。
pub const MAX_HZ: u32 = 1000;

// これらの項目を今呼ぶのはそれぞれのmoduleのテストだけなので、テストでないビルドでは使われない項目を認める
#[cfg(eml_prof)]
#[cfg_attr(not(test), expect(dead_code, reason = "only the unit tests call it"))]
mod maps;
#[cfg(eml_prof)]
#[cfg_attr(not(test), expect(dead_code, reason = "only the unit tests call it"))]
mod ring;
#[cfg(eml_prof)]
#[cfg_attr(not(test), expect(dead_code, reason = "only the unit tests call it"))]
mod sys;
#[cfg(eml_prof)]
#[cfg_attr(not(test), expect(dead_code, reason = "only the unit tests call it"))]
mod table;
#[cfg(eml_prof)]
#[cfg_attr(not(test), expect(dead_code, reason = "only the unit tests call it"))]
mod walk;
