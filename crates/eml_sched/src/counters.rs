//! `Std.Atomic.Counter`の表 (docs/spec/scheduler.mdの「`Std.Atomic`の数の表」)。プロセスに1つの`static`の表で、その欄
//! は、動かず空けない塊にある。

use std::sync::OnceLock;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::atomic::{AtomicI64, AtomicUsize};

use crate::error::RunFault;

/// 塊`b`は`FIRST << b`個の欄を持つ。
const FIRST: usize = 64;
/// 塊の数。合わせて`FIRST * (2^26 - 1)`個の欄を持つ。
const BUCKETS: usize = 26;
const FULL: RunFault = RunFault::Internal("the counter table is full");

/// 欄の表。
struct Table {
    /// 次に渡す欄の添字。`push`だけが進める。満ちた表への`push`も進めるが、欄0に巻き戻るには2^64回の`push`が要る。
    len: AtomicUsize,
    /// 塊は最初に使うときに1回だけ作り、その後は動かさない。それを作る`push`が終わるまで、同じ塊へのほかの`push`は待つ。
    buckets: [OnceLock<Box<[AtomicI64]>>; BUCKETS],
}

/// プロセスのただ1つの表。runとREPLの入力をまたいで生き、欄を空けない。
static TABLE: Table = Table::new();

