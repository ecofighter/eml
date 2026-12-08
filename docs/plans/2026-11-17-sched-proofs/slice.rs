//! S3 prototype: S2's slice with the clock gate (C-8), the positions on the Board (C-10) and
//! the list test of `Park` (Q4).

use std::sync::Arc;
use verus_state_machines_macros::tokenized_state_machine;
use vstd::atomic_ghost::*;
use vstd::cell::CellId;
use vstd::cell::pcell::{PCell, PointsTo};
#[allow(unused_imports)]
use vstd::prelude::*;

verus! {

pub ghost struct SlotG {
    pub sleeping: bool,
    pub woken: bool,
    pub inbox: nat,
    /// the length of the worker's open list
    pub open: nat,
    /// worker 0's slot only: worker 0 holds the virtual clock
    pub advancing: bool,
}

/// A worker's ghost position. `Mid1`, `Mid2` are sub-positions inside one `Park` section.
pub ghost enum Pos {
    Awake,
    /// peer: `sleeping` set and `owed` raised, `running` not yet lowered
    Mid1,
    /// peer: `running` lowered and not to zero; `owed` not yet lowered again
    Mid2,
    /// peer: its `Park` brought `running` to zero; `WakeZero` not done
    Owing,
    Slept,
    /// peer: its sleep has ended; it has not passed the clock gate
    Risen,
    /// worker 0: it holds the clock (`advancing` is raised in its slot)
    Holding,
    /// worker 0: parked, the verdict starts
    V0,
    /// `seen` is the value of `running` the `Count` read
    Counted { zero: bool, seen: nat },
    OwnA { zero: bool },
    OwnB { zero: bool, owed0: bool },
    Owned { quiet: bool },
    /// peer: it has woken worker 0 (`bye`) and may leave
    Leaving,
    Left,
}

pub open spec fn run1(s: SlotG, h: Pos) -> nat {
    if h is Left {
        0nat
    } else {
        (if s.sleeping { 0nat } else { 1nat }) + (if h is Mid1 { 1nat } else { 0nat })
    }
}

pub open spec fn owe1(h: Pos) -> nat {
    if h is Mid1 || h is Mid2 || h is Owing { 1nat } else { 0nat }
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

/// Two states that agree below `i` except at `k` differ in the sum by `k`'s term.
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

pub proof fn run_sum_le(s: Map<nat, SlotG>, h: Map<nat, Pos>, i: nat)
    ensures
        run_sum(s, h, i) <= 2 * i,
    decreases i,
{
    if i > 0 {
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

pub proof fn owe_sum_le(h: Map<nat, Pos>, i: nat)
    ensures
        owe_sum(h, i) <= i,
    decreases i,
{
    if i > 0 {
        owe_sum_le(h, (i - 1) as nat);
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
        assert(m0.remove(i)[k] == m0[k]);
    }
}

pub proof fn fresh_sums(s: Map<nat, SlotG>, h: Map<nat, Pos>, i: nat)
    requires
        forall|k: nat| k < i ==> !(#[trigger] s[k]).sleeping && h[k] is Awake,
    ensures
        run_sum(s, h, i) == i,
        owe_sum(h, i) == 0,
    decreases i,
{
    if i > 0 {
        fresh_sums(s, h, (i - 1) as nat);
    }
}

/// The positions in which a worker may be in the sleeping form.
pub open spec fn parked(k: nat, h: Pos) -> bool {
    if k == 0 {
        h is V0 || h is Counted || h is OwnA || h is OwnB || h is Owned || h is Holding
    } else {
        h is Mid1 || h is Mid2 || h is Owing || h is Slept
    }
}

/// Where a peer is from the start of its `Park` until it has passed the clock gate.
pub open spec fn resting(h: Pos) -> bool {
    h is Mid1 || h is Mid2 || h is Owing || h is Slept || h is Risen
}

pub open spec fn typed(k: nat, h: Pos) -> bool {
    h is Awake || parked(k, h) || h is Left || (k != 0 && (h is Leaving || h is Risen))
}

/// Worker 0's positions after a `Count` that read zero and before `Own` has read its slot.
pub open spec fn zeroed(h: Pos) -> bool {
    (h is Counted && h->Counted_zero) || h == (Pos::OwnA { zero: true }) || (h is OwnB
        && h->OwnB_zero)
}

tokenized_state_machine!{ proto {
    fields {
        #[sharding(constant)]
        pub n: nat,
        /// the main worker of a run with a separate seat; 0 if the run has none
        #[sharding(constant)]
        pub mw: nat,
        /// the run is on the virtual clock
        #[sharding(constant)]
        pub virt: bool,
        #[sharding(variable)]
        pub running: nat,
        #[sharding(variable)]
        pub owed: nat,
        #[sharding(map)]
        pub slots: Map<nat, SlotG>,
        #[sharding(map)]
        pub hands: Map<nat, Pos>,
        /// Every worker but worker 0 has been in the sleeping form since worker 0's last `Count`
        /// that read zero.
        #[sharding(not_tokenized)]
        pub calm: bool,
        /// `calm` at the last `Own` read of `running`.
        #[sharding(not_tokenized)]
        pub calm1: bool,
        /// Some hand was at `Owing` at the last `Own` read of `running`.
        #[sharding(not_tokenized)]
        pub owing1: bool,
    }

    #[invariant]
    pub fn shape(&self) -> bool {
        &&& self.n >= 1
        &&& forall|k: nat| self.slots.dom().contains(k) <==> k < self.n
        &&& forall|k: nat| self.hands.dom().contains(k) <==> k < self.n
        &&& forall|k: nat| k < self.n ==> typed(k, #[trigger] self.hands[k])
    }

    #[invariant]
    pub fn counts(&self) -> bool {
        &&& self.running == run_sum(self.slots, self.hands, self.n)
        &&& self.owed == owe_sum(self.hands, self.n)
    }

    #[invariant]
    pub fn asleep(&self) -> bool {
        forall|k: nat| k < self.n && (#[trigger] self.slots[k]).sleeping ==> {
            &&& parked(k, self.hands[k])
            &&& !self.slots[k].woken
            &&& self.slots[k].inbox == 0
            &&& k != self.mw ==> self.slots[k].open == 0
        }
    }

    /// The clock gate: while worker 0 holds the clock, every other worker rests.
    #[invariant]
    pub fn hold_rests(&self) -> bool {
        &&& self.slots[0].advancing <==> self.hands[0] is Holding
        &&& self.hands[0] is Holding ==> self.virt
        &&& self.hands[0] is Holding ==> forall|k: nat|
            0 < k < self.n ==> resting(#[trigger] self.hands[k]) || self.hands[k] is Left
    }

    #[invariant]
    pub fn calm_means(&self) -> bool {
        self.calm ==> forall|k: nat| 0 < k < self.n ==> (#[trigger] self.slots[k]).sleeping
            || self.hands[k] is Left
    }

    /// A peer between `bye` and `leave` has left `woken` on worker 0's slot for a verdict pass
    /// that read zero.
    #[invariant]
    pub fn leaving(&self) -> bool {
        forall|k: nat| k < self.n && #[trigger] self.hands[k] is Leaving && zeroed(self.hands[0])
            ==> self.slots[0].woken
    }

    #[invariant]
    pub fn trace1(&self) -> bool {
        let h = self.hands[0];
        let w = self.slots[0].woken;
        &&& h == (Pos::OwnA { zero: true }) ==> (self.owing1 ==> self.owing() || w)
        &&& h == (Pos::OwnB { zero: true, owed0: true }) ==> (self.owing1 ==> w)
        &&& h == (Pos::Owned { quiet: true }) ==> !self.owing1
    }

    pub open spec fn owing(&self) -> bool {
        exists|k: nat| k < self.n && #[trigger] self.hands[k] is Owing
    }

    #[invariant]
    pub fn trace(&self) -> bool {
        let h = self.hands[0];
        let w = self.slots[0].woken;
        &&& (h is Counted && h->Counted_zero) ==> self.calm || self.running >= 1 || self.owing() || w
        &&& h == (Pos::OwnA { zero: true }) ==> self.calm1 || self.owing() || w
        &&& h == (Pos::OwnB { zero: true, owed0: true }) ==> self.calm1 || w
        &&& h == (Pos::Owned { quiet: true }) ==> self.calm1
    }

    init!{
        initialize(n: nat, main: nat, virt: bool) {
            require n >= 1;
            init n = n;
            init mw = main;
            init virt = virt;
            init running = n;
            init owed = 0;
            init slots = fill(n, SlotG { sleeping: false, woken: false, inbox: 0, open: 0, advancing: false });
            init hands = fill(n, Pos::Awake);
            init calm = false;
            init calm1 = false;
            init owing1 = false;
        }
    }

    // ---- the unconditional wake and send (G-4) ----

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

    // ---- a peer's Park: up to three atomic accesses in its own slot's section ----

    transition!{
        park_refuse(k: nat) {
            have hands >= [k => Pos::Awake];
            remove slots -= [k => let s];
            add slots += [k => SlotG { woken: false, ..s }];
        }
    }

    transition!{
        park_begin(k: nat) {
            require k != 0;
            remove hands -= [k => Pos::Awake];
            remove slots -= [k => let s];
            require !s.woken && s.inbox == 0 && (k == pre.mw || s.open == 0);
            assert(!s.sleeping);
            update owed = pre.owed + 1;
            add slots += [k => SlotG { sleeping: true, ..s }];
            add hands += [k => Pos::Mid1];
        }
    }

    transition!{
        park_dec(k: nat) {
            remove hands -= [k => Pos::Mid1];
            assert(pre.running >= 1) by {
                run_sum_ge(pre.slots, pre.hands, k, pre.n);
            };
            update running = (pre.running - 1) as nat;
            add hands += [k => if pre.running == 1 { Pos::Owing } else { Pos::Mid2 }];
        }
    }

    transition!{
        park_undo(k: nat) {
            remove hands -= [k => Pos::Mid2];
            assert(pre.owed >= 1) by {
                owe_sum_ge(pre.hands, k, pre.n);
            };
            update owed = (pre.owed - 1) as nat;
            add hands += [k => Pos::Slept];
        }
    }

    // ---- WakeZero: `wake(0)`, then this, in worker 0's slot's section ----

    transition!{
        wake_zero_lower(k: nat) {
            remove hands -= [k => Pos::Owing];
            have slots >= [0 => let s];
            require s.woken;
            assert(pre.owed >= 1) by {
                owe_sum_ge(pre.hands, k, pre.n);
            };
            update owed = (pre.owed - 1) as nat;
            add hands += [k => Pos::Slept];
        }
    }

    transition!{
        sleep_exit(k: nat) {
            require k != 0;
            remove hands -= [k => Pos::Slept];
            remove slots -= [k => let s];
            require !s.sleeping;
            add slots += [k => SlotG { woken: false, ..s }];
            add hands += [k => if pre.virt { Pos::Risen } else { Pos::Awake }];
        }
    }

    /// The main worker ends its own sleep (`rise` with something ready): nobody woke it.
    transition!{
        rise_self(k: nat) {
            require k != 0 && k == pre.mw;
            remove hands -= [k => Pos::Slept];
            remove slots -= [k => let s];
            require s.sleeping;
            update running = pre.running + 1;
            add slots += [k => SlotG { sleeping: false, ..s }];
            add hands += [k => if pre.virt { Pos::Risen } else { Pos::Awake }];
            update calm = false;
        }
    }

    /// The clock gate: a risen peer goes on only while worker 0 does not hold the clock.
    transition!{
        pass(k: nat) {
            require k != 0;
            remove hands -= [k => Pos::Risen];
            have slots >= [0 => let s0];
            require !s0.advancing;
            add hands += [k => Pos::Awake];
        }
    }

    /// Worker 0 takes the clock: in its own slot's section it reads `running == 0`.
    transition!{
        hold() {
            remove hands -= [0 => let h];
            require h is Owned;
            require pre.virt;
            require pre.running == 0;
            remove slots -= [0 => let s];
            add slots += [0 => SlotG { advancing: true, ..s }];
            add hands += [0 => Pos::Holding];
        }
    }

    transition!{
        free() {
            remove hands -= [0 => Pos::Holding];
            remove slots -= [0 => let s];
            add slots += [0 => SlotG { advancing: false, ..s }];
            add hands += [0 => Pos::V0];
        }
    }

    // ---- the open list: the owner pushes, anyone takes ----

    transition!{
        push(k: nat) {
            have hands >= [k => Pos::Awake];
            remove slots -= [k => let s];
            add slots += [k => SlotG { open: s.open + 1, ..s }];
        }
    }

    transition!{
        take(j: nat) {
            remove slots -= [j => let s];
            require s.open > 0;
            add slots += [j => SlotG { open: (s.open - 1) as nat, ..s }];
        }
    }

    // ---- worker 0: Park, Count, Own's three reads, Restart ----

    transition!{
        park_zero() {
            remove hands -= [0 => Pos::Awake];
            remove slots -= [0 => let s];
            require !s.woken && s.inbox == 0 && s.open == 0;
            assert(!s.sleeping);
            assert(pre.running >= 1) by {
                run_sum_ge(pre.slots, pre.hands, 0, pre.n);
            };
            update running = (pre.running - 1) as nat;
            add slots += [0 => SlotG { sleeping: true, ..s }];
            add hands += [0 => Pos::V0];
        }
    }

    transition!{
        count() {
            remove hands -= [0 => Pos::V0];
            add hands += [0 => Pos::Counted { zero: pre.running == 0, seen: pre.running }];
            update calm = pre.running == 0;
        }
    }

    transition!{
        own_running() {
            remove hands -= [0 => let h];
            require h is Counted;
            add hands += [0 => Pos::OwnA { zero: h->Counted_zero && pre.running == 0 }];
            update calm1 = pre.calm;
            update owing1 = pre.owing();
        }
    }

    transition!{
        own_owed() {
            remove hands -= [0 => let h];
            require h is OwnA;
            add hands += [0 => Pos::OwnB { zero: h->OwnA_zero, owed0: pre.owed == 0 }];
        }
    }

    transition!{
        own_slot() {
            remove hands -= [0 => let h];
            require h is OwnB;
            have slots >= [0 => let s];
            add hands += [0 => Pos::Owned {
                quiet: h->OwnB_zero && h->OwnB_owed0 && !s.woken && s.inbox == 0,
            }];
        }
    }

    transition!{
        restart_sleeping() {
            remove hands -= [0 => let h];
            require parked(0, h) && !(h is Holding);
            remove slots -= [0 => let s];
            require s.sleeping;
            update running = pre.running + 1;
            add slots += [0 => SlotG { sleeping: false, woken: false, ..s }];
            add hands += [0 => Pos::Awake];
        }
    }

    transition!{
        restart_awake() {
            remove hands -= [0 => let h];
            require parked(0, h) && !(h is Holding);
            remove slots -= [0 => let s];
            require !s.sleeping;
            add slots += [0 => SlotG { woken: false, ..s }];
            add hands += [0 => Pos::Awake];
        }
    }

    // ---- the end of a worker: a peer wakes worker 0 (`bye`), then leaves ----

    transition!{
        bye_sleeping(k: nat) {
            require k != 0;
            remove hands -= [k => Pos::Awake];
            remove slots -= [0 => let s];
            require s.sleeping;
            update running = pre.running + 1;
            add slots += [0 => SlotG { sleeping: false, woken: true, ..s }];
            add hands += [k => Pos::Leaving];
        }
    }

    transition!{
        bye_awake(k: nat) {
            require k != 0;
            remove hands -= [k => Pos::Awake];
            remove slots -= [0 => let s];
            require !s.sleeping;
            add slots += [0 => SlotG { woken: true, ..s }];
            add hands += [k => Pos::Leaving];
        }
    }

    transition!{
        leave_peer(k: nat) {
            remove hands -= [k => Pos::Leaving];
            have slots >= [k => let s];
            assert(!s.sleeping);
            assert(pre.running >= 1) by {
                run_sum_ge(pre.slots, pre.hands, k, pre.n);
            };
            update running = (pre.running - 1) as nat;
            add hands += [k => Pos::Left];
        }
    }

    transition!{
        leave_zero_sleeping() {
            remove hands -= [0 => let h];
            require parked(0, h);
            remove slots -= [0 => let s];
            require s.sleeping;
            add slots += [0 => SlotG { sleeping: false, advancing: false, ..s }];
            add hands += [0 => Pos::Left];
        }
    }

    transition!{
        leave_zero_awake() {
            remove hands -= [0 => let h];
            require parked(0, h) || h is Awake;
            remove slots -= [0 => let s];
            require !s.sleeping;
            assert(pre.running >= 1) by {
                run_sum_ge(pre.slots, pre.hands, 0, pre.n);
            };
            update running = (pre.running - 1) as nat;
            add slots += [0 => SlotG { advancing: false, ..s }];
            add hands += [0 => Pos::Left];
        }
    }

    // ---- what the exec code needs: no counter wraps ----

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
        owed_room(k: nat) {
            have hands >= [k => Pos::Awake];
            assert(pre.owed + 1 <= pre.n) by {
                owe_sum_ge(pre.hands, k, pre.n);
            };
        }
    }

    #[inductive(initialize)]
    fn initialize_inductive(post: Self, n: nat, main: nat, virt: bool) {
        fill_is(n, SlotG { sleeping: false, woken: false, inbox: 0, open: 0, advancing: false });
        fill_is(n, Pos::Awake);
        fresh_sums(post.slots, post.hands, n);
    }

    #[inductive(wake_sleeping)]
    fn wake_sleeping_inductive(pre: Self, post: Self, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n);
        assert(pre.owing() ==> post.owing());
    }

    #[inductive(wake_awake)]
    fn wake_awake_inductive(pre: Self, post: Self, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n);
        assert(pre.owing() ==> post.owing());
    }

    #[inductive(send_sleeping)]
    fn send_sleeping_inductive(pre: Self, post: Self, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n);
        assert(pre.owing() ==> post.owing());
    }

    #[inductive(send_awake)]
    fn send_awake_inductive(pre: Self, post: Self, t: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, t, pre.n);
        assert(pre.owing() ==> post.owing());
    }

    #[inductive(park_refuse)]
    fn park_refuse_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        assert(pre.owing() ==> post.owing());
    }

    #[inductive(park_begin)]
    fn park_begin_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        assert(pre.owing() ==> post.owing()) by {
            if pre.owing() {
                let w = choose|w: nat| w < pre.n && #[trigger] pre.hands[w] is Owing;
                assert(post.hands[w] is Owing);
            }
        }
    }

    #[inductive(park_dec)]
    fn park_dec_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        assert(pre.owing() ==> post.owing()) by {
            if pre.owing() {
                let w = choose|w: nat| w < pre.n && #[trigger] pre.hands[w] is Owing;
                assert(post.hands[w] is Owing);
            }
        }
        if pre.running == 1 {
            assert(post.hands[k] is Owing);
        }
    }

    #[inductive(park_undo)]
    fn park_undo_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        assert(pre.owing() ==> post.owing()) by {
            if pre.owing() {
                let w = choose|w: nat| w < pre.n && #[trigger] pre.hands[w] is Owing;
                assert(post.hands[w] is Owing);
            }
        }
    }

    #[inductive(wake_zero_lower)]
    fn wake_zero_lower_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
    }

    #[inductive(sleep_exit)]
    fn sleep_exit_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        assert(pre.owing() ==> post.owing()) by {
            if pre.owing() {
                let w = choose|w: nat| w < pre.n && #[trigger] pre.hands[w] is Owing;
                assert(post.hands[w] is Owing);
            }
        }
    }

    #[inductive(rise_self)]
    fn rise_self_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        assert(pre.owing() ==> post.owing()) by {
            if pre.owing() {
                let w = choose|w: nat| w < pre.n && #[trigger] pre.hands[w] is Owing;
                assert(post.hands[w] is Owing);
            }
        }
    }

    #[inductive(park_zero)]
    fn park_zero_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
    }

    #[inductive(count)]
    fn count_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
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

    #[inductive(own_running)]
    fn own_running_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        assert(pre.owing() ==> post.owing()) by {
            if pre.owing() {
                let w = choose|w: nat| w < pre.n && #[trigger] pre.hands[w] is Owing;
                assert(post.hands[w] is Owing);
            }
        }
    }

    #[inductive(own_owed)]
    fn own_owed_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        if pre.owing() {
            let w = choose|w: nat| w < pre.n && #[trigger] pre.hands[w] is Owing;
            owe_sum_ge(pre.hands, w, pre.n);
        }
    }

    #[inductive(own_slot)]
    fn own_slot_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
    }

    #[inductive(restart_sleeping)]
    fn restart_sleeping_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
    }

    #[inductive(bye_sleeping)]
    fn bye_sleeping_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, pre.hands, 0, pre.n);
        run_sum_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        assert(pre.owing() ==> post.owing()) by {
            if pre.owing() {
                let w = choose|w: nat| w < pre.n && #[trigger] pre.hands[w] is Owing;
                assert(post.hands[w] is Owing);
            }
        }
    }

    #[inductive(bye_awake)]
    fn bye_awake_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, pre.hands, 0, pre.n);
        run_sum_at(post.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        assert(pre.owing() ==> post.owing()) by {
            if pre.owing() {
                let w = choose|w: nat| w < pre.n && #[trigger] pre.hands[w] is Owing;
                assert(post.hands[w] is Owing);
            }
        }
    }

    #[inductive(leave_peer)]
    fn leave_peer_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        assert(pre.owing() ==> post.owing()) by {
            if pre.owing() {
                let w = choose|w: nat| w < pre.n && #[trigger] pre.hands[w] is Owing;
                assert(post.hands[w] is Owing);
            }
        }
    }

    #[inductive(leave_zero_sleeping)]
    fn leave_zero_sleeping_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        assert(pre.owing() ==> post.owing()) by {
            if pre.owing() {
                let w = choose|w: nat| w < pre.n && #[trigger] pre.hands[w] is Owing;
                assert(post.hands[w] is Owing);
            }
        }
    }

    #[inductive(leave_zero_awake)]
    fn leave_zero_awake_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        assert(pre.owing() ==> post.owing()) by {
            if pre.owing() {
                let w = choose|w: nat| w < pre.n && #[trigger] pre.hands[w] is Owing;
                assert(post.hands[w] is Owing);
            }
        }
    }

    #[inductive(pass)]
    fn pass_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        owe_sum_at(pre.hands, post.hands, k, pre.n);
        assert(pre.owing() ==> post.owing()) by {
            if pre.owing() {
                let w = choose|w: nat| w < pre.n && #[trigger] pre.hands[w] is Owing;
                assert(post.hands[w] is Owing);
            }
        }
    }

    #[inductive(hold)]
    fn hold_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        assert forall|k: nat| 0 < k < post.n implies resting(#[trigger] post.hands[k])
            || post.hands[k] is Left by {
            run_sum_ge(pre.slots, pre.hands, k, pre.n);
        }
    }

    #[inductive(free)]
    fn free_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
        assert(pre.owing() ==> post.owing()) by {
            if pre.owing() {
                let w = choose|w: nat| w < pre.n && #[trigger] pre.hands[w] is Owing;
                assert(post.hands[w] is Owing);
            }
        }
    }

    #[inductive(push)]
    fn push_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, k, pre.n);
        assert(pre.owing() ==> post.owing());
    }

    #[inductive(take)]
    fn take_inductive(pre: Self, post: Self, j: nat) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, j, pre.n);
        assert(pre.owing() ==> post.owing());
    }

    #[inductive(restart_awake)]
    fn restart_awake_inductive(pre: Self, post: Self) {
        run_sum_at(pre.slots, pre.hands, post.slots, post.hands, 0, pre.n);
        owe_sum_at(pre.hands, post.hands, 0, pre.n);
    }
}}

