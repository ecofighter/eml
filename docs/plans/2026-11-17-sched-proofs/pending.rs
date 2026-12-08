//! Experiment: a pending step (idle::Pc, idle::Effect): the kernel stores step's answer bound through tokens.
#![allow(dead_code)]

use std::sync::Arc;
use verus_state_machines_macros::tokenized_state_machine;
use vstd::atomic_ghost::*;
#[allow(unused_imports)]
use vstd::cell::CellId;
use vstd::cell::pcell::{PCell, PointsTo};
#[allow(unused_imports)]
use vstd::prelude::*;

use crate::idle::{self, Effect, Pc, Seen};

verus! {

pub ghost struct SlotG {
    pub sleeping: bool,
    pub woken: bool,
}


/// A hand is the answer of the last `step`: the next effect `e`, and the position `pc` it leads to.
/// `Work` is the normal form of every hand whose next effect is `Work`.
pub ghost enum Pos {
    Work,
    Step { pc: Pc, e: Effect },
    Left,
}

pub open spec fn nothing() -> Seen {
    Seen { probe: false, popped: false, took: false, quiet: false, zero: false, other: false, present: false }
}

pub open spec fn norm(r: (Pc, Effect)) -> Pos {
    if r.1 == Effect::Work { Pos::Work } else { Pos::Step { pc: r.0, e: r.1 } }
}

/// The pending step of a hand; at `Work` it is the first step of the entry `entry`.
pub open spec fn cur(k: nat, virt: bool, h: Pos, entry: idle::At) -> (Pc, Effect) {
    match h {
        Pos::Step { pc, e } => (pc, e),
        _ => idle::step_spec(Pc { at: entry, worker_0: k == 0, virtual_clock: virt }, nothing()),
    }
}

pub open spec fn resting(h: Pos) -> bool {
    h is Step && h->e == Effect::Sleep
}

pub open spec fn run1(s: SlotG) -> nat {
    if s.sleeping {
        0nat
    } else {
        1nat
    }
}

pub open spec fn run_sum(s: Map<nat, SlotG>, i: nat) -> nat
    decreases i,
{
    if i == 0 {
        0
    } else {
        run_sum(s, (i - 1) as nat) + run1(s[(i - 1) as nat])
    }
}

pub proof fn run_sum_at(s1: Map<nat, SlotG>, s2: Map<nat, SlotG>, k: nat, i: nat)
    requires
        forall|j: nat| j < i && j != k ==> s1[j] == s2[j],
    ensures
        k < i ==> run_sum(s2, i) + run1(s1[k]) == run_sum(s1, i) + run1(s2[k]),
        k >= i ==> run_sum(s2, i) == run_sum(s1, i),
    decreases i,
{
    if i > 0 {
        run_sum_at(s1, s2, k, (i - 1) as nat);
    }
}

pub proof fn run_sum_le(s: Map<nat, SlotG>, i: nat)
    ensures
        run_sum(s, i) <= i,
    decreases i,
{
    if i > 0 {
        run_sum_le(s, (i - 1) as nat);
    }
}

pub proof fn run_sum_ge(s: Map<nat, SlotG>, k: nat, i: nat)
    requires
        k < i,
    ensures
        run_sum(s, i) >= run1(s[k]),
        run_sum(s, i) + 1 <= i + run1(s[k]),
    decreases i,
{
    if i - 1 > k {
        run_sum_ge(s, k, (i - 1) as nat);
    } else {
        run_sum_le(s, (i - 1) as nat);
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

pub proof fn fresh_sum(s: Map<nat, SlotG>, i: nat)
    requires
        forall|k: nat| k < i ==> !(#[trigger] s[k]).sleeping,
    ensures
        run_sum(s, i) == i,
    decreases i,
{
    if i > 0 {
        fresh_sum(s, (i - 1) as nat);
    }
}

tokenized_state_machine!{ pcm {
    fields {
        #[sharding(constant)]
        pub n: nat,
        #[sharding(constant)]
        pub virt: bool,
        #[sharding(variable)]
        pub running: nat,
        #[sharding(map)]
        pub slots: Map<nat, SlotG>,
        #[sharding(map)]
        pub hands: Map<nat, Pos>,
    }

    #[invariant]
    pub fn shape(&self) -> bool {
        &&& self.n >= 1
        &&& forall|k: nat| self.slots.dom().contains(k) <==> k < self.n
        &&& forall|k: nat| self.hands.dom().contains(k) <==> k < self.n
        &&& forall|k: nat| k < self.n && (#[trigger] self.hands[k]) is Step ==> self.hands[k]->e != Effect::Work
    }

    #[invariant]
    pub fn counts(&self) -> bool {
        self.running == run_sum(self.slots, self.n)
    }

    #[invariant]
    pub fn asleep(&self) -> bool {
        forall|k: nat| k < self.n && (#[trigger] self.slots[k]).sleeping ==> resting(self.hands[k])
            && !self.slots[k].woken
    }

    init!{
        initialize(n: nat, virt: bool) {
            require n >= 1;
            init n = n;
            init virt = virt;
            init running = n;
            init slots = fill(n, SlotG { sleeping: false, woken: false });
            init hands = fill(n, Pos::Work);
        }
    }

    transition!{
        wake_sleeping(t: nat) {
            remove slots -= [t => let s];
            require s.sleeping;
            update running = pre.running + 1;
            add slots += [t => SlotG { sleeping: false, woken: true }];
        }
    }

    transition!{
        wake_awake(t: nat) {
            remove slots -= [t => let s];
            require !s.sleeping;
            add slots += [t => SlotG { woken: true, ..s }];
        }
    }

    // An effect with no read: one rule for IncSleepers, DecSleepers, Enlist, ... (here two of them).
    transition!{
        plain(k: nat, e: Effect, entry: idle::At) {
            remove hands -= [k => let h];
            require !(h is Left);
            require e == Effect::IncSleepers || e == Effect::DecSleepers;
            require entry == idle::At::Idle;
            let (pc, e0) = cur(k, pre.virt, h, entry);
            require e0 == e;
            add hands += [k => norm(idle::step_spec(pc, nothing()))];
        }
    }

    transition!{
        park_refuse(k: nat) {
            remove hands -= [k => let h];
            require h is Step && h->e == Effect::Park;
            remove slots -= [k => let s];
            add slots += [k => SlotG { woken: false, ..s }];
            add hands += [k => norm(idle::step_spec(h->pc, Seen { quiet: false, ..nothing() }))];
        }
    }

    transition!{
        park_sleep(zero: bool) {
            remove hands -= [0 => let h];
            require h is Step && h->e == Effect::Park && h->pc.worker_0 && h->pc.at is Parked;
            remove slots -= [0 => let s];
            require !s.woken;
            assert(!s.sleeping);
            assert(pre.running >= 1) by {
                run_sum_ge(pre.slots, 0, pre.n);
            };
            update running = (pre.running - 1) as nat;
            add slots += [0 => SlotG { sleeping: true, ..s }];
            add hands += [0 => norm(idle::step_spec(h->pc, Seen { quiet: true, zero: zero, ..nothing() }))];
        }
    }

    // `other` is read by `Delist` itself: no fact arrives after the effect that reads it.
    transition!{
        delist(k: nat, other: bool, present: bool) {
            remove hands -= [k => let h];
            require h is Step && h->e == Effect::Delist;
            add hands += [k => norm(idle::step_spec(h->pc, Seen { other: other, present: present, ..nothing() }))];
        }
    }

    property!{
        running_room(t: nat) {
            have slots >= [t => let s];
            require s.sleeping;
            assert(pre.running + 1 <= pre.n) by {
                run_sum_ge(pre.slots, t, pre.n);
            };
        }
    }

    #[inductive(initialize)]
    fn initialize_inductive(post: Self, n: nat, virt: bool) {
        fill_is(n, SlotG { sleeping: false, woken: false });
        fill_is(n, Pos::Work);
        fresh_sum(post.slots, n);
    }

    #[inductive(wake_sleeping)]
    fn wake_sleeping_inductive(pre: Self, post: Self, t: nat) {
        run_sum_at(pre.slots, post.slots, t, pre.n);
    }

    #[inductive(wake_awake)]
    fn wake_awake_inductive(pre: Self, post: Self, t: nat) {
        run_sum_at(pre.slots, post.slots, t, pre.n);
    }

    #[inductive(plain)]
    fn plain_inductive(pre: Self, post: Self, k: nat, e: Effect, entry: idle::At) {
    }

    #[inductive(park_refuse)]
    fn park_refuse_inductive(pre: Self, post: Self, k: nat) {
        run_sum_at(pre.slots, post.slots, k, pre.n);
    }

    #[inductive(park_sleep)]
    fn park_sleep_inductive(pre: Self, post: Self, zero: bool) {
        run_sum_at(pre.slots, post.slots, 0, pre.n);
        run_sum_ge(pre.slots, 0, pre.n);
    }

    #[inductive(delist)]
    fn delist_inductive(pre: Self, post: Self, k: nat, other: bool, present: bool) {
    }
}}

/// The exec position: what `step` answered last.
#[derive(Clone, Copy)]
pub enum AtX {
    Out,
    Work,
    Step { at: idle::At, e: Effect },
    Left,
}

impl AtX {
    pub open spec fn pos(self, k: nat, virt: bool) -> Pos {
        match self {
            AtX::Out => arbitrary(),
            AtX::Work => Pos::Work,
            AtX::Step { at, e } => Pos::Step { pc: Pc { at, worker_0: k == 0, virtual_clock: virt }, e },
            AtX::Left => Pos::Left,
        }
    }
}

fn nothing_x() -> (r: Seen)
    ensures
        r == nothing(),
{
    Seen { probe: false, popped: false, took: false, quiet: false, zero: false, other: false, present: false }
}

/// The stored form of a `step` answer.
fn norm_x(r: (Pc, Effect)) -> (v: AtX)
    ensures
        !(v is Out),
        forall|k: nat, virt: bool| r.0.worker_0 == (k == 0) && r.0.virtual_clock == virt ==> #[trigger] v.pos(k, virt) == norm(r),
{
    if matches!(r.1, Effect::Work) { AtX::Work } else { AtX::Step { at: r.0.at, e: r.1 } }
}

struct_with_invariants!{
    pub struct BoardX {
        n: usize,
        virt: bool,
        running: AtomicUsize<_, pcm::running, _>,
        seats: Vec<PCell<AtX>>,
        at: Vec<AtomicBool<_, Option<(pcm::hands, PointsTo<AtX>)>, _>>,
        inst: Tracked<pcm::Instance>,
    }

    #[verifier::type_invariant]
    spec fn wf(&self) -> bool {
        invariant on running with (inst) is (v: usize, g: pcm::running) {
            g.instance_id() == inst@.id() && g.value() == v as nat
        }
        invariant on at with (inst, seats)
            forall |i: int| where (0 <= i < self.at@.len()) specifically (self.at@[i])
            is (v: bool, g: Option<(pcm::hands, PointsTo<AtX>)>) {
            match g {
                None => !v,
                Some((t, p)) => v && t.instance_id() == inst@.id() && t.key() == i as nat
                    && 0 <= i < seats@.len() && p.id() == seats@[i].id() && !(*p.value() is Out)
                    && t.value() == p.value().pos(i as nat, inst@.virt()),
            }
        }
        predicate {
            self.inst@.virt() == self.virt && self.inst@.n() == self.n as nat
                && self.at@.len() == self.n && self.seats@.len() == self.n
        }
    }
}

impl BoardX {
    pub closed spec fn id(&self) -> InstanceId {
        self.inst@.id()
    }

    pub closed spec fn workers(&self) -> nat {
        self.n as nat
    }

    pub closed spec fn virt(&self) -> bool {
        self.virt
    }

    pub closed spec fn seat(&self, k: int) -> CellId {
        self.seats@[k].id()
    }

    fn pick(&self, k: usize) -> (r: (
        AtX,
        Tracked<Option<pcm::hands>>,
        Tracked<Option<PointsTo<AtX>>>,
    ))
        ensures
            r.0 is Out <==> r.1@ is None,
            r.1@ is None <==> r.2@ is None,
            r.1@ matches Some(t) ==> t.instance_id() == self.id() && t.key() == k as nat
                && t.value() == r.0.pos(k as nat, self.virt()) && k < self.workers(),
            r.2@ matches Some(p) ==> p.id() == self.seat(k as int),
    {
        proof {
            use_type_invariant(self);
        }
        if k >= self.n {
            return (AtX::Out, Tracked(None), Tracked(None));
        }
        let tracked mut out: Option<(pcm::hands, PointsTo<AtX>)> = None;
        let there =
            atomic_with_ghost!(
            &self.at[k] => swap(false);
            update prev -> next;
            ghost g => {
                vstd::modes::tracked_swap(&mut out, &mut g);
            }
        );
        if !there {
            return (AtX::Out, Tracked(None), Tracked(None));
        }
        let tracked (t, p) = out.tracked_unwrap();
        let v = self.seats[k].read(Tracked(&p));
        (v, Tracked(Some(t)), Tracked(Some(p)))
    }

    fn place(
        &self,
        k: usize,
        v: AtX,
        Tracked(t): Tracked<pcm::hands>,
        Tracked(po): Tracked<Option<PointsTo<AtX>>>,
    )
        requires
            k < self.workers(),
            !(v is Out),
            t.instance_id() == self.id(),
            t.key() == k as nat,
            t.value() == v.pos(k as nat, self.virt()),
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


    /// The pending step of worker `k` at `v`; at `Work`, the first step of the entry `Idle`.
    fn cur_x(&self, k: usize, v: AtX) -> (r: (Pc, Effect))
        requires
            v is Work || v is Step,
        ensures
            r == cur(k as nat, self.virt(), v.pos(k as nat, self.virt()), idle::At::Idle),
            r.0.worker_0 == (k == 0),
            r.0.virtual_clock == self.virt(),
    {
        match v {
            AtX::Step { at, e } => (Pc { at, worker_0: k == 0, virtual_clock: self.virt }, e),
            _ => idle::step(Pc { at: idle::At::Idle, worker_0: k == 0, virtual_clock: self.virt }, nothing_x()),
        }
    }

    /// `IncSleepers` (`up`) or `DecSleepers` of worker `k`: answers the next effect; `None` is misuse.
    pub fn count_sleepers(&self, k: usize, up: bool) -> Option<Effect> {
        let (v, Tracked(ho), Tracked(po)) = self.pick(k);
        match v {
            AtX::Out => {
                return None;
            },
            AtX::Left => {
                self.place(k, v, Tracked(ho.tracked_unwrap()), Tracked(po));
                return None;
            },
            _ => {},
        }
        let tracked ht = ho.tracked_unwrap();
        let (pc, e) = self.cur_x(k, v);
        let mine = if up { matches!(e, Effect::IncSleepers) } else { matches!(e, Effect::DecSleepers) };
        if !mine {
            self.place(k, v, Tracked(ht), Tracked(po));
            return None;
        }
        proof {
            use_type_invariant(self);
        }
        let tracked ht2 = self.inst.borrow().plain(k as nat, e, idle::At::Idle, ht);
        let next = idle::step(pc, nothing_x());
        self.place(k, norm_x(next), Tracked(ht2), Tracked(po));
        Some(next.1)
    }

    /// `Delist` of worker `k` with the shell's `other`: answers the next effect; `None` is misuse.
    pub fn delist(&self, k: usize, other: bool, present: bool) -> Option<Effect> {
        let (v, Tracked(ho), Tracked(po)) = self.pick(k);
        let (at, e) = match v {
            AtX::Out => {
                return None;
            },
            AtX::Step { at, e } => (at, e),
            _ => {
                self.place(k, v, Tracked(ho.tracked_unwrap()), Tracked(po));
                return None;
            },
        };
        let tracked ht = ho.tracked_unwrap();
        if !matches!(e, Effect::Delist) {
            self.place(k, v, Tracked(ht), Tracked(po));
            return None;
        }
        proof {
            use_type_invariant(self);
        }
        let tracked ht2 = self.inst.borrow().delist(k as nat, other, present, ht);
        let pc = Pc { at, worker_0: k == 0, virtual_clock: self.virt };
        let next = idle::step(pc, Seen { other, present, ..nothing_x() });
        self.place(k, norm_x(next), Tracked(ht2), Tracked(po));
        Some(next.1)
    }

    pub fn new(n: usize, virt: bool) -> (r: Option<(Arc<BoardX>, Vec<SlotX>)>)
        ensures
            r matches Some((board, slots)) ==> {
                &&& slots.len() == n
                &&& forall|i: int| 0 <= i < n ==> (#[trigger] slots[i]).wf()
            },
    {
        if n == 0 {
            return None;
        }
        let tracked (Tracked(inst), Tracked(running), Tracked(slot_toks), Tracked(hand_toks)) =
            pcm::Instance::initialize(n as nat, virt);
        let tracked mut slot_toks = slot_toks;
        let tracked mut hand_toks = hand_toks;
        let ghost fresh = SlotG { sleeping: false, woken: false };
        let ghost work = Pos::Work;
        proof {
            fill_is(n as nat, fresh);
            fill_is(n as nat, Pos::Work);
        }
        let inst = Tracked(inst);
        let mut seats: Vec<PCell<AtX>> = Vec::new();
        let tracked mut perms: Map<int, PointsTo<AtX>> = Map::tracked_empty();
        let mut i: usize = 0;
        while i < n
            invariant
                i <= n,
                seats.len() == i,
                forall|j: int| 0 <= j < i ==> #[trigger] perms.dom().contains(j),
                forall|j: int| 0 <= j < i ==> (#[trigger] perms[j]).id() == seats[j].id(),
                forall|j: int| 0 <= j < i ==> *(#[trigger] perms[j]).value() == AtX::Work,
            decreases n - i,
        {
            let (cell, Tracked(p)) = PCell::new(AtX::Work);
            let ghost before = seats@;
            seats.push(cell);
            proof {
                perms.tracked_insert(i as int, p);
            }
            assert(forall|j: int| 0 <= j < i ==> #[trigger] seats[j] == before[j]);
            i += 1;
        }
        let mut at: Vec<AtomicBool<_, Option<(pcm::hands, PointsTo<AtX>)>, _>> = Vec::new();
        let mut i: usize = 0;
        while i < n
            invariant
                i <= n,
                at.len() == i,
                seats.len() == n,
                work is Work,
                inst@.virt() == virt,
                forall|j: int| 0 <= j < i ==> (#[trigger] at[j]).well_formed(),
                forall|j: int| 0 <= j < i ==> (#[trigger] at[j]).constant() == (inst, seats, j),
                forall|j: int| i <= j < n ==> #[trigger] perms.dom().contains(j),
                forall|j: int| i <= j < n ==> (#[trigger] perms[j]).id() == seats[j].id(),
                forall|j: int| i <= j < n ==> *(#[trigger] perms[j]).value() == AtX::Work,
                hand_toks.instance_id() == inst@.id(),
                forall|k: nat| i <= k < n ==> (#[trigger] hand_toks.map().dom().contains(k)),
                forall|k: nat| i <= k < n ==> (#[trigger] hand_toks.map()[k]) == work,
            decreases n - i,
        {
            assert(hand_toks.map().dom().contains(i as nat));
            let ghost hands_were = hand_toks.map();
            let tracked ht = hand_toks.remove(i as nat);
            proof {
                rest_after_remove(hands_were, hand_toks.map(), i as nat, n as nat, work);
            }
            let tracked p = perms.tracked_remove(i as int);
            let word = AtomicBool::new(Ghost((inst, seats, i as int)), true, Tracked(Some((ht, p))));
            let ghost before = at@;
            at.push(word);
            assert(forall|j: int| 0 <= j < i ==> #[trigger] at[j] == before[j]);
            i += 1;
        }
        let board = Arc::new(
            BoardX {
                n,
                virt,
                running: AtomicUsize::new(Ghost(inst), n, Tracked(running)),
                seats,
                at,
                inst,
            },
        );
        let mut slots: Vec<SlotX> = Vec::new();
        let mut i: usize = 0;
        while i < n
            invariant
                i <= n,
                slots.len() == i,
                board.id() == inst@.id(),
                board.workers() == n,
                fresh == (SlotG { sleeping: false, woken: false }),
                forall|j: int| 0 <= j < i ==> (#[trigger] slots[j]).wf(),
                slot_toks.instance_id() == inst@.id(),
                forall|k: nat|
                    i <= k < n ==> (#[trigger] slot_toks.map().dom().contains(k))
                        && slot_toks.map()[k] == fresh,
            decreases n - i,
        {
            assert(slot_toks.map().dom().contains(i as nat));
            let ghost slots_were = slot_toks.map();
            let tracked st = slot_toks.remove(i as nat);
            proof {
                rest_after_remove(slots_were, slot_toks.map(), i as nat, n as nat, fresh);
            }
            let slot = SlotX {
                board: board.clone(),
                k: i,
                sleeping: false,
                woken: false,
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
}

pub struct SlotX {
    board: Arc<BoardX>,
    k: usize,
    sleeping: bool,
    woken: bool,
    tok: Tracked<Option<pcm::slots>>,
}

impl SlotX {
    pub closed spec fn wf(&self) -> bool {
        &&& self.tok@ is Some
        &&& self.tok@->0.instance_id() == self.board.id()
        &&& self.tok@->0.key() == self.k as nat
        &&& self.k < self.board.workers()
        &&& self.tok@->0.value() == SlotG { sleeping: self.sleeping, woken: self.woken }
    }

    #[must_use]
    pub fn wake(&mut self) -> (rang: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let tracked tok = self.tok.borrow_mut().tracked_take();
        let ghost t = self.k as nat;
        let tracked mut out;
        let rang = self.sleeping;
        if self.sleeping {
            let b: &BoardX = &self.board;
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


    /// Worker 0's `Park`: answers the next effect; `None` is misuse.
    pub fn park(&mut self, stopping: bool) -> (r: Option<Effect>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return None;
        }
        let b: &BoardX = &self.board;
        let (v, Tracked(ho), Tracked(po)) = b.pick(0);
        let (at, e) = match v {
            AtX::Out => {
                return None;
            },
            AtX::Step { at, e } => (at, e),
            _ => {
                b.place(0, v, Tracked(ho.tracked_unwrap()), Tracked(po));
                return None;
            },
        };
        let tracked ht = ho.tracked_unwrap();
        if !matches!(e, Effect::Park) || !matches!(at, idle::At::Parked) {
            b.place(0, v, Tracked(ht), Tracked(po));
            return None;
        }
        proof {
            use_type_invariant(b);
        }
        let pc = Pc { at, worker_0: true, virtual_clock: b.virt };
        let tracked st = self.tok.borrow_mut().tracked_take();
        if self.woken || stopping {
            self.woken = false;
            let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().park_refuse(0, st, ht);
            proof {
                *self.tok.borrow_mut() = Some(s2);
            }
            let next = idle::step(pc, Seen { quiet: false, ..nothing_x() });
            b.place(0, norm_x(next), Tracked(h2), Tracked(po));
            return Some(next.1);
        }
        let tracked mut st2;
        let tracked mut ht2;
        let ghost mut zero: bool;
        self.sleeping = true;
        let before =
            atomic_with_ghost!(
            &b.running => fetch_sub_wrapping(1);
            update prev -> next;
            ghost g => {
                zero = prev == 1;
                let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().park_sleep(zero, &mut g, st, ht);
                st2 = s2;
                ht2 = h2;
            }
        );
        proof {
            *self.tok.borrow_mut() = Some(st2);
        }
        let next = idle::step(pc, Seen { quiet: true, zero: before == 1, ..nothing_x() });
        b.place(0, norm_x(next), Tracked(ht2), Tracked(po));
        Some(next.1)
    }
}

/// From `Work`, three effects with quiet answers bring a worker back to `Work`... only through the kernel:
/// the entry answers `IncSleepers`, and a refused `Park` is always followed by `Delist`.
pub proof fn a_refused_park_delists(pc: Pc)
    requires
        pc.at is Parked,
    ensures
        idle::step_spec(pc, Seen { quiet: false, ..nothing() }).1 == Effect::Delist,
{
}


/// The successor of `Delist` equals the one of the step function before `other` moved to `Delist`.
pub proof fn the_delist_successor_is_the_old_one(pc: Pc, s: Seen, other: bool, present: bool)
    ensures
        ({
            let d = Seen { other: other, present: present, ..nothing() };
            let two = |p: Pc| idle::step_spec(idle::step_spec(p, s).0, d).0.at;
            &&& pc.at is Scanned && s.took ==> two(pc) == idle::At::LoweredSleepers { search: false, pass: true }
            &&& pc.at is Parked && !s.quiet ==> two(pc) == idle::At::LoweredSleepers { search: !other, pass: !present }
            &&& pc.at is Slept && !(pc.virtual_clock && !pc.worker_0) ==> two(pc) == idle::At::LoweredSleepers {
                search: !(pc.worker_0 || other),
                pass: !present,
            }
            &&& pc.at is Risen ==> two(pc) == idle::At::LoweredSleepers { search: !(pc.worker_0 || other), pass: !present }
        }),
{
}

} // verus!
