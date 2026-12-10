//! 登録の表。ハンドラがlockを取らずに触れるのは、枠の読み、`foreign`への足し算、`Reg`の`live`、`lo`、`hi`、`tick`、
//! `answered`の読みと、自分の登録の輪、`walked`、`lost`、`answered`への書き込みだけで、ほかの読み書きはすべて`lock`の
//! 下で行う。`walked`はsamplerのスレッドも`lock`の下で0と取り替えるので書き手が2つあるが、ハンドラの側は置くだけで
//! ある。`Reg`と輪は解放せず、`Reg`は使い回さない。だから枠から読んだ空でない値は、いつでも生きた`Reg`を指す
//! (docs/implementation/architecture.mdの「`eml_prof`の内部」)。atomicの読み書きはすべて`SeqCst`で、弱い順序に頼る
//! 論証はない。
use std::ptr;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::RUN;
use crate::ring::{RING_WORDS, Ring};
use crate::sys::{Line, RegPtr, Stake};

/// 同時に登録できるスレッドの数。
pub(crate) const SLOTS: usize = 256;

/// ハンドラが引く、プロセスに1つの表。テストは自分の表を作り、これに触れない。
pub(crate) static TABLE: Table = Table::new(RING_WORDS);

/// 記録の持ち主の番号。プロセスで使い回さないので、後の記録が、終わった記録の残した登録に触れることはない。
static OWNERS: AtomicU64 = AtomicU64::new(1);

/// 登録したスレッドの状態を返す閉包。samplerのスレッドが表のmutexの下で呼ぶ。
pub(crate) type StateFn = Box<dyn Fn() -> u8 + Send>;

/// 1つの登録。`Box::leak`で作って書き終えてから枠に置き、解放も使い回しもしない。公開の後に変わるのはatomicの欄だけ
/// で、`lo`を書くのは`Table::lower`だけ、`live`を書くのは`Table::retire`だけである。
pub(crate) struct Reg {
    /// 登録した関数の枠のスタックポインタ。スタックの範囲の上の端である。
    pub(crate) hi: usize,
    pub(crate) ring: &'static Ring,
    pub(crate) owner: u64,
    pub(crate) id: u32,
    /// ファイルの中でこの登録を名指す番号。ハンドラは読まない。
    pub(crate) reg: u64,
    /// スレッドのハンドル。
    pub(crate) thread: usize,
    /// スタックの範囲の下の端。
    lo: AtomicUsize,
    live: AtomicBool,
    /// samplerのスレッドがシグナルを送った刻みの番号。
    pub(crate) tick: AtomicU64,
    /// ハンドラが最後にたどった記録の数。
    pub(crate) walked: AtomicU32,
    /// 輪が一杯で捨てた採取の数。
    #[cfg_attr(
        not(all(
            any(target_os = "linux", target_os = "macos"),
            any(target_arch = "x86_64", target_arch = "aarch64"),
            not(miri)
        )),
        allow(
            dead_code,
            reason = "only the handler and the signal's sender use it, and only targets with a sampler have them"
        )
    )]
    pub(crate) lost: AtomicU64,
    /// ハンドラが最後に答えた刻み。登録したときは0である。書くのも読むのも`Table::asked`、つまりこの登録のスレッドの
    /// ハンドラだけである。
    #[cfg_attr(
        not(all(
            any(target_os = "linux", target_os = "macos"),
            any(target_arch = "x86_64", target_arch = "aarch64"),
            not(miri)
        )),
        allow(
            dead_code,
            reason = "only the handler answers, and only targets with a sampler have it"
        )
    )]
    answered: AtomicU64,
}

impl Reg {
    /// ハンドラが引く道にあるので、panicに届く書き方をlintで断る。
    #[deny(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )]
    pub(crate) fn lo(&self) -> usize {
        self.lo.load(SeqCst)
    }

    /// ハンドラが引く道にあるので、panicに届く書き方をlintで断る。
    #[deny(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )]
    pub(crate) fn live(&self) -> bool {
        self.live.load(SeqCst)
    }
}

/// 登録しようとするスレッドについて、`publish`に渡すもの。範囲とハンドルは、`sys.rs`だけが作る`Stake`が持つ。
pub(crate) struct Claim {
    pub(crate) owner: u64,
    pub(crate) id: u32,
    pub(crate) stake: Stake,
}

/// 登録を断った理由。断られた本体は登録せずに動く。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// `hi`がスレッドのスタックの範囲にない。
    Bounds,
    /// 記録が閉じている。
    Closed,
    /// 同じスレッドの登録が生きている。
    Nested,
    /// 空いた枠がない。
    Full,
}

