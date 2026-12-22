//! 捕まえない失敗のバックトレースを記録する。フレームの記録の鎖をたどり、戻り先の番地を枠に残す。記憶は`Words`を
//! 通してだけ読み、読んだ語は比べて写すだけで、次の記録の番地として使うのは、範囲の中で上へ進むと確かめた後だけで
//! ある (docs/spec/native.mdの「バックトレース」)。
#![allow(unsafe_code)]

#[cfg(any(
    test,
    all(
        not(miri),
        any(target_arch = "x86_64", all(target_arch = "aarch64", not(windows)))
    )
))]
use std::collections::VecDeque;

use eml_sched::error::{Slot, TRACE_SLOTS, Trace};

/// たどる記録の数の上限。これより深い鎖は、印で終わる。
#[cfg(any(
    test,
    all(
        not(miri),
        any(target_arch = "x86_64", all(target_arch = "aarch64", not(windows)))
    )
))]
pub(crate) const MAX_RECORDS: usize = 4_000_000;

/// スタックの語を読む。読めない番地には`None`を返す。
#[cfg(any(
    test,
    all(
        not(miri),
        any(target_arch = "x86_64", all(target_arch = "aarch64", not(windows)))
    )
))]
pub(crate) trait Words {
    fn word(&self, addr: usize) -> Option<usize>;
}

/// フレームの記録の鎖を`start`からたどり、`keep`が残すと決めた戻り先の番地を、内側から順に枠に残す。最初の記録は
/// `floor`より下にあってはならず、そうなら何も残さない。次の記録の番地が`top`の`(lo, hi]`にあればそれは`eml_enter`の
/// stubの記録で、そこで止まり、その記録は読まない。読めない記録、上へ進まない番地、`MAX_RECORDS`を超える鎖は、
/// 印を1つ置いて終わる。枠は`room`個で、内側の`room - room / 4`個と、輪で持つ外側の`room / 4`個に分ける。枠を
/// 落としたときは、その間に印を置く (docs/spec/native.mdの「バックトレース」)。
#[cfg(any(
    test,
    all(
        not(miri),
        any(target_arch = "x86_64", all(target_arch = "aarch64", not(windows)))
    )
))]
pub(crate) fn walk(
    words: &impl Words,
    start: usize,
    floor: usize,
    top: (usize, usize),
    room: usize,
    keep: impl Fn(usize) -> bool,
) -> Vec<Slot> {
    if start < floor {
        return Vec::new();
    }
    let mut kept = Kept::new(room);
    let mut fp = start;
    let mut records = 0;
    let broken = loop {
        if records == MAX_RECORDS {
            break true;
        }
        records += 1;
        let ra = fp.checked_add(8).and_then(|addr| words.word(addr));
        let (Some(next), Some(ra)) = (words.word(fp), ra) else {
            break true;
        };
        if ra != 0 && keep(ra) {
            kept.push(ra);
        }
        if top.0 < next && next <= top.1 {
            break false;
        }
        if next <= fp {
            break true;
        }
        fp = next;
    };
    kept.finish(broken)
}

/// 残した枠。内側の枠と外側の枠の輪である。
#[cfg(any(
    test,
    all(
        not(miri),
        any(target_arch = "x86_64", all(target_arch = "aarch64", not(windows)))
    )
))]
struct Kept {
    inner: Vec<Slot>,
    inner_room: usize,
    outer: VecDeque<Slot>,
    outer_room: usize,
    /// 枠を落としたか。
    dropped: bool,
}

#[cfg(any(
    test,
    all(
        not(miri),
        any(target_arch = "x86_64", all(target_arch = "aarch64", not(windows)))
    )
))]
impl Kept {
    fn new(room: usize) -> Kept {
        let outer_room = room / 4;
        Kept {
            inner: Vec::new(),
            inner_room: room - outer_room,
            outer: VecDeque::new(),
            outer_room,
            dropped: false,
        }
    }