/// 表の欄1つ。その語は欄の番地で、`new`と`find`だけが作る。
#[derive(Debug, Clone, Copy)]
pub struct Counter(&'static AtomicI64);

impl Counter {
    /// プログラムが持つ語。欄の番地である。
    pub fn word(self) -> u64 {
        word_of(self.0)
    }

    /// `n`を足し、足した後の値を返す。64ビットで巻き戻る。
    pub fn add_and_load(self, n: i64) -> i64 {
        added(self.0, n)
    }

    pub fn load(self) -> i64 {
        self.0.load(SeqCst)
    }

    pub fn store(self, n: i64) {
        self.0.store(n, SeqCst);
    }
}

/// 新しい欄に`n`を置き、その`Counter`を返す。表が満ちていれば内部の誤りである。
pub fn new(n: i64) -> Result<Counter, RunFault> {
    TABLE.push(n).map(Counter)
}

/// `new`が渡した語`word`の`Counter`。ほかの語では`None`である (docs/spec/scheduler.mdの「`Std.Atomic`の数の表」)。
pub fn find(word: u64) -> Option<Counter> {
    TABLE.find(word).map(Counter)
}

/// 欄`slot`の語。
fn word_of(slot: &AtomicI64) -> u64 {
    std::ptr::from_ref(slot).addr() as u64
}

fn added(slot: &AtomicI64, n: i64) -> i64 {
    slot.fetch_add(n, SeqCst).wrapping_add(n)
}

/// 添字`i`の塊の番号と塊の中の位置。大きすぎる添字は`None`なので、何もあふれない。
fn locate(i: usize) -> Option<(usize, usize)> {
    let j = i.checked_add(FIRST)?;
    let b = (j.ilog2() - FIRST.ilog2()) as usize;
    Some((b, j - (FIRST << b)))
}

impl Table {
    const fn new() -> Table {
        Table {
            len: AtomicUsize::new(0),
            buckets: [const { OnceLock::new() }; BUCKETS],
        }
    }

    /// 新しい欄に`n`を置き、その欄を返す。
    fn push(&self, n: i64) -> Result<&AtomicI64, RunFault> {
        let i = self.len.fetch_add(1, SeqCst);
        let (b, o) = locate(i).ok_or(FULL)?;
        let bucket = self
            .buckets
            .get(b)
            .ok_or(FULL)?
            .get_or_init(|| (0..FIRST << b).map(|_| AtomicI64::new(0)).collect());
        bucket[o].store(n, SeqCst);
        Ok(&bucket[o])
    }

    /// 番地が`word`の欄。作った塊の中にあり、語が欄の頭を指し、添字が`len`より小さいときだけ返す。`len`は`push`が添字を
    /// 取ったとき、欄を渡す前に進むので、`push`が添字を取ってまだ戻っていない欄も見つかる。
    fn find(&self, word: u64) -> Option<&AtomicI64> {
        let word = usize::try_from(word).ok()?;
        let len = self.len.load(SeqCst);
        self.buckets.iter().enumerate().find_map(|(b, bucket)| {
            let bucket = bucket.get()?;
            let offset = word.checked_sub(word_of(bucket.first()?) as usize)?;
            if offset % size_of::<AtomicI64>() != 0 {
                return None;
            }
            let o = offset / size_of::<AtomicI64>();
            let slot = bucket.get(o)?;
            ((FIRST << b) - FIRST + o < len).then_some(slot)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::atomic::Ordering::SeqCst;

    use super::{Table, added, find, new, word_of};

    #[test]
    fn push_hands_out_distinct_slots() {
        let table = Table::new();
        let slots: Vec<_> = (0..200).map(|n| table.push(n * 3).unwrap()).collect();
        let words: HashSet<u64> = slots.iter().map(|slot| word_of(slot)).collect();
        assert_eq!(words.len(), 200);
        for (n, slot) in slots.iter().enumerate() {
            assert_eq!(slot.load(SeqCst), n as i64 * 3);
        }
    }

    #[test]
    fn find_accepts_only_handed_out_words() {
        let table = Table::new();
        let first = word_of(table.push(1).unwrap());
        let second = word_of(table.push(2).unwrap());
        assert_eq!(table.find(first).map(word_of), Some(first));
        assert_eq!(table.find(second).map(word_of), Some(second));
        let step = second - first;
        assert_eq!(step, 8);
        // 0、塊の中で渡していない欄、欄の途中、塊の外の番地は、どれも表にない
        for word in [0, second + step, first + 1, first - step, u64::MAX] {
            assert!(table.find(word).is_none(), "{word:#x} is found");
        }
    }

    #[test]
    fn add_wraps_around() {
        let table = Table::new();
        let slot = table.push(i64::MAX).unwrap();
        assert_eq!(added(slot, 1), i64::MIN);
        assert_eq!(slot.load(SeqCst), i64::MIN);
        slot.store(5, SeqCst);
        assert_eq!(added(slot, -7), -2);
    }

    #[test]
    fn a_slot_keeps_its_value_while_buckets_grow() {
        let table = Table::new();
        let first = table.push(7).unwrap();
        let word = word_of(first);
        // 最初の4つの塊 (64、128、256、512の欄) の境目をまたぐ。Miriでも流すので、それより大きくしない
        for n in 0..1000 {
            table.push(n).unwrap();
        }
        assert_eq!(word_of(first), word);
        let found = table.find(word).unwrap();
        assert_eq!(found.load(SeqCst), 7);
        let last = table.push(-1).unwrap();
        assert_eq!(table.find(word_of(last)).map(word_of), Some(word_of(last)));
        let next = word_of(last) + 8;
        assert!(table.find(next).is_none(), "{next:#x} is found");
    }

    #[test]
    fn concurrent_pushes_and_adds_agree() {
        let table = Table::new();
        let shared = table.push(0).unwrap();
        let got: Vec<Vec<(u64, i64)>> = std::thread::scope(|s| {
            let hands: Vec<_> = (0..4)
                .map(|k| {
                    let table = &table;
                    s.spawn(move || {
                        let mut mine = Vec::new();
                        for j in 0..70 {
                            let n = k * 1000 + j;
                            mine.push((word_of(table.push(n).unwrap()), n));
                        }
                        for _ in 0..200 {
                            added(shared, 1);
                        }
                        mine
                    })
                })
                .collect();
            hands.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let mut seen = HashSet::new();
        for (word, n) in got.into_iter().flatten() {
            assert!(seen.insert(word), "{word:#x} was handed out twice");
            let found = table.find(word).expect("a handed-out word is found");
            assert_eq!(found.load(SeqCst), n);
        }
        assert_eq!(seen.len(), 280);
        assert_eq!(shared.load(SeqCst), 800);
    }

    #[test]
    fn the_static_table_hands_out_counters() {
        let counter = new(40).unwrap();
        assert_ne!(counter.word(), 0);
        assert_eq!(counter.add_and_load(2), 42);
        let found = find(counter.word()).expect("a counter new made is found");
        assert_eq!(found.word(), counter.word());
        assert_eq!(found.load(), 42);
        found.store(-3);
        assert_eq!(counter.load(), -3);
        let other = new(0).unwrap();
        assert_ne!(other.word(), counter.word());
        assert!(find(0).is_none());
        assert!(find(counter.word() + 1).is_none());
    }
}