/// `hi`がOSの与えたスタックの範囲`[lo, top]`にあり、範囲`[lo, hi)`が空でない。そうでなければ、呼ぶ側はスレッド自身
/// のものでないスタックで動いている。
pub(crate) fn holds(lo: usize, hi: usize, top: usize) -> bool {
    lo < hi && hi <= top
}

/// `Table::published`の中で、登録を退ける守り。状態の閉包は、退いてmutexを放した後に落とす。
struct Retire<'a> {
    table: &'a Table,
    reg: &'static Reg,
}

impl Drop for Retire<'_> {
    fn drop(&mut self) {
        let state = self.table.retire(self.reg);
        drop(state);
    }
}

/// mutexの下の、1つの登録の項目。
struct Entry {
    reg: &'static Reg,
    /// `reg`を置いた枠。
    slot: usize,
    /// 生きている間の状態の閉包。退くときに取り出し、mutexの外で落とす。
    state: Option<StateFn>,
    first: bool,
    /// 生きたまま記録が閉じた。輪は溜めに返さず、退くときに項目を除く。
    abandoned: bool,
    /// シグナルを送らずに過ごす残りの刻みの数。たどった記録の数から足す。
    rest: u64,
    /// 最後に書き留めた状態。まだどの刻みも見ていなければ`None`で、そのときは`Start`も書いていない。
    noted: Option<u8>,
    /// 退いたことを刻みが見て、`End`を書き留めた。
    ended: bool,
}

/// samplerのスレッドが表のmutexの下で見る、生きた1つの項目。`Table::visit`だけが作り、その区間の外へ出ない。
pub(crate) struct Visit<'a> {
    entry: &'a mut Entry,
}

/// `Table::visit`が見せる項目。退いた項目は番号だけで渡す。`Visit`を生きた項目にだけ作るので、シグナルを送る関数が
/// `Visit`を取る限り、退いたスレッドへ送る道はない (docs/spec/profile.mdの「登録の表」)。
pub(crate) enum Seen<'a> {
    Live(Visit<'a>),
    /// 刻みが初めて見た、退いた登録の番号。
    Gone(u64),
}

impl Visit<'_> {
    pub(crate) fn reg(&self) -> &'static Reg {
        self.entry.reg
    }

    pub(crate) fn first(&self) -> bool {
        self.entry.first
    }

    /// 状態の閉包を呼ぶ。閉包のpanicはそのまま上へ伝わる。
    pub(crate) fn state(&self) -> u8 {
        self.entry.state.as_ref().map_or(RUN, |state| state())
    }

    pub(crate) fn rest(&mut self) -> &mut u64 {
        &mut self.entry.rest
    }

    pub(crate) fn noted(&mut self) -> &mut Option<u8> {
        &mut self.entry.noted
    }
}

/// mutexが守るもの。
struct Shared {
    /// 閉じていない記録の持ち主。
    open: Vec<u64>,
    /// 閉じていない記録の項目と、まだ退いていない捨てた項目。
    regs: Vec<Entry>,
    /// 退いて空になった輪。
    pool: Vec<&'static Ring>,
    /// 登録しないで動いた本体の数。
    unregistered: u64,
    /// 次の登録の番号。使い回さない。
    next: u64,
}

pub(crate) struct Table {
    slots: [RegPtr; SLOTS],
    /// 採取しなかったSIGPROFの数。登録が見つからなかったものと、答えていないシグナルがなかったものである。
    foreign: AtomicU64,
    lock: Mutex<Shared>,
    /// 新しく作る輪の語の数。
    ring_words: usize,
}

impl Table {
    pub(crate) const fn new(ring_words: usize) -> Table {
        Table {
            slots: [const { RegPtr::null() }; SLOTS],
            foreign: AtomicU64::new(0),
            lock: Mutex::new(Shared {
                open: Vec::new(),
                regs: Vec::new(),
                pool: Vec::new(),
                unregistered: 0,
                next: 0,
            }),
            ring_words,
        }
    }

    /// 毒は見ない。mutexの下の手順は、どれも途中で止まっても表の約束を壊さない。
    fn shared(&self) -> MutexGuard<'_, Shared> {
        self.lock.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 新しい記録を開き、その持ち主の番号を返す。
    pub(crate) fn open(&self) -> u64 {
        let owner = OWNERS.fetch_add(1, SeqCst);
        self.shared().open.push(owner);
        owner
    }

