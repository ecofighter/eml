//! 書き手1つと読み手1つの語の輪。書き手は登録したスレッドのハンドラで、シグナルの文脈で書くので、panicに届く書き方を
//! lintで断る。読み手は表のmutexの下の吸い出しである (docs/implementation/architecture.mdの「`eml_prof`の内部」)。
#![deny(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::SeqCst;

/// 1つの登録の輪の語の数。
pub(crate) const RING_WORDS: usize = 32_768;

/// 語の輪。`head`は書き手だけが、`tail`は読み手だけが進める。どちらも書いた語と読んだ語の通しの数で、語の位置はその
/// 下位のビットである。書き手は記録の語をすべて書いてから`head`を1回の書き込みで進めるので、読み手は書き終えた記録だ
/// けを見る。
pub(crate) struct Ring {
    words: Box<[AtomicU64]>,
    head: AtomicU64,
    tail: AtomicU64,
}

impl Ring {
    /// `words`を2の冪に切り上げた大きさの空の輪。
    pub(crate) fn new(words: usize) -> Ring {
        let words = words.max(1).checked_next_power_of_two().unwrap_or(1);
        Ring {
            words: (0..words).map(|_| AtomicU64::new(0)).collect(),
            head: AtomicU64::new(0),
            tail: AtomicU64::new(0),
        }
    }

    /// 語の数。
    #[cfg(test)]
    pub(crate) fn words(&self) -> usize {
        self.words.len()
    }

    fn word(&self, at: u64) -> Option<&AtomicU64> {
        let mask = (self.words.len() as u64).wrapping_sub(1);
        self.words.get(usize::try_from(at & mask).ok()?)
    }

    /// 書き手の側。`fill`が`Words::put`で渡す`len`語の記録を書いて出す。空きが足りないか、渡した語の数が`len`と違えば、
    /// 何も出さず`false`を返す。ハンドラの枠の並びから語を写す並びを持たずに直に書くので、語は閉包で受け取る。
    #[cfg_attr(
        not(all(
            any(target_os = "linux", target_os = "macos"),
            any(target_arch = "x86_64", target_arch = "aarch64"),
            not(miri)
        )),
        allow(
            dead_code,
            reason = "only the handler writes, and only targets with a sampler have it"
        )
    )]
    pub(crate) fn write(&self, len: usize, fill: impl FnOnce(&mut Put<'_>)) -> bool {
        let head = self.head.load(SeqCst);
        let used = head.wrapping_sub(self.tail.load(SeqCst));
        let free = (self.words.len() as u64).saturating_sub(used);
        if len as u64 > free {
            return false;
        }
        let mut put = Put {
            ring: self,
            at: head,
            left: len,
            spoiled: false,
        };
        fill(&mut put);
        if put.left != 0 || put.spoiled {
            return false;
        }
        self.head.store(put.at, SeqCst);
        true
    }

    /// 並びの記録を書く`write`。
    #[cfg(test)]
    pub(crate) fn push(&self, record: &[u64]) -> bool {
        self.write(record.len(), |put| {
            for &word in record {
                put.put(word);
            }
        })
    }

    /// 読み手の側。出た語をすべて`out`に足す。
    pub(crate) fn pop(&self, out: &mut Vec<u64>) {
        let head = self.head.load(SeqCst);
        let mut at = self.tail.load(SeqCst);
        while at != head {
            if let Some(word) = self.word(at) {
                out.push(word.load(SeqCst));
            }
            at = at.wrapping_add(1);
        }
        self.tail.store(head, SeqCst);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.head.load(SeqCst) == self.tail.load(SeqCst)
    }

    /// 書き手のいない輪を、溜めに返す前に空にする。
    pub(crate) fn reset(&self) {
        self.head.store(0, SeqCst);
        self.tail.store(0, SeqCst);
    }
}

