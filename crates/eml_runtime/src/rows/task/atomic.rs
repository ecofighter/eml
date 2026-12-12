//! `Std.Atomic`の4つの行のエントリ (docs/spec/native.mdの「行の下ろし方」)。どれも`eml_sched`の数の表を読み書きし、
//! 今のセルも予算も読まない。`new`の行はまだ下ろさないので、生成したコードは`new`のエントリを呼ばない。`add`、`load`、
//! `store`は検査モードのコードだけが呼び、速いコードは同じ操作をアトミックな命令で行う。エントリは語を表で探してから使うので、表にない語は内部の誤りになる
//! (docs/spec/scheduler.mdの「`Std.Atomic`の数の表」)。行は印`[plain]`を持つので、エントリは失敗の道でだけworkerの構造体を読む。
#![allow(unsafe_code)]

use eml_sched::counters::{self, Counter};

use super::Aside;

/// 語`word`の`Counter`。`new`が渡した語でなければ、内部の誤りである。
fn counter(word: i64) -> Result<Counter, Aside> {
    counters::find(word as u64).ok_or(Aside::internal(if word == 0 {
        "a counter word is 0"
    } else {
        "a counter is not in the table"
    }))
}

rows! {
    pub(crate) export const ATOMIC_ENTRIES, ATOMIC_MARKS;
    type Error = Aside;

    /// 新しい欄に`n`を置き、その番地を`Counter`の語として返す。表が満ちていれば内部の誤りである。
    [plain] fn AtomicNew(cx, n: int) -> int {
        Ok(counters::new(n)?.word() as i64)
    }

    /// `c`の欄に`n`を足し、足した後の値を返す。
    [plain] fn AtomicAdd(cx, n: int, c: int) -> int {
        counter(c).map(|counter| counter.add_and_load(n))
    }

    [plain] fn AtomicLoad(cx, c: int) -> int {
        counter(c).map(Counter::load)
    }

    [plain] fn AtomicStore(cx, n: int, c: int) -> unit {
        counter(c).map(|counter| counter.store(n))
    }
}

/// 表にある語でのエントリ。失敗の道にはworkerが要るので、`run`を通す結合テスト (`tasks::fatal::`) が受け持つ。ここはMiriでも
/// 流す (docs/implementation/testing.mdの「`eml_runtime`の検証」)。
#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use eml_heap::{Buffering, Checked, Control, Ctx, Fast, Limits, Mode, StdHost, Word};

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
