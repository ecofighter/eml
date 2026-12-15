//! R-C experiment 2: the deck with growth, the seat, and calls that name one kernel value each.
//! - Cells are allocated one level at a time; the owner's kit and the slot each keep their own handles.
//! - The machine carries the cells' ids, so a thief under the slot's lock indexes the slot's handles.
//! - The owner's kit rests in a seat; a slot-side call reaches it through the slot's own seat handle.
//! No function here takes two kernel values, and none has a precondition other than `wf`.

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
    pub ids: Map<nat, CellId>,
}

pub ghost struct Own {
    pub depth: nat,
    pub owing: bool,
    pub cells: Seq<CellId>,
}

pub ghost struct Shelf {
    pub cells: Seq<CellId>,
    pub spare: Set<nat>,
}

tokenized_state_machine!{ gk {
    fields {
        /// The word.
        #[sharding(variable)]
        pub edge: Edge,
        /// The owner's kit.
        #[sharding(variable)]
        pub own: Own,
        /// The slot, under its lock.
        #[sharding(variable)]
        pub shelf: Shelf,
    }

    #[invariant]
    pub fn stolen(&self) -> bool {
        forall|i: nat| self.shelf.spare.contains(i) <==> i < self.edge.top
    }

    #[invariant]
    pub fn agree(&self) -> bool {
        &&& self.edge.bottom == self.own.depth
        &&& self.own.depth <= self.own.cells.len()
        &&& !self.own.owing ==> self.edge.top <= self.edge.bottom
        &&& self.own.owing ==> self.edge.top == self.edge.bottom + 1
        &&& self.own.owing ==> self.own.depth < self.own.cells.len()
    }

    #[invariant]
    pub fn cells(&self) -> bool {
        &&& self.own.cells == self.shelf.cells
        &&& forall|i: nat| self.edge.top <= i < self.edge.bottom ==> self.edge.ids[i] == self.own.cells[i as int]
    }

    init!{
        initialize() {
            init edge = Edge { top: 0, bottom: 0, ids: Map::empty() };
            init own = Own { depth: 0, owing: false, cells: Seq::empty() };
            init shelf = Shelf { cells: Seq::empty(), spare: Set::empty() };
        }
    }

    transition!{
        push() {
            require !pre.own.owing;
            require pre.own.depth < pre.own.cells.len();
            update edge = Edge {
                top: pre.edge.top,
                bottom: pre.edge.bottom + 1,
                ids: pre.edge.ids.insert(pre.edge.bottom, pre.own.cells[pre.own.depth as int]),
            };
            update own = Own { depth: pre.own.depth + 1, ..pre.own };
        }
    }

    transition!{
        pop_here() {
            require !pre.own.owing;
            require pre.own.depth >= 1;
            require pre.edge.top < pre.edge.bottom;
            update edge = Edge { bottom: (pre.edge.bottom - 1) as nat, ..pre.edge };
            update own = Own { depth: (pre.own.depth - 1) as nat, ..pre.own };
        }
    }

    transition!{
        pop_stolen() {
            require !pre.own.owing;
            require pre.own.depth >= 1;
            require pre.edge.top >= pre.edge.bottom;
            update edge = Edge { bottom: (pre.edge.bottom - 1) as nat, ..pre.edge };
            update own = Own { depth: (pre.own.depth - 1) as nat, owing: true, ..pre.own };
        }
    }

    transition!{
        back() {
            require pre.own.owing;
            update shelf = Shelf { spare: pre.shelf.spare.remove(pre.own.depth), ..pre.shelf };
            update edge = Edge { top: (pre.edge.top - 1) as nat, ..pre.edge };
            update own = Own { owing: false, ..pre.own };
        }
    }

    transition!{
        steal() {
            require pre.edge.top < pre.edge.bottom;
            update shelf = Shelf { spare: pre.shelf.spare.insert(pre.edge.top), ..pre.shelf };
            update edge = Edge { top: pre.edge.top + 1, ..pre.edge };
        }
    }

    /// One more level: the owner, in a section of its own slot.
    transition!{
        grow(c: CellId) {
            update own = Own { cells: pre.own.cells.push(c), ..pre.own };
            update shelf = Shelf { cells: pre.shelf.cells.push(c), ..pre.shelf };
        }
    }

    property!{
        owed() {
            require pre.own.owing;
            assert pre.shelf.spare.contains(pre.own.depth);
            assert pre.own.cells == pre.shelf.cells;
            assert pre.own.depth < pre.own.cells.len();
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
            assert !pre.own.owing ==> pre.edge.top <= pre.edge.bottom;
            assert pre.own.owing ==> pre.edge.top == pre.edge.bottom + 1;
            assert forall|i: nat| pre.edge.top <= i < pre.edge.bottom ==> pre.edge.ids[i] == pre.own.cells[i as int];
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

    #[inductive(back)]
    fn back_inductive(pre: Self, post: Self) { }

    #[inductive(steal)]
    fn steal_inductive(pre: Self, post: Self) { }

    #[inductive(grow)]
    fn grow_inductive(pre: Self, post: Self, c: CellId) { }
}}

pub const K: u64 = 0x1_0000_0000;

/// The most levels a deck has.
pub const LEVELS: usize = 0x4000_0000;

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

struct_with_invariants!{
    /// The shared part: one word. The permissions of the cells on offer are in its ghost state.
    pub struct Deck<J> {
        pub word: AtomicU64<_, (gk::edge, Perms<J>), _>,
        pub inst: Tracked<gk::Instance>,
    }

    pub open spec fn wf(&self) -> bool {
        invariant on word with (inst) is (v: u64, g: (gk::edge, Perms<J>)) {
            let e = g.0.value();
            &&& g.0.instance_id() == inst@.id()
            &&& e.bottom <= LEVELS
            &&& e.top <= e.bottom + 1
            &&& v as nat == e.top * 0x1_0000_0000 + e.bottom
            &&& forall|i: nat| g.1.dom().contains(i) <==> e.top <= i < e.bottom
            &&& forall|i: nat| #[trigger]
                g.1.dom().contains(i) ==> g.1[i].id() == e.ids[i] && g.1[i].value() is Some
        }
    }
}

/// The owner's kit: what only the owner uses. It rests in the seat or is lifted by the worker.
pub struct Kit<J> {
    pub deck: Arc<Deck<J>>,
    pub depth: usize,
    pub owing: bool,
    pub cells: Vec<Arc<Cell<J>>>,
    pub own: Tracked<gk::own>,
    /// The permissions of the cells that are neither on offer nor stolen.
    pub free: Tracked<Perms<J>>,
}

pub enum Taken<J> {
    Here(J),
    Stolen,
    Misuse,
}

impl<J> Kit<J> {
    pub open spec fn low(&self) -> nat {
        self.depth as nat + if self.owing {
            1nat
        } else {
            0nat
        }
    }

    pub open spec fn wf(&self) -> bool {
        &&& self.deck.wf()
        &&& self.own@.instance_id() == self.deck.inst@.id()
        &&& self.own@.value().depth == self.depth
        &&& self.own@.value().owing == self.owing
        &&& self.own@.value().cells.len() == self.cells@.len()
        &&& self.cells@.len() <= LEVELS
        &&& self.depth <= self.cells@.len()
        &&& self.owing ==> self.depth < self.cells@.len()
        &&& forall|i: int|
            0 <= i < self.cells@.len() ==> (#[trigger] self.cells@[i]).id() == self.own@.value().cells[i]
        &&& forall|i: nat| self.free@.dom().contains(i) <==> self.low() <= i < self.cells@.len()
        &&& forall|i: nat| #[trigger]
            self.free@.dom().contains(i) ==> self.free@[i].id() == self.own@.value().cells[i as int]
    }

    /// The fork: one plain write of the cell and one `fetch_add`. `Err` gives the job back: the kit owes a step back
    /// or has no cell for the next level.
    pub fn push(&mut self, job: J) -> (r: Result<usize, J>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).deck == old(self).deck,
    {
        let d = self.depth;
        if self.owing || d >= self.cells.len() {
            return Err(job);
        }
        assert(self.free@.dom().contains(d as nat));
        let tracked mut p = self.free.borrow_mut().tracked_remove(d as nat);
        let cell: &Cell<J> = &self.cells[d];
        cell.write(Tracked(&mut p), Some(job));
        let deck: &Deck<J> = &self.deck;
        let tracked own = self.own.borrow_mut();
        let ghost cs = own.value().cells;
        atomic_with_ghost!(
            &deck.word => fetch_add_wrapping(1);
            update prev -> next;
            ghost g => {
                let tracked (mut e, mut m) = g;
                deck.inst.borrow().bounds(&e, &*own);
                let ghost m0 = m;
                let ghost e0 = e.value();
                deck.inst.borrow().push(&mut e, own);
                m.tracked_insert(d as nat, p);
                assert forall|i: nat| m.dom().contains(i) <==> e.value().top <= i < e.value().bottom by {
                    assert(m0.dom().contains(i) <==> e0.top <= i < e0.bottom);
                }
                assert forall|i: nat| #[trigger] m.dom().contains(i) implies m[i].id() == e.value().ids[i]
                    && m[i].value() is Some by {
                    if i != d as nat {
                        assert(m0.dom().contains(i));
                    }
                }
                assert(prev as nat + 1 == e.value().top * 0x1_0000_0000 + e.value().bottom);
                assert(e.value().top * 0x1_0000_0000 + e.value().bottom < 0x1_0000_0000_0000_0000) by (nonlinear_arith)
                    requires
                        e.value().top <= 0x4000_0001,
                        e.value().bottom <= 0x4000_0000,
                ;
                g = (e, m);
            }
        );
        self.depth = d + 1;
        Ok(d)
    }

    /// The join's take: one `fetch_sub`. `Stolen`: another worker took the job, and the kit now owes a step back.
    pub fn pop(&mut self) -> (r: Taken<J>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).deck == old(self).deck,
    {
        if self.depth == 0 || self.owing {
            return Taken::Misuse;
        }
        let d = self.depth - 1;
        let deck: &Deck<J> = &self.deck;
        let tracked mut got: Option<PointsTo<Option<J>>> = None;
        let tracked own = self.own.borrow_mut();
        let ghost cs = own.value().cells;
        let ghost mut here = false;
        let prev =
            atomic_with_ghost!(
            &deck.word => fetch_sub_wrapping(1);
            update prev -> next;
            returning ret;
            ghost g => {
                let tracked (mut e, mut m) = g;
                deck.inst.borrow().bounds(&e, &*own);
                decode(prev as nat, e.value().top, e.value().bottom);
                assert(prev as nat >= 1) by (nonlinear_arith)
                    requires
                        prev as nat == e.value().top * 0x1_0000_0000 + e.value().bottom,
                        e.value().bottom >= 1,
                ;
                let ghost m0 = m;
                let ghost e0 = e.value();
                assert(prev as nat / 0x1_0000_0000 == e0.top && prev as nat % 0x1_0000_0000 == e0.bottom);
                if e.value().top < e.value().bottom {
                    here = true;
                    assert(m.dom().contains(d as nat));
                    deck.inst.borrow().pop_here(&mut e, own);
                    got = Some(m.tracked_remove(d as nat));
                } else {
                    deck.inst.borrow().pop_stolen(&mut e, own);
                }
                assert(here == (prev as nat / 0x1_0000_0000 < prev as nat % 0x1_0000_0000));
                assert(here ==> got is Some && got->Some_0.id() == cs[d as int] && got->Some_0.value() is Some);
                assert forall|i: nat| m.dom().contains(i) <==> e.value().top <= i < e.value().bottom by {
                    assert(m0.dom().contains(i) <==> e0.top <= i < e0.bottom);
                }
                assert forall|i: nat| #[trigger] m.dom().contains(i) implies m[i].id() == e.value().ids[i]
                    && m[i].value() is Some by {
                    assert(m0.dom().contains(i));
                }
                assert(next as nat == e.value().top * 0x1_0000_0000 + e.value().bottom);
                g = (e, m);
            }
        );
        let t = prev / K;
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
            self.owing = true;
            Taken::Stolen
        }
    }
}

pub enum Steal<J> {
    Took(usize, J),
    Empty,
    Raced,
}

/// The part under the slot's lock (`&mut self` stands for the lock): the slot's own handles of the cells, and the
/// emptied cells of stolen jobs.
pub struct Stash<J> {
    pub deck: Arc<Deck<J>>,
    pub cells: Vec<Arc<Cell<J>>>,
    pub shelf: Tracked<gk::shelf>,
    pub perms: Tracked<Perms<J>>,
}

impl<J> Stash<J> {
    pub open spec fn wf(&self) -> bool {
        &&& self.deck.wf()
        &&& self.shelf@.instance_id() == self.deck.inst@.id()
        &&& self.shelf@.value().cells.len() == self.cells@.len()
        &&& self.cells@.len() <= LEVELS
        &&& forall|i: int|
            0 <= i < self.cells@.len() ==> (#[trigger] self.cells@[i]).id() == self.shelf@.value().cells[i]
        &&& self.perms@.dom() =~= self.shelf@.value().spare
        &&& forall|i: nat| #[trigger]
            self.perms@.dom().contains(i) ==> i < self.cells@.len() && self.perms@[i].id()
                == self.shelf@.value().cells[i as int]
    }

    /// A thief's visit: one load and at most one compare-and-swap, then the job moves out of its cell and the cell's
    /// permission stays here. `Raced`: the word moved between the two, and nothing changed.
    pub fn visit(&mut self) -> (r: Steal<J>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).deck == old(self).deck,
            r is Raced || r is Empty ==> *final(self) == *old(self),
    {
        let deck: &Deck<J> = &self.deck;
        let w =
            atomic_with_ghost!(
            &deck.word => load();
            ghost g => {}
        );
        let t = w / K;
        let b = w % K;
        if t >= b || w > 0x7fff_ffff_ffff_ffff {
            return Steal::Empty;
        }
        let tracked mut got: Option<PointsTo<Option<J>>> = None;
        let tracked sh = self.shelf.borrow_mut();
        let ghost sh0 = sh.value();
        let r =
            atomic_with_ghost!(
            &deck.word => compare_exchange(w, w + K);
            update prev -> next;
            returning ret;
            ghost g => {
                if ret is Ok {
                    let tracked (mut e, mut m) = g;
                    let ghost m0 = m;
                    let ghost e0 = e.value();
                    decode(prev as nat, e.value().top, e.value().bottom);
                    assert(e0.top == t as nat && e0.bottom == b as nat);
                    assert(m.dom().contains(t as nat));
                    deck.inst.borrow().fresh(&e, &*sh);
                    deck.inst.borrow().steal(&mut e, sh);
                    got = Some(m.tracked_remove(t as nat));
                    assert forall|i: nat| m.dom().contains(i) <==> e.value().top <= i < e.value().bottom by {
                        assert(m0.dom().contains(i) <==> e0.top <= i < e0.bottom);
                    }
                    assert forall|i: nat| #[trigger] m.dom().contains(i) implies m[i].id() == e.value().ids[i]
                        && m[i].value() is Some by {
                        assert(m0.dom().contains(i));
                    }
                    assert(next as nat == e.value().top * 0x1_0000_0000 + e.value().bottom) by (nonlinear_arith)
                        requires
                            next as nat == prev as nat + 0x1_0000_0000,
                            prev as nat == (e.value().top - 1) * 0x1_0000_0000 + e.value().bottom,
                            e.value().top >= 1,
                    ;
                    g = (e, m);
                }
            }
        );
        assert(r is Ok ==> got is Some && (t as nat) < sh0.cells.len() && got->Some_0.id() == sh0.cells[t as int]
            && got->Some_0.value() is Some && !sh0.spare.contains(t as nat) && sh.value().spare
            == sh0.spare.insert(t as nat) && sh.value().cells == sh0.cells);
        assert(r is Err ==> sh.value() == sh0);
        match r {
            Ok(_) => {
                let tracked mut p = got.tracked_unwrap();
                let cell: &Cell<J> = &self.cells[t as usize];
                let job = cell.replace(Tracked(&mut p), None);
                proof {
                    self.perms.borrow_mut().tracked_insert(t as nat, p);
                }
                assert(job is Some);
                Steal::Took(t as usize, job.unwrap())
            },
            Err(_) => Steal::Raced,
        }
    }
}

struct_with_invariants!{
    /// Where a worker's kit rests while it is not lifted. The word `at` is true while the kit is in the cell.
    pub struct Seat<J> {
        pub at: AtomicBool<_, Option<PointsTo<Option<Kit<J>>>>, _>,
        pub cell: PCell<Option<Kit<J>>>,
        pub deck: Arc<Deck<J>>,
    }

    pub open spec fn wf(&self) -> bool {
        invariant on at with (cell, deck) is (v: bool, g: Option<PointsTo<Option<Kit<J>>>>) {
            &&& v <==> g is Some
            &&& g matches Some(p) ==> {
                &&& p.id() == cell.id()
                &&& p.value() matches Some(h)
                &&& h.wf()
                &&& h.deck == deck
            }
        }

        predicate {
            self.deck.wf()
        }
    }
}

pub type Grip<J> = Tracked<PointsTo<Option<Kit<J>>>>;

impl<J> Seat<J> {
    /// Takes the kit out of the seat. `None`: it is not there.
    fn pick(&self) -> (r: Option<(Kit<J>, Grip<J>)>)
        requires
            self.wf(),
        ensures
            r matches Some((h, p)) ==> h.wf() && h.deck == self.deck && p@.id() == self.cell.id(),
    {
        let tracked mut got: Option<PointsTo<Option<Kit<J>>>> = None;
        let was =
            atomic_with_ghost!(
            &self.at => swap(false);
            ghost g => {
                got = g;
                g = None;
            }
        );
        if was {
            let tracked mut p = got.tracked_unwrap();
            let kit = self.cell.replace(Tracked(&mut p), None);
            Some((kit.unwrap(), Tracked(p)))
        } else {
            None
        }
    }

    /// Puts the kit back.
    fn place(&self, h: Kit<J>, Tracked(p): Grip<J>)
        requires
            self.wf(),
            h.wf(),
            h.deck == self.deck,
            p.id() == self.cell.id(),
    {
        let tracked mut p = p;
        self.cell.write(Tracked(&mut p), Some(h));
        atomic_with_ghost!(
            &self.at => store(true);
            ghost g => {
                g = Some(p);
            }
        );
    }
}

/// The worker's value: its seat, and the kit while it is lifted.
pub struct Hand<J> {
    pub seat: Arc<Seat<J>>,
    pub kit: Option<(Kit<J>, Grip<J>)>,
}

pub enum Offer<J> {
    Done(usize),
    /// The kit has no cell for the next level: lay the hand down and call the slot's `grow`.
    Grow(J),
    Misuse(J),
}

impl<J> Hand<J> {
    pub open spec fn wf(&self) -> bool {
        &&& self.seat.wf()
        &&& self.kit matches Some((h, p)) ==> h.wf() && h.deck == self.seat.deck && p@.id() == self.seat.cell.id()
    }

    /// Lifts the kit. `false`: it is not in the seat.
    pub fn lift(&mut self) -> (r: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).seat == old(self).seat,
    {
        if self.kit.is_some() {
            return true;
        }
        let seat: &Seat<J> = &self.seat;
        match seat.pick() {
            Some(k) => {
                self.kit = Some(k);
                true
            },
            None => false,
        }
    }

    /// Lays the kit down, before a call that names this worker by its index.
    pub fn lay(&mut self)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).seat == old(self).seat,
            final(self).kit is None,
    {
        let kit = self.kit.take();
        match kit {
            Some((h, p)) => {
                let seat: &Seat<J> = &self.seat;
                seat.place(h, p);
            },
            None => {},
        }
    }

    pub fn offer(&mut self, job: J) -> (r: Offer<J>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        match &mut self.kit {
            Some((h, _)) => {
                if h.owing {
                    Offer::Misuse(job)
                } else if h.depth >= h.cells.len() {
                    Offer::Grow(job)
                } else {
                    match h.push(job) {
                        Ok(level) => Offer::Done(level),
                        Err(job) => Offer::Misuse(job),
                    }
                }
            },
            None => Offer::Misuse(job),
        }
    }

    pub fn take(&mut self) -> (r: Taken<J>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        match &mut self.kit {
            Some((h, _)) => h.pop(),
            None => Taken::Misuse,
        }
    }
}

/// The slot's side: under the slot's lock. It reaches the worker's kit through its own seat handle, so a kit it gets
/// is of its own deck by the seat's invariant.
pub struct Bench<J> {
    pub seat: Arc<Seat<J>>,
    pub stash: Stash<J>,
}

impl<J> Bench<J> {
    pub open spec fn wf(&self) -> bool {
        &&& self.seat.wf()
        &&& self.stash.wf()
        &&& self.stash.deck == self.seat.deck
    }

    /// A thief's visit.
    pub fn visit(&mut self) -> (r: Steal<J>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        self.stash.visit()
    }

    /// One more level for the owner. `false`: the kit is lifted, or the deck has every level it may have.
    pub fn grow(&mut self) -> (r: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let seat: &Seat<J> = &self.seat;
        match seat.pick() {
            None => false,
            Some((h, p)) => {
                let mut h = h;
                let n = h.cells.len();
                proof {
                    h.deck.inst.borrow().same(h.own.borrow(), self.stash.shelf.borrow());
                }
                let done = if n >= LEVELS {
                    false
                } else {
                    let (cell, Tracked(perm)) = PCell::new(None);
                    let ghost id = cell.id();
                    let a = Arc::new(cell);
                    let b = a.clone();
                    let ghost f0 = h.free@;
                    let ghost oc = h.own@.value().cells;
                    proof {
                        h.deck.inst.borrow().grow(id, h.own.borrow_mut(), self.stash.shelf.borrow_mut());
                        h.free.borrow_mut().tracked_insert(n as nat, perm);
                    }
                    h.cells.push(a);
                    self.stash.cells.push(b);
                    assert forall|i: nat| h.free@.dom().contains(i) <==> h.low() <= i < h.cells@.len() by {
                        assert(f0.dom().contains(i) <==> h.low() <= i < n);
                    }
                    assert forall|i: nat| #[trigger] h.free@.dom().contains(i) implies h.free@[i].id()
                        == h.own@.value().cells[i as int] by {
                        if i != n as nat {
                            assert(f0.dom().contains(i));
                        }
                    }
                    true
                };
                seat.place(h, p);
                done
            },
        }
    }

    /// The owner's stolen join, after the result arrived: the cell comes back and the top steps back.
    /// `false`: the kit is lifted or owes nothing.
    pub fn settle(&mut self) -> (r: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let seat: &Seat<J> = &self.seat;
        match seat.pick() {
            None => false,
            Some((h, p)) => {
                let mut h = h;
                let done = if h.owing {
                    let d = h.depth;
                    let ghost f0 = h.free@;
                    let ghost len = h.cells@.len();
                    let ghost oc = h.own@.value().cells;
                    assert(forall|i: nat| f0.dom().contains(i) <==> d + 1 <= i < len) by {
                        assert(h.low() == d + 1);
                    }
                    let deck: &Deck<J> = &self.stash.deck;
                    proof {
                        deck.inst.borrow().owed(h.own.borrow(), self.stash.shelf.borrow());
                        assert(self.stash.perms@.dom().contains(d as nat));
                    }
                    let tracked q = self.stash.perms.borrow_mut().tracked_remove(d as nat);
                    let tracked own = h.own.borrow_mut();
                    let tracked sh = self.stash.shelf.borrow_mut();
                    atomic_with_ghost!(
                        &deck.word => fetch_sub_wrapping(K);
                        update prev -> next;
                        ghost g => {
                            let tracked (mut e, m) = g;
                            deck.inst.borrow().bounds(&e, &*own);
                            let ghost t0 = e.value().top;
                            deck.inst.borrow().back(&mut e, own, sh);
                            assert(prev as nat - 0x1_0000_0000 == e.value().top * 0x1_0000_0000 + e.value().bottom
                                && prev as nat >= 0x1_0000_0000) by (nonlinear_arith)
                                requires
                                    prev as nat == t0 * 0x1_0000_0000 + e.value().bottom,
                                    t0 == e.value().top + 1,
                            ;
                            g = (e, m);
                        }
                    );
                    proof {
                        h.free.borrow_mut().tracked_insert(d as nat, q);
                    }
                    h.owing = false;
                    assert(h.low() == d);
                    assert(h.free@.dom() =~= f0.dom().insert(d as nat));
                    assert forall|i: nat| h.free@.dom().contains(i) <==> h.low() <= i < h.cells@.len() by {
                        assert(f0.dom().contains(i) <==> d + 1 <= i < len);
                    }
                    assert forall|i: nat| #[trigger] h.free@.dom().contains(i) implies h.free@[i].id()
                        == h.own@.value().cells[i as int] by {
                        if i != d as nat {
                            assert(f0.dom().contains(i));
                        }
                    }
                    true
                } else {
                    false
                };
                seat.place(h, p);
                done
            },
        }
    }
}

} // verus!