/// 書きかけの記録。`head`を進めるまで、読み手には見えない。
#[cfg_attr(
    not(all(
        any(target_os = "linux", target_os = "macos"),
        any(target_arch = "x86_64", target_arch = "aarch64"),
        not(miri)
    )),
    allow(
        dead_code,
        reason = "only the handler writes, and only targets with a sampler have it"
    )
)]
pub(crate) struct Put<'a> {
    ring: &'a Ring,
    at: u64,
    /// 書いてよい残りの語の数。
    left: usize,
    /// `len`より多くの語を渡された。
    spoiled: bool,
}

#[cfg_attr(
    not(all(
        any(target_os = "linux", target_os = "macos"),
        any(target_arch = "x86_64", target_arch = "aarch64"),
        not(miri)
    )),
    allow(
        dead_code,
        reason = "only the handler writes, and only targets with a sampler have it"
    )
)]
impl Put<'_> {
    pub(crate) fn put(&mut self, value: u64) {
        let Some(left) = self.left.checked_sub(1) else {
            self.spoiled = true;
            return;
        };
        let Some(word) = self.ring.word(self.at) else {
            self.spoiled = true;
            return;
        };
        word.store(value, SeqCst);
        self.at = self.at.wrapping_add(1);
        self.left = left;
    }
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]
mod tests {
    use super::*;

    fn pop(ring: &Ring) -> Vec<u64> {
        let mut out = Vec::new();
        ring.pop(&mut out);
        out
    }

    #[test]
    fn wraps() {
        let ring = Ring::new(8);
        assert_eq!(ring.words(), 8);
        assert!(ring.push(&[1, 2, 3, 4, 5]));
        assert_eq!(pop(&ring), [1, 2, 3, 4, 5]);
        assert!(ring.is_empty());
        // 5語目から8語目を過ぎて0語目へ回る
        assert!(ring.push(&[6, 7, 8, 9, 10, 11]));
        assert_eq!(pop(&ring), [6, 7, 8, 9, 10, 11]);
        assert!(ring.push(&[12, 13, 14, 15, 16, 17, 18, 19]));
        assert_eq!(pop(&ring), [12, 13, 14, 15, 16, 17, 18, 19]);
        assert_eq!(pop(&ring), []);
        // 大きさは2の冪に切り上げる
        assert_eq!(Ring::new(5).words(), 8);
        assert_eq!(Ring::new(0).words(), 1);
        assert!(RING_WORDS.is_power_of_two());
    }

    #[test]
    fn a_full_ring_refuses_the_record() {
        let ring = Ring::new(8);
        assert!(ring.push(&[1, 2, 3, 4, 5, 6]));
        assert!(!ring.push(&[7, 8, 9]));
        assert!(ring.push(&[7, 8]));
        assert!(!ring.push(&[9]));
        // 断った記録は1語も残さない
        assert_eq!(pop(&ring), [1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(!ring.push(&[0; 9]));
        assert!(ring.is_empty());
        ring.reset();
        assert!(ring.push(&[1; 8]));
        assert!(!ring.is_empty());
    }

    /// 書き手は3語の記録`[k, k, k]`を書き続け、読み手は並べて読む。読み手が見るのは、書き終えて出した記録だけである。
    #[test]
    fn the_consumer_sees_only_published_records() {
        const RECORDS: u64 = 60;
        let ring = Ring::new(8);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut k = 1;
                while k <= RECORDS {
                    if ring.push(&[k, k, k]) {
                        k += 1;
                    } else {
                        std::thread::yield_now();
                    }
                }
            });
            let mut seen = Vec::new();
            while seen.len() < 3 * RECORDS as usize {
                let before = seen.len();
                ring.pop(&mut seen);
                assert_eq!((seen.len() - before) % 3, 0, "a part of a record");
                if seen.len() == before {
                    std::thread::yield_now();
                }
            }
            let expected: Vec<u64> = (1..=RECORDS).flat_map(|k| [k, k, k]).collect();
            assert_eq!(seen, expected);
        });
    }
}
