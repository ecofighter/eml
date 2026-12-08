//! カーネルが行う手順の状態機械`proto`とその不変条件 (docs/implementation/architecture.mdの「`eml_steps`の内部」)。
//! カーネルの状態のトークンはこの機械のもので、カーネルの関数が状態に触れるたびに機械の遷移を1つ行う。

use verus_state_machines_macros::tokenized_state_machine;
#[allow(unused_imports)]
use vstd::prelude::*;

use crate::idle;
use crate::verdict;

verus! {

/// 欄のうち機械が見るもの。`inbox`は受け箱の長さで、`advancing`はworker 0の欄だけで使う。
pub ghost struct SlotG {
    pub sleeping: bool,
    pub woken: bool,
    pub inbox: nat,
    pub advancing: bool,
}

/// runの語`waiting`の2つの数。
pub ghost struct Waiting {
    pub sleepers: nat,
    pub searching: nat,
}

/// 空きの手順の効果が覚えるもの。`Mid1`と`Mid2`は1回の`Park`の呼び出しの中だけにある: `Mid1`は眠った形になって
/// `owed`を上げ、まだ`running`を減らしていない。`Mid2`は`running`を減らして0にならず、まだ`owed`を下げていない。
pub ghost enum ISub {
    None,
    Scan { start: nat, done: nat },
    Carry { t: nat },
    Mid1,
    Mid2,
}

/// 判定の効果が覚えるもの。`OwnA`と`OwnB`は`Own`の1つ目の呼び出しの中だけにあり、`Owned`はその呼び出しが読んだもの
/// である。`Holding`は`hold`から`free`までである。
pub ghost enum VSub {
    None,
    OwnA { zero: bool },
    OwnB { zero: bool, owed0: bool },
    Owned { inbox: bool, woken: bool, running: bool, owed: bool, holds: bool },
    Holding,
}

/// workerの位置。位置は次に行う手順で、`idle::step_spec`か`verdict::step_spec`が最後に答えた効果`e`と、それが導く
/// 位置`pc`である。効果`Work`の答えは`Work`にする。`Verdict`はworker 0の`Sleep`の中の判定である。
#[allow(inconsistent_fields)]
pub ghost enum Pos {
    Work,
    Idle { pc: idle::Pc, e: idle::Effect, sub: ISub },
    Verdict { pc: verdict::Pc, e: verdict::Effect, sub: VSub },
    Leaving,
    Left,
}

/// 何も読んでいない`idle::Seen`。
pub open spec fn unread() -> idle::Seen {
    idle::unread()
}

/// 空きの手順の答え`r`を、覚えるもの`sub`とともに位置にする。
pub open spec fn put(r: (idle::Pc, idle::Effect), sub: ISub) -> Pos {
    if r.1 == idle::Effect::Work {
        Pos::Work
    } else {
        Pos::Idle { pc: r.0, e: r.1, sub }
    }
}

pub open spec fn norm(r: (idle::Pc, idle::Effect)) -> Pos {
    put(r, ISub::None)
}

pub open spec fn judged(r: (verdict::Pc, verdict::Effect)) -> Pos {
    Pos::Verdict { pc: r.0, e: r.1, sub: VSub::None }
}

/// worker `k`の入口`at`の最初の手順。
pub open spec fn entry(k: nat, virt: bool, at: idle::At) -> (idle::Pc, idle::Effect) {
    idle::step_spec(idle::Pc { at, worker_0: k == 0, virtual_clock: virt }, unread())
}

/// 判定の入口`Start`の最初の手順。
pub open spec fn start(virt: bool) -> (verdict::Pc, verdict::Effect) {
    verdict::step_spec(
        verdict::Pc { at: verdict::At::Start, virtual_clock: virt, stalled: false },
        verdict::unread(),
    )
}

/// `Park`の呼び出しの中で、最初の手順の後。
pub open spec fn mid(h: Pos) -> bool {
    h is Idle && (h->Idle_sub is Mid1 || h->Idle_sub is Mid2)
}

pub open spec fn mid1(h: Pos) -> bool {
    h is Idle && h->Idle_sub is Mid1
}

/// 次の効果が`WakeZero`である: `running`を0にして、まだworker 0を起こしていない。
pub open spec fn owes(h: Pos) -> bool {
    h is Idle && h->Idle_e == idle::Effect::WakeZero
}

pub open spec fn slept(h: Pos) -> bool {
    h is Idle && h->Idle_e == idle::Effect::Sleep
}

pub open spec fn risen(h: Pos) -> bool {
    h is Idle && h->Idle_e == idle::Effect::Gate
}

/// `Park`の最初の手順から時計の門を通るまで。
pub open spec fn resting(h: Pos) -> bool {
    mid(h) || owes(h) || slept(h) || risen(h)
}

/// workerが眠った形でいられる位置。worker 0の眠りは判定である。
pub open spec fn parked(k: nat, h: Pos) -> bool {
    if k == 0 {
        (slept(h) && h->Idle_pc.at is Slept) || h is Verdict
    } else {
        mid(h) || owes(h) || slept(h)
    }
}

/// `sleepers`に数えられている。worker 0の判定は空きの手順の`Sleep`の中にある。
pub open spec fn sleeper(h: Pos) -> bool {
    match h {
        Pos::Idle { pc, .. } => idle::sleeper_at(pc.at),
        Pos::Verdict { .. } => true,
        _ => false,
    }
}

/// `searching`に数えられている。
pub open spec fn searcher(h: Pos) -> bool {
    match h {
        Pos::Idle { pc, .. } => idle::searcher_at(pc.at),
        _ => false,
    }
}

/// 眠りの集合から`k`を除く。`k`がいなければ何も変えない。
pub open spec fn unlist(s: Seq<nat>, k: nat) -> Seq<nat> {
    if s.contains(k) {
        s.remove(s.index_of(k))
    } else {
        s
    }
}

pub open spec fn holding(h: Pos) -> bool {
    h is Verdict && h->Verdict_sub is Holding
}

/// worker 0が`Count`で0を読んだ後、`Own`の1つ目の呼び出しの前。
pub open spec fn counted(h: Pos) -> bool {
    &&& h is Verdict
    &&& h->Verdict_sub is None
    &&& h->Verdict_e == verdict::Effect::Lists || (h->Verdict_e == verdict::Effect::Registry
        && h->Verdict_pc.at is Registered) || h->Verdict_e == verdict::Effect::Own
}

/// worker 0が`Count`で0を読んだ後、`Own`がまだ自分の欄を読んでいない。
pub open spec fn zeroed(h: Pos) -> bool {
    ||| counted(h)
    ||| h is Verdict && h->Verdict_sub == (VSub::OwnA { zero: true })
    ||| h is Verdict && h->Verdict_sub is OwnB && h->Verdict_sub->OwnB_zero
}

/// `Own`が読んだものが静かである。
pub open spec fn quiet(h: Pos) -> bool {
    &&& h is Verdict
    &&& h->Verdict_sub is Owned
    &&& !h->Verdict_sub->Owned_inbox
    &&& !h->Verdict_sub->Owned_woken
    &&& !h->Verdict_sub->Owned_running
    &&& !h->Verdict_sub->Owned_owed
}

pub open spec fn terminal(e: verdict::Effect) -> bool {
    e == verdict::Effect::Restart || e == verdict::Effect::RootClosed || e == verdict::Effect::Stop
        || e == verdict::Effect::Deadlock
}

/// 空きの手順の効果`e`が導く位置。`step_spec`の答えはどれもこれを満たす。
pub open spec fn ipair(at: idle::At, e: idle::Effect) -> bool {
    match e {
        idle::Effect::Push => at is Pushed,
        idle::Effect::PassOn => at is PassedOn,
        idle::Effect::Wake => at is Woke,
        idle::Effect::IncSleepers => at is RaisedSleepers,
        idle::Effect::DecSleepers => at is LoweredSleepers,
        idle::Effect::IncSearching => at is RaisedSearching,
        idle::Effect::DecSearching => at is LoweredSearching || at is Found,
        idle::Effect::Enlist => at is Enlisted,
        idle::Effect::Delist => at is Delisted,
        idle::Effect::Scan => at is Scanned || at is Searched,
        idle::Effect::Park => at is Parked || at is MainParked,
        idle::Effect::WakeZero => at is WokeZero || at is MainWokeZero,
        idle::Effect::Sleep => at is Slept || at is MainSlept,
        idle::Effect::Gate => at is Risen || at is MainRisen,
        idle::Effect::Work => at is Done,
    }
}

/// 判定の効果`e`が導く位置。
pub open spec fn vpair(at: verdict::At, e: verdict::Effect) -> bool {
    match at {
        verdict::At::Start => false,
        verdict::At::Counted => e == verdict::Effect::Count,
        verdict::At::Listed => e == verdict::Effect::Lists,
        verdict::At::Busy => e == verdict::Effect::Registry,
        verdict::At::Registered => e == verdict::Effect::Registry,
        verdict::At::Owned(_) => e == verdict::Effect::Own,
        verdict::At::Waited => e == verdict::Effect::Wait,
        verdict::At::WaitedUntil => e == verdict::Effect::WaitUntil,
        verdict::At::Advanced => e == verdict::Effect::Advance,
        verdict::At::End => terminal(e),
    }
}

/// 位置が持ち主`k`の種類のものである。
pub open spec fn typed(k: nat, h: Pos, virt: bool) -> bool {
    match h {
        Pos::Idle { pc, e, sub } => {
            &&& pc.worker_0 == (k == 0)
            &&& pc.virtual_clock == virt
            &&& e != idle::Effect::Work
            &&& ipair(pc.at, e)
            &&& (sub is Mid1 || sub is Mid2) ==> e == idle::Effect::Park && k != 0
        },
        Pos::Verdict { pc, e, sub } => {
            &&& k == 0
            &&& pc.virtual_clock == virt
            &&& vpair(pc.at, e)
            &&& (sub is OwnA || sub is OwnB || sub is Owned) ==> e == verdict::Effect::Own
            &&& sub is Holding ==> e == verdict::Effect::Advance
        },
        Pos::Leaving => k != 0,
        _ => true,
    }
}

pub proof fn ipair_step(pc: idle::Pc, s: idle::Seen)
    ensures
        ipair(idle::step_spec(pc, s).0.at, idle::step_spec(pc, s).1),
        idle::step_spec(pc, s).0.worker_0 == pc.worker_0,
        idle::step_spec(pc, s).0.virtual_clock == pc.virtual_clock,
{
}

pub proof fn vpair_step(pc: verdict::Pc, s: verdict::Seen)
    ensures
        vpair(verdict::step_spec(pc, s).0.at, verdict::step_spec(pc, s).1),
        verdict::step_spec(pc, s).0.virtual_clock == pc.virtual_clock,
{
}

pub open spec fn run1(s: SlotG, h: Pos) -> nat {
    match h {
        Pos::Left => 0nat,
        _ => (if s.sleeping {
            0nat
        } else {
            1nat
        }) + (if mid1(h) {
            1nat
        } else {
            0nat
        }),
    }
}

pub open spec fn owe1(h: Pos) -> nat {
    if mid(h) || owes(h) {
        1nat
    } else {
        0nat
    }
}

pub open spec fn sleep1(h: Pos) -> nat {
    if sleeper(h) {
        1nat
    } else {
        0nat
    }
}

pub open spec fn search1(h: Pos) -> nat {
    if searcher(h) {
        1nat
    } else {
        0nat
    }
}

pub open spec fn run_sum(s: Map<nat, SlotG>, h: Map<nat, Pos>, i: nat) -> nat
    decreases i,
{
    if i == 0 {
        0
    } else {
        run_sum(s, h, (i - 1) as nat) + run1(s[(i - 1) as nat], h[(i - 1) as nat])
    }
}

pub open spec fn owe_sum(h: Map<nat, Pos>, i: nat) -> nat
    decreases i,
{
    if i == 0 {
        0
    } else {
        owe_sum(h, (i - 1) as nat) + owe1(h[(i - 1) as nat])
    }
}

pub open spec fn sleep_sum(h: Map<nat, Pos>, i: nat) -> nat
    decreases i,
{
    if i == 0 {
        0
    } else {
        sleep_sum(h, (i - 1) as nat) + sleep1(h[(i - 1) as nat])
    }
}

pub open spec fn search_sum(h: Map<nat, Pos>, i: nat) -> nat
    decreases i,
{
    if i == 0 {
        0
    } else {
        search_sum(h, (i - 1) as nat) + search1(h[(i - 1) as nat])
    }
}

/// 下の`i`個で`k`のほかは同じ2つの状態の和は、`k`の項だけ違う。
pub proof fn run_sum_at(
    s1: Map<nat, SlotG>,
    h1: Map<nat, Pos>,
    s2: Map<nat, SlotG>,
    h2: Map<nat, Pos>,
    k: nat,
    i: nat,
)
    requires
        forall|j: nat| j < i && j != k ==> s1[j] == s2[j] && h1[j] == h2[j],
    ensures
        k < i ==> run_sum(s2, h2, i) + run1(s1[k], h1[k]) == run_sum(s1, h1, i) + run1(
            s2[k],
            h2[k],
        ),
        k >= i ==> run_sum(s2, h2, i) == run_sum(s1, h1, i),
    decreases i,
{
    if i > 0 {
        run_sum_at(s1, h1, s2, h2, k, (i - 1) as nat);
    }
}

pub proof fn run_sum_le(s: Map<nat, SlotG>, h: Map<nat, Pos>, i: nat)
    ensures
        run_sum(s, h, i) <= 2 * i,
    decreases i,
{
    if i > 0 {
        run_sum_le(s, h, (i - 1) as nat);
    }
}

pub proof fn run_sum_ge(s: Map<nat, SlotG>, h: Map<nat, Pos>, k: nat, i: nat)
    requires
        k < i,
    ensures
        run_sum(s, h, i) >= run1(s[k], h[k]),
        run_sum(s, h, i) + 2 <= 2 * i + run1(s[k], h[k]),
    decreases i,
{
    if i - 1 > k {
        run_sum_ge(s, h, k, (i - 1) as nat);
    } else {
        run_sum_le(s, h, (i - 1) as nat);
    }
}

pub proof fn owe_sum_at(h1: Map<nat, Pos>, h2: Map<nat, Pos>, k: nat, i: nat)
    requires
        forall|j: nat| j < i && j != k ==> h1[j] == h2[j],
    ensures
        k < i ==> owe_sum(h2, i) + owe1(h1[k]) == owe_sum(h1, i) + owe1(h2[k]),
        k >= i ==> owe_sum(h2, i) == owe_sum(h1, i),
    decreases i,
{
    if i > 0 {
        owe_sum_at(h1, h2, k, (i - 1) as nat);
    }
}

pub proof fn owe_sum_le(h: Map<nat, Pos>, i: nat)
    ensures
        owe_sum(h, i) <= i,
    decreases i,
{
    if i > 0 {
        owe_sum_le(h, (i - 1) as nat);
    }
}

pub proof fn owe_sum_ge(h: Map<nat, Pos>, k: nat, i: nat)
    requires
        k < i,
    ensures
        owe_sum(h, i) >= owe1(h[k]),
        owe_sum(h, i) + 1 <= i + owe1(h[k]),
    decreases i,
{
    if i - 1 > k {
        owe_sum_ge(h, k, (i - 1) as nat);
    } else {
        owe_sum_le(h, (i - 1) as nat);
    }
}

pub proof fn waits_at(h1: Map<nat, Pos>, h2: Map<nat, Pos>, k: nat, i: nat)
    requires
        forall|j: nat| j < i && j != k ==> h1[j] == h2[j],
    ensures
        k < i ==> sleep_sum(h2, i) + sleep1(h1[k]) == sleep_sum(h1, i) + sleep1(h2[k]),
        k < i ==> search_sum(h2, i) + search1(h1[k]) == search_sum(h1, i) + search1(h2[k]),
        k >= i ==> sleep_sum(h2, i) == sleep_sum(h1, i) && search_sum(h2, i) == search_sum(h1, i),
    decreases i,
{
    if i > 0 {
        waits_at(h1, h2, k, (i - 1) as nat);
    }
}

pub proof fn waits_le(h: Map<nat, Pos>, i: nat)
    ensures
        sleep_sum(h, i) <= i,
        search_sum(h, i) <= i,
    decreases i,
{
    if i > 0 {
        waits_le(h, (i - 1) as nat);
    }
}

pub proof fn waits_ge(h: Map<nat, Pos>, k: nat, i: nat)
    requires
        k < i,
    ensures
        sleep_sum(h, i) >= sleep1(h[k]),
        search_sum(h, i) >= search1(h[k]),
    decreases i,
{
    if i - 1 > k {
        waits_ge(h, k, (i - 1) as nat);
    }
}

pub open spec fn fill<V>(n: nat, v: V) -> Map<nat, V>
    decreases n,
{
    if n == 0 {
        Map::empty()
    } else {
        fill((n - 1) as nat, v).insert((n - 1) as nat, v)
    }
}

pub proof fn fill_is<V>(n: nat, v: V)
    ensures
        forall|k: nat| #[trigger] fill(n, v).dom().contains(k) <==> k < n,
        forall|k: nat| k < n ==> #[trigger] fill(n, v)[k] == v,
    decreases n,
{
    broadcast use vstd::map::group_map_lemmas;

    if n > 0 {
        let m = fill((n - 1) as nat, v);
        fill_is((n - 1) as nat, v);
        assert forall|k: nat| #[trigger] fill(n, v).dom().contains(k) <==> k < n by {
            assert(m.dom().contains(k) <==> k < n - 1);
        }
        assert forall|k: nat| k < n implies #[trigger] fill(n, v)[k] == v by {
            if k < n - 1 {
                assert(m[k] == v);
            }
        }
    }
}