    /// 番地`ra`を残す。前に残した番地と同じなら、枠を取らずに回数を増やす。
    fn push(&mut self, ra: usize) {
        let outside = self.dropped || !self.outer.is_empty();
        let last = if outside {
            self.outer.back_mut()
        } else {
            self.inner.last_mut()
        };
        if let Some(last) = last
            && last.ra == ra
        {
            last.times = last.times.saturating_add(1);
            return;
        }
        let slot = Slot { ra, times: 1 };
        if !outside && self.inner.len() < self.inner_room {
            self.inner.push(slot);
            return;
        }
        if self.outer.len() == self.outer_room {
            self.dropped = true;
            if self.outer.pop_front().is_none() {
                return;
            }
        }
        self.outer.push_back(slot);
    }

    /// 内側から順の枠。`broken`なら、終わりに印を置く。
    fn finish(self, broken: bool) -> Vec<Slot> {
        let mut slots = self.inner;
        if self.dropped {
            slots.push(Slot::MARK);
        }
        slots.extend(self.outer);
        if broken {
            slots.push(Slot::MARK);
        }
        slots
    }
}

/// joinする記録`record`の左の子のバックトレース。スタックのいちばん上がこの記録のものなら取り、違えば何も取らない
/// (`par::Traces`の約束)。
pub(crate) fn take_own(traces: &mut Vec<(usize, Box<Trace>)>, record: usize) -> Option<Box<Trace>> {
    traces
        .pop_if(|(key, _)| *key == record)
        .map(|(_, trace)| trace)
}

/// 開いたトレース`trace`に親のフレームを足して閉じる。印を1つ置き、`outer`に残りの枠の数を渡してたどった枠を続ける。
/// 残りの枠は印でない枠だけを数え、`TRACE_SLOTS`を超えた記録には0を渡す (docs/spec/native.mdの「バックトレース」)。
pub(crate) fn close(trace: Trace, outer: impl FnOnce(usize) -> Vec<Slot>) -> Option<Trace> {
    let kept = trace.slots().iter().filter(|slot| !slot.is_mark()).count();
    let mut slots = trace.into_slots();
    slots.push(Slot::MARK);
    slots.extend(outer(TRACE_SLOTS.saturating_sub(kept)));
    Trace::closed(slots)
}

/// 生きているスタックの範囲`[lo, hi)`の語を、1語ずつasmのロードで読む読み手。範囲の外とそろわない番地は読まない。
#[cfg(all(
    not(miri),
    any(target_arch = "x86_64", all(target_arch = "aarch64", not(windows)))
))]
pub(crate) struct Live {
    lo: usize,
    hi: usize,
}

#[cfg(all(
    not(miri),
    any(target_arch = "x86_64", all(target_arch = "aarch64", not(windows)))
))]
const _: () = assert!(
    crate::arch::SUPPORTED,
    "the reader is built only for a supported target"
);

#[cfg(all(
    not(miri),
    any(target_arch = "x86_64", all(target_arch = "aarch64", not(windows)))
))]
impl Live {
    /// # Safety
    /// `[lo, hi)`は、値が生きている間、呼んだスレッドのスタックの、割り当てられて読めるメモリである。中身については何も
    /// 約束しない。
    pub(crate) unsafe fn new(lo: usize, hi: usize) -> Live {
        Live { lo, hi }
    }
}