    /// 採取しなかったSIGPROFの数。登録が見つからなかったものと、答えていないシグナルがなかったものである。
    pub(crate) fn foreign(&self) -> u64 {
        self.foreign.load(SeqCst)
    }

    /// 登録しないで動いた本体を1つ数える。OSがスタックの範囲を答えなかったときに呼ぶ。
    pub(crate) fn count_unregistered(&self) {
        self.shared().unregistered += 1;
    }

    /// 登録を置く。断ったときは、登録しないで動いた本体として数える。同じスレッドの生きた登録は、ハンドルが同じか
    /// 範囲が`hi`を持つもので、どちらでも入れ子として断る。Linuxの最初のスレッドの範囲は、スタックが伸びても`lower`
    /// が下げるまで古い`lo`を持つので、範囲だけでは入れ子を見落としうる。
    fn publish(&self, claim: Claim, state: StateFn) -> Result<&'static Reg, Refusal> {
        let stake = &claim.stake;
        let mut shared = self.shared();
        let refusal = if !stake.holds() {
            Some(Refusal::Bounds)
        } else if !shared.open.contains(&claim.owner) {
            Some(Refusal::Closed)
        } else if shared.regs.iter().any(|entry| {
            let reg = entry.reg;
            reg.live()
                && (reg.thread == stake.thread() || (reg.lo() <= stake.hi() && stake.hi() < reg.hi))
        }) {
            Some(Refusal::Nested)
        } else {
            None
        };
        let free = self.slots.iter().position(|slot| slot.get().is_none());
        let (None, Some(slot)) = (refusal, free) else {
            shared.unregistered += 1;
            drop(shared);
            // 状態の閉包は呼ぶ側のコードなので、mutexの外で落とす
            drop(state);
            return Err(refusal.unwrap_or(Refusal::Full));
        };
        let number = shared.next;
        shared.next += 1;
        let ring = match shared.pool.pop() {
            Some(ring) => ring,
            None => Box::leak(Box::new(Ring::new(self.ring_words))),
        };
        let reg: &'static Reg = Box::leak(Box::new(Reg {
            hi: stake.hi(),
            ring,
            owner: claim.owner,
            id: claim.id,
            reg: number,
            thread: stake.thread(),
            lo: AtomicUsize::new(stake.lo()),
            live: AtomicBool::new(true),
            tick: AtomicU64::new(0),
            walked: AtomicU32::new(0),
            lost: AtomicU64::new(0),
            answered: AtomicU64::new(0),
        }));
        shared.regs.push(Entry {
            reg,
            slot,
            state: Some(state),
            first: stake.first(),
            abandoned: false,
            rest: 0,
            noted: None,
            ended: false,
        });
        self.slots[slot].set(reg);
        Ok(reg)
    }

    /// 登録を置いて`body`を動かし、`body`が戻るときにも巻き戻るときにも退ける。断ったときは、登録せずに`body`を
    /// `None`で動かす。置くことと退くことはこのファイルの外からはこの関数でしかできず、退くのはこの関数の中の
    /// 守りなので、生きた`Reg`を残したまま`body`の外へ出る道はない。`Stake`は`Send`でないので、`body`はその
    /// 範囲とハンドルを読んだスレッドで動き、そのスレッドは退くまで終わらない (docs/spec/profile.mdの「信頼の一覧」)。
    pub(crate) fn published<R>(
        &self,
        claim: Claim,
        state: StateFn,
        body: impl FnOnce(Option<&'static Reg>) -> R,
    ) -> R {
        let Ok(reg) = self.publish(claim, state) else {
            return body(None);
        };
        let _retire = Retire { table: self, reg };
        body(Some(reg))
    }

    /// 登録を退ける。`live`を下ろしてから枠を空にし、状態の閉包を取り出して返す。呼ぶ側はそれをmutexの外で落とす。
    fn retire(&self, reg: &'static Reg) -> Option<StateFn> {
        let mut shared = self.shared();
        let at = shared
            .regs
            .iter()
            .position(|entry| ptr::eq(entry.reg, reg))?;
        let entry = &mut shared.regs[at];
        reg.live.store(false, SeqCst);
        self.slots[entry.slot].clear();
        let state = entry.state.take();
        if entry.abandoned {
            shared.regs.remove(at);
        }
        state
    }

    /// ハンドラの引き方。生きていて、範囲`[lo, hi)`が`sp`を持つ`Reg`を取る。なければ`foreign`を数える。ロックを取らず、
    /// 確保もしない。
    #[cfg_attr(
        not(all(
            any(target_os = "linux", target_os = "macos"),
            any(target_arch = "x86_64", target_arch = "aarch64"),
            not(miri)
        )),
        allow(
            dead_code,
            reason = "only the handler looks up, and only targets with a sampler have it"
        )
    )]
    #[deny(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )]
    pub(crate) fn lookup(&self, sp: usize) -> Option<&'static Reg> {
        for slot in &self.slots {
            if let Some(reg) = slot.get()
                && reg.live()
                && reg.lo() <= sp
                && sp < reg.hi
            {
                return Some(reg);
            }
        }
        self.foreign.fetch_add(1, SeqCst);
        None
    }

    /// ハンドラが、samplerのスレッドの送ったシグナルにまだ答えていなければ、その刻みを返して答えたことにする。答えて
    /// いれば`foreign`を数えて`None`を返す。シグナルは送り手を持たないので、答えていない送りがない間に届いたSIGPROF
    /// (外から届いたもの、同じスレッドの前の登録へ送られて遅れて届いたもの) は採取せず、答えていない送りがある間に届いた
    /// 迷いのSIGPROFはその送りの答えになり、後から届く本物のシグナルが`foreign`に数えられる。どちらでも、どの採取も、その
    /// 登録にシグナルを送った巡りに答え、1つの登録の採取の刻みは増える一方である (docs/spec/profile.mdの「ハンドラ」)。
    /// `answered`の書き手はこの登録のスレッドのハンドラだけで、ハンドラの間はSIGPROFが塞がれるので、読みと書きの間に
    /// 別の書き手は入らない。
    #[cfg_attr(
        not(all(
            any(target_os = "linux", target_os = "macos"),
            any(target_arch = "x86_64", target_arch = "aarch64"),
            not(miri)
        )),
        allow(
            dead_code,
            reason = "only the handler answers, and only targets with a sampler have it"
        )
    )]
    #[deny(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )]
    pub(crate) fn asked(&self, reg: &Reg) -> Option<u64> {
        let tick = reg.tick.load(SeqCst);
        if tick == reg.answered.load(SeqCst) {
            self.foreign.fetch_add(1, SeqCst);
            return None;
        }
        reg.answered.store(tick, SeqCst);
        Some(tick)
    }

    /// Linuxの最初のスレッドの範囲の下の端を、読み直した`[stack]`の行の始まり`line`まで下げる。その登録がまだ
    /// 生きているときだけで、上げることはない。
    pub(crate) fn lower(&self, reg: &Reg, line: Line) {
        let lo = line.lo();
        let shared = self.shared();
        let first = shared
            .regs
            .iter()
            .any(|entry| ptr::eq(entry.reg, reg) && entry.first);
        if first && reg.live() {
            reg.lo.store(reg.lo().min(lo), SeqCst);
        }
    }

    /// mutexの下で、持ち主`owner`の項目を1つずつ`f`に見せる。生きた項目は`Seen::Live`で、刻みが見たことのある退いた
    /// 項目は1回だけ`Seen::Gone`で見せ、`ended`を立てる。どの刻みも見ないまま退いた項目は見せない。
    pub(crate) fn visit(&self, owner: u64, mut f: impl FnMut(Seen<'_>)) {
        let mut shared = self.shared();
        for entry in &mut shared.regs {
            if entry.reg.owner != owner {
                continue;
            }
            if entry.reg.live() {
                f(Seen::Live(Visit { entry }));
            } else if entry.noted.is_some() && !entry.ended {
                entry.ended = true;
                f(Seen::Gone(entry.reg.reg));
            }
        }
    }

    /// 持ち主`owner`の登録の輪を`copy`に渡して写させ、退いて輪が空になった項目を除いて輪を溜めに返す。刻みが見た項目
    /// は、刻みがその退きを見て`End`を書き留めるまで残す。先に除くと、その登録の`End`を書く刻みがなくなる。`close`なら、
    /// 同じ区間で記録を閉じる。生きた項目は捨てた印を付け、その輪は返さない。輪の書き手は、まだ退いていないスレッド
    /// のハンドラだからである。退いた項目は除き、輪を溜めに返す。閉じた持ち主の吸い出しは何もしない。返すのは、同じ
    /// 区間で読んだ、登録しないで動いた本体の数である。
    pub(crate) fn drain(&self, owner: u64, close: bool, mut copy: impl FnMut(&'static Reg)) -> u64 {
        let mut shared = self.shared();
        if !shared.open.contains(&owner) {
            return shared.unregistered;
        }
        for entry in shared.regs.iter().filter(|entry| entry.reg.owner == owner) {
            copy(entry.reg);
        }
        if close {
            shared.open.retain(|&open| open != owner);
            for entry in &mut shared.regs {
                if entry.reg.owner == owner && entry.reg.live() {
                    entry.abandoned = true;
                }
            }
        }
        let Shared { regs, pool, .. } = &mut *shared;
        regs.retain(|entry| {
            let done = entry.reg.owner == owner
                && !entry.reg.live()
                && (close || ((entry.ended || entry.noted.is_none()) && entry.reg.ring.is_empty()));
            if done {
                entry.reg.ring.reset();
                pool.push(entry.reg.ring);
            }
            !done
        });
        shared.unregistered
    }
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::thread;

    /// Miriの漏れの検査は、staticから届く記憶を漏れと数えない。`Reg`と輪はわざと解放しないので、テストは作った`Reg`
    /// をここに置く。輪は、どれもそれを最初に持った`Reg`から届く。
    static KEPT: Mutex<Vec<&'static Reg>> = Mutex::new(Vec::new());

    /// 作った範囲`[lo, hi)`の登録。作ったスレッドのハンドルは範囲の下の端で、範囲ごとに別のスレッドである。
    fn claim(owner: u64, id: u32, lo: usize, hi: usize) -> Claim {
        made_up(owner, id, lo, hi, hi, lo, false)
    }

    fn made_up(
        owner: u64,
        id: u32,
        lo: usize,
        hi: usize,
        top: usize,
        thread: usize,
        first: bool,
    ) -> Claim {
        Claim {
            owner,
            id,
            stake: Stake::made_up(lo, hi, top, thread, first),
        }
    }

    fn state() -> StateFn {
        Box::new(|| 0)
    }

    fn publish(table: &Table, claim: Claim) -> &'static Reg {
        let reg = table.publish(claim, state()).unwrap();
        KEPT.lock().unwrap().push(reg);
        reg
    }

    fn pop(reg: &Reg) -> Vec<u64> {
        let mut out = Vec::new();
        reg.ring.pop(&mut out);
        out
    }

    #[test]
    fn a_retired_reg_is_never_taken() {
        let table = Table::new(4);
        let owner = table.open();
        let reg = publish(&table, claim(owner, 7, 0x1000, 0x2000));
        assert_eq!(
            (reg.owner, reg.id, reg.thread, reg.lo(), reg.hi),
            (owner, 7, 0x1000, 0x1000, 0x2000)
        );
        assert_eq!(
            (
                reg.tick.load(SeqCst),
                reg.walked.load(SeqCst),
                reg.lost.load(SeqCst)
            ),
            (0, 0, 0)
        );
        assert!(reg.live());
        assert!(ptr::eq(table.lookup(0x1800).unwrap(), reg));
        assert!(table.retire(reg).is_some());
        assert!(!reg.live());
        assert!(table.lookup(0x1800).is_none());
    }

    #[test]
    fn a_range_without_sp_is_never_taken() {
        let table = Table::new(4);
        let owner = table.open();
        let reg = publish(&table, claim(owner, 0, 0x1000, 0x2000));
        assert!(table.lookup(0x0fff).is_none());
        assert!(table.lookup(0x2000).is_none());
        assert!(table.lookup(usize::MAX).is_none());
        assert!(ptr::eq(table.lookup(0x1000).unwrap(), reg));
        assert!(ptr::eq(table.lookup(0x1fff).unwrap(), reg));
    }

    #[test]
    fn a_miss_counts_foreign() {
        let table = Table::new(4);
        assert!(table.lookup(0x1000).is_none());
        assert_eq!(table.foreign.load(SeqCst), 1);
        let owner = table.open();
        publish(&table, claim(owner, 0, 0x1000, 0x2000));
        assert!(table.lookup(0x1000).is_some());
        assert_eq!(table.foreign.load(SeqCst), 1);
        assert!(table.lookup(0x3000).is_none());
        assert_eq!(table.foreign.load(SeqCst), 2);
    }

    #[test]
    fn a_slot_is_null_after_retiring() {
        let table = Table::new(4);
        let owner = table.open();
        let reg = publish(&table, claim(owner, 0, 0x1000, 0x2000));
        let held = table.slots.iter().filter_map(RegPtr::get).count();
        assert_eq!(held, 1);
        table.retire(reg);
        assert!(table.slots.iter().all(|slot| slot.get().is_none()));
    }

    #[test]
    fn a_nested_registration_is_refused() {
        let table = Table::new(4);
        let owner = table.open();
        let outer = publish(&table, claim(owner, 0, 0x1000, 0x3000));
        assert_eq!(
            table
                .publish(claim(owner, 0, 0x1000, 0x2000), state())
                .err(),
            Some(Refusal::Nested)
        );
        assert_eq!(table.shared().unregistered, 1);
        table.retire(outer);
        publish(&table, claim(owner, 0, 0x1000, 0x2000));
    }

    /// 同じスレッドの2つ目の登録は、範囲が前の登録の範囲の外でも断る。Linuxの最初のスレッドで、前の登録の`lo`が
    /// まだ下がっていないときに起きる。
    #[test]
    fn a_second_registration_of_a_thread_is_refused_whatever_its_range() {
        let table = Table::new(4);
        let owner = table.open();
        let outer = publish(&table, made_up(owner, 0, 0x8000, 0x9000, 0x9000, 7, true));
        assert_eq!(
            table
                .publish(made_up(owner, 0, 0x6000, 0x7000, 0x9000, 7, true), state())
                .err(),
            Some(Refusal::Nested)
        );
        // ほかのスレッドの、重ならない範囲の登録は断らない
        publish(&table, made_up(owner, 1, 0x2000, 0x3000, 0x3000, 8, false));
        table.retire(outer);
        publish(&table, made_up(owner, 0, 0x6000, 0x7000, 0x9000, 7, true));
    }

    #[test]
    fn a_full_table_is_refused() {
        let table = Table::new(1);
        let owner = table.open();
        let size = 0x1000;
        for k in 0..SLOTS {
            publish(
                &table,
                claim(owner, k as u32, size * (k + 1), size * (k + 2)),
            );
        }
        let beyond = size * (SLOTS + 1);
        assert_eq!(
            table
                .publish(claim(owner, 0, beyond, beyond + size), state())
                .err(),
            Some(Refusal::Full)
        );
        assert_eq!(table.shared().unregistered, 1);
    }

    #[test]
    fn a_ring_returns_to_the_pool_only_drained() {
        let table = Table::new(4);
        let owner = table.open();
        let first = publish(&table, claim(owner, 0, 0x1000, 0x2000));
        assert!(first.ring.push(&[1, 2]));
        table.retire(first);
        // 写さない吸い出しの後も、輪は空でないので返らない
        table.drain(owner, false, |_| {});
        assert!(table.shared().pool.is_empty());
        assert_eq!(table.shared().regs.len(), 1);
        let mut copied = Vec::new();
        table.drain(owner, false, |reg| copied.push((reg.id, pop(reg))));
        assert_eq!(copied, [(0, vec![1, 2])]);
        assert_eq!(table.shared().pool.len(), 1);
        assert!(table.shared().regs.is_empty());
        let second = publish(&table, claim(owner, 1, 0x1000, 0x2000));
        assert!(ptr::eq(second.ring, first.ring));
        assert!(second.ring.is_empty());
        // 生きている登録の輪は、空でも返らない
        table.drain(owner, false, |reg| drop(pop(reg)));
        assert!(table.shared().pool.is_empty());
    }

    #[test]
    fn a_ring_live_at_the_close_is_not_returned() {
        let table = Table::new(4);
        let owner = table.open();
        let live = publish(&table, claim(owner, 0, 0x1000, 0x2000));
        table.drain(owner, true, |reg| drop(pop(reg)));
        assert!(!table.shared().open.contains(&owner));
        table.retire(live);
        assert!(table.shared().pool.is_empty());
        let next = table.open();
        let other = publish(&table, claim(next, 0, 0x1000, 0x2000));
        assert!(!ptr::eq(other.ring, live.ring));
    }

    #[test]
    fn a_closed_owner_is_refused() {
        let table = Table::new(4);
        let owner = table.open();
        let retired = publish(&table, claim(owner, 0, 0x1000, 0x2000));
        table.retire(retired);
        table.drain(owner, true, |_| {});
        // 閉じたときに退いていた項目は除かれ、輪は空にして溜めに返る
        assert!(table.shared().regs.is_empty());
        assert_eq!(table.shared().pool.len(), 1);
        assert_eq!(
            table
                .publish(claim(owner, 0, 0x1000, 0x2000), state())
                .err(),
            Some(Refusal::Closed)
        );
        // 別の表で開いた持ち主も、この表では閉じている
        let elsewhere = Table::new(4).open();
        assert_eq!(
            table
                .publish(claim(elsewhere, 0, 0x1000, 0x2000), state())
                .err(),
            Some(Refusal::Closed)
        );
        assert_eq!(table.shared().unregistered, 2);
    }

    #[test]
    fn an_abandoned_entry_is_removed_by_its_guard() {
        let table = Table::new(4);
        let owner = table.open();
        let reg = publish(&table, claim(owner, 0, 0x1000, 0x2000));
        table.drain(owner, true, |_| {});
        {
            let shared = table.shared();
            assert_eq!(shared.regs.len(), 1);
            assert!(shared.regs.iter().all(|entry| entry.abandoned));
        }
        // 閉じた後の吸い出しは、その項目に触れない
        table.drain(owner, false, |_| panic!("a closed owner is drained"));
        assert!(table.retire(reg).is_some());
        assert!(table.shared().regs.is_empty());
        assert!(table.shared().pool.is_empty());
    }

    #[test]
    fn owners_are_never_reused() {
        let one = Table::new(4);
        let two = Table::new(4);
        let owners = [one.open(), one.open(), two.open(), one.open()];
        for (k, a) in owners.iter().enumerate() {
            assert!(owners[k + 1..].iter().all(|b| a != b));
        }
        assert_eq!(one.shared().open.len(), 3);
    }

    #[test]
    fn lower_only_lowers_a_live_first_entry() {
        let table = Table::new(4);
        let owner = table.open();
        let first = publish(
            &table,
            made_up(owner, 0, 0x8000, 0x9000, 0x9000, 0x8000, true),
        );
        let other = publish(&table, claim(owner, 1, 0x2000, 0x3000));
        table.lower(first, Line::made_up(0x6000));
        assert_eq!(first.lo(), 0x6000);
        assert!(ptr::eq(table.lookup(0x6000).unwrap(), first));
        table.lower(first, Line::made_up(0x7000));
        assert_eq!(first.lo(), 0x6000);
        table.lower(other, Line::made_up(0x1000));
        assert_eq!(other.lo(), 0x2000);
        table.retire(first);
        table.lower(first, Line::made_up(0x5000));
        assert_eq!(first.lo(), 0x6000);
    }

    /// スレッドは互いに重ならない作った範囲で`Reg`を出しては退け、その間に自分の範囲の中と、どの範囲の外の`sp`で引
    /// く。別のスレッドは、スレッド0の`first`の項目を、その下の誰も持たない隙間へ下げ続ける。引いて取れた`Reg`は、ど
    /// れも引いたスレッドの生きた`Reg`である。
    #[test]
    fn interleaved() {
        const THREADS: usize = 3;
        const ROUNDS: usize = 4;
        const SIZE: usize = 0x1000;
        const GAP: usize = 0x1000;
        let base = |i: usize| 0x10_0000 + i * (SIZE + GAP) + GAP;
        let above = base(THREADS) + 8;
        let table = Table::new(2);
        let owner = table.open();
        let published: Mutex<Option<&'static Reg>> = Mutex::new(None);
        thread::scope(|scope| {
            for i in 0..THREADS {
                let (table, published) = (&table, &published);
                scope.spawn(move || {
                    for _ in 0..ROUNDS {
                        let claim = made_up(
                            owner,
                            i as u32,
                            base(i),
                            base(i) + SIZE,
                            base(i) + SIZE,
                            base(i),
                            i == 0,
                        );
                        let reg = table.publish(claim, state()).unwrap();
                        KEPT.lock().unwrap().push(reg);
                        if i == 0 {
                            *published.lock().unwrap() = Some(reg);
                        }
                        for sp in [base(i), base(i) + SIZE - 8] {
                            let taken = table.lookup(sp).unwrap();
                            assert!(ptr::eq(taken, reg) && taken.live());
                            assert_eq!(taken.id, i as u32);
                        }
                        assert!(table.lookup(above).is_none());
                        drop(table.retire(reg));
                        assert!(table.lookup(base(i)).is_none());
                    }
                });
            }
            scope.spawn(|| {
                for k in 1..=2 * ROUNDS {
                    let reg = *published.lock().unwrap();
                    if let Some(reg) = reg {
                        let before = reg.lo();
                        table.lower(reg, Line::made_up(base(0) - 8 * k));
                        assert!(reg.lo() <= before && reg.lo() >= base(0) - GAP);
                    }
                    thread::yield_now();
                }
            });
        });
        assert!(table.slots.iter().all(|slot| slot.get().is_none()));
        assert_eq!(table.shared().regs.len(), THREADS * ROUNDS);
    }

    /// 刻みの巡りのように項目を見て、生きた項目の状態を書き留め、退いた項目の番号を返す。
    fn visit_all(table: &Table, owner: u64) -> Vec<u64> {
        let mut gone = Vec::new();
        table.visit(owner, |seen| match seen {
            Seen::Live(mut visit) => *visit.noted() = Some(RUN),
            Seen::Gone(reg) => gone.push(reg),
        });
        gone
    }

    #[test]
    fn a_signal_is_answered_once() {
        let table = Table::new(4);
        let owner = table.open();
        let reg = publish(&table, claim(owner, 0, 0x1000, 0x2000));
        let before = table.foreign();
        reg.tick.store(5, SeqCst);
        assert_eq!(table.asked(reg), Some(5));
        assert_eq!(table.asked(reg), None);
        reg.tick.store(6, SeqCst);
        assert_eq!(table.asked(reg), Some(6));
        assert_eq!(table.foreign(), before + 1);
    }

    #[test]
    fn a_registration_never_signalled_answers_nothing() {
        let table = Table::new(4);
        let owner = table.open();
        let reg = publish(&table, claim(owner, 0, 0x1000, 0x2000));
        assert_eq!(table.asked(reg), None);
        assert_eq!(table.foreign(), 1);
    }

    #[test]
    fn a_miss_leaves_the_answer_open() {
        let table = Table::new(4);
        let owner = table.open();
        let reg = publish(&table, claim(owner, 0, 0x1000, 0x2000));
        reg.tick.store(5, SeqCst);
        assert!(table.lookup(0x3000).is_none());
        assert_eq!(table.asked(reg), Some(5));
    }

    #[test]
    fn registrations_are_numbered_apart() {
        let table = Table::new(4);
        let one = table.open();
        let two = table.open();
        let a = publish(&table, claim(one, 0, 0x1000, 0x2000));
        let b = publish(&table, claim(two, 0, 0x3000, 0x4000));
        table.retire(a);
        // 同じスレッドの番号で登録し直しても、番号は新しい
        let c = publish(&table, claim(one, 0, 0x1000, 0x2000));
        assert_eq!((a.reg, b.reg, c.reg), (0, 1, 2));
        assert_eq!(a.id, c.id);
    }

    #[test]
    fn a_started_entry_stays_until_its_end_is_seen() {
        let table = Table::new(4);
        let owner = table.open();
        let reg = publish(&table, claim(owner, 0, 0x1000, 0x2000));
        assert!(visit_all(&table, owner).is_empty());
        table.retire(reg);
        table.drain(owner, false, |_| {});
        assert_eq!(table.shared().regs.len(), 1);
        assert!(table.shared().pool.is_empty());
        assert_eq!(visit_all(&table, owner), [reg.reg]);
        table.drain(owner, false, |_| {});
        assert!(table.shared().regs.is_empty());
        assert_eq!(table.shared().pool.len(), 1);
        assert!(visit_all(&table, owner).is_empty());
    }

    #[test]
    fn an_unseen_entry_is_removed_at_the_drain() {
        let table = Table::new(4);
        let owner = table.open();
        let reg = publish(&table, claim(owner, 0, 0x1000, 0x2000));
        table.retire(reg);
        assert!(visit_all(&table, owner).is_empty());
        table.drain(owner, false, |_| {});
        assert!(table.shared().regs.is_empty());
        assert_eq!(table.shared().pool.len(), 1);
    }

    #[test]
    fn a_stack_pointer_above_the_range_is_refused() {
        assert!(!holds(0x1000, 0x3008, 0x3000));
        let table = Table::new(4);
        let owner = table.open();
        let above = made_up(owner, 0, 0x1000, 0x3008, 0x3000, 0x1000, false);
        assert_eq!(table.publish(above, state()).err(), Some(Refusal::Bounds));
        assert_eq!(table.shared().unregistered, 1);
    }

    #[test]
    fn a_stack_pointer_at_the_top_is_accepted() {
        assert!(holds(0x1000, 0x3000, 0x3000));
        assert!(holds(0x1000, 0x2000, 0x3000));
    }

    #[test]
    fn a_stack_pointer_below_the_range_is_refused() {
        assert!(!holds(0x1000, 0x1000, 0x3000));
        assert!(!holds(0x1000, 0x0800, 0x3000));
        let table = Table::new(4);
        let owner = table.open();
        assert_eq!(
            table
                .publish(claim(owner, 0, 0x1000, 0x1000), state())
                .err(),
            Some(Refusal::Bounds)
        );
    }
}