/// The slice's claim, in the shape `claims.rs` will use: when `Own` reads quiet, no worker but
/// worker 0 left the sleeping form between the `Count` that read zero and `Own`'s read of
/// `running`; `wake` and `send` at any time do not falsify it.
pub proof fn own_quiet_was_calm(s: proto::State)
    requires
        s.invariant(),
        s.hands[0] == (Pos::Owned { quiet: true }),
    ensures
        s.calm1,
        !s.owing1,
{
}

/// What `calm` means in a state: every other worker is in the sleeping form, parked, with an
/// empty inbox.
pub proof fn calm_is_asleep(s: proto::State, k: nat)
    requires
        s.invariant(),
        s.calm,
        0 < k < s.n,
        !(s.hands[k] is Left),
    ensures
        s.slots[k].sleeping,
        parked(k, s.hands[k]),
        s.slots[k].inbox == 0,
{
}

/// P3's core half: while worker 0 holds the clock, every other worker that has not left is at
/// rest, from the start of its `Park` to the clock gate; `wake` and `send` do not falsify it.
pub proof fn the_clock_is_held_at_rest(s: proto::State, k: nat)
    requires
        s.invariant(),
        s.hands[0] is Holding,
        0 < k < s.n,
        !(s.hands[k] is Left),
    ensures
        resting(s.hands[k]),
{
}