pub proof fn rest_after_remove<V>(m0: Map<nat, V>, m1: Map<nat, V>, i: nat, n: nat, v: V)
    requires
        m1 == m0.remove(i),
        forall|k: nat| i <= k < n ==> (#[trigger] m0.dom().contains(k)) && m0[k] == v,
    ensures
        forall|k: nat| i + 1 <= k < n ==> (#[trigger] m1.dom().contains(k)) && m1[k] == v,
{
    broadcast use vstd::map::group_map_lemmas;

    assert forall|k: nat| i + 1 <= k < n implies (#[trigger] m1.dom().contains(k)) && m1[k]
        == v by {
        assert(m0.dom().contains(k));
        assert(k != i);
        assert(m0.remove(i).dom().contains(k));
        assert(m0.remove(i)[k] == m0[k]);
    }
}

pub proof fn fresh_sums(s: Map<nat, SlotG>, h: Map<nat, Pos>, i: nat)
    requires
        forall|k: nat| k < i ==> !(#[trigger] s[k]).sleeping && h[k] is Work,
    ensures
        run_sum(s, h, i) == i,
        owe_sum(h, i) == 0,
        sleep_sum(h, i) == 0,
        search_sum(h, i) == 0,
    decreases i,
{
    if i > 0 {
        fresh_sums(s, h, (i - 1) as nat);
    }
}

/// どれかの位置の次の効果が`WakeZero`である。
pub open spec fn owing_any(h: Map<nat, Pos>, n: nat) -> bool {
    exists|k: nat| k < n && owes(#[trigger] h[k])
}

/// `k`のほかは同じ位置で、`k`が`WakeZero`を負っていたならまだ負っている。
pub proof fn owing_kept(h1: Map<nat, Pos>, h2: Map<nat, Pos>, k: nat, n: nat)
    requires
        forall|j: nat| j < n && j != k ==> h1[j] == h2[j],
        owes(h1[k]) ==> owes(h2[k]),
    ensures
        owing_any(h1, n) ==> owing_any(h2, n),
{
    if owing_any(h1, n) {
        let w = choose|w: nat| w < n && owes(#[trigger] h1[w]);
        assert(owes(h2[w]));
    }
}

/// `WakeZero`を負う位置があれば`owed`は0でない。
pub proof fn owing_counts(h: Map<nat, Pos>, n: nat)
    requires
        owing_any(h, n),
    ensures
        owe_sum(h, n) >= 1,
{
    let w = choose|w: nat| w < n && owes(#[trigger] h[w]);
    owe_sum_ge(h, w, n);
}

tokenized_state_machine!{ proto {
    fields {
        #[sharding(constant)]
        pub n: nat,
        /// 分かれた席のメインのworker。なければ0である。
        #[sharding(constant)]
        pub mw: nat,
        /// runは仮想の時計で動く。
        #[sharding(constant)]
        pub virt: bool,
        #[sharding(variable)]
        pub running: nat,
        #[sharding(variable)]
        pub waiting: Waiting,
        #[sharding(variable)]
        pub owed: nat,
        #[sharding(map)]
        pub slots: Map<nat, SlotG>,
        /// 眠りの集合の並び。`pop`は末尾を取る。
        #[sharding(variable)]
        pub set: Seq<nat>,
        #[sharding(map)]
        pub hands: Map<nat, Pos>,
        /// worker 0が0を読んだ最後の`Count`から、worker 0のほかのworkerはみな眠った形のままである。
        #[sharding(not_tokenized)]
        pub calm: bool,
        /// 最後の`Own`が`running`を読んだときの`calm`。
        #[sharding(not_tokenized)]
        pub calm1: bool,
        /// 最後の`Own`が`running`を読んだとき、どれかの位置が`WakeZero`を負っていた。
        #[sharding(not_tokenized)]
        pub owing1: bool,
    }

    pub open spec fn owing(&self) -> bool {
        owing_any(self.hands, self.n)
    }

    #[invariant]
    pub fn shape(&self) -> bool {
        &&& self.n >= 1
        &&& forall|k: nat| self.slots.dom().contains(k) <==> k < self.n
        &&& forall|k: nat| self.hands.dom().contains(k) <==> k < self.n
        &&& forall|k: nat| k < self.n ==> typed(k, #[trigger] self.hands[k], self.virt)
    }

    #[invariant]
    pub fn counts(&self) -> bool {
        &&& self.running == run_sum(self.slots, self.hands, self.n)
        &&& self.owed == owe_sum(self.hands, self.n)
    }

    #[invariant]
    pub fn waits(&self) -> bool {
        &&& self.waiting.sleepers == sleep_sum(self.hands, self.n)
        &&& self.waiting.searching == search_sum(self.hands, self.n)
    }

    #[invariant]
    pub fn asleep(&self) -> bool {
        forall|k: nat| k < self.n && (#[trigger] self.slots[k]).sleeping ==> {
            &&& parked(k, self.hands[k])
            &&& !self.slots[k].woken
            &&& self.slots[k].inbox == 0
        }
    }

    /// 時計の止め: worker 0が時計を持つ間、ほかのworkerはみな休んでいる。
    #[invariant]
    pub fn hold_rests(&self) -> bool {
        &&& self.slots[0].advancing <==> holding(self.hands[0])
        &&& holding(self.hands[0]) ==> self.virt
        &&& holding(self.hands[0]) ==> forall|k: nat|
            0 < k < self.n ==> resting(#[trigger] self.hands[k]) || self.hands[k] is Left
    }

    #[invariant]
    pub fn calm_means(&self) -> bool {
        self.calm ==> forall|k: nat| 0 < k < self.n ==> (#[trigger] self.slots[k]).sleeping
            || self.hands[k] is Left
    }

    /// `bye`から`leave`までのworkerは、0を読んだ判定のためにworker 0の欄に`woken`を残している。
    #[invariant]
    pub fn leaving(&self) -> bool {
        forall|k: nat| k < self.n && #[trigger] self.hands[k] is Leaving && zeroed(self.hands[0])
            ==> self.slots[0].woken
    }

    #[invariant]
    pub fn trace(&self) -> bool {
        let h = self.hands[0];
        let w = self.slots[0].woken;
        &&& counted(h) ==> self.calm || self.running >= 1 || self.owing() || w
        &&& h is Verdict && h->Verdict_sub == (VSub::OwnA { zero: true }) ==> self.calm1
            || self.owing() || w
        &&& h is Verdict && h->Verdict_sub == (VSub::OwnB { zero: true, owed0: true }) ==> self.calm1
            || w
        &&& quiet(h) ==> self.calm1
    }

    #[invariant]
    pub fn trace1(&self) -> bool {
        let h = self.hands[0];
        let w = self.slots[0].woken;
        &&& h is Verdict && h->Verdict_sub == (VSub::OwnA { zero: true }) ==> (self.owing1
            ==> self.owing() || w)
        &&& h is Verdict && h->Verdict_sub == (VSub::OwnB { zero: true, owed0: true }) ==> (
        self.owing1 ==> w)
        &&& quiet(h) ==> !self.owing1
    }

    init!{
        initialize(n: nat, mw: nat, virt: bool) {
            require n >= 1;
            init n = n;
            init mw = mw;
            init virt = virt;
            init running = n;
            init waiting = Waiting { sleepers: 0, searching: 0 };
            init owed = 0;
            init slots = fill(n, SlotG { sleeping: false, woken: false, inbox: 0, advancing: false });
            init set = Seq::empty();
            init hands = fill(n, Pos::Work);
            init calm = false;
            init calm1 = false;
            init owing1 = false;
        }
    }

    transition!{
        wake_sleeping(t: nat) {
            remove slots -= [t => let s];
            require s.sleeping;
            update running = pre.running + 1;
            add slots += [t => SlotG { sleeping: false, woken: true, ..s }];
            update calm = pre.calm && t == 0;
        }
    }

    transition!{
        wake_awake(t: nat) {
            remove slots -= [t => let s];
            require !s.sleeping;
            add slots += [t => SlotG { woken: true, ..s }];
        }
    }

    transition!{
        send_sleeping(t: nat) {
            remove slots -= [t => let s];
            require s.sleeping;
            update running = pre.running + 1;
            add slots += [t => SlotG { sleeping: false, woken: true, inbox: s.inbox + 1, ..s }];
            update calm = pre.calm && t == 0;
        }
    }

    transition!{
        send_awake(t: nat) {
            remove slots -= [t => let s];
            require !s.sleeping;
            add slots += [t => SlotG { inbox: s.inbox + 1, ..s }];
        }
    }

    transition!{
        drain(k: nat) {
            remove slots -= [k => let s];
            add slots += [k => SlotG { inbox: 0, ..s }];
        }
    }

    transition!{
        join_take(k: nat) {
            remove slots -= [k => let s];
            require s.inbox > 0;
            add slots += [k => SlotG { inbox: (s.inbox - 1) as nat, ..s }];
        }
    }

    transition!{
        publish(k: nat, probe: bool) {
            remove hands -= [k => Pos::Work];
            let pc = entry(k, pre.virt, idle::At::Publish).0;
            add hands += [k => norm(idle::step_spec(pc, idle::Seen { probe: probe, ..unread() }))];
        }
    }

    transition!{
        inc_sleepers(k: nat) {
            remove hands -= [k => let h];
            require h is Work || (h is Idle && h->Idle_e == idle::Effect::IncSleepers);
            let pc = if h is Work { entry(k, pre.virt, idle::At::Idle).0 } else { h->Idle_pc };
            update waiting = Waiting { sleepers: pre.waiting.sleepers + 1, ..pre.waiting };
            add hands += [k => norm(idle::step_spec(pc, unread()))];
        }
    }

    transition!{
        dec_sleepers(k: nat) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::DecSleepers;
            assert(pre.waiting.sleepers >= 1) by {
                waits_ge(pre.hands, k, pre.n);
            };
            update waiting = Waiting { sleepers: (pre.waiting.sleepers - 1) as nat, ..pre.waiting };
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    transition!{
        inc_searching(k: nat) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::IncSearching;
            update waiting = Waiting { searching: pre.waiting.searching + 1, ..pre.waiting };
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    transition!{
        dec_searching(k: nat) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::DecSearching;
            assert(pre.waiting.searching >= 1) by {
                waits_ge(pre.hands, k, pre.n);
            };
            update waiting = Waiting { searching: (pre.waiting.searching - 1) as nat, ..pre.waiting };
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    transition!{
        enlist(k: nat) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::Enlist;
            update set = if pre.set.contains(k) { pre.set } else { pre.set.push(k) };
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    /// `present`は、`k`がまだ眠りの集合にいたかである。
    transition!{
        delist(k: nat, other: bool) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::Delist;
            let present = pre.set.contains(k);
            update set = unlist(pre.set, k);
            add hands += [k => norm(idle::step_spec(
                h->Idle_pc,
                idle::Seen { other: other, present: present, ..unread() },
            ))];
        }
    }

    /// 眠りの集合の末尾のworkerを取り出し、`Wake`でそれを起こす。
    transition!{
        pass_on(k: nat) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::PassOn;
            let popped = pre.set.len() > 0;
            update set = if popped { pre.set.drop_last() } else { pre.set };
            add hands += [k => put(
                idle::step_spec(h->Idle_pc, idle::Seen { popped: popped, ..unread() }),
                if popped { ISub::Carry { t: pre.set.last() } } else { ISub::None },
            )];
        }
    }

    transition!{
        carry_wake_sleeping(k: nat, t: nat) {
            remove slots -= [t => let s];
            require s.sleeping;
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::Wake && h->Idle_sub == (ISub::Carry { t });
            update running = pre.running + 1;
            add slots += [t => SlotG { sleeping: false, woken: true, ..s }];
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
            update calm = pre.calm && t == 0;
        }
    }

    transition!{
        carry_wake_awake(k: nat, t: nat) {
            remove slots -= [t => let s];
            require !s.sleeping;
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::Wake && h->Idle_sub == (ISub::Carry { t });
            add slots += [t => SlotG { woken: true, ..s }];
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    /// 走査の1回の訪問。`start`は最初に訪れた欄で、仕事を取った訪問が走査を終える。
    transition!{
        scan_visit(k: nat, start: nat, took: bool) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::Scan;
            require h->Idle_sub is None || (h->Idle_sub is Scan && h->Idle_sub->Scan_start == start);
            let done = if h->Idle_sub is Scan { h->Idle_sub->Scan_done } else { 0 };
            add hands += [k => if took {
                norm(idle::step_spec(h->Idle_pc, idle::Seen { took: true, ..unread() }))
            } else {
                Pos::Idle { pc: h->Idle_pc, e: idle::Effect::Scan, sub: ISub::Scan { start, done: done + 1 } }
            }];
        }
    }

    transition!{
        scan_end(k: nat) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_e == idle::Effect::Scan;
            require h->Idle_sub is None || h->Idle_sub is Scan;
            let done = if h->Idle_sub is Scan { h->Idle_sub->Scan_done } else { 0 };
            require done + 1 == pre.n;
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    // ---- `Park`: 自分の欄の区間で、runの語への操作を3つまで、それぞれ1つの遷移で行う ----

    transition!{
        park_refuse(k: nat) {
            remove slots -= [k => let s];
            remove hands -= [k => let h];
            require (h is Work && k != 0 && k == pre.mw) || (h is Idle && h->Idle_e == idle::Effect::Park
                && !mid(h));
            let pc = if h is Work { entry(k, pre.virt, idle::At::MainPark).0 } else { h->Idle_pc };
            add slots += [k => SlotG { woken: false, ..s }];
            add hands += [k => norm(idle::step_spec(pc, idle::Seen { quiet: false, ..unread() }))];
        }
    }

    transition!{
        park_begin(k: nat) {
            require k != 0;
            remove slots -= [k => let s];
            require !s.woken && s.inbox == 0;
            remove hands -= [k => let h];
            require (h is Work && k == pre.mw) || (h is Idle && h->Idle_e == idle::Effect::Park
                && !mid(h));
            let pc = if h is Work { entry(k, pre.virt, idle::At::MainPark).0 } else { h->Idle_pc };
            assert(!s.sleeping);
            update owed = pre.owed + 1;
            add slots += [k => SlotG { sleeping: true, ..s }];
            add hands += [k => Pos::Idle { pc, e: idle::Effect::Park, sub: ISub::Mid1 }];
        }
    }

    transition!{
        park_dec(k: nat) {
            remove hands -= [k => let h];
            require mid1(h);
            assert(pre.running >= 1) by {
                run_sum_ge(pre.slots, pre.hands, k, pre.n);
            };
            update running = (pre.running - 1) as nat;
            add hands += [k => if pre.running == 1 {
                norm(idle::step_spec(h->Idle_pc, idle::Seen { quiet: true, zero: true, ..unread() }))
            } else {
                Pos::Idle { pc: h->Idle_pc, e: idle::Effect::Park, sub: ISub::Mid2 }
            }];
        }
    }

    transition!{
        park_undo(k: nat) {
            remove hands -= [k => let h];
            require h is Idle && h->Idle_sub is Mid2;
            assert(pre.owed >= 1) by {
                owe_sum_ge(pre.hands, k, pre.n);
            };
            update owed = (pre.owed - 1) as nat;
            add hands += [k => norm(idle::step_spec(
                h->Idle_pc,
                idle::Seen { quiet: true, zero: false, ..unread() },
            ))];
        }
    }

    /// worker 0の`Park`。worker 0は`owed`を使わず、その眠りは`Parked`からだけ判定に入る。
    transition!{
        park_zero() {
            remove slots -= [0 => let s];
            require !s.woken && s.inbox == 0;
            remove hands -= [0 => let h];
            require h is Idle && h->Idle_e == idle::Effect::Park && !mid(h);
            require h->Idle_pc.at is Parked;
            assert(!s.sleeping);
            assert(pre.running >= 1) by {
                run_sum_ge(pre.slots, pre.hands, 0, pre.n);
            };
            update running = (pre.running - 1) as nat;
            add slots += [0 => SlotG { sleeping: true, ..s }];
            add hands += [0 => norm(idle::step_spec(
                h->Idle_pc,
                idle::Seen { quiet: true, zero: pre.running == 1, ..unread() },
            ))];
        }
    }

    /// `WakeZero`は、worker 0の欄の区間で`wake(0)`の後に`owed`を下げる。
    transition!{
        wake_zero_lower(k: nat) {
            have slots >= [0 => let s];
            require s.woken;
            remove hands -= [k => let h];
            require owes(h);
            assert(pre.owed >= 1) by {
                owe_sum_ge(pre.hands, k, pre.n);
            };
            update owed = (pre.owed - 1) as nat;
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    // ---- 眠りの出口 ----

    transition!{
        sleep_exit(k: nat) {
            require k != 0;
            remove slots -= [k => let s];
            require !s.sleeping;
            remove hands -= [k => let h];
            require slept(h);
            add slots += [k => SlotG { woken: false, ..s }];
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    /// 本物の時計で、worker 0のほかのworkerのdriverの待ちが自分で戻った。
    transition!{
        self_wake(k: nat) {
            require k != 0 && !pre.virt;
            remove slots -= [k => let s];
            require s.sleeping;
            remove hands -= [k => let h];
            require slept(h);
            update running = pre.running + 1;
            add slots += [k => SlotG { sleeping: false, woken: false, ..s }];
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
            update calm = false;
        }
    }

    /// 判定の`WaitUntil`か`Advance`のdriverの待ちの後。位置は変わらない。
    transition!{
        zero_woke_sleeping() {
            remove slots -= [0 => let s];
            require s.sleeping;
            have hands >= [0 => let h];
            require h is Verdict && (h->Verdict_e == verdict::Effect::WaitUntil || h->Verdict_e
                == verdict::Effect::Advance);
            update running = pre.running + 1;
            add slots += [0 => SlotG { sleeping: false, woken: false, ..s }];
        }
    }

    transition!{
        zero_woke_awake() {
            remove slots -= [0 => let s];
            require !s.sleeping;
            have hands >= [0 => let h];
            require h is Verdict && (h->Verdict_e == verdict::Effect::WaitUntil || h->Verdict_e
                == verdict::Effect::Advance);
            add slots += [0 => SlotG { woken: false, ..s }];
        }
    }

    /// メインのworkerが自分で眠りを終える (`rise`で何かがある)。誰もそれを起こしていない。
    transition!{
        rise_self(k: nat) {
            require k != 0 && k == pre.mw;
            remove slots -= [k => let s];
            require s.sleeping;
            remove hands -= [k => let h];
            require slept(h);
            update running = pre.running + 1;
            add slots += [k => SlotG { sleeping: false, woken: false, ..s }];
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
            update calm = false;
        }
    }

    /// 時計の門: 眠りを終えたworkerは、worker 0が時計を持たない間だけ進む。
    transition!{
        pass(k: nat) {
            require k != 0;
            have slots >= [0 => let s0];
            require !s0.advancing;
            remove hands -= [k => let h];
            require risen(h);
            add hands += [k => norm(idle::step_spec(h->Idle_pc, unread()))];
        }
    }

    // ---- worker 0の判定 ----

    transition!{
        count() {
            remove hands -= [0 => let h];
            require (slept(h) && h->Idle_pc.at is Slept) || (h is Verdict && h->Verdict_e
                == verdict::Effect::Count && h->Verdict_sub is None);
            let pc = if h is Verdict { h->Verdict_pc } else { start(pre.virt).0 };
            add hands += [0 => judged(verdict::step_spec(
                pc,
                verdict::Seen { others_running: pre.running != 0, ..verdict::unread() },
            ))];
            update calm = pre.running == 0;
        }
    }

    transition!{
        lists(any: bool) {
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_e == verdict::Effect::Lists && h->Verdict_sub is None;
            add hands += [0 => judged(verdict::step_spec(
                h->Verdict_pc,
                verdict::Seen { listed: any, ..verdict::unread() },
            ))];
        }
    }

    transition!{
        registry(r: verdict::Registered) {
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_e == verdict::Effect::Registry && h->Verdict_sub is None;
            add hands += [0 => judged(verdict::step_spec(
                h->Verdict_pc,
                verdict::Seen {
                    timer: r.timer,
                    ops: r.ops,
                    signal_waiters: r.signal_waiters,
                    root: r.root,
                    ..verdict::unread()
                },
            ))];
        }
    }

    /// 判定の条件変数の待ち (`Wait`と、driverのない`WaitUntil`) の出口。
    transition!{
        rest() {
            have slots >= [0 => let s];
            require !s.sleeping;
            remove hands -= [0 => let h];
            require h is Verdict && (h->Verdict_e == verdict::Effect::Wait || h->Verdict_e
                == verdict::Effect::WaitUntil) && h->Verdict_sub is None;
            add hands += [0 => judged(verdict::step_spec(h->Verdict_pc, verdict::unread()))];
        }
    }

    transition!{
        after_wait(stalled: bool) {
            remove hands -= [0 => let h];
            require h is Verdict && (h->Verdict_e == verdict::Effect::WaitUntil || h->Verdict_e
                == verdict::Effect::Advance) && h->Verdict_sub is None;
            add hands += [0 => judged(verdict::step_spec(
                h->Verdict_pc,
                verdict::Seen { stalled: stalled, ..verdict::unread() },
            ))];
        }
    }

    // `Own`の1つ目の呼び出し: `running`、`owed`をこの順に読み、最後に欄を読む

    transition!{
        own_running() {
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_e == verdict::Effect::Own && h->Verdict_sub is None;
            add hands += [0 => Pos::Verdict {
                pc: h->Verdict_pc,
                e: verdict::Effect::Own,
                sub: VSub::OwnA { zero: pre.running == 0 },
            }];
            update calm1 = pre.calm;
            update owing1 = pre.owing();
        }
    }

    transition!{
        own_owed() {
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_sub is OwnA;
            add hands += [0 => Pos::Verdict {
                pc: h->Verdict_pc,
                e: h->Verdict_e,
                sub: VSub::OwnB { zero: h->Verdict_sub->OwnA_zero, owed0: pre.owed == 0 },
            }];
        }
    }

    transition!{
        own_slot(holds: bool) {
            have slots >= [0 => let s];
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_sub is OwnB;
            add hands += [0 => Pos::Verdict {
                pc: h->Verdict_pc,
                e: h->Verdict_e,
                sub: VSub::Owned {
                    inbox: s.inbox > 0,
                    woken: s.woken,
                    running: !h->Verdict_sub->OwnB_zero,
                    owed: !h->Verdict_sub->OwnB_owed0,
                    holds: holds,
                },
            }];
        }
    }

    transition!{
        own_facts(mail: bool, notice: bool, stop: bool) {
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_sub is Owned;
            let o = h->Verdict_sub;
            add hands += [0 => judged(verdict::step_spec(
                h->Verdict_pc,
                verdict::Seen {
                    inbox: o->Owned_inbox,
                    woken: o->Owned_woken,
                    others_running: o->Owned_running,
                    mail: mail,
                    notice: notice,
                    stop: stop,
                    holds: o->Owned_holds,
                    owed: o->Owned_owed,
                    ..verdict::unread()
                },
            ))];
        }
    }

    /// worker 0が時計を持つ: 自分の欄の区間で`running == 0`を読む。
    transition!{
        hold() {
            require pre.virt;
            require pre.running == 0;
            remove slots -= [0 => let s];
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_e == verdict::Effect::Advance && h->Verdict_sub is None;
            add slots += [0 => SlotG { advancing: true, ..s }];
            add hands += [0 => Pos::Verdict { pc: h->Verdict_pc, e: h->Verdict_e, sub: VSub::Holding }];
        }
    }

    transition!{
        free() {
            remove slots -= [0 => let s];
            remove hands -= [0 => let h];
            require holding(h);
            add slots += [0 => SlotG { advancing: false, ..s }];
            add hands += [0 => Pos::Verdict { pc: h->Verdict_pc, e: h->Verdict_e, sub: VSub::None }];
        }
    }

    /// 判定を終える効果のどれでも: worker 0は眠った形を終え、空きの手順の`Delist`に戻る。
    transition!{
        end_sleeping() {
            remove slots -= [0 => let s];
            require s.sleeping;
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_sub is None && terminal(h->Verdict_e);
            update running = pre.running + 1;
            add slots += [0 => SlotG { sleeping: false, woken: false, ..s }];
            add hands += [0 => norm(idle::step_spec(
                idle::Pc { at: idle::At::Slept, worker_0: true, virtual_clock: pre.virt },
                unread(),
            ))];
        }
    }

    transition!{
        end_awake() {
            remove slots -= [0 => let s];
            require !s.sleeping;
            remove hands -= [0 => let h];
            require h is Verdict && h->Verdict_sub is None && terminal(h->Verdict_e);
            add slots += [0 => SlotG { woken: false, ..s }];
            add hands += [0 => norm(idle::step_spec(
                idle::Pc { at: idle::At::Slept, worker_0: true, virtual_clock: pre.virt },
                unread(),
            ))];
        }
    }

    // ---- workerの終わり: worker 0のほかのworkerはworker 0を起こし (`bye`)、それから去る ----

    transition!{
        bye_sleeping(k: nat) {
            require k != 0;
            remove slots -= [0 => let s];
            require s.sleeping;
            remove hands -= [k => Pos::Work];
            update running = pre.running + 1;
            add slots += [0 => SlotG { sleeping: false, woken: true, ..s }];
            add hands += [k => Pos::Leaving];
        }
    }

    transition!{
        bye_awake(k: nat) {
            require k != 0;
            remove slots -= [0 => let s];
            require !s.sleeping;
            remove hands -= [k => Pos::Work];
            add slots += [0 => SlotG { woken: true, ..s }];
            add hands += [k => Pos::Leaving];
        }
    }

    transition!{
        leave_peer(k: nat) {
            have slots >= [k => let s];
            remove hands -= [k => Pos::Leaving];
            assert(!s.sleeping);
            assert(pre.running >= 1) by {
                run_sum_ge(pre.slots, pre.hands, k, pre.n);
            };
            update running = (pre.running - 1) as nat;
            add hands += [k => Pos::Left];
        }
    }

    transition!{
        leave_zero() {
            have slots >= [0 => let s];
            remove hands -= [0 => Pos::Work];
            assert(!s.sleeping);
            assert(pre.running >= 1) by {
                run_sum_ge(pre.slots, pre.hands, 0, pre.n);
            };
            update running = (pre.running - 1) as nat;
            add hands += [0 => Pos::Left];
        }
    }

    // ---- 実行のコードが要るもの: 数は溢れない ----

    property!{
        running_room(t: nat) {
            have slots >= [t => let s];
            require s.sleeping;
            assert(pre.running + 1 <= 2 * pre.n) by {
                run_sum_ge(pre.slots, pre.hands, t, pre.n);
            };
        }
    }

    property!{
        waiting_room() {
            assert(pre.waiting.sleepers <= pre.n && pre.waiting.searching <= pre.n) by {
                waits_le(pre.hands, pre.n);
            };
        }
    }

    property!{
        owed_room(k: nat) {
            have hands >= [k => let h];
            require owe1(h) == 0;
            assert(pre.owed + 1 <= pre.n) by {
                owe_sum_ge(pre.hands, k, pre.n);
            };
        }
    }

    #[inductive(initialize)]
    fn initialize_inductive(post: Self, n: nat, mw: nat, virt: bool) {
        fill_is(n, SlotG { sleeping: false, woken: false, inbox: 0, advancing: false });
        fill_is(n, Pos::Work);
        fresh_sums(post.slots, post.hands, n);
    }

    #[inductive(wake_sleeping)]
    fn wake_sleeping_inductive(pre: Self, post: Self, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n);
    }

    #[inductive(wake_awake)]
    fn wake_awake_inductive(pre: Self, post: Self, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n);
    }

    #[inductive(send_sleeping)]
    fn send_sleeping_inductive(pre: Self, post: Self, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n);
    }

    #[inductive(send_awake)]
    fn send_awake_inductive(pre: Self, post: Self, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n);
    }

    #[inductive(drain)]
    fn drain_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
    }

    #[inductive(join_take)]
    fn join_take_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
    }

    #[inductive(publish)]
    fn publish_inductive(pre: Self, post: Self, k: nat, probe: bool) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        let pc = entry(k, pre.virt, idle::At::Publish).0;
        ipair_step(idle::Pc { at: idle::At::Publish, worker_0: k == 0, virtual_clock: pre.virt }, unread());
        ipair_step(pc, idle::Seen { probe: probe, ..unread() });
    }

    #[inductive(inc_sleepers)]
    fn inc_sleepers_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        let h = pre.hands[k];
        let pc = if h is Work { entry(k, pre.virt, idle::At::Idle).0 } else { h->Idle_pc };
        ipair_step(idle::Pc { at: idle::At::Idle, worker_0: k == 0, virtual_clock: pre.virt }, unread());
        ipair_step(pc, unread());
    }

    #[inductive(dec_sleepers)]
    fn dec_sleepers_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
    }

    #[inductive(inc_searching)]
    fn inc_searching_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
    }

    #[inductive(dec_searching)]
    fn dec_searching_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
    }

    #[inductive(enlist)]
    fn enlist_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
    }

    #[inductive(delist)]
    fn delist_inductive(pre: Self, post: Self, k: nat, other: bool) {
        let present = pre.set.contains(k);
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, idle::Seen { other: other, present: present, ..unread() });
    }

    #[inductive(pass_on)]
    fn pass_on_inductive(pre: Self, post: Self, k: nat) {
        let popped = pre.set.len() > 0;
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, idle::Seen { popped: popped, ..unread() });
    }

    #[inductive(carry_wake_sleeping)]
    fn carry_wake_sleeping_inductive(pre: Self, post: Self, k: nat, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, pre.hands, t, pre.n);
        run_sum_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
    }

    #[inductive(carry_wake_awake)]
    fn carry_wake_awake_inductive(pre: Self, post: Self, k: nat, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, pre.hands, t, pre.n);
        run_sum_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
    }

    #[inductive(scan_visit)]
    fn scan_visit_inductive(pre: Self, post: Self, k: nat, start: nat, took: bool) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, idle::Seen { took: true, ..unread() });
    }

    #[inductive(scan_end)]
    fn scan_end_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
    }

    #[inductive(park_refuse)]
    fn park_refuse_inductive(pre: Self, post: Self, k: nat) {
        let h = pre.hands[k];
        let pc = if h is Work { entry(k, pre.virt, idle::At::MainPark).0 } else { h->Idle_pc };
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(idle::Pc { at: idle::At::MainPark, worker_0: k == 0, virtual_clock: pre.virt }, unread());
        ipair_step(pc, idle::Seen { quiet: false, ..unread() });
    }

    #[inductive(park_begin)]
    fn park_begin_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(idle::Pc { at: idle::At::MainPark, worker_0: k == 0, virtual_clock: pre.virt }, unread());
    }

    #[inductive(park_dec)]
    fn park_dec_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, idle::Seen { quiet: true, zero: true, ..unread() });
        if pre.running == 1 {
            assert(owes(post.hands[k]));
        }
    }

    #[inductive(park_undo)]
    fn park_undo_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, idle::Seen { quiet: true, zero: false, ..unread() });
    }

    #[inductive(park_zero)]
    fn park_zero_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        ipair_step(pre.hands[0]->Idle_pc, idle::Seen { quiet: true, zero: pre.running == 1, ..unread() });
    }

    #[inductive(wake_zero_lower)]
    fn wake_zero_lower_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
    }

    #[inductive(sleep_exit)]
    fn sleep_exit_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
    }

    #[inductive(self_wake)]
    fn self_wake_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
    }

    #[inductive(zero_woke_sleeping)]
    fn zero_woke_sleeping_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
    }

    #[inductive(zero_woke_awake)]
    fn zero_woke_awake_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
    }

    #[inductive(rise_self)]
    fn rise_self_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
    }

    #[inductive(pass)]
    fn pass_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
        ipair_step(pre.hands[k]->Idle_pc, unread());
    }

    #[inductive(count)]
    fn count_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        let h = pre.hands[0];
        let pc = if h is Verdict { h->Verdict_pc } else { start(pre.virt).0 };
        vpair_step(verdict::Pc { at: verdict::At::Start, virtual_clock: pre.virt, stalled: false }, verdict::unread());
        vpair_step(pc, verdict::Seen { others_running: pre.running != 0, ..verdict::unread() });
        if pre.running == 0 {
            assert forall|k: nat| 0 < k < post.n implies (#[trigger] post.slots[k]).sleeping
                || post.hands[k] is Left by {
                run_sum_ge(pre.slots, pre.hands, k, pre.n);
            }
            assert forall|k: nat| k < post.n implies !(#[trigger] post.hands[k] is Leaving) by {
                run_sum_ge(pre.slots, pre.hands, k, pre.n);
            }
        }
    }

    #[inductive(lists)]
    fn lists_inductive(pre: Self, post: Self, any: bool) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        vpair_step(pre.hands[0]->Verdict_pc, verdict::Seen { listed: any, ..verdict::unread() });
    }

    #[inductive(registry)]
    fn registry_inductive(pre: Self, post: Self, r: verdict::Registered) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        vpair_step(
            pre.hands[0]->Verdict_pc,
            verdict::Seen {
                timer: r.timer,
                ops: r.ops,
                signal_waiters: r.signal_waiters,
                root: r.root,
                ..verdict::unread()
            },
        );
    }

    #[inductive(rest)]
    fn rest_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        vpair_step(pre.hands[0]->Verdict_pc, verdict::unread());
    }

    #[inductive(after_wait)]
    fn after_wait_inductive(pre: Self, post: Self, stalled: bool) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        vpair_step(pre.hands[0]->Verdict_pc, verdict::Seen { stalled: stalled, ..verdict::unread() });
    }

    #[inductive(own_running)]
    fn own_running_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
    }

    #[inductive(own_owed)]
    fn own_owed_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        if pre.owing() {
            owing_counts(pre.hands, pre.n);
        }
    }

    #[inductive(own_slot)]
    fn own_slot_inductive(pre: Self, post: Self, holds: bool) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
    }

    #[inductive(own_facts)]
    fn own_facts_inductive(pre: Self, post: Self, mail: bool, notice: bool, stop: bool) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        let o = pre.hands[0]->Verdict_sub;
        vpair_step(
            pre.hands[0]->Verdict_pc,
            verdict::Seen {
                inbox: o->Owned_inbox,
                woken: o->Owned_woken,
                others_running: o->Owned_running,
                mail: mail,
                notice: notice,
                stop: stop,
                holds: o->Owned_holds,
                owed: o->Owned_owed,
                ..verdict::unread()
            },
        );
    }

    #[inductive(hold)]
    fn hold_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        assert forall|k: nat| 0 < k < post.n implies resting(#[trigger] post.hands[k])
            || post.hands[k] is Left by {
            run_sum_ge(pre.slots, pre.hands, k, pre.n);
        }
    }

    #[inductive(free)]
    fn free_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
    }

    #[inductive(end_sleeping)]
    fn end_sleeping_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        ipair_step(idle::Pc { at: idle::At::Slept, worker_0: true, virtual_clock: pre.virt }, unread());
    }

    #[inductive(end_awake)]
    fn end_awake_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
        ipair_step(idle::Pc { at: idle::At::Slept, worker_0: true, virtual_clock: pre.virt }, unread());
    }

    #[inductive(bye_sleeping)]
    fn bye_sleeping_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, pre.hands, 0, pre.n);
        run_sum_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
    }

    #[inductive(bye_awake)]
    fn bye_awake_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, pre.hands, 0, pre.n);
        run_sum_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
    }

    #[inductive(leave_peer)]
    fn leave_peer_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        waits_at(pre.hands, post.hands, k, pre.n);
        owing_kept(pre.hands, post.hands, k, pre.n);
    }

    #[inductive(leave_zero)]
    fn leave_zero_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        waits_at(pre.hands, post.hands, 0, pre.n);
        owing_kept(pre.hands, post.hands, 0, pre.n);
    }
}}

} // verus!
