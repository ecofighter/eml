//! workerのdeck: 1つの語と段ごとのセル、そしてworkerのkit (docs/implementation/architecture.mdの「`eml_steps`の内部」)。
//! 語への4つの操作は、どれも1回の原子の操作で、その中で機械の遷移を1つ行う。

use std::sync::Arc;
use vstd::atomic_ghost::*;
use vstd::cell::pcell::{PCell, PointsTo};
#[allow(unused_imports)]
use vstd::prelude::*;
#[allow(unused_imports)]
use vstd::tokens::InstanceId;

use crate::board::Board;
#[allow(unused_imports)]
use crate::proto::{DeckG, ForkG, Pos, SlotG, proto};

verus! {

/// 語の`top`の単位。下の32ビットが`bottom`である。
pub(crate) const TOP: u64 = 0x1_0000_0000;

/// deckの段の数の上限。
pub const LEVELS: usize = 0x4000_0000;

/// 段のセル: forkの通し番号と仕事。
pub type Cell<J> = PCell<Option<(u64, J)>>;

/// セルの許しの、段からの写像。
pub type Perms<J> = Map<nat, PointsTo<Option<(u64, J)>>>;

/// workerのkit: 持ち主だけが使うもの。席に休むか、workerの手が持ち上げる。`depth`はまだ取り戻していないforkの数、
/// `owing`は最も新しいforkが盗まれていてその`Joined`をまだ取っていないこと、`owed`はそのforkの通し番号、`next`は次の
/// forkの通し番号である。`cells`は段ごとのセルで、欄も同じセルを持つ。
pub struct Kit<J> {
    pub(crate) depth: usize,
    pub(crate) owing: bool,
    pub(crate) owed: u64,
    pub(crate) next: u64,
    pub(crate) cells: Vec<Arc<Cell<J>>>,
}

impl<J> Kit<J> {
    pub(crate) fn new() -> (r: Self)
        ensures
            r.depth == 0,
            !r.owing,
            r.cells@.len() == 0,
    {
        Kit { depth: 0, owing: false, owed: 0, next: 0, cells: Vec::new() }
    }
}

/// kitの許しが空いた段: 負っていれば`depth + 1`から、そうでなければ`depth`から、セルの数まで。
pub open spec fn low(depth: nat, owing: bool) -> nat {
    if owing {
        depth + 1
    } else {
        depth
    }
}

/// kitの値`kit`、機械の`fork[k]`の値`f`、空いた段の許し`free`が合う。空いた段のセルは空 (`None`) なので、`Hand::offer`
/// の書き込みは仕事を上書きしない。
pub closed spec fn kit_ok<J>(f: ForkG, kit: Kit<J>, free: Perms<J>) -> bool {
    &&& kit.depth == f.depth
    &&& kit.owing == f.owing
    &&& kit.cells@.len() == f.cells.len()
    &&& kit.cells@.len() <= LEVELS
    &&& kit.depth <= kit.cells@.len()
    &&& kit.owing ==> kit.depth < kit.cells@.len()
    &&& forall|i: int| 0 <= i < kit.cells@.len() ==> (#[trigger] kit.cells@[i]).id() == f.cells[i]
    &&& forall|i: nat| free.dom().contains(i) <==> low(f.depth, f.owing) <= i < f.cells.len()
    &&& forall|i: nat| #[trigger]
        free.dom().contains(i) ==> free[i].id() == f.cells[i as int] && free[i].value() is None
}

pub(crate) proof fn kit_facts<J>(f: ForkG, kit: Kit<J>, free: Perms<J>)
    requires
        kit_ok(f, kit, free),
    ensures
        kit.depth == f.depth,
        kit.owing == f.owing,
        kit.cells@.len() == f.cells.len(),
        kit.cells@.len() <= LEVELS,
        kit.depth <= kit.cells@.len(),
        kit.owing ==> kit.depth < kit.cells@.len(),
        forall|i: int| 0 <= i < kit.cells@.len() ==> (#[trigger] kit.cells@[i]).id() == f.cells[i],
        forall|i: nat| free.dom().contains(i) <==> low(f.depth, f.owing) <= i < f.cells.len(),
        forall|i: nat| #[trigger]
            free.dom().contains(i) ==> free[i].id() == f.cells[i as int] && free[i].value() is None,
{
}

pub(crate) proof fn kit_made<J>(f: ForkG, kit: Kit<J>, free: Perms<J>)
    requires
        kit.depth == f.depth,
        kit.owing == f.owing,
        kit.cells@.len() == f.cells.len(),
        kit.cells@.len() <= LEVELS,
        kit.depth <= kit.cells@.len(),
        kit.owing ==> kit.depth < kit.cells@.len(),
        forall|i: int| 0 <= i < kit.cells@.len() ==> (#[trigger] kit.cells@[i]).id() == f.cells[i],
        forall|i: nat| free.dom().contains(i) <==> low(f.depth, f.owing) <= i < f.cells.len(),
        forall|i: nat| #[trigger]
            free.dom().contains(i) ==> free[i].id() == f.cells[i as int] && free[i].value() is None,
    ensures
        kit_ok(f, kit, free),
{
}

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

/// 語の値の上限。`top`は`bottom + 1`以下で、`bottom`は`LEVELS`以下である。
pub(crate) proof fn bounded(top: nat, bottom: nat)
    requires
        top <= bottom + 1,
        bottom <= 0x4000_0000,
    ensures
        top * 0x1_0000_0000 + bottom < 0x8000_0000_0000_0000,
{
    assert(top * 0x1_0000_0000 + bottom < 0x8000_0000_0000_0000) by (nonlinear_arith)
        requires
            top <= 0x4000_0001,
            bottom <= 0x4000_0000,
    ;
}

/// 語の不変条件: 値は`top * 2^32 + bottom`で、載った段`top..bottom`のセルの許しを、仕事の入ったまま持つ。
pub open spec fn holds_word<J>(v: u64, d: DeckG, m: Perms<J>) -> bool {
    &&& d.bottom <= LEVELS
    &&& d.top <= d.bottom + 1
    &&& v as nat == d.top * 0x1_0000_0000 + d.bottom
    &&& forall|i: nat| m.dom().contains(i) <==> d.top <= i < d.bottom
    &&& forall|i: nat| #[trigger]
        m.dom().contains(i) ==> m[i].id() == d.ids[i] && m[i].value() is Some
}

// ほかのworkerの席と同じキャッシュラインに載らないよう、128バイトにそろえる。語を書くのは持ち主の`fetch_add`と
// `fetch_sub`と、盗む側の比較と交換である
struct_with_invariants!{
    #[repr(align(128))]
    pub(crate) struct Deck<J> {
        pub(crate) word: AtomicU64<_, (proto::deck, Perms<J>), _>,
        #[allow(dead_code, reason = "検証だけが読む")]
        pub(crate) id: Ghost<InstanceId>,
        #[allow(dead_code, reason = "検証だけが読む")]
        pub(crate) k: Ghost<nat>,
    }

    pub(crate) open spec fn wf(&self) -> bool {
        invariant on word with (id, k) is (v: u64, g: (proto::deck, Perms<J>)) {
            &&& g.0.instance_id() == id@
            &&& g.0.key() == k@
            &&& holds_word(v, g.0.value(), g.1)
        }
    }
}

impl<J> Deck<J> {
    pub(crate) fn fresh(
        Tracked(d): Tracked<proto::deck>,
        Ghost(id): Ghost<InstanceId>,
        Ghost(k): Ghost<nat>,
    ) -> (r: Self)
        requires
            d.instance_id() == id,
            d.key() == k,
            d.value() == crate::proto::fresh_deck(),
        ensures
            r.wf(),
            r.id@ == id,
            r.k@ == k,
    {
        let tracked m: Perms<J> = Map::tracked_empty();
        assert(holds_word(0, d.value(), m));
        let word = AtomicU64::new(Ghost((Ghost(id), Ghost(k))), 0, Tracked((d, m)));
        Deck { word, id: Ghost(id), k: Ghost(k) }
    }
}

impl<J> Board<J> {
    /// worker `k`のdeckに載った段か、盗まれてまだ片付いていない段か、負った段がある。語の1回の読みで、lockもkitも
    /// 使わない。
    pub fn pending(&self, k: usize) -> bool {
        proof {
            use_type_invariant(self);
        }
        if k >= self.seats.len() {
            return false;
        }
        let w =
            atomic_with_ghost!(
            &self.seats[k].deck.word => load();
            ghost g => {}
        );
        w != 0
    }

    /// worker `j`のdeckか開いた一覧に、ほかのworkerが取れる仕事があるか: deckに誰も取っていない段がある
    /// (`top < bottom`) か、開いた一覧の長さ`listed`が0でない。lockもkitも使わない最大2回の読みで、遷移を行わず、
    /// 何も決めない。
    pub fn shows_work(&self, j: usize) -> bool {
        proof {
            use_type_invariant(self);
        }
        if j >= self.seats.len() {
            return false;
        }
        let w =
            atomic_with_ghost!(
            &self.seats[j].deck.word => load();
            ghost g => {}
        );
        if (w >> 32) < (w & 0xffff_ffff) {
            return true;
        }
        let l =
            atomic_with_ghost!(
            &self.seats[j].listed => load();
            ghost g => {}
        );
        l != 0
    }

    /// forkの`fetch_add`: 段`d`のセルに仕事を書いた後、その許しを語に入れて`bottom`を1つ上げる。位置は`Work`から
    /// `Pushed`に移る (機械の`offer`)。
    #[inline(always)]
    pub(crate) fn deck_offer(
        &self,
        k: usize,
        Ghost(d): Ghost<usize>,
        Tracked(t): Tracked<proto::hands>,
        Tracked(f): Tracked<proto::fork>,
        Tracked(p): Tracked<PointsTo<Option<(u64, J)>>>,
    ) -> (r: (Tracked<proto::hands>, Tracked<proto::fork>))
        requires
            k < self.n,
            t.instance_id() == self.id(),
            t.key() == k,
            t.value() == Pos::Work,
            f.instance_id() == self.id(),
            f.key() == k,
            !f.value().owing,
            f.value().depth == d,
            d < f.value().cells.len(),
            f.value().cells.len() <= LEVELS,
            p.id() == f.value().cells[d as int],
            p.value() is Some,
        ensures
            r.0@.instance_id() == self.id(),
            r.0@.key() == k,
            r.0@.value() == (Pos::Idle {
                pc: crate::proto::entry(k as nat, self.virt, crate::idle::At::Publish).0,
                e: crate::idle::Effect::Push,
                sub: crate::proto::ISub::Pushed,
            }),
            r.1@.instance_id() == self.id(),
            r.1@.key() == k,
            r.1@.value() == (ForkG { depth: f.value().depth + 1, ..f.value() }),
    {
        proof {
            use_type_invariant(self);
        }
        let deck = &self.seats[k].deck;
        let tracked mut t2;
        let tracked mut f2;
        atomic_with_ghost!(
            &deck.word => fetch_add_wrapping(1);
            update prev -> next;
            ghost g => {
                let tracked (e, mut m) = g;
                self.inst.borrow().deck_kit(k as nat, &e, &f);
                let ghost m0 = m;
                let ghost e0 = e.value();
                let tracked (Tracked(h2), Tracked(e2), Tracked(fk2)) = self.inst.borrow().offer(k as nat, t, e, f);
                t2 = h2;
                f2 = fk2;
                m.tracked_insert(d as nat, p);
                assert forall|i: nat| m.dom().contains(i) <==> e2.value().top <= i < e2.value().bottom by {
                    assert(m0.dom().contains(i) <==> e0.top <= i < e0.bottom);
                }
                assert forall|i: nat| #[trigger] m.dom().contains(i) implies m[i].id() == e2.value().ids[i]
                    && m[i].value() is Some by {
                    if i != d as nat {
                        assert(m0.dom().contains(i));
                    }
                }
                bounded(e2.value().top, e2.value().bottom);
                g = (e2, m);
            }
        );
        (Tracked(t2), Tracked(f2))
    }

    /// joinの`fetch_sub`: `bottom`を1つ下げ、前の語で決める。前の語に載った段があれば、その許しを返す (`Some`)。
    /// なければその段は盗まれていて、持ち主はそれを負う (機械の`pop`)。
    #[inline(always)]
    pub(crate) fn deck_take(
        &self,
        k: usize,
        Tracked(t): Tracked<&proto::hands>,
        Tracked(f): Tracked<proto::fork>,
    ) -> (r: (bool, Tracked<proto::fork>, Tracked<Option<PointsTo<Option<(u64, J)>>>>))
        requires
            k < self.n,
            t.instance_id() == self.id(),
            t.key() == k,
            t.value() == Pos::Work,
            f.instance_id() == self.id(),
            f.key() == k,
            !f.value().owing,
            f.value().depth >= 1,
        ensures
            r.1@.instance_id() == self.id(),
            r.1@.key() == k,
            r.1@.value() == (ForkG {
                depth: (f.value().depth - 1) as nat,
                owing: !r.0,
                ..f.value()
            }),
            r.0 ==> r.2@ is Some && r.2@->0.id() == f.value().cells[f.value().depth - 1]
                && r.2@->0.value() is Some,
    {
        proof {
            use_type_invariant(self);
        }
        let deck = &self.seats[k].deck;
        let ghost d = (f.value().depth - 1) as nat;
        let tracked mut got: Option<PointsTo<Option<(u64, J)>>> = None;
        let tracked mut f2;
        let ghost mut was = false;
        let prev =
            atomic_with_ghost!(
            &deck.word => fetch_sub_wrapping(1);
            update prev -> next;
            returning ret;
            ghost g => {
                let tracked (e, mut m) = g;
                self.inst.borrow().deck_kit(k as nat, &e, &f);
                let ghost m0 = m;
                let ghost e0 = e.value();
                decode(prev as nat, e0.top, e0.bottom);
                assert(prev as nat >= 1) by (nonlinear_arith)
                    requires
                        prev as nat == e0.top * 0x1_0000_0000 + e0.bottom,
                        e0.bottom >= 1,
                ;
                let tracked (Tracked(e2), Tracked(fk2)) = self.inst.borrow().pop(k as nat, t, e, f);
                f2 = fk2;
                was = e0.top < e0.bottom;
                assert(was == (prev as nat / 0x1_0000_0000 < prev as nat % 0x1_0000_0000));
                if e0.top < e0.bottom {
                    assert(m.dom().contains(d));
                    got = Some(m.tracked_remove(d));
                }
                assert forall|i: nat| m.dom().contains(i) <==> e2.value().top <= i < e2.value().bottom by {
                    assert(m0.dom().contains(i) <==> e0.top <= i < e0.bottom);
                }
                assert forall|i: nat| #[trigger] m.dom().contains(i) implies m[i].id() == e2.value().ids[i]
                    && m[i].value() is Some by {
                    assert(m0.dom().contains(i));
                }
                g = (e2, m);
            }
        );
        let here = prev / TOP < prev % TOP;
        assert(here == was);
        (here, Tracked(f2), Tracked(got))
    }

    /// 盗まれた段のjoinの片付け: 語の`top`を1つ下げる。`Joined`を取る区間の中で、機械の`join_take`を行う。
    #[inline(always)]
    pub(crate) fn deck_settle(
        &self,
        k: usize,
        Ghost(at): Ghost<usize>,
        Tracked(st): Tracked<proto::slots>,
        Tracked(f): Tracked<proto::fork>,
    ) -> (r: (Tracked<proto::slots>, Tracked<proto::fork>))
        requires
            k < self.n,
            st.instance_id() == self.id(),
            st.key() == k,
            f.instance_id() == self.id(),
            f.key() == k,
            f.value().owing,
            st.value().inbox > 0,
            at < st.value().joined.len(),
            st.value().joined[at as int] == Some(f.value().depth),
        ensures
            r.0@.instance_id() == self.id(),
            r.0@.key() == k,
            r.0@.value() == (SlotG {
                joining: false,
                inbox: (st.value().inbox - 1) as nat,
                joined: st.value().joined.remove(at as int),
                spare: st.value().spare.remove(f.value().depth),
                ..st.value()
            }),
            r.1@.instance_id() == self.id(),
            r.1@.key() == k,
            r.1@.value() == (ForkG { owing: false, ..f.value() }),
    {
        proof {
            use_type_invariant(self);
        }
        let deck = &self.seats[k].deck;
        let tracked mut st2;
        let tracked mut f2;
        atomic_with_ghost!(
            &deck.word => fetch_sub_wrapping(TOP);
            update prev -> next;
            ghost g => {
                let tracked (e, m) = g;
                self.inst.borrow().deck_kit(k as nat, &e, &f);
                let ghost e0 = e.value();
                let tracked (Tracked(s2), Tracked(e2), Tracked(fk2)) = self.inst.borrow().join_take(
                    k as nat,
                    at as nat,
                    st,
                    e,
                    f,
                );
                st2 = s2;
                f2 = fk2;
                assert forall|i: nat| m.dom().contains(i) <==> e2.value().top <= i < e2.value().bottom by {}
                assert(prev as nat - 0x1_0000_0000 == e2.value().top * 0x1_0000_0000 + e2.value().bottom
                    && prev as nat >= 0x1_0000_0000) by (nonlinear_arith)
                    requires
                        prev as nat == e0.top * 0x1_0000_0000 + e0.bottom,
                        e0.top == e2.value().top + 1,
                        e0.bottom == e2.value().bottom,
                ;
                g = (e2, m);
            }
        );
        (Tracked(st2), Tracked(f2))
    }
}

} // verus!