/// Q4: no taker is in the sleeping form with a job in its own list. The main worker may be.
pub proof fn a_sleeper_lists_nothing(s: proto::State, k: nat)
    requires
        s.invariant(),
        k < s.n,
        k != s.mw,
        s.slots[k].sleeping,
    ensures
        s.slots[k].open == 0,
{
}

// ---------------------------------------------------------------------------------------------
// The exec kernel of the slice. There is no `Hand`: a worker's position is a word of the `Board`
// (`at[k]`) whose ghost state is the worker's `hands` token. A kernel function takes at most one
// lock-guarded object (a `Slot`) and reaches every other token through that object's `Board`, so
// no function has a "same run" precondition.

/// A worker's position between kernel calls, as the exec code keeps it in the worker's cell of
/// the `Board`. It carries the data of the position; `pos` is its ghost position.
#[derive(Clone, Copy)]
pub enum At {
    /// only what `pick` answers when the position is not home
    Out,
    Awake,
    Owing,
    Slept,
    Risen,
    V0,
    Counted { zero: bool, seen: usize },
    Owned { quiet: bool },
    Holding,
}

impl At {
    pub open spec fn pos(self) -> Pos {
        match self {
            At::Out => arbitrary(),
            At::Awake => Pos::Awake,
            At::Owing => Pos::Owing,
            At::Slept => Pos::Slept,
            At::Risen => Pos::Risen,
            At::V0 => Pos::V0,
            At::Counted { zero, seen } => Pos::Counted { zero, seen: seen as nat },
            At::Owned { quiet } => Pos::Owned { quiet },
            At::Holding => Pos::Holding,
        }
    }

