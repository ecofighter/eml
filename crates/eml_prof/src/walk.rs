//! フレームの記録の鎖をたどる。ハンドラがシグナルの文脈で呼ぶので、panicに届く書き方をlintで断る。記憶は`Words`を
//! 通してだけ読み、読んだ値は比べて書き写すだけで、番地として使うのは次の記録の番地として確かめた後だけである
//! (docs/implementation/architecture.mdの「`eml_prof`の内部」)。
#![deny(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use std::sync::atomic::Ordering::SeqCst;

use crate::record::{self, Walk};
use crate::table::Reg;

/// 葉の側に、内側から順に残す枠の数。
pub(crate) const LEAF: usize = 48;
/// 根の側に、外側の終わりから残す枠の数。間の枠は捨て、数だけを`walked`に残す。
pub(crate) const ROOT: usize = 16;
/// たどる記録の数の上限。これより深い鎖は根を失う。
pub(crate) const MAX_RECORDS: u32 = 4_000_000;

/// スタックの語を読む。読めない番地には`None`を返す。
pub(crate) trait Words {
    fn word(&self, addr: usize) -> Option<usize>;
}

/// たどり始める所。`fp`は割り込まれたフレームポインタ、`hi`は登録した関数の枠のスタックポインタである。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Start {
    pub(crate) fp: usize,
    pub(crate) hi: usize,
}

/// 戻り番地と、それが続けて現れた回数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    addr: usize,
    count: u32,
}

const EMPTY: Slot = Slot { addr: 0, count: 0 };

/// たどった戻り番地。葉の側の`LEAF`個の枠と、根の側の`ROOT`個の枠の輪を持つ。同じ番地が続けば、直前の枠の数を
/// 増やす。深い自己再帰が1つの枠に収まるためである。
pub(crate) struct Stack {
    leaf: [Slot; LEAF],
    leaf_n: usize,
    root: [Slot; ROOT],
    /// 根の側に使った枠の数。`ROOT`で止まる。
    root_n: usize,
    /// 根の側の次に書く枠。
    root_at: usize,
    walked: u32,
    aux: [Option<usize>; 2],
}

impl Stack {
    pub(crate) const fn new() -> Stack {
        Stack {
            leaf: [EMPTY; LEAF],
            leaf_n: 0,
            root: [EMPTY; ROOT],
            root_n: 0,
            root_at: 0,
            walked: 0,
            aux: [None, None],
        }
    }

    /// たどった記録の数。
    pub(crate) fn walked(&self) -> u32 {
        self.walked
    }

    /// `slots`のうち葉の側の数。
    pub(crate) fn leaf(&self) -> usize {
        self.leaf_n
    }

    /// 鎖の外の2語。
    pub(crate) fn aux(&self) -> [Option<usize>; 2] {
        self.aux
    }

    pub(crate) fn set_aux(&mut self, aux: [Option<usize>; 2]) {
        self.aux = aux;
    }

    /// 使った枠の数。
    pub(crate) fn len(&self) -> usize {
        self.leaf_n.saturating_add(self.root_n)
    }

    /// 内側から外側へ、枠ごとに`f`を呼ぶ。葉の側、根の側の順である。ハンドラの道にあるので、iteratorの組み合わせで
    /// なく添え字の繰り返しで書き、外の関数を呼ばない。
    pub(crate) fn each(&self, mut f: impl FnMut(usize, u32)) {
        for slot in self.leaf.iter().take(self.leaf_n) {
            f(slot.addr, slot.count);
        }
        // 根の側は輪なので、一巡していれば次に書く枠が最も古い
        let from = if self.root_n < ROOT { 0 } else { self.root_at };
        let mut at = from;
        for _ in 0..self.root_n {
            if let Some(slot) = self.root.get(at) {
                f(slot.addr, slot.count);
            }
            at = if at.wrapping_add(1) < ROOT {
                at.wrapping_add(1)
            } else {
                0
            };
        }
    }

