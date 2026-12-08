//! runのカーネルの状態のうちlockの外にあるもの: runの数と、workerごとの位置と一覧の長さ
//! (docs/implementation/architecture.mdの「`eml_steps`の内部」)。

use std::sync::Arc;
use vstd::atomic_ghost::*;
#[allow(unused_imports)]
use vstd::cell::CellId;
use vstd::cell::pcell::{PCell, PointsTo};
#[allow(unused_imports)]
use vstd::prelude::*;

use crate::set::Set;
use crate::slot::Slot;

verus! {

/// 1つのrunのカーネルの状態: lockの外にあるもの、workerごとの欄、眠りの集合。
pub type Parts<N, J> = (Arc<Board>, Vec<Slot<N, J>>, Set);

/// `waiting`の中の`sleepers`の単位。下の32ビットが`searching`である。
pub(crate) const SLEEPER: u64 = 0x1_0000_0000;

/// カーネルの呼び出しの間の、workerの位置。呼び出しは`pick`で取り、`place`で戻す。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum At {
    /// `pick`だけがこれを答える: そのworkerはいないか、位置がほかの呼び出しの中にある。
    Out,
    /// 起きて`running`に数えられ、ループか項か空きの手順を動かす。
    Work,
    /// 眠りの集合から`t`を取り出し、まだ`t`を起こしていない (`Slot::carry_wake`)。
    Carry { t: usize },
    /// worker 0のほかのworkerの`Park`が`running`を0にし、まだ`WakeZero`をしていない。
    Owing,
    /// worker 0のほかのworkerが眠った形に入り、まだ眠りを終えていない。
    Slept,
    /// 仮想の時計で眠りを終え、まだ時計の門を通っていない。
    Risen,
    /// worker 0が`Park`で眠った形に入り、判定を動かす。
    Judging,
    /// worker 0の判定の`Own`が事実を決めた。`quiet`: どれも静かだった。
    Owned { quiet: bool },
    /// worker 0が仮想の時計を持つ (`hold`から`free`まで)。
    Holding,
    /// worker 0のほかのworkerがworker 0を起こし (`Slot::bye`)、まだ`running`から抜けていない。
    Leaving,
    Left,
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

    /// worker `k`が`Work`にいれば、`waiting`に`d`を足すか (`up`)、引く。どちらもwrappingである。
    fn wait_count(&self, k: usize, d: u64, up: bool) -> bool {
        let (v, Tracked(po)) = self.pick(k);
        match v {
            At::Work => {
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
                self.place(k, At::Work, Tracked(po));
                true
            },
            At::Out => false,
            other => {
                self.place(k, other, Tracked(po));
                false
            },
        }
    }

    /// worker `k`の`IncSleepers`。偽は誤用である。
    pub fn raise_sleepers(&self, k: usize) -> bool {
        self.wait_count(k, SLEEPER, true)
    }

    /// worker `k`の`DecSleepers`。偽は誤用である。
    pub fn lower_sleepers(&self, k: usize) -> bool {
        self.wait_count(k, SLEEPER, false)
    }

    /// worker `k`の`IncSearching`。偽は誤用である。
    pub fn raise_searching(&self, k: usize) -> bool {
        self.wait_count(k, 1, true)
    }

    /// worker `k`の`DecSearching`。偽は誤用である。
    pub fn lower_searching(&self, k: usize) -> bool {
        self.wait_count(k, 1, false)
    }

    /// 判定の`Count`: 眠った形にないworkerがあるか。`None`は誤用である。
    pub fn count(&self) -> Option<bool> {
        let (v, Tracked(po)) = self.pick(0);
        match v {
            At::Judging | At::Owned { .. } => {
                let running = self.running_load();
                self.place(0, At::Judging, Tracked(po));
                Some(running != 0)
            },
            At::Out => None,
            other => {
                self.place(0, other, Tracked(po));
                None
            },
        }
    }

    /// 判定の`Lists`: どれかの欄の一覧に仕事があるか。各欄の長さをlockなしで読む。
    pub fn lists(&self) -> bool {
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
