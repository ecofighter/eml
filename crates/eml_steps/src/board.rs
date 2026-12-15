//! runのカーネルの状態のうちlockの外にあるもの: runの数と、workerごとの位置と一覧の長さ
//! (docs/implementation/architecture.mdの「`eml_steps`の内部」)。

use std::sync::Arc;
use vstd::atomic_ghost::*;
#[allow(unused_imports)]
use vstd::cell::CellId;
use vstd::cell::pcell::{PCell, PointsTo};
#[allow(unused_imports)]
use vstd::prelude::*;
#[allow(unused_imports)]
use vstd::tokens::InstanceId;

use crate::deck::{Deck, Kit, Perms};
use crate::idle;
#[allow(unused_imports)]
use crate::proto::{ForkG, ISub, Pos, SlotG, VSub, proto};
use crate::set::Set;
use crate::slot::{Own, Slot};
use crate::verdict;

verus! {

/// 1つのrunのカーネルの状態: lockの外にあるもの、workerごとの欄、眠りの集合。
pub type Parts<N, J> = (Arc<Board<J>>, Vec<Slot<N, J>>, Set<J>);

/// 取り出したkitの権利: 機械のworkerの位置のトークンと、その許し。
pub(crate) type Grip<J> = Option<(proto::hands, Perm<J>)>;

/// 持つforkの持ち主、段、通し番号の写し。
pub(crate) type Holder = Option<(u32, u32, u64)>;

/// 位置とともに動く許し: 位置を書いた欄の許し、機械の`held[k]`のトークン、その写しを書いた欄の許し、機械の
/// `fork[k]`のトークン、kitを書いた欄の許し、kitの空いた段のセルの許し。
pub(crate) type Perm<J> = (
    PointsTo<At>,
    proto::held,
    PointsTo<Holder>,
    proto::fork,
    PointsTo<Kit<J>>,
    Perms<J>,
);

/// 持つforkの持ち主と段の写しが表す機械の値。
pub open spec fn holding(o: Holder) -> Option<(nat, nat)> {
    match o {
        Some((x, lv, _)) => Some((x as nat, lv as nat)),
        None => None,
    }
}

/// 位置を取り出す関数の答え: 取り出した位置、次の効果が求めたものなら`P`、位置の権利。
pub(crate) type Taken<P, J> = (At, Option<P>, Tracked<Grip<J>>);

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
    /// 手順は`Roam`から`Idle`か`Search`、メインのworkerのparkは`MainPark`から入る。
    Work,
    /// 項と項の間で、何も出しておらず、何も持たず、ほかの一覧から取るか空きの手順に入るところ
    /// (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    Roam,
    /// 空きの手順の中: 次に行う効果`e`と、それが導く位置`at`。
    Idle { at: idle::At, e: idle::Effect, sub: Sub },
    /// worker 0の`Sleep`の中の判定: 次に行う効果`e`と、それが導く位置`at`、driverの待ちが行き詰まったか (`stalled`)。
    Verdict { at: verdict::At, stalled: bool, e: verdict::Effect, sub: Mark },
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

/// 位置`v`から入口`entry`に入る: メインのworkerのparkは`Work`から、空きの手順は`Roam`から入る。
pub open spec fn entered(v: At, entry: Option<idle::At>) -> bool {
    ||| v is Work && entry == Some(idle::At::MainPark)
    ||| v is Roam && entry == Some(idle::At::Idle)
    ||| v is Roam && entry == Some(idle::At::Search)
}

impl At {
    /// 機械の位置。`At`と機械をつなぐのはこれだけである。
    pub open spec fn pos(self, k: nat, virt: bool) -> Pos {
        match self {
            At::Out => arbitrary(),
            At::Work => Pos::Work,
            At::Roam => Pos::Roam,
            At::Idle { at, e, sub } => Pos::Idle {
                pc: idle::Pc { at, worker_0: k == 0, virtual_clock: virt },
                e,
                sub: sub.ghost(),
            },
            At::Verdict { at, stalled, e, sub } => Pos::Verdict {
                pc: verdict::Pc { at, virtual_clock: virt, stalled },
                e,
                sub: sub.ghost(),
            },
            At::Left => Pos::Left,
        }
    }
}

impl Sub {
    pub open spec fn ghost(self) -> ISub {
        match self {
            Sub::None => ISub::None,
            Sub::Scan { start, done } => ISub::Scan { start: start as nat, done: done as nat },
            Sub::To(t) => ISub::Carry { t: t as nat },
        }
    }
}

impl Mark {
    pub open spec fn ghost(self) -> VSub {
        match self {
            Mark::None => VSub::None,
            Mark::Counted(own) => VSub::Owned {
                inbox: own.inbox,
                woken: own.woken,
                running: own.others_running,
                owed: own.owed,
                holds: own.holds,
            },
            Mark::Holding => VSub::Holding,
        }
    }
}

// workerの席: kitと一覧の長さとdeck。ほかのworkerのものと同じキャッシュラインに載らないよう、128バイトにそろえる。
// kitは位置を書いた欄`cell`、持つforkの写しを書いた欄`owner`、kitの値を書いた欄`kit`と、`at`の中身からなる。`at`の
// 中身は、機械のworker `k`の位置のトークンと`held[k]`と`fork[k]`のトークン、3つの欄の許し、空いた段のセルの許しで
// ある。`listed`は機械の`listed[k]`のトークンを持つ
struct_with_invariants!{
    #[repr(align(128))]
    pub(crate) struct Seat<J> {
        pub(crate) cell: PCell<At>,
        pub(crate) owner: PCell<Holder>,
        pub(crate) kit: PCell<Kit<J>>,
        pub(crate) at: AtomicBool<_, Grip<J>, _>,
        pub(crate) listed: AtomicU64<_, proto::listed, _>,
        pub(crate) deck: Deck<J>,
        #[allow(dead_code, reason = "検証だけが読む")]
        pub(crate) id: Ghost<InstanceId>,
        #[allow(dead_code, reason = "検証だけが読む")]
        pub(crate) virt: Ghost<bool>,
        #[allow(dead_code, reason = "検証だけが読む")]
        pub(crate) k: Ghost<nat>,
    }

    pub(crate) open spec fn wf(&self) -> bool {
        invariant on at with (cell, owner, kit, id, virt, k) is (v: bool, g: Grip<J>) {
            match g {
                None => !v,
                Some((t, p)) => {
                    &&& v
                    &&& t.instance_id() == id@
                    &&& t.key() == k@
                    &&& p.0.id() == cell.id()
                    &&& !(*p.0.value() is Out)
                    &&& t.value() == p.0.value().pos(k@, virt@)
                    &&& p.1.instance_id() == id@
                    &&& p.1.key() == k@
                    &&& p.2.id() == owner.id()
                    &&& p.1.value() == holding(*p.2.value())
                    &&& p.3.instance_id() == id@
                    &&& p.3.key() == k@
                    &&& p.4.id() == kit.id()
                    &&& crate::deck::kit_ok(p.3.value(), *p.4.value(), p.5)
                },
            }
        }

        invariant on listed with (id, k) is (v: u64, g: proto::listed) {
            &&& g.instance_id() == id@
            &&& g.key() == k@
            &&& g.value() == v as nat
        }

        predicate {
            &&& self.deck.wf()
            &&& self.deck.id@ == self.id@
            &&& self.deck.k@ == self.k@
        }
    }
}

struct_with_invariants!{
    /// runの終わりに終えた欄の数。欄`0..swept`は終わっていて、`swept`は増えるだけである。書くのは`Slot::close`、読むのは
    /// `Slot::leave`で、どちらもENDの後に動くので、runの間は誰もこの語を書かない。
    pub(crate) struct End {
        pub(crate) swept: AtomicUsize<_, proto::swept, _>,
        #[allow(dead_code, reason = "検証だけが読む")]
        pub(crate) id: Ghost<InstanceId>,
    }

    pub(crate) open spec fn wf(&self) -> bool {
        invariant on swept with (id) is (v: usize, g: proto::swept) {
            g.instance_id() == id@ && g.value() == v as nat
        }
    }
}

struct_with_invariants!{
    /// runのworkerが分け合うカーネルの状態。`running`は眠った形にないworkerの数、`waiting`は上の32ビットが`sleepers`で
    /// 下の32ビットが`searching`、`owed`は`running`を0にしてまだworker 0を起こしていない`Park`の数、`holds`はメイン
    /// のworkerの`Park`がrunの外の待ちを持つかである。どれも`SeqCst`で読み書きする。
    pub struct Board<J> {
        pub(crate) n: usize,
        pub(crate) main: usize,
        pub(crate) virt: bool,
        pub(crate) running: AtomicUsize<_, proto::running, _>,
        pub(crate) waiting: AtomicU64<_, proto::waiting, _>,
        pub(crate) owed: AtomicUsize<_, proto::owed, _>,
        pub(crate) holds: AtomicBool<_, proto::holds, _>,
        /// 終えた欄の数。`Board`の不変条件の原子にすると、これを読まない呼び出し (`Slot::publish`など) の証明も
        /// その不変条件を運んで費用が上がるので、構造体を分けてある。
        pub(crate) end: End,
        pub(crate) seats: Vec<Seat<J>>,
        #[allow(dead_code, reason = "検証だけが読む")]
        pub(crate) inst: Tracked<proto::Instance>,
    }

    #[verifier::type_invariant]
    pub(crate) open spec fn wf(&self) -> bool {
        invariant on running with (inst) is (v: usize, g: proto::running) {
            g.instance_id() == inst@.id() && g.value() == v as nat
        }

        invariant on waiting with (inst) is (v: u64, g: proto::waiting) {
            g.instance_id() == inst@.id() && v as nat == g.value().sleepers * 0x1_0000_0000
                + g.value().searching
        }

        invariant on owed with (inst) is (v: usize, g: proto::owed) {
            g.instance_id() == inst@.id() && g.value() == v as nat
        }

        invariant on holds with (inst) is (v: bool, g: proto::holds) {
            g.instance_id() == inst@.id() && g.value() == v
        }

        predicate {
            &&& self.inst@.n() == self.n as nat
            &&& self.inst@.mw() == self.main as nat
            &&& self.inst@.virt() == self.virt
            &&& 2 * self.n <= usize::MAX
            &&& self.n <= u32::MAX
            &&& self.seats@.len() == self.n
            &&& self.end.wf()
            &&& self.end.id@ == self.inst@.id()
            &&& forall|i: int| 0 <= i < self.seats@.len() ==> (#[trigger] self.seats@[i]).wf()
            &&& forall|i: int| 0 <= i < self.seats@.len() ==> (#[trigger] self.seats@[i]).id@ == self.inst@.id()
            &&& forall|i: int| 0 <= i < self.seats@.len() ==> (#[trigger] self.seats@[i]).virt@ == self.virt
            &&& forall|i: int| 0 <= i < self.seats@.len() ==> (#[trigger] self.seats@[i]).k@ == i as nat
        }
    }
}

impl<J> Board<J> {
    pub closed spec fn workers(&self) -> nat {
        self.n as nat
    }

    pub closed spec fn seat(&self, k: int) -> CellId {
        self.seats@[k].cell.id()
    }

    pub(crate) open spec fn id(&self) -> InstanceId {
        self.inst@.id()
    }

    /// `g`は、worker `k`の位置のトークンとその欄の許し、`held[k]`のトークンとその写しの許し、`fork[k]`のトークンと
    /// kitの欄の許しを持ち、kitは席にある。
    pub(crate) open spec fn tokened(&self, k: nat, g: Grip<J>) -> bool {
        &&& g is Some
        &&& self.tokened_kit(k, g, *g.unwrap().1.4.value())
    }

    /// `tokened`のうち、kitの値を`kit`とするもの。手が持ち上げたkitは席の欄になく、手が持つ。
    pub(crate) open spec fn tokened_kit(&self, k: nat, g: Grip<J>, kit: Kit<J>) -> bool {
        match g {
            Some((t, p)) => {
                &&& k < self.n
                &&& t.instance_id() == self.id()
                &&& t.key() == k
                &&& p.0.id() == self.seats@[k as int].cell.id()
                &&& p.1.instance_id() == self.id()
                &&& p.1.key() == k
                &&& p.2.id() == self.seats@[k as int].owner.id()
                &&& p.1.value() == holding(*p.2.value())
                &&& p.3.instance_id() == self.id()
                &&& p.3.key() == k
                &&& p.4.id() == self.seats@[k as int].kit.id()
                &&& crate::deck::kit_ok(p.3.value(), kit, p.5)
            },
            None => false,
        }
    }

    /// 権利`g`のworkerのkitの`fork[k]`の値。
    pub(crate) open spec fn fork_of(g: Grip<J>) -> ForkG {
        g.unwrap().1.3.value()
    }

    /// 権利`g`のworker `k`は、forkを持たず何も負わない。
    #[inline(always)]
    pub(crate) fn rests(&self, k: usize, Tracked(g): Tracked<&Grip<J>>) -> (r: bool)
        requires
            self.tokened(k as nat, *g),
        ensures
            r == (Self::fork_of(*g).depth == 0 && !Self::fork_of(*g).owing),
    {
        proof {
            use_type_invariant(self);
        }
        let tracked p = &g.tracked_borrow().1;
        let kit = self.seats[k].kit.borrow(Tracked(&p.4));
        proof {
            crate::deck::kit_facts(p.3.value(), *kit, p.5);
        }
        kit.depth == 0 && !kit.owing
    }

    /// 権利`g`のworker `k`が負っていれば、その段 (`depth`) と負ったforkの通し番号。
    pub(crate) fn owes(&self, k: usize, Tracked(g): Tracked<&Grip<J>>) -> (r: Option<(u32, u64)>)
        requires
            self.tokened(k as nat, *g),
        ensures
            r is Some <==> Self::fork_of(*g).owing,
            r matches Some((d, _)) ==> d as nat == Self::fork_of(*g).depth,
    {
        proof {
            use_type_invariant(self);
        }
        let tracked p = &g.tracked_borrow().1;
        let kit = self.seats[k].kit.borrow(Tracked(&p.4));
        proof {
            crate::deck::kit_facts(p.3.value(), *kit, p.5);
        }
        if kit.owing {
            Some((kit.depth as u32, kit.owed))
        } else {
            None
        }
    }

    /// 権利`g`のworkerが持つforkの持ち主と段 (機械の`held[k]`)。
    pub(crate) open spec fn holder(g: Grip<J>) -> Option<(nat, nat)> {
        g.unwrap().1.1.value()
    }

    /// 権利`g`のworker `k`が持つforkの持ち主、段、通し番号を、写しから読む。
    #[inline(always)]
    pub(crate) fn owner(&self, k: usize, Tracked(g): Tracked<&Grip<J>>) -> (r: Holder)
        requires
            self.tokened(k as nat, *g),
        ensures
            holding(r) == Self::holder(*g),
    {
        proof {
            use_type_invariant(self);
        }
        let tracked p = &g.tracked_borrow().1;
        *self.seats[k].owner.borrow(Tracked(&p.2))
    }

    /// 権利`g`が持つ機械の位置。
    pub(crate) open spec fn held(g: Grip<J>) -> Pos {
        g.unwrap().0.value()
    }

    /// `g`は、位置`v`にあるworker `k`の権利である。
    pub(crate) open spec fn grips(&self, k: nat, v: At, g: Grip<J>) -> bool {
        &&& !(v is Out)
        &&& self.tokened(k, g)
        &&& Self::held(g) == v.pos(k, self.virt)
    }

    /// runのworkerの数。worker 0を含む。
    pub fn n(&self) -> (r: usize)
        ensures
            r == self.workers(),
    {
        self.n
    }

    /// 分かれた席のrunのメインのworker。なければ0である (worker 0はメインのworkerでない)。
    pub(crate) fn main(&self) -> (r: usize)
        ensures
            r == self.main,
    {
        self.main
    }

    pub(crate) fn virt(&self) -> (r: bool)
        ensures
            r == self.virt,
    {
        self.virt
    }

    /// worker `k`の位置を取り出す。`k`がworkerでないか、位置がほかの呼び出しの中にあれば`Out`で、権利はない。
    pub(crate) fn pick(&self, k: usize) -> (r: (At, Tracked<Grip<J>>))
        ensures
            r.0 is Out <==> r.1@ is None,
            !(r.0 is Out) ==> self.grips(k as nat, r.0, r.1@) && *r.1@.unwrap().1.0.value() == r.0,
    {
        proof {
            use_type_invariant(self);
        }
        if k >= self.seats.len() {
            return (At::Out, Tracked(None));
        }
        let seat = &self.seats[k];
        let tracked mut out: Grip<J> = None;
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
        let tracked (t, p) = out.tracked_unwrap();
        let v = seat.cell.read(Tracked(&p.0));
        (v, Tracked(Some((t, p))))
    }

    /// worker `k`の位置を`v`にして戻す。
    pub(crate) fn place(&self, k: usize, v: At, Tracked(g): Tracked<Grip<J>>)
        requires
            self.grips(k as nat, v, g),
    {
        proof {
            use_type_invariant(self);
        }
        let tracked (t, p0) = g.tracked_unwrap();
        let tracked mut p = p0;
        let seat = &self.seats[k];
        seat.cell.write(Tracked(&mut p.0), v);
        atomic_with_ghost!(
            &seat.at => store(true);
            ghost g2 => {
                g2 = Some((t, p));
            }
        );
    }

    #[inline(always)]
    pub(crate) fn idle_pc(&self, k: usize, at: idle::At) -> (r: idle::Pc)
        ensures
            r == (idle::Pc { at, worker_0: k == 0, virtual_clock: self.virt }),
    {
        idle::Pc { at, worker_0: k == 0, virtual_clock: self.virt }
    }

    /// worker `k`の位置`v`での空きの手順の次の効果が`want`なら、それが導く`Pc`と覚えたもの。`Work`での次の手順は入口
    /// `entry`の最初の手順で、入口のない効果は`None`を渡す。
    #[inline(always)]
    fn idle_on(&self, k: usize, v: At, entry: Option<idle::At>, want: idle::Effect) -> (r: Option<
        (idle::Pc, Sub),
    >)
        ensures
            r matches Some((pc, sub)) ==> pc.worker_0 == (k == 0) && pc.virtual_clock == self.virt
                && ((crate::board::entered(v, entry) && (pc, want) == crate::proto::entry(
                k as nat,
                self.virt,
                entry->0,
            ) && sub is None) || (v is Idle && v->Idle_e == want && pc.at == v->Idle_at && sub
                == v->Idle_sub)),
    {
        match v {
            At::Work | At::Roam => match entry {
                Some(at) => {
                    let from_work = matches!(v, At::Work);
                    let to_park = matches!(at, idle::At::MainPark);
                    let to_idle = matches!(at, idle::At::Idle | idle::At::Search);
                    if !((from_work && to_park) || (!from_work && to_idle)) {
                        return None;
                    }
                    let pc = self.idle_pc(k, at);
                    let r = idle::step(pc, idle::none());
                    proof {
                        crate::proto::ipair_step(pc, idle::unread());
                    }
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
        Taken<(idle::Pc, Sub), J>)
        ensures
            r.1 is None ==> r.2@ is None,
            r.1 matches Some((pc, sub)) ==> self.grips(k as nat, r.0, r.2@) && pc.worker_0 == (k
                == 0) && pc.virtual_clock == self.virt && ((crate::board::entered(r.0, entry) && (
                pc,
                want,
            ) == crate::proto::entry(k as nat, self.virt, entry->0) && sub is None) || (r.0 is Idle
                && r.0->Idle_e == want && pc.at == r.0->Idle_at && sub == r.0->Idle_sub)),
    {
        let (v, Tracked(g)) = self.pick(k);
        if matches!(v, At::Out) {
            return (v, None, Tracked(None));
        }
        match self.idle_on(k, v, entry, want) {
            Some(x) => (v, Some(x), Tracked(g)),
            None => {
                self.place(k, v, Tracked(g));
                (v, None, Tracked(None))
            },
        }
    }

    /// `idle::step`の答え`r`を、worker `k`の位置として置く。効果`Work`の答えは`Work`である。`g`の位置のトークンは、
    /// もうその位置にある。
    #[inline(always)]
    pub(crate) fn settle(
        &self,
        k: usize,
        r: (idle::Pc, idle::Effect),
        sub: Sub,
        Tracked(g): Tracked<Grip<J>>,
    )
        requires
            r.0.worker_0 == (k == 0),
            r.0.virtual_clock == self.virt,
            self.tokened(k as nat, g),
            Self::held(g) == crate::proto::put(r, sub.ghost()),
    {
        let v = match r.1 {
            idle::Effect::Work => At::Work,
            e => At::Idle { at: r.0.at, e, sub },
        };
        self.place(k, v, Tracked(g));
    }

    /// worker 0の位置`v`での判定の次の効果と、それが導く`Pc`と覚えたもの。worker 0の空きの手順の`Sleep`が判定で、その
    /// 次の手順は入口`Start`の最初の手順である。
    fn verdict_next(&self, v: At) -> (r: Option<(verdict::Pc, verdict::Effect, Mark)>)
        ensures
            r matches Some((pc, e, m)) ==> pc.virtual_clock == self.virt && ((v is Idle
                && v->Idle_at is Slept && v->Idle_e == idle::Effect::Sleep && (pc, e)
                == crate::proto::start(self.virt) && m is None) || (v is Verdict && pc == (
            verdict::Pc {
                at: v->Verdict_at,
                virtual_clock: self.virt,
                stalled: v->Verdict_stalled,
            }) && e == v->Verdict_e && m == v->Verdict_sub)),
    {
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
    pub(crate) fn take_verdict(&self) -> (r: Taken<(verdict::Pc, verdict::Effect, Mark), J>)
        ensures
            r.1 is None ==> r.2@ is None,
            r.1 matches Some((pc, e, m)) ==> self.grips(0, r.0, r.2@) && pc.virtual_clock
                == self.virt && ((r.0 is Idle && r.0->Idle_at is Slept && r.0->Idle_e
                == idle::Effect::Sleep && (pc, e) == crate::proto::start(self.virt) && m is None)
                || (r.0 is Verdict && pc == (verdict::Pc {
                at: r.0->Verdict_at,
                virtual_clock: self.virt,
                stalled: r.0->Verdict_stalled,
            }) && e == r.0->Verdict_e && m == r.0->Verdict_sub)),
    {
        let (v, Tracked(g)) = self.pick(0);
        if matches!(v, At::Out) {
            return (v, None, Tracked(None));
        }
        match self.verdict_next(v) {
            Some(x) => (v, Some(x), Tracked(g)),
            None => {
                self.place(0, v, Tracked(g));
                (v, None, Tracked(None))
            },
        }
    }

    /// `verdict::step`の答え`r`を、worker 0の位置として置く。`g`の位置のトークンは、もうその位置にある。
    pub(crate) fn judged(
        &self,
        r: (verdict::Pc, verdict::Effect),
        sub: Mark,
        Tracked(g): Tracked<Grip<J>>,
    )
        requires
            r.0.virtual_clock == self.virt,
            self.tokened(0, g),
            Self::held(g) == (Pos::Verdict { pc: r.0, e: r.1, sub: sub.ghost() }),
    {
        self.place(0, At::Verdict { at: r.0.at, stalled: r.0.stalled, e: r.1, sub }, Tracked(g));
    }

    /// worker 0の位置を取り出し、判定の次の効果が`want`で何も覚えていなければ、`Some`でそれが導く`Pc`を答える。そうで
    /// なければ位置を戻して`None`である。
    pub(crate) fn take_effect(&self, want: verdict::Effect) -> (r: (
        Option<verdict::Pc>,
        Tracked<Grip<J>>,
    ))
        ensures
            r.0 is None ==> r.1@ is None,
            r.0 matches Some(pc) ==> self.tokened(0, r.1@) && pc.virtual_clock == self.virt && ({
                let h = Self::held(r.1@);
                ||| crate::proto::slept(h) && h->Idle_pc.at is Slept && (pc, want)
                    == crate::proto::start(self.virt)
                ||| h is Verdict && h->Verdict_pc == pc && h->Verdict_e == want
                    && h->Verdict_sub is None
            }),
    {
        let (v, x, Tracked(g)) = self.take_verdict();
        match x {
            Some((pc, e, Mark::None)) => if e.same(want) {
                (Some(pc), Tracked(g))
            } else {
                self.place(0, v, Tracked(g));
                (None, Tracked(None))
            },
            Some(_) => {
                self.place(0, v, Tracked(g));
                (None, Tracked(None))
            },
            None => (None, Tracked(None)),
        }
    }

    /// worker `k`の`waiting`の効果`want`。`IncSleepers`と`DecSleepers`は上の32ビットに、`IncSearching`と
    /// `DecSearching`は下の32ビットに1を足すか引く。どれもwrappingの操作で、機械が数を`n`以下に保ち、`Board::new`が
    /// `n`を`u32::MAX`以下に限るので溢れない。答えは次の効果で、`None`は誤用である。
    #[inline(always)]
    fn wait_count(&self, k: usize, want: idle::Effect, entry: Option<idle::At>) -> Option<
        idle::Effect,
    >
        requires
            want == idle::Effect::IncSleepers && entry == Some(idle::At::Idle) || want
                == idle::Effect::IncSearching && entry == Some(idle::At::Search) || (want
                == idle::Effect::DecSleepers || want == idle::Effect::DecSearching)
                && entry is None,
    {
        let (_, x, Tracked(g)) = self.take_idle(k, entry, want);
        let pc = match x {
            Some((pc, _)) => pc,
            None => {
                return None;
            },
        };
        proof {
            use_type_invariant(self);
        }
        let ghost gk = k as nat;
        let tracked (t, p) = g.tracked_unwrap();
        let tracked mut t2;
        match want {
            idle::Effect::IncSleepers => {
                atomic_with_ghost!(
                    &self.waiting => fetch_add_wrapping(SLEEPER);
                    ghost w => {
                        t2 = self.inst.borrow().inc_sleepers(gk, &mut w, t);
                        self.inst.borrow().waiting_room(&w);
                    }
                );
            },
            idle::Effect::DecSleepers => {
                atomic_with_ghost!(
                    &self.waiting => fetch_sub_wrapping(SLEEPER);
                    ghost w => {
                        t2 = self.inst.borrow().dec_sleepers(gk, &mut w, t);
                    }
                );
            },
            idle::Effect::IncSearching => {
                atomic_with_ghost!(
                    &self.waiting => fetch_add_wrapping(1);
                    ghost w => {
                        t2 = self.inst.borrow().inc_searching(gk, &mut w, t);
                        self.inst.borrow().waiting_room(&w);
                    }
                );
            },
            _ => {
                atomic_with_ghost!(
                    &self.waiting => fetch_sub_wrapping(1);
                    ghost w => {
                        t2 = self.inst.borrow().dec_searching(gk, &mut w, t);
                    }
                );
            },
        }
        let r = idle::step(pc, idle::none());
        proof {
            crate::proto::ipair_step(pc, idle::unread());
        }
        self.settle(k, r, Sub::None, Tracked(Some((t2, p))));
        Some(r.1)
    }

    /// worker `k`の`IncSleepers`。空きの手順の入口`Idle`の最初の効果でもある。答えは次の効果で、`None`は誤用である。
    pub fn raise_sleepers(&self, k: usize) -> Option<idle::Effect> {
        self.wait_count(k, idle::Effect::IncSleepers, Some(idle::At::Idle))
    }

    /// worker `k`の`DecSleepers`。答えは次の効果で、`None`は誤用である。
    pub fn lower_sleepers(&self, k: usize) -> Option<idle::Effect> {
        self.wait_count(k, idle::Effect::DecSleepers, None)
    }

    /// worker `k`の`IncSearching`。空きの手順の入口`Search`の最初の効果でもある。答えは次の効果で、`None`は誤用で
    /// ある。
    pub fn raise_searching(&self, k: usize) -> Option<idle::Effect> {
        self.wait_count(k, idle::Effect::IncSearching, Some(idle::At::Search))
    }

    /// worker `k`の`DecSearching`。答えは次の効果で、`None`は誤用である。
    pub fn lower_searching(&self, k: usize) -> Option<idle::Effect> {
        self.wait_count(k, idle::Effect::DecSearching, None)
    }

    /// `Foreign`が何も取らなかったworker `k`を、`Roam`から項を動かす`Work`に戻す。`Roam`になければ誤用で、偽である。
    pub fn unroam(&self, k: usize) -> bool {
        let (v, Tracked(g)) = self.pick(k);
        match v {
            At::Out => false,
            At::Roam => {
                proof {
                    use_type_invariant(self);
                }
                let tracked (t, p) = g.tracked_unwrap();
                let tracked t2 = self.inst.borrow().unroam(k as nat, t);
                self.place(k, At::Work, Tracked(Some((t2, p))));
                true
            },
            other => {
                self.place(k, other, Tracked(g));
                false
            },
        }
    }

    /// worker `k`の走査の`done`回目の訪問 (0から数える) の欄。走査は欄`start`から始め、ほかの欄を番号の巡る順に訪れる。
    /// 範囲の外なら`None`である。
    pub(crate) fn scan_slot(&self, k: usize, start: usize, done: usize) -> (r: Option<usize>)
        ensures
            r matches Some(j) ==> crate::proto::visits(
                self.n as nat,
                k as nat,
                start as nat,
                done as nat,
                j as nat,
            ),
    {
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
        let (v, x, Tracked(g)) = self.take_idle(k, None, idle::Effect::Scan);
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
                self.place(k, v, Tracked(g));
                return None;
            },
        };
        if done != self.n - 1 {
            self.place(k, v, Tracked(g));
            return None;
        }
        proof {
            use_type_invariant(self);
        }
        let r = idle::step(pc, idle::Seen { took: false, ..idle::none() });
        let tracked (t, p) = g.tracked_unwrap();
        let tracked t2;
        proof {
            t2 = self.inst.borrow().scan_end(k as nat, t);
        }
        self.settle(k, r, Sub::None, Tracked(Some((t2, p))));
        Some(r.1)
    }

    /// 判定の`Count`: 眠った形にないworkerがあるかを読む。答えは次の効果で、`None`は誤用である。
    pub fn count(&self) -> Option<verdict::Effect> {
        let (x, Tracked(g)) = self.take_effect(verdict::Effect::Count);
        let pc = match x {
            Some(pc) => pc,
            None => {
                return None;
            },
        };
        proof {
            use_type_invariant(self);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked mut t2;
        let running =
            atomic_with_ghost!(
            &self.running => load();
            ghost rg => {
                t2 = self.inst.borrow().count(&rg, t);
            }
        );
        let r = verdict::step(
            pc,
            verdict::Seen { others_running: running != 0, ..verdict::none() },
        );
        self.judged(r, Mark::None, Tracked(Some((t2, p))));
        Some(r.1)
    }

    /// 判定の`Lists`: どれかの欄の一覧に仕事があるかを読む。各欄の長さを欄0から順にlockなしで読み、0でないものを読んだら
    /// 読むのをやめる。1回の読みが機械の遷移を1つ行う。答えは次の効果で、`None`は誤用である。
    pub fn lists(&self) -> Option<verdict::Effect> {
        let (x, Tracked(g)) = self.take_effect(verdict::Effect::Lists);
        let pc = match x {
            Some(pc) => pc,
            None => {
                return None;
            },
        };
        proof {
            use_type_invariant(self);
        }
        let tracked (t0, p) = g.tracked_unwrap();
        let tracked mut t = t0;
        assert(t.value() == (Pos::Verdict { pc, e: verdict::Effect::Lists, sub: VSub::None }));
        let mut i: usize = 0;
        let mut any = false;
        while i < self.seats.len() && !any
            invariant
                i <= self.seats@.len(),
                self.seats@.len() == self.n,
                self.inst@.n() == self.n as nat,
                forall|j: int| 0 <= j < self.seats@.len() ==> (#[trigger] self.seats@[j]).wf(),
                forall|j: int|
                    0 <= j < self.seats@.len() ==> (#[trigger] self.seats@[j]).id@
                        == self.inst@.id(),
                forall|j: int|
                    0 <= j < self.seats@.len() ==> (#[trigger] self.seats@[j]).k@ == j as nat,
                t.instance_id() == self.inst@.id(),
                t.key() == 0,
                any ==> i > 0,
                i == 0 ==> t.value() == (Pos::Verdict {
                    pc,
                    e: verdict::Effect::Lists,
                    sub: VSub::None,
                }),
                i > 0 ==> t.value() == (Pos::Verdict {
                    pc,
                    e: verdict::Effect::Lists,
                    sub: VSub::Lists { next: i as nat, any },
                }),
            decreases self.seats@.len() - i,
        {
            let ghost gi = i as nat;
            assert(self.seats@[i as int].id@ == self.inst@.id());
            assert(self.seats@[i as int].k@ == gi);
            let listed =
                atomic_with_ghost!(
                &self.seats[i].listed => load();
                ghost l => {
                    t = self.inst.borrow().lists_visit(gi, &l, t);
                }
            );
            any = listed != 0;
            i += 1;
        }
        let r = verdict::step(pc, verdict::Seen { listed: any, ..verdict::none() });
        let tracked t2;
        proof {
            t2 = self.inst.borrow().lists_end(t);
        }
        self.judged(r, Mark::None, Tracked(Some((t2, p))));
        Some(r.1)
    }

    /// 判定の`Registry`: シェルが登録表の区間で読んだもの`r`を受け取る。答えは次の効果で、`None`は誤用である。
    pub fn registry(&self, r: verdict::Registered) -> Option<verdict::Effect> {
        let (x, Tracked(g)) = self.take_effect(verdict::Effect::Registry);
        let pc = match x {
            Some(pc) => pc,
            None => {
                return None;
            },
        };
        let s = verdict::step(
            pc,
            verdict::Seen {
                timer: r.timer,
                ops: r.ops,
                signal_waiters: r.signal_waiters,
                root: r.root,
                ..verdict::none()
            },
        );
        let tracked (t, p) = g.tracked_unwrap();
        let tracked t2;
        proof {
            t2 = self.inst.borrow().registry(r, t);
        }
        self.judged(s, Mark::None, Tracked(Some((t2, p))));
        Some(s.1)
    }

    /// `WaitUntil`か`Advance`のdriverの待ちの後の手順。`stalled`は待ちが何も進められないと答えたかである。`Advance`では
    /// `free`の後に呼ぶ。答えは次の効果で、`None`は誤用である。
    pub fn after_wait(&self, stalled: bool) -> Option<verdict::Effect> {
        let (v, x, Tracked(g)) = self.take_verdict();
        let pc = match x {
            Some((pc, e, Mark::None)) => match e {
                verdict::Effect::WaitUntil | verdict::Effect::Advance => pc,
                _ => {
                    self.place(0, v, Tracked(g));
                    return None;
                },
            },
            Some(_) => {
                self.place(0, v, Tracked(g));
                return None;
            },
            None => {
                return None;
            },
        };
        let r = verdict::step(pc, verdict::Seen { stalled, ..verdict::none() });
        let tracked (t, p) = g.tracked_unwrap();
        let tracked t2;
        proof {
            t2 = self.inst.borrow().after_wait(stalled, t);
        }
        self.judged(r, Mark::None, Tracked(Some((t2, p))));
        Some(r.1)
    }

    /// `holds`を立て、前の値を返す。
    pub fn raise_holds(&self) -> bool {
        proof {
            use_type_invariant(self);
        }
        atomic_with_ghost!(
            &self.holds => swap(true);
            ghost g => {
                self.inst.borrow().raise_holds(&mut g);
            }
        )
    }

    /// `holds`を読む。状態を変えない読みである。
    pub fn holds(&self) -> bool {
        proof {
            use_type_invariant(self);
        }
        atomic_with_ghost!(
            &self.holds => load();
            ghost g => {}
        )
    }

    /// `n`個のworkerのrunのカーネルの状態。`main`は分かれた席のメインのworkerで、なければ0、`virt`はrunが仮想の時計で
    /// 動くかである。`n`が0か、数が溢れうるほど大きければ`None`である。
    pub fn new<N>(n: usize, main: usize, virt: bool) -> (r: Option<Parts<N, J>>)
        ensures
            r matches Some((board, slots, set)) ==> {
                &&& slots.len() == n
                &&& forall|i: int| 0 <= i < n ==> (#[trigger] slots[i]).wf()
                &&& set.wf()
            },
    {
        if n == 0 || n > usize::MAX / 2 || n > u32::MAX as usize {
            return None;
        }
        let tracked (
            Tracked(inst),
            Tracked(running),
            Tracked(waiting),
            Tracked(owed),
            Tracked(holds),
            Tracked(listed_toks),
            Tracked(slot_toks),
            Tracked(set_tok),
            Tracked(hand_toks),
            Tracked(held_toks),
            Tracked(deck_toks),
            Tracked(fork_toks),
            Tracked(swept),
        ) = proto::Instance::initialize(n as nat, main as nat, virt);
        let tracked mut held_toks = held_toks;
        let tracked mut deck_toks = deck_toks;
        let tracked mut fork_toks = fork_toks;
        let tracked mut listed_toks = listed_toks;
        let tracked mut slot_toks = slot_toks;
        let tracked mut hand_toks = hand_toks;
        let ghost fresh = crate::proto::fresh_slot();
        let ghost id = inst.id();
        proof {
            crate::proto::fill_is(n as nat, fresh);
            crate::proto::fill_is(n as nat, Pos::Work);
            crate::proto::fill_is(n as nat, 0nat);
            crate::proto::fill_is(n as nat, Option::<(nat, nat)>::None);
            crate::proto::fill_is(n as nat, crate::proto::fresh_deck());
            crate::proto::fill_is(n as nat, crate::proto::fresh_fork());
        }
        let mut seats: Vec<Seat<J>> = Vec::new();
        let mut i: usize = 0;
        while i < n
            invariant
                i <= n,
                seats@.len() == i,
                forall|j: int| 0 <= j < i ==> (#[trigger] seats@[j]).wf(),
                forall|j: int| 0 <= j < i ==> (#[trigger] seats@[j]).id@ == id,
                forall|j: int| 0 <= j < i ==> (#[trigger] seats@[j]).virt@ == virt,
                forall|j: int| 0 <= j < i ==> (#[trigger] seats@[j]).k@ == j as nat,
                hand_toks.instance_id() == id,
                forall|k: nat| i <= k < n ==> (#[trigger] hand_toks.map().dom().contains(k)),
                forall|k: nat| i <= k < n ==> (#[trigger] hand_toks.map()[k]) == Pos::Work,
                listed_toks.instance_id() == id,
                forall|k: nat| i <= k < n ==> (#[trigger] listed_toks.map().dom().contains(k)),
                forall|k: nat| i <= k < n ==> (#[trigger] listed_toks.map()[k]) == 0nat,
                held_toks.instance_id() == id,
                forall|k: nat| i <= k < n ==> (#[trigger] held_toks.map().dom().contains(k)),
                forall|k: nat|
                    i <= k < n ==> (#[trigger] held_toks.map()[k]) == Option::<(nat, nat)>::None,
                deck_toks.instance_id() == id,
                forall|k: nat| i <= k < n ==> (#[trigger] deck_toks.map().dom().contains(k)),
                forall|k: nat|
                    i <= k < n ==> (#[trigger] deck_toks.map()[k]) == crate::proto::fresh_deck(),
                fork_toks.instance_id() == id,
                forall|k: nat| i <= k < n ==> (#[trigger] fork_toks.map().dom().contains(k)),
                forall|k: nat|
                    i <= k < n ==> (#[trigger] fork_toks.map()[k]) == crate::proto::fresh_fork(),
            decreases n - i,
        {
            assert(hand_toks.map().dom().contains(i as nat));
            let ghost hands_were = hand_toks.map();
            let tracked t = hand_toks.remove(i as nat);
            assert(listed_toks.map().dom().contains(i as nat));
            let ghost listed_were = listed_toks.map();
            let tracked l = listed_toks.remove(i as nat);
            assert(held_toks.map().dom().contains(i as nat));
            let ghost held_were = held_toks.map();
            let tracked hd = held_toks.remove(i as nat);
            assert(deck_toks.map().dom().contains(i as nat));
            let ghost decks_were = deck_toks.map();
            let tracked dk = deck_toks.remove(i as nat);
            assert(fork_toks.map().dom().contains(i as nat));
            let ghost forks_were = fork_toks.map();
            let tracked fk = fork_toks.remove(i as nat);
            proof {
                crate::proto::rest_after_remove(
                    held_were,
                    held_toks.map(),
                    i as nat,
                    n as nat,
                    Option::<(nat, nat)>::None,
                );
                crate::proto::rest_after_remove(
                    decks_were,
                    deck_toks.map(),
                    i as nat,
                    n as nat,
                    crate::proto::fresh_deck(),
                );
                crate::proto::rest_after_remove(
                    forks_were,
                    fork_toks.map(),
                    i as nat,
                    n as nat,
                    crate::proto::fresh_fork(),
                );
                crate::proto::rest_after_remove(
                    hands_were,
                    hand_toks.map(),
                    i as nat,
                    n as nat,
                    Pos::Work,
                );
                crate::proto::rest_after_remove(
                    listed_were,
                    listed_toks.map(),
                    i as nat,
                    n as nat,
                    0nat,
                );
            }
            let (cell, Tracked(p)) = PCell::new(At::Work);
            let (owner, Tracked(q)) = PCell::new(None);
            let (kit, Tracked(kp)) = PCell::new(Kit::new());
            let tracked free: Perms<J> = Map::tracked_empty();
            proof {
                crate::deck::kit_made(fk.value(), *kp.value(), free);
            }
            let at = AtomicBool::new(
                Ghost((cell, owner, kit, Ghost(id), Ghost(virt), Ghost(i as nat))),
                true,
                Tracked(Some((t, (p, hd, q, fk, kp, free)))),
            );
            let listed = AtomicU64::new(Ghost((Ghost(id), Ghost(i as nat))), 0, Tracked(l));
            let deck = Deck::fresh(Tracked(dk), Ghost(id), Ghost(i as nat));
            let seat = Seat {
                cell,
                owner,
                kit,
                at,
                listed,
                deck,
                id: Ghost(id),
                virt: Ghost(virt),
                k: Ghost(i as nat),
            };
            assert(seat.wf());
            let ghost before = seats@;
            seats.push(seat);
            assert(forall|j: int| 0 <= j < i ==> #[trigger] seats@[j] == before[j]);
            i += 1;
        }
        let end = End {
            swept: AtomicUsize::new(Ghost(Ghost(id)), 0, Tracked(swept)),
            id: Ghost(id),
        };
        let inst = Tracked(inst);
        let board = Arc::new(
            Board {
                n,
                main,
                virt,
                running: AtomicUsize::new(Ghost(inst), n, Tracked(running)),
                waiting: AtomicU64::new(Ghost(inst), 0, Tracked(waiting)),
                owed: AtomicUsize::new(Ghost(inst), 0, Tracked(owed)),
                holds: AtomicBool::new(Ghost(inst), false, Tracked(holds)),
                end,
                seats,
                inst,
            },
        );
        let mut slots: Vec<Slot<N, J>> = Vec::new();
        let mut i: usize = 0;
        while i < n
            invariant
                i <= n,
                slots@.len() == i,
                board.workers() == n,
                board.id() == id,
                fresh == crate::proto::fresh_slot(),
                forall|j: int| 0 <= j < i ==> (#[trigger] slots@[j]).wf(),
                slot_toks.instance_id() == id,
                forall|k: nat|
                    i <= k < n ==> (#[trigger] slot_toks.map().dom().contains(k))
                        && slot_toks.map()[k] == fresh,
            decreases n - i,
        {
            assert(slot_toks.map().dom().contains(i as nat));
            let ghost slots_were = slot_toks.map();
            let tracked st = slot_toks.remove(i as nat);
            proof {
                crate::proto::rest_after_remove(
                    slots_were,
                    slot_toks.map(),
                    i as nat,
                    n as nat,
                    fresh,
                );
            }
            let slot = Slot::fresh(board.clone(), i, Tracked(st));
            let ghost before = slots@;
            slots.push(slot);
            assert(forall|j: int| 0 <= j < i ==> #[trigger] slots@[j] == before[j]);
            i += 1;
        }
        let set = Set::fresh(board.clone(), Tracked(set_tok));
        Some((board, slots, set))
    }
}

impl<J> Board<J> {
    /// runの終わりに、席に休むkitをすべて取り出して落とし、席は取り出したままにする。vstdの`PCell`は中身を落とさない
    /// ので、こうしないとkitの段のセルの持ち手が漏れる。遷移は行わず、その後でworkerを名指す呼び出しはどれも誤用と
    /// 答える (docs/spec/scheduler.mdの「仕事の一覧」)。
    pub fn retire(&self) {
        proof {
            use_type_invariant(self);
        }
        let n = self.seats.len();
        let mut k: usize = 0;
        while k < n
            invariant
                n == self.seats@.len(),
            decreases n - k,
        {
            let (v, Tracked(g)) = self.pick(k);
            if !matches!(v, At::Out) {
                let tracked (t, p) = g.tracked_unwrap();
                let tracked (pa, ph, po, pf, pk, free) = p;
                let tracked mut pk = pk;
                let _kit = self.seats[k].kit.replace(Tracked(&mut pk), Kit::new());
            }
            k += 1;
        }
    }
}

} // verus!