    fn same(self, o: At) -> (r: bool)
        ensures
            r == (self == o),
    {
        match (self, o) {
            (At::Out, At::Out) => true,
            (At::Awake, At::Awake) => true,
            (At::Owing, At::Owing) => true,
            (At::Slept, At::Slept) => true,
            (At::Risen, At::Risen) => true,
            (At::V0, At::V0) => true,
            (At::Counted { zero: a, seen: x }, At::Counted { zero: b, seen: y }) => a == b && x == y,
            (At::Owned { quiet: a }, At::Owned { quiet: b }) => a == b,
            (At::Holding, At::Holding) => true,
            _ => false,
        }
    }
}

struct_with_invariants!{
    pub struct Board {
        n: usize,
        main: usize,
        virt: bool,
        running: AtomicUsize<_, proto::running, _>,
        owed: AtomicUsize<_, proto::owed, _>,
        /// the code of each worker's position; read and written only by the holder of the word's ghost state
        seats: Vec<PCell<At>>,
        at: Vec<AtomicBool<_, Option<(proto::hands, PointsTo<At>)>, _>>,
        inst: Tracked<proto::Instance>,
    }

    #[verifier::type_invariant]
    spec fn wf(&self) -> bool {
        invariant on running with (inst) is (v: usize, g: proto::running) {
            g.instance_id() == inst@.id() && g.value() == v as nat
        }
        invariant on owed with (inst) is (v: usize, g: proto::owed) {
            g.instance_id() == inst@.id() && g.value() == v as nat
        }
        invariant on at with (inst, seats)
            forall |i: int| where (0 <= i < self.at@.len()) specifically (self.at@[i])
            is (v: bool, g: Option<(proto::hands, PointsTo<At>)>) {
            match g {
                None => !v,
                Some((t, p)) => v && t.instance_id() == inst@.id() && t.key() == i as nat
                    && 0 <= i < seats@.len() && p.id() == seats@[i].id() && !(*p.value() is Out)
                    && t.value() == p.value().pos(),
            }
        }
        predicate {
            self.inst@.mw() == self.main as nat && self.inst@.virt() == self.virt
                && self.inst@.n() == self.n as nat && 2 * self.n <= usize::MAX && self.at@.len() == self.n
                && self.seats@.len() == self.n
        }
    }
}