#[cfg(all(
    not(miri),
    any(target_arch = "x86_64", all(target_arch = "aarch64", not(windows)))
))]
impl Words for Live {
    fn word(&self, addr: usize) -> Option<usize> {
        if !addr.is_multiple_of(8) || addr < self.lo || addr.checked_add(8)? > self.hi {
            return None;
        }
        // SAFETY: `addr`が8にそろい`[lo, hi)`の中にあることを確かめた。`Live::new`の約束で、その範囲は読める
        Some(unsafe { crate::arch::load_word(addr) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `base`から並ぶ語の列で読む`Words`。番地は数で、記憶を指さない。
    struct Stack {
        base: usize,
        words: Vec<usize>,
    }

    impl Words for Stack {
        fn word(&self, addr: usize) -> Option<usize> {
            let offset = addr.checked_sub(self.base)?;
            if !offset.is_multiple_of(8) {
                return None;
            }
            self.words.get(offset / 8).copied()
        }
    }

    const BASE: usize = 0x1000;
    /// stubの記録。どの鎖の番地より上にある。
    const STUB: (usize, usize) = (0x10_0000, 0x10_0040);

    /// `ras`を内側から順に戻り先に持つ記録の鎖。記録`i`は`BASE + 16 * i`にあり、最後の記録の次はstubの記録である。
    fn chain(ras: &[usize]) -> Stack {
        let mut words = Vec::new();
        for (i, &ra) in ras.iter().enumerate() {
            let next = if i + 1 == ras.len() {
                STUB.1
            } else {
                BASE + 16 * (i + 1)
            };
            words.extend([next, ra]);
        }
        Stack { base: BASE, words }
    }

    fn slot(ra: usize) -> Slot {
        Slot { ra, times: 1 }
    }

    fn all(_: usize) -> bool {
        true
    }

    #[test]
    fn a_start_below_the_floor_records_nothing() {
        let stack = chain(&[0x40, 0x50]);
        assert_eq!(walk(&stack, BASE, BASE + 8, STUB, TRACE_SLOTS, all), []);
    }

    /// 最後の記録の戻り先の語が読み手の範囲の外にあれば、印で終わる。
    #[test]
    fn a_read_outside_the_reader_ends_with_a_mark() {
        let mut stack = chain(&[0x40, 0x50]);
        stack.words.truncate(3);
        assert_eq!(
            walk(&stack, BASE, BASE, STUB, TRACE_SLOTS, all),
            [slot(0x40), Slot::MARK]
        );
    }

    #[test]
    fn a_link_that_does_not_ascend_ends_with_a_mark() {
        let mut stack = chain(&[0x40, 0x50, 0x60]);
        stack.words[2] = BASE;
        assert_eq!(
            walk(&stack, BASE, BASE, STUB, TRACE_SLOTS, all),
            [slot(0x40), slot(0x50), Slot::MARK]
        );
    }

    /// stubの記録で止まり、それを読まない。stubへの戻り先は`keep`が捨てる。
    #[test]
    fn the_walk_stops_at_the_stub_record() {
        let stack = chain(&[0x40, 0x50, 0x999]);
        assert_eq!(
            walk(&stack, BASE, BASE, STUB, TRACE_SLOTS, |ra| ra != 0x999),
            [slot(0x40), slot(0x50)]
        );
    }

    #[cfg(not(miri))]
    #[cfg(any(target_arch = "x86_64", all(target_arch = "aarch64", not(windows))))]
    #[test]
    fn the_live_reader_refuses_addresses_outside_its_range() {
        let words: [usize; 4] = [11, 22, 33, 44];
        let lo = std::hint::black_box(&words).as_ptr().addr();
        // SAFETY: `words`はこのスレッドのスタックかその偽のスタックの、読める4語で、読み手より長く生きる
        let live = unsafe { Live::new(lo, lo + 32) };
        assert_eq!(live.word(lo - 8), None);
        assert_eq!(live.word(lo + 32), None);
        assert_eq!(live.word(lo + 4), None);
        assert_eq!(live.word(lo), Some(11));
        assert_eq!(live.word(lo + 24), Some(44));
    }

    #[test]
    fn equal_neighbours_share_a_slot() {
        let stack = chain(&[0x40, 0x50, 0x50, 0x50, 0x60, 0x50]);
        assert_eq!(
            walk(&stack, BASE, BASE, STUB, TRACE_SLOTS, all),
            [
                slot(0x40),
                Slot { ra: 0x50, times: 3 },
                slot(0x60),
                slot(0x50)
            ]
        );
    }

    #[test]
    fn the_outermost_slots_survive_a_deep_chain() {
        let ras: Vec<usize> = (1..=200).map(|i| 0x100 * i).collect();
        let stack = chain(&ras);
        let mut expected: Vec<Slot> = ras[..48].iter().map(|&ra| slot(ra)).collect();
        expected.push(Slot::MARK);
        expected.extend(ras[184..].iter().map(|&ra| slot(ra)));
        assert_eq!(walk(&stack, BASE, BASE, STUB, TRACE_SLOTS, all), expected);
    }

    /// 番地から語を計算する鎖。記録は16バイトごとに上へ続き、どの戻り先も同じである。
    struct Endless;

    impl Words for Endless {
        fn word(&self, addr: usize) -> Option<usize> {
            Some(if addr.is_multiple_of(16) {
                addr + 16
            } else {
                0x40
            })
        }
    }

    /// 開いたトレース。
    fn open(slots: Vec<Slot>) -> Trace {
        Trace::closed(slots).unwrap().into_open()
    }

    #[test]
    fn a_join_takes_the_trace_of_its_own_record() {
        let mut traces = vec![
            (0x200, Box::new(open(vec![slot(0x40)]))),
            (0x100, Box::new(open(vec![slot(0x50)]))),
        ];
        let taken = take_own(&mut traces, 0x100).map(|trace| trace.slots().to_vec());
        assert_eq!(taken, Some(vec![slot(0x50)]));
        assert_eq!(traces.len(), 1);
    }

    /// いちばん上がほかの記録のものなら、その下に同じ記録があっても取らない。
    #[test]
    fn a_join_of_another_record_takes_nothing() {
        let mut traces = vec![
            (0x100, Box::new(open(vec![slot(0x40)]))),
            (0x200, Box::new(open(vec![slot(0x50)]))),
        ];
        assert!(take_own(&mut traces, 0x100).is_none());
        assert!(take_own(&mut Vec::new(), 0x100).is_none());
        assert_eq!(traces.len(), 2);
    }

    #[test]
    fn appending_to_an_open_trace_puts_a_mark_first() {
        let stack = chain(&[0x60, 0x70]);
        let closed = close(open(vec![slot(0x40), slot(0x50)]), |room| {
            assert_eq!(room, TRACE_SLOTS - 2);
            walk(&stack, BASE, BASE, STUB, room, all)
        })
        .unwrap();
        assert!(!closed.is_open());
        assert_eq!(
            closed.slots(),
            [slot(0x40), slot(0x50), Slot::MARK, slot(0x60), slot(0x70)]
        );
    }

    /// 満ちた記録 (内側の48枠、印、外側の16枠、壊れた鎖の印) に足すときは、残りの枠を0として数え、引き算で溢れない。
    /// 枠のないたどりは、親のフレームを落とした印だけを残す。
    #[test]
    fn appending_to_a_full_open_trace_leaves_no_room() {
        let ras: Vec<usize> = (1..=200).map(|i| 0x100 * i).collect();
        let mut full = walk(&chain(&ras), BASE, BASE, STUB, TRACE_SLOTS, all);
        full.push(Slot::MARK);
        assert_eq!(full.len(), TRACE_SLOTS + 2);
        let stack = chain(&[0x60, 0x70]);
        let closed = close(open(full.clone()), |room| {
            assert_eq!(room, 0);
            walk(&stack, BASE, BASE, STUB, room, all)
        })
        .unwrap();
        full.extend([Slot::MARK, Slot::MARK]);
        assert_eq!(closed.slots(), full);
    }

    #[test]
    fn a_chain_longer_than_the_record_cap_ends_with_a_mark() {
        let slots = walk(&Endless, BASE, BASE, (0, 0), TRACE_SLOTS, all);
        assert_eq!(
            slots,
            [
                Slot {
                    ra: 0x40,
                    times: MAX_RECORDS as u32
                },
                Slot::MARK
            ]
        );
    }
}