    /// 内側から外側への枠。葉の側、根の側の順である。
    #[cfg(test)]
    pub(crate) fn slots(&self) -> impl Iterator<Item = (usize, u32)> + '_ {
        let from = if self.root_n < ROOT { 0 } else { self.root_at };
        self.leaf
            .iter()
            .take(self.leaf_n)
            .chain(self.root.iter().cycle().skip(from).take(self.root_n))
            .map(|slot| (slot.addr, slot.count))
    }

    /// 最後に書いた枠。
    fn last(&mut self) -> Option<&mut Slot> {
        if self.root_n > 0 {
            let at = self.root_at.checked_sub(1).unwrap_or(ROOT.wrapping_sub(1));
            self.root.get_mut(at)
        } else {
            let at = self.leaf_n.checked_sub(1)?;
            self.leaf.get_mut(at)
        }
    }

    fn push(&mut self, addr: usize) {
        if let Some(last) = self.last()
            && last.addr == addr
        {
            last.count = last.count.saturating_add(1);
            return;
        }
        let slot = Slot { addr, count: 1 };
        if let Some(free) = self.leaf.get_mut(self.leaf_n) {
            *free = slot;
            self.leaf_n = self.leaf_n.wrapping_add(1);
        } else {
            if let Some(next) = self.root.get_mut(self.root_at) {
                *next = slot;
            }
            self.root_at = if self.root_at.wrapping_add(1) < ROOT {
                self.root_at.wrapping_add(1)
            } else {
                0
            };
            self.root_n = ROOT.min(self.root_n.wrapping_add(1));
        }
    }
}

/// 割り込まれた所のレジスタ。`lr`はaarch64だけが持つ。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Interrupted {
    pub(crate) pc: usize,
    pub(crate) fp: usize,
    pub(crate) sp: usize,
    pub(crate) lr: Option<usize>,
}

/// 輪の中の採取の、枠の前の語の数。0語目は枠の数 (0..16ビット)、葉の側の数 (16..32)、たどり終えた理由 (32..40)、
/// 鎖の外の2語があるかの印 (40..48) で、続いて`tick`、`lost`、`pc`、`walked`、鎖の外の2語がある。その後に枠ごとの
/// 番地と数の2語が続く。輪に書くのも読むのもこのファイルだけである。
const HEAD: usize = 7;

/// ハンドラの採取。`reg`の登録のスレッドの鎖を`mem`を通してたどり、答えたシグナルの刻み`tick`を付けた記録を`reg`の
/// 輪に書く。輪が一杯なら`lost`を増やす。たどった記録の数を`walked`に置き、samplerのスレッドがそれを休みに換える。
/// 枠の並びはこの関数の枠に置き、登録を引く関数の枠には置かない。登録のないスレッドに届いたシグナルの道を小さく
/// 保つためである (docs/spec/profile.mdの「ハンドラ」)。
#[inline(never)]
pub(crate) fn sample<W: Words>(mem: &W, reg: &Reg, at: Interrupted, tick: u64) {
    let mut stack = Stack::new();
    // aarch64は`lr`を、x86_64はスタックポインタの所の2語を残す。関数の入り口と`ret`では、その2語が呼んだ所である
    stack.set_aux(match at.lr {
        Some(lr) => [Some(lr), None],
        None => [
            mem.word(at.sp),
            at.sp.checked_add(8).and_then(|next| mem.word(next)),
        ],
    });
    let walk = walk(
        mem,
        Start {
            fp: at.fp,
            hi: reg.hi,
        },
        &mut stack,
    );
    let lost = reg.lost.load(SeqCst);
    let n = stack.len();
    let [aux0, aux1] = stack.aux();
    let head = [
        (n as u64)
            | ((stack.leaf() as u64) << 16)
            | (u64::from(walk as u8) << 32)
            | (u64::from(u8::from(aux0.is_some()) | (u8::from(aux1.is_some()) << 1)) << 40),
        tick,
        lost,
        at.pc as u64,
        u64::from(stack.walked()),
        aux0.unwrap_or(0) as u64,
        aux1.unwrap_or(0) as u64,
    ];
    let len = n.saturating_mul(2).saturating_add(HEAD);
    let written = reg.ring.write(len, |words| {
        for word in head {
            words.put(word);
        }
        stack.each(|addr, count| {
            words.put(addr as u64);
            words.put(u64::from(count));
        });
    });
    if !written {
        reg.lost.store(lost.wrapping_add(1), SeqCst);
    }
    reg.walked.store(stack.walked(), SeqCst);
}