impl Board {
    pub closed spec fn id(&self) -> InstanceId {
        self.inst@.id()
    }

    pub closed spec fn workers(&self) -> nat {
        self.n as nat
    }

    pub closed spec fn seat(&self, k: int) -> CellId {
        self.seats@[k].id()
    }

    /// Takes worker `k`'s position out of its word. `OUT` (and no token) if `k` is not a worker
    /// or another call for `k` is in flight.
    fn pick(&self, k: usize) -> (r: (At, Tracked<Option<proto::hands>>, Tracked<Option<PointsTo<At>>>))
        ensures
            r.0 is Out <==> r.1@ is None,
            r.1@ is None <==> r.2@ is None,
            r.1@ matches Some(t) ==> t.instance_id() == self.id() && t.key() == k as nat
                && t.value() == r.0.pos() && k < self.workers(),
            r.2@ matches Some(p) ==> p.id() == self.seat(k as int),
    {
        proof {
            use_type_invariant(self);
        }
        if k >= self.n {
            return (At::Out, Tracked(None), Tracked(None));
        }
        let tracked mut out: Option<(proto::hands, PointsTo<At>)> = None;
        let there =
            atomic_with_ghost!(
            &self.at[k] => swap(false);
            update prev -> next;
            ghost g => {
                vstd::modes::tracked_swap(&mut out, &mut g);
            }
        );
        if !there {
            return (At::Out, Tracked(None), Tracked(None));
        }
        let tracked (t, p) = out.tracked_unwrap();
        let v = self.seats[k].read(Tracked(&p));
        (v, Tracked(Some(t)), Tracked(Some(p)))
    }

    /// Puts worker `k`'s position back.
    fn place(
        &self,
        k: usize,
        v: At,
        Tracked(t): Tracked<proto::hands>,
        Tracked(po): Tracked<Option<PointsTo<At>>>,
    )
        requires
            k < self.workers(),
            !(v is Out),
            t.instance_id() == self.id(),
            t.key() == k as nat,
            t.value() == v.pos(),
            po matches Some(p) && p.id() == self.seat(k as int),
    {
        proof {
            use_type_invariant(self);
        }
        let tracked mut p = po.tracked_unwrap();
        self.seats[k].write(Tracked(&mut p), v);
        atomic_with_ghost!(
            &self.at[k] => store(true);
            update prev -> next;
            ghost g => {
                g = Some((t, p));
            }
        );
    }
}

/// The locked part of a worker's slot. The shell keeps it in its own `Mutex`.
pub struct Slot<N> {
    board: Arc<Board>,
    k: usize,
    sleeping: bool,
    woken: bool,
    advancing: bool,
    inbox: Vec<N>,
    open: Vec<N>,
    tok: Tracked<Option<proto::slots>>,
}

/// What a peer's `Park` answers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Parked {
    /// wrong slot or wrong position
    Misuse,
    /// the worker's own list has a job: the loop asked a taker to sleep with work listed
    Listed,
    /// something was there: `woken` is lowered, the worker stays awake
    Awake,
    Slept,
    /// the worker sleeps and brought `running` to zero: it owes `WakeZero`
    Zero,
}

/// What the clock gate answers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gate {
    Misuse,
    /// worker 0 holds the clock: wait on worker 0's slot and ask again
    Held,
    Passed,
}

/// What `Own` read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Own {
    pub inbox: bool,
    pub woken: bool,
    pub others_running: bool,
    pub owed: bool,
}

