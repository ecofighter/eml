//! runのカーネルの状態のうちlockの外にあるもの: runの数と、workerごとの位置と一覧の長さ
//! (docs/implementation/architecture.mdの「`eml_steps`の内部」)。

use std::sync::Arc;
use vstd::atomic_ghost::*;
#[allow(unused_imports)]
use vstd::cell::CellId;
use vstd::cell::pcell::{PCell, PointsTo};
#[allow(unused_imports)]
use vstd::prelude::*;

use crate::idle;
use crate::set::Set;
use crate::slot::{Own, Slot};
use crate::verdict;

verus! {

/// 1つのrunのカーネルの状態: lockの外にあるもの、workerごとの欄、眠りの集合。
pub type Parts<N, J> = (Arc<Board>, Vec<Slot<N, J>>, Set);

/// 位置を取り出す関数の答え: 取り出した位置、次の効果が求めたものなら`P`、位置の権利。
pub(crate) type Taken<P> = (At, Option<P>, Tracked<Option<PointsTo<At>>>);

/// `waiting`の中の`sleepers`の単位。下の32ビットが`searching`である。
pub(crate) const SLEEPER: u64 = 0x1_0000_0000;

/// カーネルの呼び出しの間の、workerの位置。位置は次に行う手順で、`idle::step`か`verdict::step`が最後に答えた効果と、
/// それが導く位置である。呼び出しは`pick`で取り、`place`で戻す (docs/spec/scheduler.mdの「眠りと起こし」)。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(inconsistent_fields)]
pub enum At {
    /// `pick`だけがこれを答える: そのworkerはいないか、位置がほかの呼び出しの中にある。
    Out,
    /// 起きて`running`に数えられ、ループか項を動かす。次の手順は入口の最初の手順である: 出すことは`Publish`、空きの
    /// 手順は`Idle`、メインのworkerのparkは`MainPark`から入る。
    Work,
    /// 空きの手順の中: 次に行う効果`e`と、それが導く位置`at`。
    Idle { at: idle::At, e: idle::Effect, sub: Sub },
    /// worker 0の`Sleep`の中の判定: 次に行う効果`e`と、それが導く位置`at`、driverの待ちが行き詰まったか (`stalled`)。
    Verdict { at: verdict::At, stalled: bool, e: verdict::Effect, sub: Mark },
    /// worker 0のほかのworkerが`Work`からworker 0を起こし (`Slot::bye`)、まだ`running`から抜けていない。
    Leaving,
    /// ループを出て`running`から抜けた。どのworkerも`Work`から出るので、眠りの集合にも`waiting`にも何も残さない。
    Left,
}

/// 空きの手順の効果が、2つ以上の呼び出しにまたがって覚えるもの。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sub {
    None,
    /// 走査が、欄`start`から巡る順にほかの欄を`done`個訪れ、まだ何も取っていない。
    Scan { start: u32, done: u32 },
    /// `PassOn`が眠りの集合から取り出したworker。`Wake`がそれを起こす。
    To(u32),
}

/// 判定の効果が、2つ以上の呼び出しにまたがって覚えるもの。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    None,
    /// `Own`の1つ目の呼び出しが読んだもの。2つ目の呼び出しがシェルの事実と合わせて決める。
    Counted(Own),
    /// `Advance`の中で、worker 0が仮想の時計を持つ (`hold`から`free`まで)。
    Holding,
}

// workerごとの位置と一覧の長さ。ほかのworkerのものと同じキャッシュラインに載らないよう、128バイトにそろえる
struct_with_invariants!{
    #[repr(align(128))]
    struct Seat {
        cell: PCell<At>,
        at: AtomicBool<_, Option<PointsTo<At>>, _>,
        listed: AtomicUsize<_, (), _>,
    }

    spec fn wf(&self) -> bool {
        invariant on at with (cell) is (v: bool, g: Option<PointsTo<At>>) {
            match g {
                None => !v,
                Some(p) => v && p.id() == cell.id() && !(*p.value() is Out),
            }
        }

        invariant on listed is (v: usize, g: ()) {
            true
        }
    }
}