/// `sample`が登録`reg`の輪に書いた語を採取に戻す。形の合わない所で止まる。
pub(crate) fn decode(mut words: &[u64], reg: u64) -> Vec<record::Sample> {
    let mut out = Vec::new();
    while let Some(sample) = decode_one(&mut words, reg) {
        out.push(sample);
    }
    out
}

fn decode_one(words: &mut &[u64], reg: u64) -> Option<record::Sample> {
    let (head, rest) = words.split_first_chunk::<HEAD>()?;
    let [first, tick, lost, pc, walked, aux0, aux1] = *head;
    let n = usize::try_from(first & 0xffff).ok()?;
    let (body, rest) = rest.split_at_checked(n.checked_mul(2)?)?;
    let walk = [Walk::End, Walk::Top, Walk::Broken, Walk::Deep]
        .into_iter()
        .find(|walk| u64::from(*walk as u8) == (first >> 32) & 0xff)?;
    let flags = (first >> 40) & 0xff;
    let slots = body
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[addr, count]| {
            Some(record::Slot {
                addr,
                count: u32::try_from(count).ok()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    *words = rest;
    Some(record::Sample {
        tick,
        reg,
        lost,
        walk,
        pc,
        walked: u32::try_from(walked).ok()?,
        aux: [
            (flags & 1 != 0).then_some(aux0),
            (flags & 2 != 0).then_some(aux1),
        ],
        leaf: u32::try_from((first >> 16) & 0xffff).ok()?,
        slots,
    })
}

/// 鎖を`start.fp`から根へたどり、戻り番地を`out`に積む。
pub(crate) fn walk<W: Words>(mem: &W, start: Start, out: &mut Stack) -> Walk {
    walk_to(mem, start, out, MAX_RECORDS)
}

/// 記録`fp`は、保存したフレームポインタと戻り番地の2語である。それを使うのは、2語とも読めて、`fp`が前の記録の番地
/// より上にあるときだけである。保存した0は`End`、`hi - 16`以上は登録した枠に着いた`Top`、ほかに条件を外れれば
/// `Broken`、`cap`個の記録の後は`Deep`で終わる。
fn walk_to<W: Words>(mem: &W, start: Start, out: &mut Stack, cap: u32) -> Walk {
    let top = start.hi.saturating_sub(16);
    let mut fp = start.fp;
    let mut below: Option<usize> = None;
    loop {
        if fp == 0 {
            return Walk::End;
        }
        if fp >= top {
            return Walk::Top;
        }
        if below.is_some_and(|below| fp <= below) {
            return Walk::Broken;
        }
        // `fp < top`なので`fp + 8`はあふれない
        let (Some(next), Some(ra)) = (mem.word(fp), mem.word(fp.wrapping_add(8))) else {
            return Walk::Broken;
        };
        if out.walked >= cap {
            return Walk::Deep;
        }
        out.push(ra);
        out.walked = out.walked.wrapping_add(1);
        below = Some(fp);
        fp = next;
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

    const BASE: usize = 0x1000;

    /// 番地`BASE`から並ぶ語。範囲の外の番地と、8に揃わない番地は読めない。
    struct Mem(Vec<usize>);

    impl Words for Mem {
        fn word(&self, addr: usize) -> Option<usize> {
            let off = addr.checked_sub(BASE)?;
            if off % 8 != 0 {
                return None;
            }
            self.0.get(off / 8).copied()
        }
    }

    /// 戻り番地`ras`の記録を内側から順に`BASE`から積んだスタック。最後の記録の保存したfpは`last`で、その上の記録が
    /// `hi - 16`にある。`last`が`None`なら、それは`hi - 16`を指す。
    fn chain(ras: &[usize], last: Option<usize>) -> (Mem, Start) {
        let hi = BASE + 16 * ras.len() + 16;
        let mut words = Vec::new();
        for (i, &ra) in ras.iter().enumerate() {
            let saved = if i + 1 < ras.len() {
                BASE + 16 * (i + 1)
            } else {
                last.unwrap_or(hi - 16)
            };
            words.extend([saved, ra]);
        }
        words.extend([0, 0]);
        (Mem(words), Start { fp: BASE, hi })
    }

    fn slots(stack: &Stack) -> Vec<(usize, u32)> {
        stack.slots().collect()
    }

    #[test]
    fn ends_at_a_zero_frame_pointer() {
        let (mem, start) = chain(&[1, 2, 3], Some(0));
        let mut stack = Stack::new();
        assert_eq!(walk(&mem, start, &mut stack), Walk::End);
        assert_eq!(slots(&stack), [(1, 1), (2, 1), (3, 1)]);
        assert_eq!(stack.walked(), 3);
        let mut stack = Stack::new();
        assert_eq!(
            walk(
                &mem,
                Start {
                    fp: 0,
                    hi: start.hi
                },
                &mut stack
            ),
            Walk::End
        );
        assert_eq!(stack.walked(), 0);
    }

    #[test]
    fn reaches_the_top() {
        let (mem, start) = chain(&[1, 2, 3], None);
        let mut stack = Stack::new();
        assert_eq!(walk(&mem, start, &mut stack), Walk::Top);
        assert_eq!(slots(&stack), [(1, 1), (2, 1), (3, 1)]);
        // 割り込まれた所が登録した枠の中なら、記録を1つも読まずに頂に着く
        let mut stack = Stack::new();
        let fp = start.hi - 16;
        assert_eq!(
            walk(&mem, Start { fp, hi: start.hi }, &mut stack),
            Walk::Top
        );
        assert_eq!(stack.walked(), 0);
    }

    #[test]
    fn breaks_on_a_record_that_does_not_ascend() {
        let (mut mem, start) = chain(&[1, 2, 3], None);
        // 2つ目の記録が1つ目の記録を指す
        mem.0[2] = BASE;
        let mut stack = Stack::new();
        assert_eq!(walk(&mem, start, &mut stack), Walk::Broken);
        assert_eq!(slots(&stack), [(1, 1), (2, 1)]);
        // 同じ番地を指す記録も上っていない
        mem.0[2] = BASE + 16;
        let mut stack = Stack::new();
        assert_eq!(walk(&mem, start, &mut stack), Walk::Broken);
        assert_eq!(stack.walked(), 2);
    }

    #[test]
    fn breaks_on_an_unaligned_record() {
        let (mut mem, start) = chain(&[1, 2, 3], None);
        mem.0[0] = BASE + 20;
        let mut stack = Stack::new();
        assert_eq!(walk(&mem, start, &mut stack), Walk::Broken);
        assert_eq!(slots(&stack), [(1, 1)]);
    }

    #[test]
    fn breaks_outside_the_range() {
        let (mut mem, start) = chain(&[1, 2, 3], None);
        // 頂より下だが、読める語の外
        let hi = BASE + 0x10_0000;
        mem.0[0] = BASE + 0x8000;
        let mut stack = Stack::new();
        assert_eq!(walk(&mem, Start { fp: BASE, hi }, &mut stack), Walk::Broken);
        assert_eq!(stack.walked(), 1);
        // 読める範囲の下から始まる
        let mut stack = Stack::new();
        let below = Start {
            fp: BASE - 16,
            hi: start.hi,
        };
        assert_eq!(walk(&mem, below, &mut stack), Walk::Broken);
        assert_eq!(stack.walked(), 0);
    }

    /// 上へ終わりなく続く鎖。記録`fp`の戻り番地は`fp`である。
    struct Endless;

    impl Words for Endless {
        fn word(&self, addr: usize) -> Option<usize> {
            Some(if addr.is_multiple_of(16) {
                addr + 16
            } else {
                addr - 8
            })
        }
    }

    #[test]
    fn stops_at_the_record_cap() {
        assert_eq!(MAX_RECORDS, 4_000_000);
        let mut stack = Stack::new();
        let start = Start {
            fp: BASE,
            hi: usize::MAX,
        };
        assert_eq!(walk_to(&Endless, start, &mut stack, 100), Walk::Deep);
        assert_eq!(stack.walked(), 100);
        assert_eq!(stack.slots().count(), LEAF + ROOT);
        assert_eq!(stack.slots().last(), Some((BASE + 16 * 99, 1)));
    }

    #[test]
    fn counts_repeats() {
        let (mem, start) = chain(&[1, 1, 1, 2, 2, 1], None);
        let mut stack = Stack::new();
        assert_eq!(walk(&mem, start, &mut stack), Walk::Top);
        assert_eq!(slots(&stack), [(1, 3), (2, 2), (1, 1)]);
        assert_eq!(stack.leaf(), 3);
        assert_eq!(stack.walked(), 6);
    }

    #[test]
    fn elides_the_middle() {
        let ras: Vec<usize> = (1..=100).collect();
        let (mem, start) = chain(&ras, None);
        let mut stack = Stack::new();
        assert_eq!(walk(&mem, start, &mut stack), Walk::Top);
        let expected: Vec<(usize, u32)> = (1..=48).chain(85..=100).map(|ra| (ra, 1)).collect();
        assert_eq!(slots(&stack), expected);
        assert_eq!(stack.leaf(), LEAF);
        assert_eq!(stack.walked(), 100);
        // 根の側の並びが一巡した後でも、繰り返しは直前の枠に数える
        let ras: Vec<usize> = (1..=70).chain([70, 70]).collect();
        let (mem, start) = chain(&ras, None);
        let mut stack = Stack::new();
        assert_eq!(walk(&mem, start, &mut stack), Walk::Top);
        assert_eq!(stack.slots().last(), Some((70, 3)));
        assert_eq!(stack.slots().nth(LEAF), Some((55, 1)));
    }

    /// 採取の頭の2語目は、ハンドラが答えたシグナルの刻みで、`Reg`の今の`tick`ではない。
    #[test]
    fn a_sample_carries_the_tick_it_answers() {
        use crate::sys::Stake;
        use crate::table::{Claim, Table};
        use std::sync::Mutex;
        /// Miriの漏れの検査は、staticから届く記憶を漏れと数えない。`Reg`はわざと解放しない
        static KEPT: Mutex<Vec<&'static Reg>> = Mutex::new(Vec::new());
        let (mem, start) = chain(&[1, 2], None);
        let table = Table::new(64);
        let owner = table.open();
        let claim = Claim {
            owner,
            id: 0,
            stake: Stake::made_up(BASE, start.hi, start.hi, 0, false),
        };
        table.published(claim, Box::new(|| 0), |reg| {
            let reg = reg.unwrap();
            KEPT.lock().unwrap().push(reg);
            reg.tick.store(9, SeqCst);
            let at = Interrupted {
                pc: 0x77,
                fp: start.fp,
                sp: BASE,
                lr: Some(3),
            };
            sample(&mem, reg, at, 5);
            let mut words = Vec::new();
            reg.ring.pop(&mut words);
            assert_eq!(words.get(1), Some(&5));
            let samples = decode(&words, reg.reg);
            assert_eq!(samples.len(), 1);
            assert_eq!(
                (samples[0].tick, samples[0].pc, samples[0].walk),
                (5, 0x77, Walk::Top)
            );
        });
    }

    #[test]
    fn keeps_the_aux_words() {
        let (mem, start) = chain(&[1, 2], None);
        let mut stack = Stack::new();
        assert_eq!(stack.aux(), [None, None]);
        stack.set_aux([Some(9), None]);
        assert_eq!(walk(&mem, start, &mut stack), Walk::Top);
        assert_eq!(stack.aux(), [Some(9), None]);
        assert_eq!(slots(&stack), [(1, 1), (2, 1)]);
        // x86_64の2語は`Words`を通して読み、読めない番地の語はない
        stack.set_aux([mem.word(BASE + 8), mem.word(BASE - 8)]);
        assert_eq!(stack.aux(), [Some(1), None]);
    }
}
