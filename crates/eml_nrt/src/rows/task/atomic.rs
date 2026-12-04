//! `Std.Atomic`の4つの行のエントリ (docs/spec/native.mdの「行の下ろし方」)。どれも`eml_sched`の数の表を読み書きし、
//! 今のセルも予算も読まない。`new`の行はまだ下ろさないので、生成したコードは`new`のエントリを呼ばない。`add`、`load`、
//! `store`は検査モードのコードだけが呼び、速いコードは同じ操作をアトミックな命令で行う。エントリは語を表で探してから使うので、表にない語は内部の誤りになる
//! (docs/spec/runtime.mdの「`Std.Atomic`の数の表」)。
#![allow(unsafe_code)]

use eml_rt::{Ctx, Mode, Word};
use eml_sched::counters::{self, Counter};
use eml_sched::error::RunFault;

use crate::enter::Fatal;
use crate::worker;

/// 内部の類の誤り`fault`をworkerの構造体へ移す。
///
/// # Safety
/// `worker::record`と同じ。
unsafe fn fail<M: Mode>(ctx: &mut Ctx<M>, fault: RunFault) -> Fatal {
    // SAFETY: 呼ぶ側の約束
    unsafe { worker::record(ctx, fault, None) }
}

/// 語`word`の`Counter`。`new`が渡した語でなければ、内部の誤りを記録する。
///
/// # Safety
/// `worker::record`と同じ。
unsafe fn counter<M: Mode>(ctx: &mut Ctx<M>, word: i64) -> Result<Counter, Fatal> {
    counters::find(word as u64).ok_or_else(|| {
        let fault = if word == 0 {
            RunFault::Internal("a counter word is 0")
        } else {
            RunFault::Internal("a counter is not in the table")
        };
        // SAFETY: 呼ぶ側の約束
        unsafe { fail(ctx, fault) }
    })
}

crate::entries! {
    pub(crate) const ATOMIC_ENTRIES = "eml_x_";

    /// 新しい欄に`n`を置き、その番地を`Counter`の語として返す。表が満ちていれば内部の誤りである。
    #[allow(non_snake_case)]
    pub(crate) shim[Row] fn AtomicNew(ctx, n: int) -> int {
        match counters::new(n) {
            Ok(counter) => Ok(counter.word() as i64),
            // SAFETY: 行のエントリは、`ctx.runtime()`が生きている`Worker`を指し、呼び出しの間ほかの誰もそれに触れない
            // ときだけ呼ぶ (docs/spec/native.mdの「実行の始めと終わり」)
            Err(fault) => Err(unsafe { fail(ctx, fault) }),
        }
    }

    /// `c`の欄に`n`を足し、足した後の値を返す。
    #[allow(non_snake_case)]
    pub(crate) shim[Row] fn AtomicAdd(ctx, n: int, c: int) -> int {
        // SAFETY: `AtomicNew`と同じ
        unsafe { counter(ctx, c) }.map(|counter| counter.add_and_load(n))
    }

    #[allow(non_snake_case)]
    pub(crate) shim[Row] fn AtomicLoad(ctx, c: int) -> int {
        // SAFETY: `AtomicNew`と同じ
        unsafe { counter(ctx, c) }.map(Counter::load)
    }

    #[allow(non_snake_case)]
    pub(crate) shim[Row] fn AtomicStore(ctx, n: int, c: int) -> unit {
        // SAFETY: `AtomicNew`と同じ
        unsafe { counter(ctx, c) }.map(|counter| {
            counter.store(n);
            Word::UNIT.bits() as i64
        })
    }
}

/// 表にある語でのエントリ。失敗の道にはworkerが要るので、`run`を通す結合テスト (`tasks::fatal::`) が受け持つ。ここはMiriでも
/// 流す (docs/implementation/testing.mdの「`eml_nrt`の検証」)。
#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use eml_rt::{Buffering, Checked, Control, Ctx, Fast, Limits, Mode, StdHost, Word};

    use super::{AtomicAdd, AtomicLoad, AtomicNew, AtomicStore};
    use crate::HostRef;

    fn ctx<M: Mode>() -> Box<Ctx<M>> {
        let host = StdHost::new(
            Box::new(std::io::sink()),
            Box::new(std::io::sink()),
            std::path::PathBuf::new(),
            Buffering::Block,
        );
        let control = Arc::new(Control::new(Limits::default()));
        Box::new(Ctx::new(control, HostRef::new(Arc::new(host))))
    }

    fn counts<M: Mode>() {
        let mut ctx = ctx::<M>();
        let ctx: *mut Ctx<M> = &mut *ctx;
        // SAFETY: エントリの約束は`ctx.runtime()`の後ろに生きている`Worker`を求めるが、それを読むのは誤りを記録する道
        // だけである。`ctx`は生きている`Ctx`で、語はどれも`AtomicNew`が返したもの、表は満ちていないので、どの呼び出しも
        // 成功の道を通り、workerを読まない
        unsafe {
            let c = AtomicNew(ctx, 40);
            let d = AtomicNew(ctx, -1);
            assert_ne!(c, d);
            assert_eq!(AtomicAdd(ctx, 2, c), 42);
            assert_eq!(AtomicLoad(ctx, c), 42);
            assert_eq!(AtomicStore(ctx, i64::MAX, c), Word::UNIT.bits() as i64);
            assert_eq!(AtomicAdd(ctx, 1, c), i64::MIN);
            assert_eq!(AtomicLoad(ctx, d), -1);
        }
    }

    #[test]
    fn the_entries_use_the_counter_of_the_word() {
        counts::<Fast>();
        counts::<Checked>();
    }
}
