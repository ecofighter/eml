//! R-C experiment 3: "the hand carries its board". No kit, no lift, no lay.
//! - The hand is issued once per seat and owns the deck's owner side for good: its token and its cell permissions.
//! - The worker's position stays with the index calls (here: the bench, standing for the slot's calls through the
//!   grip). The hand never holds it.
//! - What the fork needs to know about the position travels in the deck's word: a deck is closed while its worker
//!   is not at `Work`.
//! - What the owner and the slot side exchange (cell handles, the permissions of stolen cells) rests in a box of the
//!   seat behind a flag; neither side takes the other's value.
//! No function takes two kernel values, and none has a precondition other than `wf`.

use std::sync::Arc;
use verus_state_machines_macros::tokenized_state_machine;
use vstd::atomic_ghost::*;
use vstd::cell::pcell::{PCell, PointsTo};
use vstd::cell::CellId;
use vstd::prelude::*;

verus! {

pub ghost struct Edge {
    pub top: nat,
    pub bottom: nat,
    pub closed: bool,
    /// The hand left a wake to carry: the next index call of the worker carries it.
    pub carry: bool,
    pub ids: Map<nat, CellId>,
}

pub ghost enum St {
    /// The hand has the permission of level `depth`.
    Has,
    /// A thief took level `depth`; its permission is in the box.
    Lacks,
    /// The stolen join is settled; the hand may take the permission back.
    Due,
}

pub ghost struct Own {
    pub depth: nat,
    pub st: St,
    /// The hand offered a level and has not read `waiting` since.
    pub fresh: bool,
    pub cells: Seq<CellId>,
}

pub ghost struct Shelf {
    pub cells: Seq<CellId>,
    pub spare: Set<nat>,
}

pub ghost enum Pos {
    Work,
    Rest,
}

tokenized_state_machine!{ gk {
    fields {
        /// The word.
        #[sharding(variable)]
        pub edge: Edge,
        /// The hand.
        #[sharding(variable)]
        pub own: Own,
        /// The box of the seat.
        #[sharding(variable)]
        pub shelf: Shelf,
        /// The worker's position: with the index calls.
        #[sharding(variable)]
        pub pos: Pos,
        /// An index call read the deck closed and unmarked: kept with the position.
        #[sharding(variable)]
        pub stowed: bool,
    }

    #[invariant]
    pub fn stolen(&self) -> bool {
        forall|i: nat| self.shelf.spare.contains(i) <==> (i < self.edge.top || (!(self.own.st is Has) && i == self.own.depth))
    }

    #[invariant]
    pub fn agree(&self) -> bool {
        &&& self.edge.bottom == self.own.depth
        &&& self.own.depth <= self.own.cells.len()
        &&& self.edge.top <= self.edge.bottom + 1
        &&& self.edge.top == self.edge.bottom + 1 ==> self.own.st is Lacks
        &&& self.own.st is Has ==> self.edge.top <= self.edge.bottom
        &&& self.own.st is Due ==> self.edge.top <= self.edge.bottom
        &&& !(self.own.st is Has) ==> self.own.depth < self.own.cells.len()
    }

    /// An open deck's worker is at `Work`. The hand closes the deck; an index call opens it.
    #[invariant]
    pub fn opens(&self) -> bool {
        self.pos is Rest ==> self.stowed
    }

    #[invariant]
    pub fn stows(&self) -> bool {
        self.stowed ==> self.edge.closed && !self.edge.carry
    }

    /// What A's machine needs in `fork` and `dprobe`: the worker of a due probe is at `Work`.
    #[invariant]
    pub fn working(&self) -> bool {
        self.own.fresh || self.edge.carry ==> self.pos is Work
    }

    #[invariant]
    pub fn marks(&self) -> bool {
        self.edge.carry ==> self.edge.closed
    }

    /// A's `freshes`, through the word: an offer whose probe is still due has its worker at `Work`.
    #[invariant]
    pub fn freshes(&self) -> bool {
        self.own.fresh ==> !self.edge.closed
    }

    #[invariant]
    pub fn cells(&self) -> bool {
        &&& self.own.cells == self.shelf.cells
        &&& forall|i: nat| self.edge.top <= i < self.own.depth ==> self.edge.ids[i] == self.own.cells[i as int]
    }

    init!{
        initialize() {
            init edge = Edge { top: 0, bottom: 0, closed: false, carry: false, ids: Map::empty() };
            init own = Own { depth: 0, st: St::Has, fresh: false, cells: Seq::empty() };
            init shelf = Shelf { cells: Seq::empty(), spare: Set::empty() };
            init pos = Pos::Work;
            init stowed = false;
        }
    }

    transition!{
        push() {
            require pre.own.st is Has;
            require pre.own.depth < pre.own.cells.len();
            require !pre.edge.closed;
            update edge = Edge {
                bottom: pre.edge.bottom + 1,
                ids: pre.edge.ids.insert(pre.edge.bottom, pre.own.cells[pre.own.depth as int]),
                ..pre.edge
            };
            update own = Own { depth: pre.own.depth + 1, fresh: true, ..pre.own };
        }
    }

    transition!{
        pop_here() {
            require pre.own.st is Has;
            require pre.own.depth >= 1;
            require pre.edge.top < pre.edge.bottom;
            update edge = Edge { bottom: (pre.edge.bottom - 1) as nat, ..pre.edge };
            update own = Own { depth: (pre.own.depth - 1) as nat, ..pre.own };
        }
    }

    transition!{
        pop_stolen() {
            require pre.own.st is Has;
            require pre.own.depth >= 1;
            require pre.edge.top >= pre.edge.bottom;
            update edge = Edge { bottom: (pre.edge.bottom - 1) as nat, ..pre.edge };
            update own = Own { depth: (pre.own.depth - 1) as nat, st: St::Lacks, ..pre.own };
        }
    }

    transition!{
        steal() {
            require pre.edge.top < pre.edge.bottom;
            update shelf = Shelf { spare: pre.shelf.spare.insert(pre.edge.top), ..pre.shelf };
            update edge = Edge { top: pre.edge.top + 1, ..pre.edge };
        }
    }

    /// The slot side settles the stolen join: the top steps back. The hand is not there.
    transition!{
        back() {
            require pre.edge.top == pre.edge.bottom + 1;
            update edge = Edge { top: (pre.edge.top - 1) as nat, ..pre.edge };
        }
    }

    /// The hand reads the word and sees its stolen join settled.
    transition!{
        due() {
            require pre.own.st is Lacks;
            require pre.edge.top <= pre.edge.bottom;
            update own = Own { st: St::Due, ..pre.own };
        }
    }

    /// The hand takes the stolen level's permission back from the box.
    transition!{
        regain() {
            require pre.own.st is Due;
            update shelf = Shelf { spare: pre.shelf.spare.remove(pre.own.depth), ..pre.shelf };
            update own = Own { st: St::Has, ..pre.own };
        }
    }

    transition!{
        grow(c: CellId) {
            update own = Own { cells: pre.own.cells.push(c), ..pre.own };
            update shelf = Shelf { cells: pre.shelf.cells.push(c), ..pre.shelf };
        }
    }

    /// The fork's second half: the hand read `waiting`. (In the kernel: A's `dprobe`, which needs the worker at `Work`.)
    transition!{
        dprobe() {
            require pre.own.fresh;
            update own = Own { fresh: false, ..pre.own };
        }
    }

    /// The fork's second half when a worker sleeps and none searches: the hand closes its deck and leaves the wake to
    /// the worker's next index call. (In the kernel: the first half of A's `dcarry`.)
    transition!{
        hand_over() {
            require pre.own.fresh;
            require !pre.edge.closed;
            update own = Own { fresh: false, ..pre.own };
            update edge = Edge { closed: true, carry: true, ..pre.edge };
        }
    }

    /// The index call that carries the wake: it takes the mark and leaves `Work`. (The second half of A's `dcarry`.)
    transition!{
        carry() {
            require pre.edge.carry;
            update edge = Edge { carry: false, ..pre.edge };
            update stowed = true;
            update pos = Pos::Rest;
        }
    }

    /// The hand closes its deck before an index call that leaves `Work`. Its levels stay on offer.
    transition!{
        close() {
            require !pre.own.fresh;
            update edge = Edge { closed: true, ..pre.edge };
        }
    }

    /// An index call reads the deck closed and unmarked, in one load, and keeps the fact with the position.
    transition!{
        stow() {
            require pre.edge.closed;
            require !pre.edge.carry;
            update stowed = true;
        }
    }

    /// An index call that leaves `Work` (roam, park, publishing a cell job): no word is read.
    transition!{
        rest() {
            require pre.pos is Work;
            require pre.stowed;
            update pos = Pos::Rest;
        }
    }

    /// An index call that comes back to `Work`. The deck stays closed.
    transition!{
        wake() {
            require pre.pos is Rest;
            update pos = Pos::Work;
        }
    }

    /// An index call of a worker at `Work` opens its deck.
    transition!{
        open() {
            require pre.pos is Work;
            require !pre.edge.carry;
            update edge = Edge { closed: false, ..pre.edge };
            update stowed = false;
        }
    }

    property!{
        fresh() {
            require pre.edge.top < pre.edge.bottom;
            assert !pre.shelf.spare.contains(pre.edge.top);
            assert pre.edge.top < pre.shelf.cells.len();
            assert pre.edge.ids[pre.edge.top] == pre.shelf.cells[pre.edge.top as int];
        }
    }

    property!{
        bounds() {
            assert pre.edge.bottom == pre.own.depth;
            assert pre.own.depth <= pre.own.cells.len();
            assert pre.edge.top <= pre.edge.bottom + 1;
            assert pre.own.st is Has ==> pre.edge.top <= pre.edge.bottom;
            assert pre.edge.top == pre.edge.bottom + 1 ==> pre.own.st is Lacks;
            assert pre.edge.carry ==> pre.edge.closed;
            assert pre.own.fresh ==> !pre.edge.closed;
            assert forall|i: nat| pre.edge.top <= i < pre.own.depth ==> pre.edge.ids[i] == pre.own.cells[i as int];
        }
    }

    property!{
        owed() {
            require !(pre.own.st is Has);
            assert pre.shelf.spare.contains(pre.own.depth);
            assert pre.own.cells == pre.shelf.cells;
            assert pre.own.depth < pre.own.cells.len();
        }
    }

    property!{
        same() {
            assert pre.own.cells == pre.shelf.cells;
        }
    }

    #[inductive(initialize)]
    fn initialize_inductive(post: Self) { }

    #[inductive(push)]
    fn push_inductive(pre: Self, post: Self) { }

    #[inductive(pop_here)]
    fn pop_here_inductive(pre: Self, post: Self) { }

    #[inductive(pop_stolen)]
    fn pop_stolen_inductive(pre: Self, post: Self) { }

    #[inductive(steal)]
    fn steal_inductive(pre: Self, post: Self) { }

    #[inductive(back)]
    fn back_inductive(pre: Self, post: Self) { }

    #[inductive(due)]
    fn due_inductive(pre: Self, post: Self) { }

    #[inductive(regain)]
    fn regain_inductive(pre: Self, post: Self) { }

    #[inductive(grow)]
    fn grow_inductive(pre: Self, post: Self, c: CellId) { }

    #[inductive(stow)]
    fn stow_inductive(pre: Self, post: Self) { }

    #[inductive(hand_over)]
    fn hand_over_inductive(pre: Self, post: Self) { }

    #[inductive(carry)]
    fn carry_inductive(pre: Self, post: Self) { }

    #[inductive(dprobe)]
    fn dprobe_inductive(pre: Self, post: Self) { }

    #[inductive(close)]
    fn close_inductive(pre: Self, post: Self) { }

    #[inductive(open)]
    fn open_inductive(pre: Self, post: Self) { }

    #[inductive(rest)]
    fn rest_inductive(pre: Self, post: Self) { }

    #[inductive(wake)]
    fn wake_inductive(pre: Self, post: Self) { }
}}

pub const K: u64 = 0x1_0000_0000;

/// The `top` half of a closed word.
pub const SHUT: u64 = 0x8000_0000;

/// The most levels a deck has.
pub const LEVELS: usize = 0x2000_0000;

/// The carry mark in the `top` half.
pub const MARK: u64 = 0x4000_0000;

pub type Cell<J> = PCell<Option<J>>;

pub type Perms<J> = Map<nat, PointsTo<Option<J>>>;

pub proof fn decode(v: nat, top: nat, bottom: nat)
    requires
        v == top * 0x1_0000_0000 + bottom,
        bottom < 0x1_0000_0000,
    ensures
        v / 0x1_0000_0000 == top,
        v % 0x1_0000_0000 == bottom,
{
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(
        v as int,
        0x1_0000_0000,
        top as int,
        bottom as int,
    );
}

/// The `top` half the word shows.
pub open spec fn shown(e: Edge) -> nat {
    e.top + if e.closed {
        0x8000_0000nat
    } else {
        0nat
    } + if e.carry {
        0x4000_0000nat
    } else {
        0nat
    }
}

/// The `top` in a `top` half.
pub open spec fn top_of(u: nat) -> nat {
    let a = if u >= 0x8000_0000 {
        (u - 0x8000_0000) as nat
    } else {
        u
    };
    if a >= 0x4000_0000 {
        (a - 0x4000_0000) as nat
    } else {
        a
    }
}

pub open spec fn carry_of(u: nat) -> bool {
    (if u >= 0x8000_0000 {
        (u - 0x8000_0000) as nat
    } else {
        u
    }) >= 0x4000_0000
}

pub fn strip(u: u64) -> (t: u64)
    ensures
        t == top_of(u as nat),
{
    let a = if u >= SHUT {
        u - SHUT
    } else {
        u
    };
    if a >= MARK {
        a - MARK
    } else {
        a
    }
}

pub proof fn lemma_shown(e: Edge)
    requires
        e.top < 0x4000_0000,
    ensures
        top_of(shown(e)) == e.top,
        (shown(e) >= 0x8000_0000) == e.closed,
        carry_of(shown(e)) == e.carry,
        shown(e) < 0x1_0000_0000,
{
}

/// Reads a word of the seat.
pub proof fn read(v: nat, e: Edge)
    requires
        v == shown(e) * 0x1_0000_0000 + e.bottom,
        e.bottom <= 0x2000_0001,
        e.top <= e.bottom + 1,
    ensures
        top_of(v / 0x1_0000_0000) == e.top,
        v % 0x1_0000_0000 == e.bottom,
        (v >= 0x8000_0000_0000_0000) == e.closed,
        (v / 0x1_0000_0000 >= 0x8000_0000) == e.closed,
        carry_of(v / 0x1_0000_0000) == e.carry,
        v < 0x1_0000_0000_0000_0000,
{
    lemma_shown(e);
    decode(v, shown(e), e.bottom);
    assert(v < 0x1_0000_0000_0000_0000 && (v >= 0x8000_0000_0000_0000) == (shown(e) >= 0x8000_0000))
        by (nonlinear_arith)
        requires
            v == shown(e) * 0x1_0000_0000 + e.bottom,
            e.bottom < 0x1_0000_0000,
            shown(e) < 0x1_0000_0000,
    ;
}

/// What the owner and the slot side exchange: the slot side's handles of the cells and the permissions of the
/// stolen cells. It rests in the seat behind a flag.
pub struct Tray<J> {
    pub cells: Vec<Arc<Cell<J>>>,
    pub shelf: Tracked<gk::shelf>,
    pub perms: Tracked<Perms<J>>,
}

impl<J> Tray<J> {
    pub open spec fn wf(&self, inst: InstanceId) -> bool {
        &&& self.shelf@.instance_id() == inst
        &&& self.shelf@.value().cells.len() == self.cells@.len()
        &&& self.cells@.len() <= LEVELS
        &&& forall|i: int|
            0 <= i < self.cells@.len() ==> (#[trigger] self.cells@[i]).id() == self.shelf@.value().cells[i]
        &&& self.perms@.dom() =~= self.shelf@.value().spare
        &&& forall|i: nat| #[trigger]
            self.perms@.dom().contains(i) ==> i < self.cells@.len() && self.perms@[i].id()
                == self.shelf@.value().cells[i as int]
    }
}

struct_with_invariants!{
    /// The shared root of one worker: the word, the flag that issues the hand once, and the tray behind its flag.
    pub struct Seat<J> {
        pub word: AtomicU64<_, (gk::edge, Perms<J>), _>,
        pub issued: AtomicBool<_, Option<gk::own>, _>,
        pub tray_at: AtomicBool<_, Option<PointsTo<Option<Tray<J>>>>, _>,
        pub tray: PCell<Option<Tray<J>>>,
        pub inst: Tracked<gk::Instance>,
    }

    pub open spec fn wf(&self) -> bool {
        invariant on word with (inst) is (v: u64, g: (gk::edge, Perms<J>)) {
            let e = g.0.value();
            &&& g.0.instance_id() == inst@.id()
            &&& e.bottom <= LEVELS + 1
            &&& e.top <= e.bottom + 1
            &&& v as nat == shown(e) * 0x1_0000_0000 + e.bottom
            &&& forall|i: nat| g.1.dom().contains(i) <==> e.top <= i < e.bottom
            &&& forall|i: nat| #[trigger]
                g.1.dom().contains(i) ==> g.1[i].id() == e.ids[i] && g.1[i].value() is Some
        }

        invariant on issued with (inst) is (v: bool, g: Option<gk::own>) {
            &&& v <==> g is None
            &&& g matches Some(o) ==> o.instance_id() == inst@.id() && o.value() == (Own {
                depth: 0,
                st: St::Has,
                fresh: false,
                cells: Seq::empty(),
            })
        }

        invariant on tray_at with (inst, tray) is (v: bool, g: Option<PointsTo<Option<Tray<J>>>>) {
            &&& v <==> g is Some
            &&& g matches Some(p) ==> {
                &&& p.id() == tray.id()
                &&& p.value() matches Some(t)
                &&& t.wf(inst@.id())
            }
        }
    }
}

pub type Hold<J> = Tracked<PointsTo<Option<Tray<J>>>>;

impl<J> Seat<J> {
    /// Takes the tray. `None`: the other side has it now.
    fn pick(&self) -> (r: Option<(Tray<J>, Hold<J>)>)
        requires
            self.wf(),
        ensures
            r matches Some((t, p)) ==> t.wf(self.inst@.id()) && p@.id() == self.tray.id(),
    {
        let tracked mut got: Option<PointsTo<Option<Tray<J>>>> = None;
        let was =
            atomic_with_ghost!(
            &self.tray_at => swap(false);
            ghost g => {
                got = g;
                g = None;
            }
        );
        if was {
            let tracked mut p = got.tracked_unwrap();
            let t = self.tray.replace(Tracked(&mut p), None);
            Some((t.unwrap(), Tracked(p)))
        } else {
            None
        }
    }

    fn place(&self, t: Tray<J>, Tracked(p): Hold<J>)
        requires
            self.wf(),
            t.wf(self.inst@.id()),
            p.id() == self.tray.id(),
    {
        let tracked mut p = p;
        self.tray.write(Tracked(&mut p), Some(t));
        atomic_with_ghost!(
            &self.tray_at => store(true);
            ghost g => {
                g = Some(p);
            }
        );
    }

    /// Issues the seat's hand. `None`: it was issued before.
    pub fn hand(this: &Arc<Seat<J>>) -> (r: Option<Hand<J>>)
        requires
            this.wf(),
        ensures
            r matches Some(h) ==> h.wf() && h.seat == *this,
    {
        let seat: &Seat<J> = &*this;
        let tracked mut got: Option<gk::own> = None;
        let was =
            atomic_with_ghost!(
            &seat.issued => swap(true);
            ghost g => {
                got = g;
                g = None;
            }
        );
        if was {
            None
        } else {
            let tracked own = got.tracked_unwrap();
            let h = Hand {
                seat: this.clone(),
                depth: 0,
                st: Have::Has,
                fresh: false,
                cells: Vec::new(),
                own: Tracked(own),
                free: Tracked(Map::tracked_empty()),
            };
            assert(h.free@.dom() =~= Set::<nat>::empty());
            Some(h)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Have {
    Has,
    Lacks,
    Due,
}

pub fn holds(h: Have) -> (r: bool)
    ensures
        r == (h == Have::Has),
{
    match h {
        Have::Has => true,
        _ => false,
    }
}

pub fn lacks(h: Have) -> (r: bool)
    ensures
        r == (h == Have::Lacks),
{
    match h {
        Have::Lacks => true,
        _ => false,
    }
}

pub open spec fn st_of(h: Have) -> St {
    match h {
        Have::Has => St::Has,
        Have::Lacks => St::Lacks,
        Have::Due => St::Due,
    }
}

/// The worker's hand. It is issued once per seat and keeps the deck's owner side for good.
/// Its tokens are of its own seat's instance by `wf`; no function takes a hand and anything else.
pub struct Hand<J> {
    pub seat: Arc<Seat<J>>,
    pub depth: usize,
    pub st: Have,
    pub fresh: bool,
    pub cells: Vec<Arc<Cell<J>>>,
    pub own: Tracked<gk::own>,
    /// The permissions of the cells that are neither on offer nor stolen.
    pub free: Tracked<Perms<J>>,
}

pub enum Offer<J> {
    Done(usize),
    /// The hand has no cell for the next level: call `grow`.
    Grow(J),
    /// The worker is not at `Work`.
    Misuse(J),
    /// A thief moved the word between the fork's read and its exchange: offer again.
    Raced(J),
}

pub enum Taken<J> {
    Here(J),
    Stolen,
    Misuse,
}

impl<J> Hand<J> {
    pub open spec fn low(&self) -> nat {
        self.depth as nat + if self.st == Have::Has {
            0nat
        } else {
            1nat
        }
    }

    pub open spec fn wf(&self) -> bool {
        &&& self.seat.wf()
        &&& self.own@.instance_id() == self.seat.inst@.id()
        &&& self.own@.value().depth == self.depth
        &&& self.own@.value().st == st_of(self.st)
        &&& self.own@.value().fresh == self.fresh
        &&& self.own@.value().cells.len() == self.cells@.len()
        &&& self.cells@.len() <= LEVELS
        &&& self.depth <= self.cells@.len()
        &&& self.st != Have::Has ==> self.depth < self.cells@.len()
        &&& forall|i: int|
            0 <= i < self.cells@.len() ==> (#[trigger] self.cells@[i]).id() == self.own@.value().cells[i]
        &&& forall|i: nat| self.free@.dom().contains(i) <==> self.low() <= i < self.cells@.len()
        &&& forall|i: nat| #[trigger]
            self.free@.dom().contains(i) ==> self.free@[i].id() == self.own@.value().cells[i as int]
    }

    /// The fork: one plain write of the cell and one `fetch_add`. The old value says whether the deck is open, that
    /// is, whether the worker is at `Work`.
    pub fn offer(&mut self, job: J) -> (r: Offer<J>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).seat == old(self).seat,
    {
        let d = self.depth;
        if !holds(self.st) {
            return Offer::Misuse(job);
        }
        if d >= self.cells.len() {
            return Offer::Grow(job);
        }
        assert(self.free@.dom().contains(d as nat));
        let tracked mut p = self.free.borrow_mut().tracked_remove(d as nat);
        let cell: &Cell<J> = &self.cells[d];
        cell.write(Tracked(&mut p), Some(job));
        let seat: &Seat<J> = &self.seat;
        let tracked own = self.own.borrow_mut();
        let tracked mut kept: Option<PointsTo<Option<J>>> = Some(p);
        let w =
            atomic_with_ghost!(
            &seat.word => load();
            ghost g => {}
        );
        let r = if w >= 0x8000_0000_0000_0000 {
            Err(w)
        } else {
            atomic_with_ghost!(
                &seat.word => compare_exchange(w, w + 1);
                update prev -> next;
                returning ret;
                ghost g => {
                    if ret is Ok {
                        let tracked (mut e, mut m) = g;
                        seat.inst.borrow().bounds(&e, &*own);
                        let ghost m0 = m;
                        let ghost e0 = e.value();
                        decode(prev as nat, shown(e0), e0.bottom);
                        // The open word is the proof that the worker is at `Work`; the hand holds no position.
                        assert(!e0.closed) by {
                            if e0.closed {
                                assert(prev as nat >= 0x8000_0000 * 0x1_0000_0000) by (nonlinear_arith)
                                    requires
                                        prev as nat == shown(e0) * 0x1_0000_0000 + e0.bottom,
                                        shown(e0) >= 0x8000_0000,
                                ;
                            }
                        }
                        seat.inst.borrow().push(&mut e, own);
                        m.tracked_insert(d as nat, kept.tracked_unwrap());
                        kept = None;
                        assert forall|i: nat| m.dom().contains(i) <==> e.value().top <= i < e.value().bottom by {
                            assert(m0.dom().contains(i) <==> e0.top <= i < e0.bottom);
                        }
                        assert forall|i: nat| #[trigger] m.dom().contains(i) implies m[i].id() == e.value().ids[i]
                            && m[i].value() is Some by {
                            if i != d as nat {
                                assert(m0.dom().contains(i));
                            }
                        }
                        assert(next as nat == shown(e.value()) * 0x1_0000_0000 + e.value().bottom);
                        g = (e, m);
                    }
                }
            )
        };
        match r {
            Ok(_) => {
                self.depth = d + 1;
                self.fresh = true;
                Offer::Done(d)
            },
            Err(_) => {
                let tracked mut p = kept.tracked_unwrap();
                let cell: &Cell<J> = &self.cells[d];
                let job = cell.replace(Tracked(&mut p), None);
                proof {
                    self.free.borrow_mut().tracked_insert(d as nat, p);
                }
                if w >= 0x8000_0000_0000_0000 {
                    Offer::Misuse(job.unwrap())
                } else {
                    Offer::Raced(job.unwrap())
                }
            },
        }
    }

    /// The fork's second half. `sleeper`: what the one load of `waiting` said (a worker sleeps and none searches).
    /// `true`: the fork is over, or the deck is closed with the carry mark and the shell makes the carrying index
    /// call. `false`: a thief moved the word; again.
    pub fn probe(&mut self, sleeper: bool) -> (r: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).seat == old(self).seat,
    {
        if !self.fresh {
            return true;
        }
        let seat: &Seat<J> = &self.seat;
        let tracked own = self.own.borrow_mut();
        if !sleeper {
            let _ =
                atomic_with_ghost!(
                &seat.issued => load();
                ghost g => {
                    seat.inst.borrow().dprobe(own);
                }
            );
            self.fresh = false;
            return true;
        }
        let w =
            atomic_with_ghost!(
            &seat.word => load();
            ghost g => {}
        );
        if w >= 0x4000_0000_0000_0000 {
            return false;
        }
        let r =
            atomic_with_ghost!(
            &seat.word => compare_exchange(w, w + 0xc000_0000_0000_0000);
            update prev -> next;
            returning ret;
            ghost g => {
                if ret is Ok {
                    let tracked (mut e, m) = g;
                    let ghost e0 = e.value();
                    seat.inst.borrow().bounds(&e, &*own);
                    read(prev as nat, e0);
                    seat.inst.borrow().hand_over(&mut e, own);
                    assert(next as nat == shown(e.value()) * 0x1_0000_0000 + e.value().bottom) by (nonlinear_arith)
                        requires
                            next as nat == prev as nat + 0xc000_0000_0000_0000,
                            prev as nat == e0.top * 0x1_0000_0000 + e0.bottom,
                            shown(e.value()) == e0.top + 0xc000_0000,
                            e.value().bottom == e0.bottom,
                    ;
                    g = (e, m);
                }
            }
        );
        if r.is_ok() {
            self.fresh = false;
            true
        } else {
            false
        }
    }

    /// Closes the deck before an index call that leaves `Work`. `false`: a probe is due, or a thief moved the word.
    pub fn close(&mut self) -> (r: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).seat == old(self).seat,
    {
        if self.fresh {
            return false;
        }
        let seat: &Seat<J> = &self.seat;
        let tracked own = self.own.borrow();
        let w =
            atomic_with_ghost!(
            &seat.word => load();
            ghost g => {}
        );
        if w >= 0x8000_0000_0000_0000 {
            return true;
        }
        let r =
            atomic_with_ghost!(
            &seat.word => compare_exchange(w, w + 0x8000_0000_0000_0000);
            update prev -> next;
            returning ret;
            ghost g => {
                if ret is Ok {
                    let tracked (mut e, m) = g;
                    let ghost e0 = e.value();
                    decode(prev as nat, shown(e0), e0.bottom);
                    assert(!e0.closed) by {
                        if e0.closed {
                            assert(prev as nat >= 0x8000_0000 * 0x1_0000_0000) by (nonlinear_arith)
                                requires
                                    prev as nat == shown(e0) * 0x1_0000_0000 + e0.bottom,
                                    shown(e0) >= 0x8000_0000,
                            ;
                        }
                    }
                    seat.inst.borrow().bounds(&e, own);
                    seat.inst.borrow().close(&mut e, own);
                    assert(next as nat == shown(e.value()) * 0x1_0000_0000 + e.value().bottom) by (nonlinear_arith)
                        requires
                            next as nat == prev as nat + 0x8000_0000_0000_0000,
                            prev as nat == e0.top * 0x1_0000_0000 + e0.bottom,
                            shown(e.value()) == e0.top + 0x8000_0000,
                            e.value().bottom == e0.bottom,
                    ;
                    g = (e, m);
                }
            }
        );
        r.is_ok()
    }

    /// The join's take: one `fetch_sub`.
    pub fn take(&mut self) -> (r: Taken<J>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).seat == old(self).seat,
    {
        if self.depth == 0 || !holds(self.st) {
            return Taken::Misuse;
        }
        let d = self.depth - 1;
        let seat: &Seat<J> = &self.seat;
        let tracked mut got: Option<PointsTo<Option<J>>> = None;
        let tracked own = self.own.borrow_mut();
        let ghost cs = own.value().cells;
        let ghost mut here = false;
        let ghost mut shut = false;
        let prev =
            atomic_with_ghost!(
            &seat.word => fetch_sub_wrapping(1);
            update prev -> next;
            returning ret;
            ghost g => {
                let tracked (mut e, mut m) = g;
                seat.inst.borrow().bounds(&e, &*own);
                let ghost m0 = m;
                let ghost e0 = e.value();
                decode(prev as nat, shown(e0), e0.bottom);
                assert(prev as nat >= 1) by (nonlinear_arith)
                    requires
                        prev as nat == shown(e0) * 0x1_0000_0000 + e0.bottom,
                        e0.bottom >= 1,
                ;
                shut = e0.closed;
                if e0.top < e0.bottom {
                    here = true;
                    assert(m.dom().contains(d as nat));
                    seat.inst.borrow().pop_here(&mut e, own);
                    got = Some(m.tracked_remove(d as nat));
                } else {
                    seat.inst.borrow().pop_stolen(&mut e, own);
                }
                read(prev as nat, e0);
                assert(here == (top_of(prev as nat / 0x1_0000_0000) < prev as nat % 0x1_0000_0000));
                assert(here ==> got is Some && got->Some_0.id() == cs[d as int] && got->Some_0.value() is Some);
                assert forall|i: nat| m.dom().contains(i) <==> e.value().top <= i < e.value().bottom by {
                    assert(m0.dom().contains(i) <==> e0.top <= i < e0.bottom);
                }
                assert forall|i: nat| #[trigger] m.dom().contains(i) implies m[i].id() == e.value().ids[i]
                    && m[i].value() is Some by {
                    assert(m0.dom().contains(i));
                }
                assert(next as nat == shown(e.value()) * 0x1_0000_0000 + e.value().bottom);
                g = (e, m);
            }
        );
        let t = strip(prev / K);
        let b = prev % K;
        self.depth = d;
        assert(here == (t < b));
        if t < b {
            let tracked mut p = got.tracked_unwrap();
            let cell: &Cell<J> = &self.cells[d];
            let job = cell.replace(Tracked(&mut p), None);
            proof {
                self.free.borrow_mut().tracked_insert(d as nat, p);
            }
            match job {
                Some(job) => Taken::Here(job),
                None => Taken::Misuse,
            }
        } else {
            self.st = Have::Lacks;
            Taken::Stolen
        }
    }

    /// After a stolen join: the hand reads the word, and once the slot side has settled the join it takes the level's
    /// permission back from the tray. `false`: not settled yet, or the other side has the tray now.
    pub fn regain(&mut self) -> (r: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).seat == old(self).seat,
    {
        if holds(self.st) {
            return true;
        }
        let seat: &Seat<J> = &self.seat;
        let d = self.depth;
        if lacks(self.st) {
            let tracked own = self.own.borrow_mut();
            let ghost mut ok = false;
            let ghost mut shut = false;
            let w =
                atomic_with_ghost!(
                &seat.word => load();
                returning ret;
                ghost g => {
                    seat.inst.borrow().bounds(&g.0, &*own);
                    decode(ret as nat, shown(g.0.value()), g.0.value().bottom);
                    shut = g.0.value().closed;
                    if g.0.value().top <= g.0.value().bottom {
                        ok = true;
                        seat.inst.borrow().due(&g.0, own);
                    }
                    read(ret as nat, g.0.value());
                    assert(ok == (top_of(ret as nat / 0x1_0000_0000) <= ret as nat % 0x1_0000_0000));
                }
            );
            let t = strip(w / K);
            if t <= w % K {
                self.st = Have::Due;
            } else {
                return false;
            }
        }
        match seat.pick() {
            None => false,
            Some((t, p)) => {
                let mut t = t;
                proof {
                    seat.inst.borrow().owed(self.own.borrow(), t.shelf.borrow());
                    assert(t.perms@.dom().contains(d as nat));
                }
                let tracked q = t.perms.borrow_mut().tracked_remove(d as nat);
                let ghost f0 = self.free@;
                let ghost len = self.cells@.len();
                assert(forall|i: nat| f0.dom().contains(i) <==> d + 1 <= i < len) by {
                    assert(self.low() == d + 1);
                }
                proof {
                    seat.inst.borrow().regain(self.own.borrow_mut(), t.shelf.borrow_mut());
                    self.free.borrow_mut().tracked_insert(d as nat, q);
                }
                self.st = Have::Has;
                assert(self.low() == d);
                assert(self.free@.dom() =~= f0.dom().insert(d as nat));
                assert forall|i: nat| self.free@.dom().contains(i) <==> self.low() <= i < self.cells@.len() by {
                    assert(f0.dom().contains(i) <==> d + 1 <= i < len);
                }
                assert forall|i: nat| #[trigger] self.free@.dom().contains(i) implies self.free@[i].id()
                    == self.own@.value().cells[i as int] by {
                    if i != d as nat {
                        assert(f0.dom().contains(i));
                    }
                }
                seat.place(t, p);
                true
            },
        }
    }

    /// One more level. `false`: the other side has the tray now, or the deck has every level it may have.
    pub fn grow(&mut self) -> (r: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).seat == old(self).seat,
    {
        let seat: &Seat<J> = &self.seat;
        let n = self.cells.len();
        if n >= LEVELS {
            return false;
        }
        match seat.pick() {
            None => false,
            Some((t, p)) => {
                let mut t = t;
                proof {
                    seat.inst.borrow().same(self.own.borrow(), t.shelf.borrow());
                }
                let (cell, Tracked(perm)) = PCell::new(None);
                let ghost id = cell.id();
                let a = Arc::new(cell);
                let b = a.clone();
                let ghost f0 = self.free@;
                proof {
                    seat.inst.borrow().grow(id, self.own.borrow_mut(), t.shelf.borrow_mut());
                    self.free.borrow_mut().tracked_insert(n as nat, perm);
                }
                self.cells.push(a);
                t.cells.push(b);
                assert forall|i: nat| self.free@.dom().contains(i) <==> self.low() <= i < self.cells@.len() by {
                    assert(f0.dom().contains(i) <==> self.low() <= i < n);
                }
                assert forall|i: nat| #[trigger] self.free@.dom().contains(i) implies self.free@[i].id()
                    == self.own@.value().cells[i as int] by {
                    if i != n as nat {
                        assert(f0.dom().contains(i));
                    }
                }
                seat.place(t, p);
                true
            },
        }
    }
}

pub enum Steal<J> {
    Took(usize, J),
    Empty,
    Raced,
}

/// The slot's side, under the slot's lock: the index calls. It holds the worker's position (in the kernel: through
/// the grip of its own board) and never a hand.
pub struct Bench<J> {
    pub seat: Arc<Seat<J>>,
    pub pos: Tracked<gk::pos>,
    pub mark: Tracked<gk::stowed>,
    pub resting: bool,
    pub stowed: bool,
}

impl<J> Bench<J> {
    pub open spec fn wf(&self) -> bool {
        &&& self.seat.wf()
        &&& self.pos@.instance_id() == self.seat.inst@.id()
        &&& self.resting == (self.pos@.value() is Rest)
        &&& self.mark@.instance_id() == self.seat.inst@.id()
        &&& self.stowed == self.mark@.value()
    }

    /// A thief's visit.
    pub fn visit(&mut self) -> (r: Steal<J>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let seat: &Seat<J> = &self.seat;
        let (t, p) = match seat.pick() {
            None => {
                return Steal::Raced;
            },
            Some(tp) => tp,
        };
        let mut t = t;
        let w =
            atomic_with_ghost!(
            &seat.word => load();
            ghost g => {}
        );
        let top = strip(w / K);
        let b = w % K;
        if top >= b || top >= 0x3fff_0000 {
            seat.place(t, p);
            return Steal::Empty;
        }
        let tracked mut got: Option<PointsTo<Option<J>>> = None;
        let tracked sh = t.shelf.borrow_mut();
        let ghost sh0 = sh.value();
        let r =
            atomic_with_ghost!(
            &seat.word => compare_exchange(w, w + K);
            update prev -> next;
            returning ret;
            ghost g => {
                if ret is Ok {
                    let tracked (mut e, mut m) = g;
                    let ghost m0 = m;
                    let ghost e0 = e.value();
                    decode(prev as nat, shown(e0), e0.bottom);
                    read(prev as nat, e0);
                    assert(e0.top == top as nat && e0.bottom == b as nat);
                    assert(m.dom().contains(top as nat));
                    seat.inst.borrow().fresh(&e, &*sh);
                    seat.inst.borrow().steal(&mut e, sh);
                    got = Some(m.tracked_remove(top as nat));
                    assert forall|i: nat| m.dom().contains(i) <==> e.value().top <= i < e.value().bottom by {
                        assert(m0.dom().contains(i) <==> e0.top <= i < e0.bottom);
                    }
                    assert forall|i: nat| #[trigger] m.dom().contains(i) implies m[i].id() == e.value().ids[i]
                        && m[i].value() is Some by {
                        assert(m0.dom().contains(i));
                    }
                    assert(next as nat == shown(e.value()) * 0x1_0000_0000 + e.value().bottom) by (nonlinear_arith)
                        requires
                            next as nat == prev as nat + 0x1_0000_0000,
                            prev as nat == (shown(e.value()) - 1) * 0x1_0000_0000 + e.value().bottom,
                            shown(e.value()) >= 1,
                    ;
                    g = (e, m);
                }
            }
        );
        assert(r is Ok ==> got is Some && (top as nat) < sh0.cells.len() && got->Some_0.id() == sh0.cells[top as int]
            && got->Some_0.value() is Some && !sh0.spare.contains(top as nat) && sh.value().spare
            == sh0.spare.insert(top as nat) && sh.value().cells == sh0.cells);
        assert(r is Err ==> sh.value() == sh0);
        match r {
            Ok(_) => {
                let tracked mut q = got.tracked_unwrap();
                let cell: &Cell<J> = &t.cells[top as usize];
                let job = cell.replace(Tracked(&mut q), None);
                proof {
                    t.perms.borrow_mut().tracked_insert(top as nat, q);
                }
                assert(job is Some);
                seat.place(t, p);
                Steal::Took(top as usize, job.unwrap())
            },
            Err(_) => {
                seat.place(t, p);
                Steal::Raced
            },
        }
    }

    /// The stolen join's result arrived (the section that takes the `Joined`): the top steps back.
    /// `false`: nothing is owed, or the word moved.
    pub fn settle(&mut self) -> (r: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let seat: &Seat<J> = &self.seat;
        let w =
            atomic_with_ghost!(
            &seat.word => load();
            ghost g => {}
        );
        let top = strip(w / K);
        if top != w % K + 1 || w < K {
            return false;
        }
        let r =
            atomic_with_ghost!(
            &seat.word => compare_exchange(w, (w - K) as u64);
            update prev -> next;
            returning ret;
            ghost g => {
                if ret is Ok {
                    let tracked (mut e, m) = g;
                    let ghost e0 = e.value();
                    decode(prev as nat, shown(e0), e0.bottom);
                    read(prev as nat, e0);
                    seat.inst.borrow().back(&mut e);
                    assert(next as nat == shown(e.value()) * 0x1_0000_0000 + e.value().bottom) by (nonlinear_arith)
                        requires
                            next as nat == prev as nat - 0x1_0000_0000,
                            prev as nat == (shown(e.value()) + 1) * 0x1_0000_0000 + e.value().bottom,
                    ;
                    g = (e, m);
                }
            }
        );
        r.is_ok()
    }

    /// An index call reads the deck: `true` if it is closed and unmarked. One load.
    pub fn stow(&mut self) -> (r: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            r ==> final(self).stowed,
    {
        let seat: &Seat<J> = &self.seat;
        let tracked mark = self.mark.borrow_mut();
        let ghost mut ok = false;
        let w =
            atomic_with_ghost!(
            &seat.word => load();
            returning ret;
            ghost g => {
                let ghost e0 = g.0.value();
                read(ret as nat, e0);
                if e0.closed && !e0.carry {
                    ok = true;
                    seat.inst.borrow().stow(&g.0, mark);
                }
                assert(ok == (ret >= 0x8000_0000_0000_0000 && !carry_of(ret as nat / 0x1_0000_0000)));
            }
        );
        if w >= 0x8000_0000_0000_0000 && w / K - SHUT < MARK {
            self.stowed = true;
            true
        } else {
            false
        }
    }

    /// An index call that leaves `Work`: it reads no word. `false`: the deck is not stowed, or the worker is not at
    /// `Work`.
    pub fn rest(&mut self) -> (r: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            r ==> final(self).resting,
    {
        if self.resting || !self.stowed {
            return false;
        }
        proof {
            self.seat.inst.borrow().rest(self.pos.borrow_mut(), self.mark.borrow());
        }
        self.resting = true;
        true
    }

    /// The index call that carries the hand's wake: it takes the mark off the word and leaves `Work`. `false`: no
    /// mark, or a thief moved the word.
    pub fn carry(&mut self) -> (r: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            r ==> final(self).resting,
    {
        let seat: &Seat<J> = &self.seat;
        let tracked pos = self.pos.borrow_mut();
        let tracked mark = self.mark.borrow_mut();
        let w =
            atomic_with_ghost!(
            &seat.word => load();
            ghost g => {}
        );
        if w < 0xc000_0000_0000_0000 {
            return false;
        }
        let r =
            atomic_with_ghost!(
            &seat.word => compare_exchange(w, (w - 0x4000_0000_0000_0000) as u64);
            update prev -> next;
            returning ret;
            ghost g => {
                if ret is Ok {
                    let tracked (mut e, m) = g;
                    let ghost e0 = e.value();
                    read(prev as nat, e0);
                    assert(e0.carry) by {
                        if !e0.carry {
                            assert((prev as nat) < 0xc000_0000 * 0x1_0000_0000) by (nonlinear_arith)
                                requires
                                    prev as nat == shown(e0) * 0x1_0000_0000 + e0.bottom,
                                    shown(e0) <= 0x8000_0000 + 0x2000_0002,
                                    e0.bottom <= 0x2000_0001,
                            ;
                        }
                    }
                    seat.inst.borrow().carry(&mut e, pos, mark);
                    assert(next as nat == shown(e.value()) * 0x1_0000_0000 + e.value().bottom) by (nonlinear_arith)
                        requires
                            next as nat == prev as nat - 0x4000_0000_0000_0000,
                            prev as nat == shown(e0) * 0x1_0000_0000 + e0.bottom,
                            shown(e.value()) == shown(e0) - 0x4000_0000,
                            e.value().bottom == e0.bottom,
                    ;
                    g = (e, m);
                }
            }
        );
        if r.is_ok() {
            self.stowed = true;
            self.resting = true;
            true
        } else {
            false
        }
    }

    /// An index call that comes back to `Work`. The deck stays closed until `open`.
    pub fn wake(&mut self) -> (r: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            r ==> !final(self).resting,
    {
        if !self.resting {
            return false;
        }
        proof {
            self.seat.inst.borrow().wake(self.pos.borrow_mut());
        }
        self.resting = false;
        true
    }

    /// An index call of a worker at `Work`: it opens the deck for the hand's forks. `false`: the worker is not at
    /// `Work`, or a thief or the hand moved the word.
    pub fn open(&mut self) -> (r: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.resting {
            return false;
        }
        let seat: &Seat<J> = &self.seat;
        let tracked pos = self.pos.borrow();
        let tracked mark = self.mark.borrow_mut();
        let w =
            atomic_with_ghost!(
            &seat.word => load();
            ghost g => {}
        );
        if w < 0x8000_0000_0000_0000 {
            return true;
        }
        if w >= 0xc000_0000_0000_0000 {
            return false;
        }
        let r =
            atomic_with_ghost!(
            &seat.word => compare_exchange(w, (w - 0x8000_0000_0000_0000) as u64);
            update prev -> next;
            returning ret;
            ghost g => {
                if ret is Ok {
                    let tracked (mut e, m) = g;
                    let ghost e0 = e.value();
                    decode(prev as nat, shown(e0), e0.bottom);
                    read(prev as nat, e0);
                    assert(!e0.carry) by {
                        if e0.carry {
                            assert(prev as nat >= 0xc000_0000 * 0x1_0000_0000) by (nonlinear_arith)
                                requires
                                    prev as nat == shown(e0) * 0x1_0000_0000 + e0.bottom,
                                    shown(e0) >= 0xc000_0000,
                            ;
                        }
                    }
                    seat.inst.borrow().open(&mut e, pos, mark);
                    assert(next as nat == shown(e.value()) * 0x1_0000_0000 + e.value().bottom) by (nonlinear_arith)
                        requires
                            next as nat == prev as nat - 0x8000_0000_0000_0000,
                            prev as nat == (e0.top + 0x8000_0000) * 0x1_0000_0000 + e0.bottom,
                            shown(e.value()) == e0.top,
                            e.value().bottom == e0.bottom,
                    ;
                    g = (e, m);
                }
            }
        );
        if r.is_ok() {
            self.stowed = false;
            true
        } else {
            false
        }
    }
}

} // verus!
