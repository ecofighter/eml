//! 項の上限の類と、`stack_limit`のただ1つの書き手 (docs/spec/native.mdの「タスクの上限」)。

use eml_rt::{Ctx, Mode};
pub(crate) use eml_steps::limit::Limit;

use crate::run::LIMIT_HEADROOM_BYTES;
use crate::worker::Worker;

/// `IOErrorKind`の`ResourceLimit`のタグ。Preludeの宣言の順で、VMが起こす`eml_lir::IO_RESOURCE_LIMIT`と同じ値である
/// (docs/spec/stdlib.mdの「`try_io`」)。`eml_native`の`tests/placement.rs`がこの行を確かめる。
pub(crate) const IO_RESOURCE_LIMIT: i64 = 9;

/// 安全点が`ResourceLimit`として起こす失敗の文言。VMと同じ文言である。
pub(crate) const DEPTH_MESSAGE: &str = "the call depth limit is exceeded";

/// workerのスタックの2つの限度。`hard`は`base`に余白を足した所で、`real`は`hard`に`LIMIT_HEADROOM_BYTES`を足した所
/// である (docs/spec/native.mdの「安全点」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Bounds {
    pub(crate) hard: usize,
    pub(crate) real: usize,
}

impl Bounds {
    /// `base`から`margin`バイト上を`hard`とする限度。
    pub(crate) fn new(base: usize, margin: usize) -> Bounds {
        let hard = base.saturating_add(margin);
        Bounds {
            hard,
            real: hard.saturating_add(LIMIT_HEADROOM_BYTES),
        }
    }
}

/// workerの今の上限の類と、スタックの限度。限度が`None`のworkerはスタックを測っていない。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limits {
    pub(crate) class: Limit,
    pub(crate) bounds: Option<Bounds>,
    /// 最初の項を開くときにスタックを測るか。真になるのは分かれた席のメインのworkerだけで、測ると偽に戻る。runの始めに
    /// 測らないのは、固定したタスクを始めないrunがその値を使わないからである (docs/spec/native.mdの「メインのworker」)
    pub(crate) later: bool,
}

impl Limits {
    /// 項を開く前の上限。類は`Stops`である。
    pub(crate) fn new(bounds: Option<Bounds>) -> Limits {
        Limits {
            class: Limit::Stops,
            bounds,
            later: false,
        }
    }
}

/// 項の種類が決める上限の類。根の項と仕事の項は`Stops`、タスクの項は`Task`である。
pub(crate) fn of_item(task: bool) -> Limit {
    if task { Limit::Task } else { Limit::Stops }
}

/// workerの上限の類を`class`にし、`ctx`の`stack_limit`をそれに合わせて書く。`stack_limit`を書くのはこの関数だけで
/// ある。`Stops`と`Task`では`real`、`Aborting`では`hard`である。測っていないworkerでは`usize::MAX`なので、どの安全点も
/// 冷たい側へ進み、そこで止まる (docs/spec/native.mdの「タスクの上限」)。
pub(crate) fn set<M: Mode>(worker: &mut Worker<'_>, ctx: &mut Ctx<M>, class: Limit) {
    worker.limits.class = class;
    let limit = match (worker.limits.bounds, class) {
        (None, _) => usize::MAX,
        (Some(bounds), Limit::Stops | Limit::Task) => bounds.real,
        (Some(bounds), Limit::Aborting) => bounds.hard,
    };
    ctx.set_stack_limit(limit);
}

/// 上限で起こした中断が片付いた。`Aborting`の類を、それを起こした項の類`Task`に戻す。ほかの類では何もしない。
/// `Aborting`になるのはタスクの項の中だけである (docs/spec/native.mdの「タスクの上限」)。
pub(crate) fn settled<M: Mode>(worker: &mut Worker<'_>, ctx: &mut Ctx<M>) {
    if worker.limits.class == Limit::Aborting {
        set(worker, ctx, Limit::Task);
    }
}

#[cfg(test)]
mod tests;