impl Board {
    /// The kernel state of a run with `n` workers. `None` if `n` is zero or too large for the
    /// counters.
    pub fn new<N>(n: usize, main: usize, virt: bool) -> (r: Option<(Arc<Board>, Vec<Slot<N>>)>)
        ensures
            r matches Some((board, slots)) ==> {
                &&& slots.len() == n
                &&& forall|i: int| 0 <= i < n ==> (#[trigger] slots[i]).wf()
            },
    {
        if n == 0 || n > usize::MAX / 2 {
            return None;
        }
        let tracked (
            Tracked(inst),
            Tracked(running),
            Tracked(owed),
            Tracked(slot_toks),
            Tracked(hand_toks),
        ) = proto::Instance::initialize(n as nat, main as nat, virt);
        let tracked mut slot_toks = slot_toks;
        let tracked mut hand_toks = hand_toks;
        let ghost fresh = SlotG { sleeping: false, woken: false, inbox: 0, open: 0, advancing: false };
        let ghost awake = Pos::Awake;
        proof {
            fill_is(n as nat, fresh);
            fill_is(n as nat, Pos::Awake);
        }
        let inst = Tracked(inst);
        let mut seats: Vec<PCell<At>> = Vec::new();
        let tracked mut perms: Map<int, PointsTo<At>> = Map::tracked_empty();
        let mut i: usize = 0;
        while i < n
            invariant
                i <= n,
                seats.len() == i,
                forall|j: int| 0 <= j < i ==> #[trigger] perms.dom().contains(j),
                forall|j: int| 0 <= j < i ==> (#[trigger] perms[j]).id() == seats[j].id(),
                forall|j: int| 0 <= j < i ==> *(#[trigger] perms[j]).value() == At::Awake,
            decreases n - i,
        {
            let (cell, Tracked(p)) = PCell::new(At::Awake);
            let ghost before = seats@;
            seats.push(cell);
            proof {
                perms.tracked_insert(i as int, p);
            }
            assert(forall|j: int| 0 <= j < i ==> #[trigger] seats[j] == before[j]);
            i += 1;
        }
        let mut at: Vec<AtomicBool<_, Option<(proto::hands, PointsTo<At>)>, _>> = Vec::new();
        let mut i: usize = 0;
        while i < n
            invariant
                i <= n,
                at.len() == i,
                seats.len() == n,
                awake is Awake,
                forall|j: int| 0 <= j < i ==> (#[trigger] at[j]).well_formed(),
                forall|j: int| 0 <= j < i ==> (#[trigger] at[j]).constant() == (inst, seats, j),
                forall|j: int| i <= j < n ==> #[trigger] perms.dom().contains(j),
                forall|j: int| i <= j < n ==> (#[trigger] perms[j]).id() == seats[j].id(),
                forall|j: int| i <= j < n ==> *(#[trigger] perms[j]).value() == At::Awake,
                hand_toks.instance_id() == inst@.id(),
                forall|k: nat| i <= k < n ==> (#[trigger] hand_toks.map().dom().contains(k)),
                forall|k: nat| i <= k < n ==> (#[trigger] hand_toks.map()[k]) == awake,
            decreases n - i,
        {
            assert(hand_toks.map().dom().contains(i as nat));
            let ghost hands_were = hand_toks.map();
            let tracked ht = hand_toks.remove(i as nat);
            proof {
                rest_after_remove(hands_were, hand_toks.map(), i as nat, n as nat, awake);
            }
            let tracked p = perms.tracked_remove(i as int);
            let word = AtomicBool::new(Ghost((inst, seats, i as int)), true, Tracked(Some((ht, p))));
            let ghost before = at@;
            at.push(word);
            assert(forall|j: int| 0 <= j < i ==> #[trigger] at[j] == before[j]);
            i += 1;
        }
        let board = Arc::new(
            Board {
                n,
                main,
                virt,
                running: AtomicUsize::new(Ghost(inst), n, Tracked(running)),
                owed: AtomicUsize::new(Ghost(inst), 0, Tracked(owed)),
                seats,
                at,
                inst,
            },
        );
        let mut slots: Vec<Slot<N>> = Vec::new();
        let mut i: usize = 0;
        while i < n
            invariant
                i <= n,
                slots.len() == i,
                board.id() == inst@.id(),
                board.workers() == n,
                fresh == (SlotG { sleeping: false, woken: false, inbox: 0, open: 0, advancing: false }),
                forall|j: int| 0 <= j < i ==> (#[trigger] slots[j]).wf(),
                slot_toks.instance_id() == inst@.id(),
                forall|k: nat|
                    i <= k < n ==> (#[trigger] slot_toks.map().dom().contains(k)) && slot_toks.map()[k]
                        == fresh,
            decreases n - i,
        {
            assert(slot_toks.map().dom().contains(i as nat));
            let ghost slots_were = slot_toks.map();
            let tracked st = slot_toks.remove(i as nat);
            proof {
                rest_after_remove(slots_were, slot_toks.map(), i as nat, n as nat, fresh);
            }
            let slot = Slot {
                board: board.clone(),
                k: i,
                sleeping: false,
                woken: false,
                advancing: false,
                inbox: Vec::new(),
                open: Vec::new(),
                tok: Tracked(Some(st)),
            };
            assert(slot.wf());
            let ghost slots_before = slots@;
            slots.push(slot);
            assert(forall|j: int| 0 <= j < i ==> #[trigger] slots[j] == slots_before[j]);
            i += 1;
        }
        Some((board, slots))
    }

    /// The verdict's `Count`. Answers whether a worker is counted; `None` is misuse.
    pub fn count(&self) -> (others: Option<bool>) {
        let (v, Tracked(ho), Tracked(po)) = self.pick(0);
        if v.same(At::Out) {
            return None;
        }
        let tracked ht = ho.tracked_unwrap();
        if !v.same(At::V0) {
            self.place(0, v, Tracked(ht), Tracked(po));
            return None;
        }
        proof {
            use_type_invariant(self);
        }
        let tracked mut ht2;
        let running =
            atomic_with_ghost!(
            &self.running => load();
            ghost g => {
                ht2 = self.inst.borrow().count(&g, ht);
            }
        );
        self.place(0, At::Counted { zero: running == 0, seen: running }, Tracked(ht2), Tracked(po));
        Some(running != 0)
    }
}

impl<N> Slot<N> {
    pub closed spec fn wf(&self) -> bool {
        &&& self.tok@ is Some
        &&& self.tok@->0.instance_id() == self.board.id()
        &&& self.tok@->0.key() == self.k as nat
        &&& self.k < self.board.workers()
        &&& self.tok@->0.value() == SlotG {
            sleeping: self.sleeping,
            woken: self.woken,
            inbox: self.inbox@.len(),
            open: self.open@.len(),
            advancing: self.advancing,
        }
    }

    pub closed spec fn is_woken(&self) -> bool {
        self.woken
    }

    /// The same slot of the same run.
    pub closed spec fn seat(&self) -> (Arc<Board>, usize) {
        (self.board, self.k)
    }

    /// `wake(t)`: any thread, any time. Answers whether it ended the sleeping form (the ring).
    #[must_use]
    pub fn wake(&mut self) -> (rang: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).is_woken(),
            final(self).seat() == old(self).seat(),
    {
        let tracked tok = self.tok.borrow_mut().tracked_take();
        let ghost t = self.k as nat;
        let tracked mut out;
        let rang = self.sleeping;
        if self.sleeping {
            let b: &Board = &self.board;
            proof {
                use_type_invariant(b);
            }
            self.sleeping = false;
            self.woken = true;
            atomic_with_ghost!(
                &b.running => fetch_add_wrapping(1);
                update prev -> next;
                ghost g => {
                    b.inst.borrow().running_room(t, &g, &tok);
                    out = b.inst.borrow().wake_sleeping(t, &mut g, tok);
                }
            );
        } else {
            self.woken = true;
            proof {
                out = self.board.inst.borrow().wake_awake(t, tok);
            }
        }
        proof {
            *self.tok.borrow_mut() = Some(out);
        }
        rang
    }

    /// `send(t)`: any thread, any time. Answers whether it ended the sleeping form (the ring).
    #[must_use]
    pub fn send(&mut self, notice: N) -> (rang: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let tracked tok = self.tok.borrow_mut().tracked_take();
        let ghost t = self.k as nat;
        let tracked mut out;
        let rang = self.sleeping;
        self.inbox.push(notice);
        if self.sleeping {
            let b: &Board = &self.board;
            proof {
                use_type_invariant(b);
            }
            self.sleeping = false;
            self.woken = true;
            atomic_with_ghost!(
                &b.running => fetch_add_wrapping(1);
                update prev -> next;
                ghost g => {
                    b.inst.borrow().running_room(t, &g, &tok);
                    out = b.inst.borrow().send_sleeping(t, &mut g, tok);
                }
            );
        } else {
            proof {
                out = self.board.inst.borrow().send_awake(t, tok);
            }
        }
        proof {
            *self.tok.borrow_mut() = Some(out);
        }
        rang
    }

    /// The owner lists a job. `false` is misuse (the owner is not awake).
    pub fn push(&mut self, job: N) -> (done: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let (v, Tracked(ho), Tracked(po)) = self.board.pick(self.k);
        if v.same(At::Out) {
            return false;
        }
        let tracked ht = ho.tracked_unwrap();
        if !v.same(At::Awake) {
            self.board.place(self.k, v, Tracked(ht), Tracked(po));
            return false;
        }
        let tracked st = self.tok.borrow_mut().tracked_take();
        self.open.push(job);
        proof {
            let tracked out = self.board.inst.borrow().push(self.k as nat, st, &ht);
            *self.tok.borrow_mut() = Some(out);
        }
        self.board.place(self.k, v, Tracked(ht), Tracked(po));
        true
    }

    /// Anyone takes the newest job of this list, at any time.
    pub fn take(&mut self) -> (job: Option<N>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.open.len() == 0 {
            return None;
        }
        let tracked st = self.tok.borrow_mut().tracked_take();
        let job = self.open.pop();
        proof {
            let tracked out = self.board.inst.borrow().take(self.k as nat, st);
            *self.tok.borrow_mut() = Some(out);
        }
        job
    }

    /// A peer's `Park` in its own slot's section: up to three accesses to run-wide words, each
    /// its own transition.
    pub fn park(&mut self) -> (r: Parked)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k == 0 {
            return Parked::Misuse;
        }
        let b: &Board = &self.board;
        let (v, Tracked(ho), Tracked(po)) = b.pick(self.k);
        if v.same(At::Out) {
            return Parked::Misuse;
        }
        let tracked ht = ho.tracked_unwrap();
        if !v.same(At::Awake) {
            b.place(self.k, v, Tracked(ht), Tracked(po));
            return Parked::Misuse;
        }
        let ghost k = self.k as nat;
        proof {
            use_type_invariant(b);
        }
        let tracked st = self.tok.borrow_mut().tracked_take();
        if self.woken || self.inbox.len() != 0 {
            self.woken = false;
            proof {
                let tracked out = b.inst.borrow().park_refuse(k, st, &ht);
                *self.tok.borrow_mut() = Some(out);
            }
            b.place(self.k, At::Awake, Tracked(ht), Tracked(po));
            return Parked::Awake;
        }
        if self.k != b.main && self.open.len() != 0 {
            proof {
                *self.tok.borrow_mut() = Some(st);
            }
            b.place(self.k, At::Awake, Tracked(ht), Tracked(po));
            return Parked::Listed;
        }
        let tracked mut st2;
        let tracked mut ht2;
        self.sleeping = true;
        atomic_with_ghost!(
            &b.owed => fetch_add_wrapping(1);
            update prev -> next;
            ghost g => {
                b.inst.borrow().owed_room(k, &g, &ht);
                let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().park_begin(k, &mut g, st, ht);
                st2 = s2;
                ht2 = h2;
            }
        );
        proof {
            *self.tok.borrow_mut() = Some(st2);
        }
        let tracked mut ht3;
        let before =
            atomic_with_ghost!(
            &b.running => fetch_sub_wrapping(1);
            update prev -> next;
            ghost g => {
                ht3 = b.inst.borrow().park_dec(k, &mut g, ht2);
            }
        );
        if before == 1 {
            b.place(self.k, At::Owing, Tracked(ht3), Tracked(po));
            return Parked::Zero;
        }
        let tracked mut ht4;
        atomic_with_ghost!(
            &b.owed => fetch_sub_wrapping(1);
            update prev -> next;
            ghost g => {
                ht4 = b.inst.borrow().park_undo(k, &mut g, ht3);
            }
        );
        b.place(self.k, At::Slept, Tracked(ht4), Tracked(po));
        Parked::Slept
    }

    /// `WakeZero` by worker `k`, in worker 0's slot's section: `wake(0)`, then `owed` is lowered.
    /// `None` is misuse; `Some(rang)` carries the ring of the wake.
    #[must_use]
    pub fn wake_zero(&mut self, k: usize) -> (r: Option<bool>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return None;
        }
        let (v, Tracked(ho), Tracked(po)) = self.board.pick(k);
        if v.same(At::Out) {
            return None;
        }
        let tracked ht = ho.tracked_unwrap();
        if !v.same(At::Owing) {
            self.board.place(k, v, Tracked(ht), Tracked(po));
            return None;
        }
        let rang = self.wake();
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked mut ht2;
        atomic_with_ghost!(
            &b.owed => fetch_sub_wrapping(1);
            update prev -> next;
            ghost g => {
                ht2 = b.inst.borrow().wake_zero_lower(k as nat, &mut g, self.tok.borrow().tracked_borrow(), ht);
            }
        );
        b.place(k, At::Slept, Tracked(ht2), Tracked(po));
        Some(rang)
    }

    /// The exit of a peer's `Sleep`, in its own slot's section. `None`: still in the sleeping
    /// form (wait) or misuse. The worker then passes the clock gate.
    pub fn sleep_exit(&mut self) -> (other: Option<bool>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k == 0 || self.sleeping {
            return None;
        }
        let (v, Tracked(ho), Tracked(po)) = self.board.pick(self.k);
        if v.same(At::Out) {
            return None;
        }
        let tracked ht = ho.tracked_unwrap();
        if !v.same(At::Slept) {
            self.board.place(self.k, v, Tracked(ht), Tracked(po));
            return None;
        }
        let ghost k = self.k as nat;
        let tracked st = self.tok.borrow_mut().tracked_take();
        self.woken = false;
        let tracked mut ht2;
        proof {
            let tracked (Tracked(s2), Tracked(h2)) = self.board.inst.borrow().sleep_exit(k, st, ht);
            *self.tok.borrow_mut() = Some(s2);
            ht2 = h2;
        }
        proof {
            use_type_invariant(&*self.board);
        }
        let to = if self.board.virt { At::Risen } else { At::Awake };
        self.board.place(self.k, to, Tracked(ht2), Tracked(po));
        Some(self.inbox.len() != 0)
    }

    /// The main worker's `rise`, in its own slot's section. `ready`: the loop has something to
    /// run, to collect, or a stop. `Some(false)`: it stays asleep. `Some(true)`: its sleep has
    /// ended, by a wake, a notice or by itself; it then passes the clock gate. `None` is misuse.
    pub fn rise(&mut self, ready: bool) -> (risen: Option<bool>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        if self.k == 0 || self.k != b.main {
            return None;
        }
        if self.sleeping && !ready {
            return Some(false);
        }
        let (v, Tracked(ho), Tracked(po)) = b.pick(self.k);
        if v.same(At::Out) {
            return None;
        }
        let tracked ht = ho.tracked_unwrap();
        if !v.same(At::Slept) {
            b.place(self.k, v, Tracked(ht), Tracked(po));
            return None;
        }
        let ghost k = self.k as nat;
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut st2;
        let tracked mut ht2;
        if self.sleeping {
            self.sleeping = false;
            atomic_with_ghost!(
                &b.running => fetch_add_wrapping(1);
                update prev -> next;
                ghost g => {
                    b.inst.borrow().running_room(k, &g, &st);
                    let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().rise_self(k, &mut g, st, ht);
                    st2 = s2;
                    ht2 = h2;
                }
            );
        } else {
            self.woken = false;
            proof {
                let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().sleep_exit(k, st, ht);
                st2 = s2;
                ht2 = h2;
            }
        }
        proof {
            *self.tok.borrow_mut() = Some(st2);
        }
        let to = if b.virt { At::Risen } else { At::Awake };
        b.place(self.k, to, Tracked(ht2), Tracked(po));
        Some(true)
    }

    /// The clock gate, in worker 0's slot's section: worker `k`, risen from a sleep, goes on
    /// only while worker 0 does not hold the clock.
    pub fn pass(&mut self, k: usize) -> (r: Gate)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 || k == 0 {
            return Gate::Misuse;
        }
        let (v, Tracked(ho), Tracked(po)) = self.board.pick(k);
        if v.same(At::Out) {
            return Gate::Misuse;
        }
        let tracked ht = ho.tracked_unwrap();
        if !v.same(At::Risen) {
            self.board.place(k, v, Tracked(ht), Tracked(po));
            return Gate::Misuse;
        }
        if self.advancing {
            self.board.place(k, v, Tracked(ht), Tracked(po));
            return Gate::Held;
        }
        let tracked mut ht2;
        proof {
            ht2 = self.board.inst.borrow().pass(k as nat, self.tok.borrow().tracked_borrow(), ht);
        }
        self.board.place(k, At::Awake, Tracked(ht2), Tracked(po));
        Gate::Passed
    }

    /// Worker 0's `Park`. Answers whether it sleeps; `None` is misuse or a listed job.
    pub fn park_zero(&mut self) -> (quiet: Option<bool>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return None;
        }
        let b: &Board = &self.board;
        let (v, Tracked(ho), Tracked(po)) = b.pick(0);
        if v.same(At::Out) {
            return None;
        }
        let tracked ht = ho.tracked_unwrap();
        if !v.same(At::Awake) {
            b.place(0, v, Tracked(ht), Tracked(po));
            return None;
        }
        proof {
            use_type_invariant(b);
        }
        let tracked st = self.tok.borrow_mut().tracked_take();
        if self.woken || self.inbox.len() != 0 {
            self.woken = false;
            proof {
                let tracked out = b.inst.borrow().park_refuse(0, st, &ht);
                *self.tok.borrow_mut() = Some(out);
            }
            b.place(0, At::Awake, Tracked(ht), Tracked(po));
            return Some(false);
        }
        if self.open.len() != 0 {
            proof {
                *self.tok.borrow_mut() = Some(st);
            }
            b.place(0, At::Awake, Tracked(ht), Tracked(po));
            return None;
        }
        let tracked mut st2;
        let tracked mut ht2;
        self.sleeping = true;
        atomic_with_ghost!(
            &b.running => fetch_sub_wrapping(1);
            update prev -> next;
            ghost g => {
                let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().park_zero(&mut g, st, ht);
                st2 = s2;
                ht2 = h2;
            }
        );
        proof {
            *self.tok.borrow_mut() = Some(st2);
        }
        b.place(0, At::V0, Tracked(ht2), Tracked(po));
        Some(true)
    }

    /// The verdict's `Own`, first call: the kernel's own reads under worker 0's guard. Three
    /// transitions: `running`, `owed`, then the slot. `None` is misuse.
    pub fn own_counts(&mut self) -> (own: Option<Own>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return None;
        }
        let b: &Board = &self.board;
        let (v, Tracked(ho), Tracked(po)) = b.pick(0);
        if v.same(At::Out) {
            return None;
        }
        let tracked ht = ho.tracked_unwrap();
        let zero = match v {
            At::Counted { zero, seen: _ } => zero,
            _ => {
                b.place(0, v, Tracked(ht), Tracked(po));
                return None;
            },
        };
        proof {
            use_type_invariant(b);
        }
        let tracked mut ht2;
        let running =
            atomic_with_ghost!(
            &b.running => load();
            ghost g => {
                ht2 = b.inst.borrow().own_running(&g, ht);
            }
        );
        let tracked mut ht3;
        let owed =
            atomic_with_ghost!(
            &b.owed => load();
            ghost g => {
                ht3 = b.inst.borrow().own_owed(&g, ht2);
            }
        );
        let inbox = self.inbox.len() != 0;
        let woken = self.woken;
        let tracked mut ht4;
        proof {
            ht4 = b.inst.borrow().own_slot(self.tok.borrow().tracked_borrow(), ht3);
        }
        let quiet = zero && running == 0 && owed == 0 && !woken && !inbox;
        b.place(0, At::Owned { quiet }, Tracked(ht4), Tracked(po));
        Some(Own { inbox, woken, others_running: running != 0, owed: owed != 0 })
    }

    /// `Advance`'s hold, in worker 0's own slot's section: reads `running` and, if no worker is
    /// counted, raises `advancing`. `None` is misuse; `Some(false)`: a worker is counted.
    pub fn hold(&mut self) -> (held: Option<bool>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return None;
        }
        let b: &Board = &self.board;
        let (v, Tracked(ho), Tracked(po)) = b.pick(0);
        if v.same(At::Out) {
            return None;
        }
        let tracked ht = ho.tracked_unwrap();
        let owned = match v {
            At::Owned { quiet: _ } => true,
            _ => false,
        };
        if !owned || !b.virt {
            b.place(0, v, Tracked(ht), Tracked(po));
            return None;
        }
        proof {
            use_type_invariant(b);
        }
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut st2;
        let tracked mut ht2;
        let running =
            atomic_with_ghost!(
            &b.running => load();
            ghost g => {
                if g.value() == 0 {
                    let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().hold(&g, st, ht);
                    st2 = s2;
                    ht2 = h2;
                } else {
                    st2 = st;
                    ht2 = ht;
                }
            }
        );
        proof {
            *self.tok.borrow_mut() = Some(st2);
        }
        if running == 0 {
            self.advancing = true;
            b.place(0, At::Holding, Tracked(ht2), Tracked(po));
            Some(true)
        } else {
            b.place(0, v, Tracked(ht2), Tracked(po));
            Some(false)
        }
    }

    /// The free: lowers `advancing`. Answers whether the gate's waiters are to be rung.
    #[must_use]
    pub fn free(&mut self) -> (rang: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return false;
        }
        let b: &Board = &self.board;
        let (v, Tracked(ho), Tracked(po)) = b.pick(0);
        if v.same(At::Out) {
            return false;
        }
        let tracked ht = ho.tracked_unwrap();
        if !v.same(At::Holding) {
            b.place(0, v, Tracked(ht), Tracked(po));
            return false;
        }
        let tracked st = self.tok.borrow_mut().tracked_take();
        self.advancing = false;
        let tracked mut ht2;
        proof {
            let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().free(st, ht);
            *self.tok.borrow_mut() = Some(s2);
            ht2 = h2;
        }
        b.place(0, At::V0, Tracked(ht2), Tracked(po));
        true
    }

    /// The verdict's `Restart`: worker 0 ends its own sleeping form.
    pub fn restart(&mut self) -> (done: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return false;
        }
        let b: &Board = &self.board;
        let (v, Tracked(ho), Tracked(po)) = b.pick(0);
        if v.same(At::Out) {
            return false;
        }
        let tracked ht = ho.tracked_unwrap();
        let parked = match v {
            At::V0 => true,
            At::Counted { zero: _, seen: _ } => true,
            At::Owned { quiet: _ } => true,
            _ => false,
        };
        if !parked {
            b.place(0, v, Tracked(ht), Tracked(po));
            return false;
        }
        proof {
            use_type_invariant(b);
        }
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut st2;
        let tracked mut ht2;
        if self.sleeping {
            self.sleeping = false;
            self.woken = false;
            atomic_with_ghost!(
                &b.running => fetch_add_wrapping(1);
                update prev -> next;
                ghost g => {
                    b.inst.borrow().running_room(0, &g, &st);
                    let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().restart_sleeping(&mut g, st, ht);
                    st2 = s2;
                    ht2 = h2;
                }
            );
        } else {
            self.woken = false;
            proof {
                let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().restart_awake(st, ht);
                st2 = s2;
                ht2 = h2;
            }
        }
        proof {
            *self.tok.borrow_mut() = Some(st2);
        }
        b.place(0, At::Awake, Tracked(ht2), Tracked(po));
        true
    }
}

} // verus!