struct_with_invariants!{
    /// runのworkerが分け合うカーネルの状態。`running`は眠った形にないworkerの数、`waiting`は上の32ビットが`sleepers`で
    /// 下の32ビットが`searching`、`owed`は`running`を0にしてまだworker 0を起こしていない`Park`の数、`holds`はメイン
    /// のworkerの`Park`がrunの外の待ちを持つかである。どれも`SeqCst`で読み書きする。
    pub struct Board {
        n: usize,
        main: usize,
        virt: bool,
        running: AtomicUsize<_, (), _>,
        waiting: AtomicU64<_, (), _>,
        owed: AtomicUsize<_, (), _>,
        holds: AtomicBool<_, (), _>,
        seats: Vec<Seat>,
    }

    #[verifier::type_invariant]
    spec fn wf(&self) -> bool {
        invariant on running is (v: usize, g: ()) {
            true
        }

        invariant on waiting is (v: u64, g: ()) {
            true
        }

        invariant on owed is (v: usize, g: ()) {
            true
        }

        invariant on holds is (v: bool, g: ()) {
            true
        }

        predicate {
            &&& self.seats@.len() == self.n
            &&& forall|i: int| 0 <= i < self.seats@.len() ==> (#[trigger] self.seats@[i]).wf()
        }
    }
}

impl Board {
    pub closed spec fn workers(&self) -> nat {
        self.n as nat
    }

    pub closed spec fn seat(&self, k: int) -> CellId {
        self.seats@[k].cell.id()
    }

    /// runのworkerの数。worker 0を含む。
    pub fn n(&self) -> (r: usize)
        ensures
            r == self.workers(),
    {
        self.n
    }

    /// 分かれた席のrunのメインのworker。なければ0である (worker 0はメインのworkerでない)。
    pub(crate) fn main(&self) -> usize {
        self.main
    }

    pub(crate) fn virt(&self) -> bool {
        self.virt
    }

    /// worker `k`の位置を取り出す。`k`がworkerでないか、位置がほかの呼び出しの中にあれば`Out`で、許しはない。
    pub(crate) fn pick(&self, k: usize) -> (r: (At, Tracked<Option<PointsTo<At>>>))
        ensures
            r.0 is Out <==> r.1@ is None,
            r.1@ matches Some(p) ==> k < self.workers() && p.id() == self.seat(k as int),
    {
        proof {
            use_type_invariant(self);
        }
        if k >= self.seats.len() {
            return (At::Out, Tracked(None));
        }
        let seat = &self.seats[k];
        let tracked mut out: Option<PointsTo<At>> = None;
        let there =
            atomic_with_ghost!(
            &seat.at => swap(false);
            ghost g => {
                vstd::modes::tracked_swap(&mut out, &mut g);
            }
        );
        if !there {
            return (At::Out, Tracked(None));
        }
        let tracked p = out.tracked_unwrap();
        let v = seat.cell.read(Tracked(&p));
        (v, Tracked(Some(p)))
    }

    /// worker `k`の位置を`v`にして戻す。
    pub(crate) fn place(&self, k: usize, v: At, Tracked(po): Tracked<Option<PointsTo<At>>>)
        requires
            k < self.workers(),
            !(v is Out),
            po matches Some(p) && p.id() == self.seat(k as int),
    {
        proof {
            use_type_invariant(self);
        }
        let tracked mut p = po.tracked_unwrap();
        let seat = &self.seats[k];
        seat.cell.write(Tracked(&mut p), v);
        atomic_with_ghost!(
            &seat.at => store(true);
            ghost g => {
                g = Some(p);
            }
        );
    }

    /// 欄`k`の一覧の長さを書く。欄の区間の中でだけ呼ぶ。
    pub(crate) fn list(&self, k: usize, len: u64) {
        proof {
            use_type_invariant(self);
        }
        if k < self.seats.len() {
            atomic_with_ghost!(
                &self.seats[k].listed => store(len as usize);
                ghost g => {}
            );
        }
    }

    pub(crate) fn running_add(&self) {
        proof {
            use_type_invariant(self);
        }
        atomic_with_ghost!(
            &self.running => fetch_add_wrapping(1);
            ghost g => {}
        );
    }

    /// `running`を1つ減らし、前の値を返す。
    pub(crate) fn running_sub(&self) -> usize {
        proof {
            use_type_invariant(self);
        }
        atomic_with_ghost!(
            &self.running => fetch_sub_wrapping(1);
            ghost g => {}
        )
    }

    pub(crate) fn running_load(&self) -> usize {
        proof {
            use_type_invariant(self);
        }
        atomic_with_ghost!(
            &self.running => load();
            ghost g => {}
        )
    }

    pub(crate) fn owed_add(&self) {
        proof {
            use_type_invariant(self);
        }
        atomic_with_ghost!(
            &self.owed => fetch_add_wrapping(1);
            ghost g => {}
        );
    }

    pub(crate) fn owed_sub(&self) {
        proof {
            use_type_invariant(self);
        }
        atomic_with_ghost!(
            &self.owed => fetch_sub_wrapping(1);
            ghost g => {}
        );
    }

    pub(crate) fn owed_load(&self) -> usize {
        proof {
            use_type_invariant(self);
        }
        atomic_with_ghost!(
            &self.owed => load();
            ghost g => {}
        )
    }

    pub(crate) fn holds_load(&self) -> bool {
        proof {
            use_type_invariant(self);
        }
        atomic_with_ghost!(
            &self.holds => load();
            ghost g => {}
        )
    }

    pub(crate) fn holds_swap(&self, on: bool) -> bool {
        proof {
            use_type_invariant(self);
        }
        atomic_with_ghost!(
            &self.holds => swap(on);
            ghost g => {}
        )
    }

    /// 眠ったworkerがいて探すworkerがいないかを、1回の読みで読む。
    pub(crate) fn probe(&self) -> bool {
        proof {
            use_type_invariant(self);
        }
        let waiting =
            atomic_with_ghost!(
            &self.waiting => load();
            ghost g => {}
        );
        waiting >= SLEEPER && waiting % SLEEPER == 0
    }

    #[inline(always)]
    pub(crate) fn idle_pc(&self, k: usize, at: idle::At) -> idle::Pc {
        idle::Pc { at, worker_0: k == 0, virtual_clock: self.virt }
    }

    /// worker `k`の位置`v`での空きの手順の次の効果が`want`なら、それが導く`Pc`と覚えたもの。`Work`での次の手順は入口
    /// `entry`の最初の手順で、入口のない効果は`None`を渡す。
    #[inline(always)]
    fn idle_on(&self, k: usize, v: At, entry: Option<idle::At>, want: idle::Effect) -> Option<
        (idle::Pc, Sub),
    > {
        match v {
            At::Work => match entry {
                Some(at) => {
                    let r = idle::step(self.idle_pc(k, at), idle::none());
                    if r.1.same(want) {
                        Some((r.0, Sub::None))
                    } else {
                        None
                    }
                },
                None => None,
            },
            At::Idle { at, e, sub } => if e.same(want) {
                Some((self.idle_pc(k, at), sub))
            } else {
                None
            },
            _ => None,
        }
    }

    /// worker `k`の位置を取り出し、次の効果が`want`なら`Some`で、それが導く`Pc`と覚えたものを答える。そうでなければ
    /// 位置を戻して`None`である。
    #[inline(always)]
    pub(crate) fn take_idle(&self, k: usize, entry: Option<idle::At>, want: idle::Effect) -> (r:
        Taken<(idle::Pc, Sub)>)
        ensures
            r.1 is Some ==> !(r.0 is Out) && k < self.workers() && (r.2@ matches Some(p) && p.id()
                == self.seat(k as int)),
    {
        let (v, Tracked(po)) = self.pick(k);
        if matches!(v, At::Out) {
            return (v, None, Tracked(None));
        }
        match self.idle_on(k, v, entry, want) {
            Some(x) => (v, Some(x), Tracked(po)),
            None => {
                self.place(k, v, Tracked(po));
                (v, None, Tracked(None))
            },
        }
    }

    /// `idle::step`の答え`r`を、worker `k`の位置として置く。効果`Work`の答えは`Work`である。
    #[inline(always)]
    pub(crate) fn settle(
        &self,
        k: usize,
        r: (idle::Pc, idle::Effect),
        sub: Sub,
        Tracked(po): Tracked<Option<PointsTo<At>>>,
    )
        requires
            k < self.workers(),
            po matches Some(p) && p.id() == self.seat(k as int),
    {
        let v = match r.1 {
            idle::Effect::Work => At::Work,
            e => At::Idle { at: r.0.at, e, sub },
        };
        self.place(k, v, Tracked(po));
    }

    /// worker 0の位置`v`での判定の次の効果と、それが導く`Pc`と覚えたもの。worker 0の空きの手順の`Sleep`が判定で、その
    /// 次の手順は入口`Start`の最初の手順である。
    fn verdict_next(&self, v: At) -> Option<(verdict::Pc, verdict::Effect, Mark)> {
        match v {
            At::Idle { at: idle::At::Slept, e: idle::Effect::Sleep, .. } => {
                let r = verdict::step(
                    verdict::Pc {
                        at: verdict::At::Start,
                        virtual_clock: self.virt,
                        stalled: false,
                    },
                    verdict::none(),
                );
                Some((r.0, r.1, Mark::None))
            },
            At::Verdict { at, stalled, e, sub } => Some(
                (verdict::Pc { at, virtual_clock: self.virt, stalled }, e, sub),
            ),
            _ => None,
        }
    }

    /// worker 0の位置を取り出し、判定の中なら`Some`で、次の効果、それが導く`Pc`、覚えたものを答える。そうでなければ位置を
    /// 戻して`None`である。
    pub(crate) fn take_verdict(&self) -> (r: Taken<(verdict::Pc, verdict::Effect, Mark)>)
        ensures
            r.1 is Some ==> !(r.0 is Out) && 0 < self.workers() && (r.2@ matches Some(p) && p.id()
                == self.seat(0)),
    {
        let (v, Tracked(po)) = self.pick(0);
        if matches!(v, At::Out) {
            return (v, None, Tracked(None));
        }
        match self.verdict_next(v) {
            Some(x) => (v, Some(x), Tracked(po)),
            None => {
                self.place(0, v, Tracked(po));
                (v, None, Tracked(None))
            },
        }
    }

    /// `verdict::step`の答え`r`を、worker 0の位置として置く。
    pub(crate) fn judged(
        &self,
        r: (verdict::Pc, verdict::Effect),
        sub: Mark,
        Tracked(po): Tracked<Option<PointsTo<At>>>,
    )
        requires
            0 < self.workers(),
            po matches Some(p) && p.id() == self.seat(0),
    {
        self.place(0, At::Verdict { at: r.0.at, stalled: r.0.stalled, e: r.1, sub }, Tracked(po));
    }

    /// worker 0の位置を取り出し、判定の次の効果が`want`で何も覚えていなければ、`Some`でそれが導く`Pc`を答える。そうで
    /// なければ位置を戻して`None`である。
    pub(crate) fn take_effect(&self, want: verdict::Effect) -> (r: (
        Option<verdict::Pc>,
        Tracked<Option<PointsTo<At>>>,
    ))
        ensures
            r.0 is Some ==> 0 < self.workers() && (r.1@ matches Some(p) && p.id() == self.seat(0)),
    {
        let (v, x, Tracked(po)) = self.take_verdict();
        match x {
            Some((pc, e, Mark::None)) => if e.same(want) {
                (Some(pc), Tracked(po))
            } else {
                self.place(0, v, Tracked(po));
                (None, Tracked(None))
            },
            Some(_) => {
                self.place(0, v, Tracked(po));
                (None, Tracked(None))
            },
            None => (None, Tracked(None)),
        }
    }

    /// worker `k`の`waiting`の効果`want`。`waiting`に`d`を足すか (`up`)、引く。どちらもwrappingである。答えは次の効果
    /// で、`None`は誤用である。
    fn wait_count(
        &self,
        k: usize,
        want: idle::Effect,
        entry: Option<idle::At>,
        d: u64,
        up: bool,
    ) -> Option<idle::Effect> {
        let (_, x, Tracked(po)) = self.take_idle(k, entry, want);
        let pc = match x {
            Some((pc, _)) => pc,
            None => {
                return None;
            },
        };
        proof {
            use_type_invariant(self);
        }
        if up {
            atomic_with_ghost!(
                &self.waiting => fetch_add_wrapping(d);
                ghost g => {}
            );
        } else {
            atomic_with_ghost!(
                &self.waiting => fetch_sub_wrapping(d);
                ghost g => {}
            );
        }
        let r = idle::step(pc, idle::none());
        self.settle(k, r, Sub::None, Tracked(po));
        Some(r.1)
    }

    /// worker `k`の`IncSleepers`。空きの手順の入口`Idle`の最初の効果でもある。答えは次の効果で、`None`は誤用である。
    pub fn raise_sleepers(&self, k: usize) -> Option<idle::Effect> {
        self.wait_count(k, idle::Effect::IncSleepers, Some(idle::At::Idle), SLEEPER, true)
    }

    /// worker `k`の`DecSleepers`。答えは次の効果で、`None`は誤用である。
    pub fn lower_sleepers(&self, k: usize) -> Option<idle::Effect> {
        self.wait_count(k, idle::Effect::DecSleepers, None, SLEEPER, false)
    }

    /// worker `k`の`IncSearching`。答えは次の効果で、`None`は誤用である。
    pub fn raise_searching(&self, k: usize) -> Option<idle::Effect> {
        self.wait_count(k, idle::Effect::IncSearching, None, 1, true)
    }

    /// worker `k`の`DecSearching`。答えは次の効果で、`None`は誤用である。
    pub fn lower_searching(&self, k: usize) -> Option<idle::Effect> {
        self.wait_count(k, idle::Effect::DecSearching, None, 1, false)
    }

    /// worker `k`の走査の`done`回目の訪問 (0から数える) の欄。走査は欄`start`から始め、ほかの欄を番号の巡る順に訪れる。
    /// 範囲の外なら`None`である。
    pub(crate) fn scan_slot(&self, k: usize, start: usize, done: usize) -> Option<usize> {
        let n = self.n;
        if k >= n || start >= n || start == k || n < 2 {
            return None;
        }
        let others = n - 1;
        if done >= others {
            return None;
        }
        // `k`を除いたほかの欄の並びでの、`start`の位置

        let first = if start < k {
            start
        } else {
            start - 1
        };
        let i = if first < others - done {
            first + done
        } else {
            first - (others - done)
        };
        Some(
            if i < k {
                i
            } else {
                i + 1
            },
        )
    }

    /// 何も取らなかった走査を、ほかの欄をすべて訪れた後に終える。ほかの欄のないrunの走査は、これだけである。答えは次の
    /// 効果で、`None`は誤用である。
    pub fn scan_end(&self, k: usize) -> Option<idle::Effect> {
        let (v, x, Tracked(po)) = self.take_idle(k, None, idle::Effect::Scan);
        let (pc, sub) = match x {
            Some(x) => x,
            None => {
                return None;
            },
        };
        let done: usize = match sub {
            Sub::None => 0,
            Sub::Scan { done, .. } => done as usize,
            Sub::To(_) => {
                self.place(k, v, Tracked(po));
                return None;
            },
        };
        if done != self.n - 1 {
            self.place(k, v, Tracked(po));
            return None;
        }
        let r = idle::step(pc, idle::Seen { took: false, ..idle::none() });
        self.settle(k, r, Sub::None, Tracked(po));
        Some(r.1)
    }

    /// 判定の`Count`: 眠った形にないworkerがあるかを読む。答えは次の効果で、`None`は誤用である。
    pub fn count(&self) -> Option<verdict::Effect> {
        let (x, Tracked(po)) = self.take_effect(verdict::Effect::Count);
        let pc = match x {
            Some(pc) => pc,
            None => {
                return None;
            },
        };
        let running = self.running_load();
        let r = verdict::step(
            pc,
            verdict::Seen { others_running: running != 0, ..verdict::none() },
        );
        self.judged(r, Mark::None, Tracked(po));
        Some(r.1)
    }

    /// どれかの欄の一覧に仕事があるか。各欄の長さをlockなしで読む。
    fn listed_any(&self) -> bool {
        proof {
            use_type_invariant(self);
        }
        let mut i: usize = 0;
        while i < self.seats.len()
            invariant
                i <= self.seats@.len(),
                forall|j: int| 0 <= j < self.seats@.len() ==> (#[trigger] self.seats@[j]).wf(),
            decreases self.seats@.len() - i,
        {
            let listed =
                atomic_with_ghost!(
                &self.seats[i].listed => load();
                ghost g => {}
            );
            if listed != 0 {
                return true;
            }
            i += 1;
        }
        false
    }

    /// 判定の`Lists`: どれかの欄の一覧に仕事があるかを読む。答えは次の効果で、`None`は誤用である。
    pub fn lists(&self) -> Option<verdict::Effect> {
        let (x, Tracked(po)) = self.take_effect(verdict::Effect::Lists);
        let pc = match x {
            Some(pc) => pc,
            None => {
                return None;
            },
        };
        let listed = self.listed_any();
        let r = verdict::step(pc, verdict::Seen { listed, ..verdict::none() });
        self.judged(r, Mark::None, Tracked(po));
        Some(r.1)
    }

    /// 判定の`Registry`: シェルが登録表の区間で読んだもの`r`を受け取る。答えは次の効果で、`None`は誤用である。
    pub fn registry(&self, r: verdict::Registered) -> Option<verdict::Effect> {
        let (x, Tracked(po)) = self.take_effect(verdict::Effect::Registry);
        let pc = match x {
            Some(pc) => pc,
            None => {
                return None;
            },
        };
        let r = verdict::step(
            pc,
            verdict::Seen {
                timer: r.timer,
                ops: r.ops,
                signal_waiters: r.signal_waiters,
                root: r.root,
                ..verdict::none()
            },
        );
        self.judged(r, Mark::None, Tracked(po));
        Some(r.1)
    }

    /// `WaitUntil`か`Advance`のdriverの待ちの後の手順。`stalled`は待ちが何も進められないと答えたかである。`Advance`では
    /// `free`の後に呼ぶ。答えは次の効果で、`None`は誤用である。
    pub fn after_wait(&self, stalled: bool) -> Option<verdict::Effect> {
        let (v, x, Tracked(po)) = self.take_verdict();
        let pc = match x {
            Some((pc, e, Mark::None)) => match e {
                verdict::Effect::WaitUntil | verdict::Effect::Advance => pc,
                _ => {
                    self.place(0, v, Tracked(po));
                    return None;
                },
            },
            Some(_) => {
                self.place(0, v, Tracked(po));
                return None;
            },
            None => {
                return None;
            },
        };
        let r = verdict::step(pc, verdict::Seen { stalled, ..verdict::none() });
        self.judged(r, Mark::None, Tracked(po));
        Some(r.1)
    }

    /// `holds`を立て、前の値を返す。
    pub fn raise_holds(&self) -> bool {
        self.holds_swap(true)
    }

    /// `holds`を読む。
    pub fn holds(&self) -> bool {
        self.holds_load()
    }

    /// `n`個のworkerのrunのカーネルの状態。`main`は分かれた席のメインのworkerで、なければ0、`virt`はrunが仮想の時計で
    /// 動くかである。`n`が0か、数が溢れうるほど大きければ`None`である。
    pub fn new<N, J>(n: usize, main: usize, virt: bool) -> (r: Option<Parts<N, J>>)
        ensures
            r matches Some((board, slots, set)) ==> {
                &&& slots.len() == n
                &&& forall|i: int| 0 <= i < n ==> (#[trigger] slots[i]).wf()
                &&& set.wf()
            },
    {
        if n == 0 || n > usize::MAX / 2 {
            return None;
        }
        let mut seats: Vec<Seat> = Vec::new();
        let mut i: usize = 0;
        while i < n
            invariant
                i <= n,
                seats@.len() == i,
                forall|j: int| 0 <= j < i ==> (#[trigger] seats@[j]).wf(),
            decreases n - i,
        {
            let (cell, Tracked(p)) = PCell::new(At::Work);
            let at = AtomicBool::new(Ghost(cell), true, Tracked(Some(p)));
            let listed = AtomicUsize::new(Ghost(()), 0, Tracked(()));
            let seat = Seat { cell, at, listed };
            assert(seat.wf());
            let ghost before = seats@;
            seats.push(seat);
            assert(forall|j: int| 0 <= j < i ==> #[trigger] seats@[j] == before[j]);
            i += 1;
        }
        let board = Arc::new(
            Board {
                n,
                main,
                virt,
                running: AtomicUsize::new(Ghost(()), n, Tracked(())),
                waiting: AtomicU64::new(Ghost(()), 0, Tracked(())),
                owed: AtomicUsize::new(Ghost(()), 0, Tracked(())),
                holds: AtomicBool::new(Ghost(()), false, Tracked(())),
                seats,
            },
        );
        let mut slots: Vec<Slot<N, J>> = Vec::new();
        let mut i: usize = 0;
        while i < n
            invariant
                i <= n,
                slots@.len() == i,
                board.workers() == n,
                forall|j: int| 0 <= j < i ==> (#[trigger] slots@[j]).wf(),
            decreases n - i,
        {
            let slot = Slot::fresh(board.clone(), i);
            let ghost before = slots@;
            slots.push(slot);
            assert(forall|j: int| 0 <= j < i ==> #[trigger] slots@[j] == before[j]);
            i += 1;
        }
        let set = Set::fresh(board.clone());
        Some((board, slots, set))
    }
}

} // verus!
