//! workerの欄のうち、シェルのlockの下にあるもの: 受け箱、開いた一覧、眠った形の印 (docs/implementation/architecture.md
//! の「`eml_steps`の内部」)。

use std::sync::Arc;
use vstd::atomic_ghost::*;
#[allow(unused_imports)]
use vstd::prelude::*;

use crate::board::{At, Board, Grip, Mark, SLEEPER, Sub};
use crate::idle;
use crate::open::Open;
#[allow(unused_imports)]
use crate::proto::{SlotG, proto};
use crate::verdict;

verus! {

/// 区間の後にシェルが鳴らすもの。区間の中で、眠った形を変える前に決める。
#[must_use]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ring {
    Quiet,
    /// 区間がworkerを眠った形から出した: 欄の条件変数とworkerのwakerを鳴らす。
    Sleeper,
    /// workerは`wait_join`で欄の条件変数を待つ: それだけを鳴らす。
    Joiner,
}

/// `Park`の答え。`next`は次の効果である。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Parked {
    Misuse,
    /// 取る側 (メインのworkerでないworker) の自分の一覧に仕事がある: ループは仕事を載せたまま眠らせようとした。
    Listed,
    /// workerはほかのworkerのjoinの仕事を持ち、その`Joined`をまだ送っていない。
    Holding,
    /// 何かがあった: `woken`を下ろし、workerは起きたままである。`other`: 受け箱に知らせがあるか、止まりがある。
    Awake { other: bool, next: idle::Effect },
    Slept { next: idle::Effect },
    /// workerは眠り、`running`を0にした。worker 0のほかのworkerは次に`WakeZero`を行う。
    Zero { next: idle::Effect },
}

/// 眠りの出口の答え。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Exit {
    Misuse,
    /// まだ眠った形にある: 欄の条件変数で待ち、また呼ぶ。
    Asleep,
    /// 眠りを終えた。`other`: 受け箱に知らせがあるか、止まりがある。`next`は次の効果で、判定の中のworker 0ではまだ
    /// `Sleep`である。
    Woke { other: bool, next: idle::Effect },
}

/// 時計の門の答え。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gate {
    Misuse,
    /// worker 0が時計を持つ: worker 0の欄の条件変数で待ち、また呼ぶ。
    Held,
    /// 門を通った。次の効果を持つ。
    Passed(idle::Effect),
}

/// メインのworkerの眠りの出口の答え。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rise {
    Misuse,
    /// 眠りのままである。
    Asleep,
    /// 眠りを終えた。次の効果を持つ。
    Rose(idle::Effect),
    /// 眠りはもう終わっていて、位置は`Work`である。何も変えていない。
    Awake,
}

/// 判定の条件変数の待ちの出口の答え。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rest {
    Misuse,
    /// まだ眠った形にある: 欄の条件変数で待ち、また呼ぶ。
    Asleep,
    /// 眠った形が終わった。判定の次の効果を持つ。
    Woke(verdict::Effect),
}

/// `leave`の答え。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Leave {
    Misuse,
    /// workerは`Work`にいて、終えた欄の数が欄の数に達していた: `running`から抜けた。
    Left,
    /// 終えた欄の数は欄の数に達しているが、workerは手順の中にいる: その位置に留まり、`running`に数えられたままで
    /// ある。
    Stranded,
    /// 終えた欄の数が欄の数に達していない。数は欄を順に終えたときだけ進むので、終わっていない欄があるか、前の欄より
    /// 先に終えた欄がある。シェルは欄を順に終えるので、これを受け取らない。
    Unswept,
}

/// `join_begin`の答え。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Join {
    Misuse,
    /// 欄は終わっている: workerは待たない。
    Ended,
    /// 待ち始めた。
    Waiting,
}

/// 出すことの答え。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Published {
    Misuse,
    /// 通し番号を使い切っていて、仕事は載らなかった。
    Full,
    /// 載せた。`serial`は仕事の通し番号で、`next`は次の効果である。眠ったworkerがいて探すworkerがいなければ、出す側は
    /// 次に起こしを渡す (`PassOn`)。
    Pushed { serial: u64, next: idle::Effect },
}

/// 走査の1回の訪問の答え。
pub enum Visit<J> {
    Misuse,
    /// この欄の一覧に仕事はなかった。
    Empty,
    /// 最も古い仕事を取った。`serial`はこの一覧での通し番号で、`next`は次の効果である。
    Took { serial: u64, job: J, next: idle::Effect },
}

/// 判定の`Own`の1つ目の呼び出しが読んだもの。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Own {
    pub inbox: bool,
    pub woken: bool,
    pub others_running: bool,
    pub owed: bool,
    pub holds: bool,
}

/// 欄の、シェルのlockの下にある部分。シェルは自分の`Mutex`に入れて持つ。`N`は知らせ、`J`は仕事である。
pub struct Slot<N, J> {
    board: Arc<Board>,
    k: usize,
    /// workerが眠った形にあり、`running`に数えられていない。
    sleeping: bool,
    /// 誰かがworkerを起こした。workerは次の`Park`か眠りの出口でこれを下ろす。
    woken: bool,
    /// workerは`wait_join`の中で欄の条件変数を待つ。`running`には数えられたままである。
    joining: bool,
    /// worker 0の欄だけ: worker 0が仮想の時計を持つ。
    advancing: bool,
    /// workerはループを出た (位置が`Left`である)。joinの待ちは欄の区間の中でこれを見て断る。
    left: bool,
    /// 欄は終わった (`close`)。一度立つと下りず、終わった欄は眠った形にならず、joinでも待たない。
    ended: bool,
    inbox: Vec<N>,
    /// 受け箱の知らせごとに、それが`Joined`ならその仕事の通し番号。`inbox`と同じ長さである。
    joined: Vec<Option<u64>>,
    open: Open<J>,
    /// このworkerが出したjoinの仕事のうち、ほかのworkerが取って持つものの通し番号。
    lent: Lent,
    /// joinで待つ仕事の通し番号。`joining`の間だけ意味を持つ。
    want: u64,
    /// 機械の欄`k`のトークン。値はこの欄の眠った形の印、`woken`、`joining`、`advancing`、`left`、受け箱の長さ、開いた
    /// 一覧の長さ、そのjoinの仕事の数、ほかのworkerが持つ仕事の通し番号からそのworkerへの写像 (`lent`はその定義域)、
    /// 受け箱の知らせごとの`Joined`の通し番号、待つ仕事の通し番号である。
    #[allow(dead_code, reason = "検証だけが読む")]
    tok: Tracked<Option<proto::slots>>,
}

/// このworkerが出したjoinの仕事のうち、ほかのworkerが取って持つものの通し番号。重なりはない。
struct Lent {
    serials: Vec<u64>,
}

impl Lent {
    /// 通し番号の集合。
    closed spec fn set(&self) -> Set<u64> {
        self.serials@.to_set()
    }

    closed spec fn wf(&self) -> bool {
        self.serials@.no_duplicates()
    }

    fn new() -> (r: Self)
        ensures
            r.wf(),
            r.set() == Set::<u64>::empty(),
    {
        let r = Lent { serials: Vec::new() };
        assert(r.serials@.to_set() =~= Set::<u64>::empty()) by {
            broadcast use Seq::to_set_ensures;

        };
        r
    }

    fn position(&self, x: u64) -> (r: Option<usize>)
        ensures
            match r {
                Some(i) => i < self.serials@.len() && self.serials@[i as int] == x,
                None => !self.serials@.contains(x),
            },
    {
        let mut i = 0;
        while i < self.serials.len()
            invariant
                0 <= i <= self.serials@.len(),
                forall|j: int| 0 <= j < i ==> self.serials@[j] != x,
            decreases self.serials@.len() - i,
        {
            if self.serials[i] == x {
                return Some(i);
            }
            i += 1;
        }
        None
    }

    fn has(&self, x: u64) -> (r: bool)
        ensures
            r == self.set().contains(x),
    {
        broadcast use Seq::to_set_ensures;

        self.position(x).is_some()
    }

    fn is_empty(&self) -> (r: bool)
        ensures
            r == (self.set().len() == 0),
    {
        broadcast use Seq::to_set_ensures;

        if self.serials.len() == 0 {
            assert(self.serials@.to_set() =~= Set::<u64>::empty());
            true
        } else {
            proof {
                assert(self.set().contains(self.serials@[0]));
                vstd::set::lemma_set_contains_len(self.set(), self.serials@[0]);
            }
            false
        }
    }

    fn add(&mut self, x: u64)
        requires
            old(self).wf(),
            !old(self).set().contains(x),
        ensures
            final(self).wf(),
            final(self).set() == old(self).set().insert(x),
    {
        broadcast use Seq::to_set_ensures;

        let ghost before = self.serials@;
        self.serials.push(x);
        assert forall|y: u64| #[trigger]
            self.serials@.contains(y) <==> (before.contains(y) || y == x) by {
            if before.contains(y) {
                let j = choose|j: int| 0 <= j < before.len() && before[j] == y;
                assert(self.serials@[j] == y);
            }
            if y == x {
                assert(self.serials@[before.len() as int] == x);
            }
            if self.serials@.contains(y) {
                let j = choose|j: int| 0 <= j < self.serials@.len() && self.serials@[j] == y;
                if j < before.len() {
                    assert(before[j] == y);
                }
            }
        };
        assert(self.set() =~= old(self).set().insert(x));
    }

    fn take(&mut self, x: u64)
        requires
            old(self).wf(),
            old(self).set().contains(x),
        ensures
            final(self).wf(),
            final(self).set() == old(self).set().remove(x),
    {
        broadcast use Seq::to_set_ensures;

        if let Some(i) = self.position(x) {
            let ghost before = self.serials@;
            self.serials.remove(i);
            proof {
                crate::sleepers::lemma_remove_keeps_no_duplicates(before, i as int);
            }
            assert(self.set() =~= old(self).set().remove(x));
        }
    }
}

impl<N, J> Slot<N, J> {
    pub closed spec fn wf(&self) -> bool {
        self.wf_at(self.open_count(), self.open.joins().len())
    }

    /// 機械の欄のトークンが、`open`を一覧の長さ、`joins`をそのjoinの仕事の数とするほかは、この欄に等しい。
    pub(crate) closed spec fn wf_at(&self, open: nat, joins: nat) -> bool {
        &&& self.k < self.board.n
        &&& self.open.wf()
        &&& self.tok@ is Some
        &&& self.tok@->0.instance_id() == self.board.id()
        &&& self.tok@->0.key() == self.k as nat
        &&& self.tok@->0.value() == (SlotG {
            sleeping: self.sleeping,
            woken: self.woken,
            joining: self.joining,
            advancing: self.advancing,
            left: self.left,
            ended: self.ended,
            inbox: self.inbox@.len(),
            open,
            joins,
            lent: self.tok@->0.value().lent,
            joined: self.joined@,
            want: self.want,
        })
        &&& self.lent.wf()
        &&& self.lent.set() == self.tok@->0.value().lent.dom()
        &&& self.joined@.len() == self.inbox@.len()
    }

    /// 開いた一覧の仕事の数。
    pub closed spec fn open_count(&self) -> nat {
        (self.open.joins().len() + self.open.cells().len()) as nat
    }

    pub(crate) fn fresh(board: Arc<Board>, k: usize, Tracked(st): Tracked<proto::slots>) -> (r:
        Self)
        requires
            k < board.n,
            st.instance_id() == board.id(),
            st.key() == k as nat,
            st.value() == crate::proto::fresh_slot(),
        ensures
            r.wf(),
    {
        Slot {
            board,
            k,
            sleeping: false,
            woken: false,
            joining: false,
            advancing: false,
            left: false,
            ended: false,
            inbox: Vec::new(),
            joined: Vec::new(),
            open: Open::new(),
            lent: Lent::new(),
            want: 0,
            tok: Tracked(Some(st)),
        }
    }

    fn ring(&self) -> Ring {
        if self.sleeping {
            Ring::Sleeper
        } else if self.joining {
            Ring::Joiner
        } else {
            Ring::Quiet
        }
    }

    /// `woken`を立て、眠った形なら形を終えて`running`に数える。
    fn rouse(&mut self) -> (r: Ring)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).board == old(self).board,
            final(self).k == old(self).k,
            final(self).woken,
            !final(self).sleeping,
    {
        let ring = self.ring();
        let ghost t = self.k as nat;
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut out;
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        if self.sleeping {
            self.sleeping = false;
            atomic_with_ghost!(
                &b.running => fetch_add_wrapping(1);
                ghost g => {
                    b.inst.borrow().running_room(t, &g, &st);
                    out = b.inst.borrow().wake_sleeping(t, &mut g, st);
                }
            );
        } else {
            proof {
                out = b.inst.borrow().wake_awake(t, st);
            }
        }
        self.woken = true;
        proof {
            self.tok = Tracked(Some(out));
        }
        ring
    }

    /// 欄を終える。`rouse`と同じく眠った形を終え、そのうえjoinの印を下ろして`ended`を立てる。
    fn finish(&mut self) -> (r: Ring)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).board == old(self).board,
            final(self).k == old(self).k,
            final(self).woken,
            final(self).ended,
            !final(self).sleeping,
            !final(self).joining,
    {
        let ring = self.ring();
        let ghost t = self.k as nat;
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut out;
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        if self.sleeping {
            self.sleeping = false;
            atomic_with_ghost!(
                &b.running => fetch_add_wrapping(1);
                ghost g => {
                    b.inst.borrow().running_room(t, &g, &st);
                    out = b.inst.borrow().ended_sleeping(t, &mut g, st);
                }
            );
        } else {
            proof {
                out = b.inst.borrow().ended_awake(t, st);
            }
        }
        self.woken = true;
        self.joining = false;
        self.ended = true;
        proof {
            self.tok = Tracked(Some(out));
        }
        ring
    }

    /// 持ち主が自分の一覧から仕事を1つ取った後、同じ区間で一覧の長さを`listed`に書く。`join`は、取ったのがjoinの仕事
    /// であることである。
    #[inline(always)]
    fn took(&mut self, Ghost(join): Ghost<bool>)
        requires
            old(self).wf_at(
                old(self).open_count() + 1,
                old(self).open.joins().len() + if join {
                    1nat
                } else {
                    0nat
                },
            ),
        ensures
            final(self).wf(),
            final(self).board == old(self).board,
            final(self).k == old(self).k,
    {
        let len = self.open.len();
        let k = self.k;
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut st2;
        atomic_with_ghost!(
            &b.seats[k].listed => store(len);
            ghost l => {
                let tracked (Tracked(l2), Tracked(s2)) = b.inst.borrow().take(k as nat, join, l, st);
                l = l2;
                st2 = s2;
            }
        );
        proof {
            self.tok = Tracked(Some(st2));
        }
    }

    /// このworkerを起こす。どのスレッドからもいつでも呼べる。
    pub fn wake(&mut self) -> Ring
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        self.rouse()
    }

    /// このworkerの受け箱に`notice`を積む。眠った形なら`woken`を立て、形を終えて`running`に数える。どのスレッドからも
    /// いつでも呼べる。
    pub fn send(&mut self, notice: N) -> Ring
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let ring = self.ring();
        let ghost t = self.k as nat;
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut out;
        self.inbox.push(notice);
        self.joined.push(None);
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        if self.sleeping {
            self.sleeping = false;
            self.woken = true;
            atomic_with_ghost!(
                &b.running => fetch_add_wrapping(1);
                ghost g => {
                    b.inst.borrow().running_room(t, &g, &st);
                    out = b.inst.borrow().send_sleeping(t, &mut g, st);
                }
            );
        } else {
            proof {
                out = b.inst.borrow().send_awake(t, st);
            }
        }
        proof {
            self.tok = Tracked(Some(out));
        }
        ring
    }

    /// worker `h`が持つjoinの仕事の終わり`notice` (`Joined`) を、仕事を出したこのworkerの受け箱に積む。`send`と同じく、
    /// 眠った形なら`woken`を立て、形を終えて`running`に数える。`h`はもう何も持たない。`h`がこのworkerの仕事を持たなければ
    /// 誤用で、`None`である (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    pub fn send_joined(&mut self, h: usize, notice: N) -> Option<Ring>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let t = self.k;
        let (v, Tracked(g)) = self.board.pick(h);
        if matches!(v, At::Out) {
            return None;
        }
        let sr = match self.board.owner(h, Tracked(&g)) {
            Some((o, sr)) if o as usize == t => sr,
            _ => {
                self.board.place(h, v, Tracked(g));
                return None;
            },
        };
        let ring = self.ring();
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (th, p) = g.tracked_unwrap();
        let tracked (pa, ph, po) = p;
        let tracked mut po = po;
        let tracked st = self.tok.borrow_mut().tracked_take();
        proof {
            b.inst.borrow().lent_has(h as nat, t as nat, sr, &st, &ph);
        }
        self.lent.take(sr);
        b.seats[h].owner.write(Tracked(&mut po), None);
        self.inbox.push(notice);
        self.joined.push(Some(sr));
        let tracked mut out;
        let tracked mut ph2;
        if self.sleeping {
            self.sleeping = false;
            self.woken = true;
            atomic_with_ghost!(
                &b.running => fetch_add_wrapping(1);
                ghost rg => {
                    b.inst.borrow().running_room(t as nat, &rg, &st);
                    let tracked (Tracked(s2), Tracked(d2)) = b.inst.borrow().send_joined_sleeping(
                        h as nat,
                        t as nat,
                        sr,
                        &mut rg,
                        st,
                        ph,
                    );
                    out = s2;
                    ph2 = d2;
                }
            );
        } else {
            proof {
                let tracked (Tracked(s2), Tracked(d2)) = b.inst.borrow().send_joined_awake(
                    h as nat,
                    t as nat,
                    sr,
                    st,
                    ph,
                );
                out = s2;
                ph2 = d2;
            }
        }
        proof {
            self.tok = Tracked(Some(out));
        }
        b.place(h, v, Tracked(Some((th, (pa, ph2, po)))));
        Some(ring)
    }

    /// ループがほかの一覧から取るか空きの手順に入る前に、`Work`から`Roam`に移る。自分の一覧にjoinの仕事があるか、その
    /// 仕事を持つworkerがいるか、自分がほかのworkerの仕事を持てば、項がforkをjoinせずに戻ったので誤用で、偽である
    /// (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    pub fn roam(&mut self) -> bool
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let k = self.k;
        let (v, Tracked(g)) = self.board.pick(k);
        match v {
            At::Work => {},
            At::Out => {
                return false;
            },
            other => {
                self.board.place(k, other, Tracked(g));
                return false;
            },
        }
        if self.open.join_count() != 0 || !self.lent.is_empty() || self.board.owner(
            k,
            Tracked(&g),
        ).is_some() {
            self.board.place(k, v, Tracked(g));
            return false;
        }
        proof {
            use_type_invariant(&*self.board);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked t2;
        proof {
            t2 =
            self.board.inst.borrow().roam(k as nat, self.tok.borrow().tracked_borrow(), t, &p.1);
        }
        self.board.place(k, At::Roam, Tracked(Some((t2, p))));
        true
    }

    /// 受け箱の知らせを、届いた順にすべて取る。joinで待つworkerは受け箱を取らないので、待つ間の呼び出しは何も変えずに
    /// 断る (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    pub fn take_notices(&mut self) -> Option<Vec<N>>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.joining {
            return None;
        }
        let mut out = Vec::new();
        std::mem::swap(&mut self.inbox, &mut out);
        self.joined = Vec::new();
        proof {
            let tracked st = self.tok.borrow_mut().tracked_take();
            self.tok = Tracked(Some(self.board.inst.borrow().drain(self.k as nat, st)));
        }
        Some(out)
    }

    /// 眠った形にあるか。位置を変えない読みで、driverを持たないメインのworkerの待ちだけが、これが偽になるまで欄の条件
    /// 変数で待つ。眠りを終えるのはその後の`rise`である。
    pub fn sleeps(&self) -> (r: bool)
        requires
            self.wf(),
        ensures
            r == self.sleep_mark(),
    {
        self.sleeping
    }

    /// 機械の欄`k`のトークンが持つ、眠った形の印。
    pub closed spec fn sleep_mark(&self) -> bool {
        self.tok@->0.value().sleeping
    }

    /// 受け箱の知らせ。届いた順である。
    pub fn notices(&self) -> &[N] {
        self.inbox.as_slice()
    }

    /// `wait_join`で通し番号`serial`の仕事を待ち始める (`Waiting`)。眠った形のworkerとループを出たworkerは項を動かして
    /// いないので、誤用である。待つのはほかのworkerが持つ仕事だけなので、その仕事をほかのworkerが持たなければ誤用で
    /// ある。欄が終わっていれば、待たずに`Ended`と答える。終わった欄を後で起こす者はいないからである
    /// (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    pub fn join_begin(&mut self, serial: u64) -> Join
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.sleeping || self.left || !self.lent.has(serial) {
            return Join::Misuse;
        }
        if self.ended {
            return Join::Ended;
        }
        self.joining = true;
        self.want = serial;
        proof {
            let tracked st = self.tok.borrow_mut().tracked_take();
            self.tok = Tracked(
                Some(self.board.inst.borrow().join_begin(self.k as nat, serial, st)),
            );
        }
        Join::Waiting
    }

    /// `wait_join`の待ちを止まりで出る。
    pub fn join_stop(&mut self)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        self.joining = false;
        proof {
            let tracked st = self.tok.borrow_mut().tracked_take();
            self.tok = Tracked(Some(self.board.inst.borrow().join_stop(self.k as nat, st)));
        }
    }

    /// `wait_join`の待ちを、受け箱の`at`番目の知らせを取って出る。`None`: そこに通し番号`serial`の仕事の`Joined`の
    /// 知らせはない。
    pub fn join_take(&mut self, at: usize, serial: u64) -> Option<N>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if at >= self.inbox.len() {
            return None;
        }
        match self.joined[at] {
            Some(sr) if sr == serial => {},
            _ => {
                return None;
            },
        }
        self.joining = false;
        let n = self.inbox.remove(at);
        self.joined.remove(at);
        proof {
            let tracked st = self.tok.borrow_mut().tracked_take();
            self.tok = Tracked(
                Some(self.board.inst.borrow().join_take(self.k as nat, at as nat, serial, st)),
            );
        }
        Some(n)
    }

    /// 開いた一覧の仕事の数。
    pub fn open_len(&self) -> u64
        requires
            self.wf(),
    {
        self.open.len()
    }

    /// 自分の一覧の最も新しいjoinの仕事の通し番号。
    pub fn newest_join(&self) -> Option<u64>
        requires
            self.wf(),
    {
        self.open.newest_join()
    }

    /// joinが自分の仕事 (通し番号`serial`) を取る。
    #[inline]
    pub fn take_own(&mut self, serial: u64) -> Option<J>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let r = self.open.take_own(serial);
        if r.is_some() {
            self.took(Ghost(true));
        }
        r
    }

    /// ループの`Detached`: 自分の一覧の最も古いセルの仕事を取る。
    pub fn take_detached(&mut self) -> Option<J>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let r = self.open.take_detached();
        if r.is_some() {
            self.took(Ghost(false));
        }
        r
    }

    /// worker `k`の走査がこの欄を訪れ、最も古い仕事を取る。空きの手順の`Scan`では、走査はほかの欄を最初に訪れた欄から
    /// 番号の巡る順に訪れ、仕事を取った訪問が走査を終える。ループの`Foreign`は`Roam`から訪れ、取ったら`Work`に戻る。
    /// joinの仕事を取ったworkerはそれを持つworkerになり、何かを持つworkerは取れない (docs/spec/scheduler.mdの「`par`の
    /// forkとjoin」)。
    pub fn scan_visit(&mut self, k: usize) -> Visit<J>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let j = self.k;
        if k == j {
            return Visit::Misuse;
        }
        let (v, Tracked(g)) = self.board.pick(k);
        match v {
            At::Roam => self.foreign_visit(k, Tracked(g)),
            At::Idle { at, e: idle::Effect::Scan, sub } => self.scan_step(k, at, sub, Tracked(g)),
            At::Out => Visit::Misuse,
            _ => {
                self.board.place(k, v, Tracked(g));
                Visit::Misuse
            },
        }
    }

    /// ループの`Foreign`の訪問: `Roam`のworker `k`がこの欄の最も古い仕事を取る。
    fn foreign_visit(&mut self, k: usize, Tracked(g): Tracked<Grip>) -> Visit<J>
        requires
            old(self).wf(),
            k != old(self).k,
            old(self).board.grips(k as nat, At::Roam, g),
        ensures
            final(self).wf(),
    {
        let j = self.k;
        if self.board.owner(k, Tracked(&g)).is_some() {
            self.board.place(k, At::Roam, Tracked(g));
            return Visit::Misuse;
        }
        let (serial, join) = match self.open.oldest() {
            Some(x) => x,
            None => {
                self.board.place(k, At::Roam, Tracked(g));
                return Visit::Empty;
            },
        };
        // 一覧の通し番号は重ならないので、持たれた仕事の番号と同じものはない。カーネルはそれを確かめてから取る
        if join && self.lent.has(serial) {
            self.board.place(k, At::Roam, Tracked(g));
            return Visit::Misuse;
        }
        let job = match self.open.take_oldest() {
            Some((_, job)) => job,
            None => {
                self.board.place(k, At::Roam, Tracked(g));
                return Visit::Misuse;
            },
        };
        let len = self.open.len();
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked (pa, ph, po) = p;
        let tracked mut po = po;
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut st2;
        let tracked mut t2;
        let tracked mut ph2;
        if join {
            self.lent.add(serial);
            b.seats[k].owner.write(Tracked(&mut po), Some((j as u32, serial)));
            atomic_with_ghost!(
                &b.seats[j].listed => store(len);
                ghost l => {
                    let tracked (Tracked(l2), Tracked(s2), Tracked(h2), Tracked(d2)) =
                        b.inst.borrow().foreign_join(k as nat, j as nat, serial, l, st, t, ph);
                    l = l2;
                    st2 = s2;
                    t2 = h2;
                    ph2 = d2;
                }
            );
        } else {
            atomic_with_ghost!(
                &b.seats[j].listed => store(len);
                ghost l => {
                    let tracked (Tracked(l2), Tracked(s2), Tracked(h2)) = b.inst.borrow().foreign(
                        k as nat,
                        j as nat,
                        l,
                        st,
                        t,
                    );
                    l = l2;
                    st2 = s2;
                    t2 = h2;
                    ph2 = ph;
                }
            );
        }
        proof {
            self.tok = Tracked(Some(st2));
        }
        b.place(k, At::Work, Tracked(Some((t2, (pa, ph2, po)))));
        Visit::Took { serial, job, next: idle::Effect::Work }
    }

    /// 空きの手順の`Scan`の訪問: 走査の位置`at`、`sub`のworker `k`が、巡る順で次の欄がこの欄なら、その最も古い仕事を
    /// 取る。
    fn scan_step(&mut self, k: usize, at: idle::At, sub: Sub, Tracked(g): Tracked<Grip>) -> Visit<J>
        requires
            old(self).wf(),
            k != old(self).k,
            old(self).board.grips(k as nat, At::Idle { at, e: idle::Effect::Scan, sub }, g),
        ensures
            final(self).wf(),
    {
        let j = self.k;
        let v = At::Idle { at, e: idle::Effect::Scan, sub };
        let pc = self.board.idle_pc(k, at);
        let (start, done) = match sub {
            Sub::None => (j, 0usize),
            Sub::Scan { start, done } => (start as usize, done as usize),
            Sub::To(_) => {
                self.board.place(k, v, Tracked(g));
                return Visit::Misuse;
            },
        };
        let due = match self.board.scan_slot(k, start, done) {
            Some(x) => x == j,
            None => false,
        };
        if !due || start > u32::MAX as usize || done >= u32::MAX as usize || self.board.owner(
            k,
            Tracked(&g),
        ).is_some() {
            self.board.place(k, v, Tracked(g));
            return Visit::Misuse;
        }
        let (serial, join) = match self.open.oldest() {
            Some(x) => x,
            None => {
                let b: &Board = &self.board;
                proof {
                    use_type_invariant(b);
                }
                let tracked (t, p) = g.tracked_unwrap();
                let tracked t2;
                let sub = Sub::Scan { start: start as u32, done: (done + 1) as u32 };
                proof {
                    t2 =
                    b.inst.borrow().scan_miss(
                        k as nat,
                        j as nat,
                        self.tok.borrow().tracked_borrow(),
                        t,
                    );
                }
                b.place(
                    k,
                    At::Idle { at: pc.at, e: idle::Effect::Scan, sub },
                    Tracked(Some((t2, p))),
                );
                return Visit::Empty;
            },
        };
        // 一覧の通し番号は重ならないので、持たれた仕事の番号と同じものはない。カーネルはそれを確かめてから取る
        if join && self.lent.has(serial) {
            self.board.place(k, v, Tracked(g));
            return Visit::Misuse;
        }
        let job = match self.open.take_oldest() {
            Some((_, job)) => job,
            None => {
                self.board.place(k, v, Tracked(g));
                return Visit::Misuse;
            },
        };
        if join {
            self.scan_lend(k, at, Ghost(sub), serial, job, Tracked(g))
        } else {
            self.scan_cell(k, at, Ghost(sub), serial, job, Tracked(g))
        }
    }

    /// `scan_step`の訪問がセルの仕事を取ったあと。仕事は開いた一覧から取ってある。検証の費用を抑えるため、`scan_step`
    /// から分けた。
    fn scan_cell(
        &mut self,
        k: usize,
        at: idle::At,
        Ghost(sub): Ghost<Sub>,
        serial: u64,
        job: J,
        Tracked(g): Tracked<Grip>,
    ) -> Visit<J>
        requires
            old(self).wf_at(old(self).open_count() + 1, old(self).open.joins().len()),
            k != old(self).k,
            old(self).board.grips(k as nat, At::Idle { at, e: idle::Effect::Scan, sub }, g),
            sub is None || sub is Scan,
            crate::proto::visits(
                old(self).board.n as nat,
                k as nat,
                crate::proto::scan_start(Board::held(g), old(self).k as nat),
                crate::proto::scan_done(Board::held(g)),
                old(self).k as nat,
            ),
        ensures
            final(self).wf(),
    {
        let j = self.k;
        let len = self.open.len();
        let pc = self.board.idle_pc(k, at);
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut st2;
        let tracked mut t2;
        atomic_with_ghost!(
            &b.seats[j].listed => store(len);
            ghost l => {
                let tracked (Tracked(l2), Tracked(s2), Tracked(h2)) =
                    b.inst.borrow().scan_take(k as nat, j as nat, l, st, t);
                l = l2;
                st2 = s2;
                t2 = h2;
            }
        );
        proof {
            self.tok = Tracked(Some(st2));
        }
        let s = idle::Seen { took: true, ..idle::none() };
        let r = idle::step(pc, s);
        proof {
            crate::proto::ipair_step(pc, s);
        }
        b.settle(k, r, Sub::None, Tracked(Some((t2, p))));
        Visit::Took { serial, job, next: r.1 }
    }

    /// `scan_step`の訪問がjoinの仕事を取ったあと: worker `k`はその仕事を持つworkerになる。仕事は開いた一覧から取って
    /// ある。検証の費用を抑えるため、`scan_step`から分けた。
    fn scan_lend(
        &mut self,
        k: usize,
        at: idle::At,
        Ghost(sub): Ghost<Sub>,
        serial: u64,
        job: J,
        Tracked(g): Tracked<Grip>,
    ) -> Visit<J>
        requires
            old(self).wf_at(old(self).open_count() + 1, old(self).open.joins().len() + 1),
            k != old(self).k,
            old(self).board.grips(k as nat, At::Idle { at, e: idle::Effect::Scan, sub }, g),
            Board::holder(g) is None,
            !old(self).lent.set().contains(serial),
            sub is None || sub is Scan,
            crate::proto::visits(
                old(self).board.n as nat,
                k as nat,
                crate::proto::scan_start(Board::held(g), old(self).k as nat),
                crate::proto::scan_done(Board::held(g)),
                old(self).k as nat,
            ),
        ensures
            final(self).wf(),
    {
        let j = self.k;
        let len = self.open.len();
        let pc = self.board.idle_pc(k, at);
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked (pa, ph, po) = p;
        let tracked mut po = po;
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut st2;
        let tracked mut t2;
        let tracked mut ph2;
        self.lent.add(serial);
        b.seats[k].owner.write(Tracked(&mut po), Some((j as u32, serial)));
        atomic_with_ghost!(
            &b.seats[j].listed => store(len);
            ghost l => {
                let tracked (Tracked(l2), Tracked(s2), Tracked(h2), Tracked(d2)) =
                    b.inst.borrow().scan_take_join(k as nat, j as nat, serial, l, st, t, ph);
                l = l2;
                st2 = s2;
                t2 = h2;
                ph2 = d2;
            }
        );
        proof {
            self.tok = Tracked(Some(st2));
        }
        let s = idle::Seen { took: true, ..idle::none() };
        let r = idle::step(pc, s);
        proof {
            crate::proto::ipair_step(pc, s);
        }
        b.settle(k, r, Sub::None, Tracked(Some((t2, (pa, ph2, po)))));
        Visit::Took { serial, job, next: r.1 }
    }

    /// 欄の持ち主の`Push`: 項の中から`job`を出す (`join`ならjoinの仕事、そうでなければセルの仕事)。1つの区間で仕事を積んで
    /// `listed`を書き、眠ったworkerがいて探すworkerがいないかを1回の読みで読む。出すことの入口`Publish`の最初の効果で、
    /// `Work`からだけ行う。
    #[inline]
    pub fn publish(&mut self, job: J, join: bool) -> Published
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let k = self.k;
        let (v, Tracked(g)) = self.board.pick(k);
        match v {
            At::Work => {},
            At::Out => {
                return Published::Misuse;
            },
            other => {
                self.board.place(k, other, Tracked(g));
                return Published::Misuse;
            },
        }
        proof {
            use_type_invariant(&*self.board);
        }
        let (pc, e) = idle::step(self.board.idle_pc(k, idle::At::Publish), idle::none());
        if !matches!(e, idle::Effect::Push) {
            self.board.place(k, v, Tracked(g));
            return Published::Misuse;
        }
        let pushed = self.open.push(job, join);
        let serial = match pushed {
            Some(serial) => serial,
            None => {
                // 何も積まなかったので、`listed`も位置も変わらない
                self.board.place(k, v, Tracked(g));
                return Published::Full;
            },
        };
        let len = self.open.len();
        let b: &Board = &self.board;
        let tracked (t, p) = g.tracked_unwrap();
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut st2;
        let tracked mut t2;
        atomic_with_ghost!(
            &b.seats[k].listed => store(len);
            ghost l => {
                let tracked (Tracked(l2), Tracked(s2), Tracked(h2)) = b.inst.borrow().push(k as nat, join, l, st, t);
                l = l2;
                st2 = s2;
                t2 = h2;
            }
        );
        proof {
            self.tok = Tracked(Some(st2));
        }
        let tracked mut t3;
        let waiting =
            atomic_with_ghost!(
            &b.waiting => load();
            returning w;
            ghost wg => {
                b.inst.borrow().waiting_room(&wg);
                crate::proto::decode(w as nat, wg.value().sleepers, wg.value().searching);
                t3 = b.inst.borrow().probe(k as nat, &wg, t2);
            }
        );
        // 欄はもう変わらないので、`wf`をここで示す。`idle::step`と`settle`の事実が加わった後で示すと、解く側が
        // それらの間を探して、検証の費用が数倍になる
        proof {
            assert(self.wf());
        }
        let probe = waiting >= SLEEPER && waiting % SLEEPER == 0;
        let s = idle::Seen { probe, ..idle::none() };
        let r = idle::step(pc, s);
        proof {
            crate::proto::ipair_step(pc, s);
        }
        b.settle(k, r, Sub::None, Tracked(Some((t3, p))));
        Published::Pushed { serial, next: r.1 }
    }

    /// `Park`。受け箱、`woken`、止まり (`stopping`) を読み直す。どれかがあれば`woken`を下ろして答える。取る側 (メインの
    /// workerでないworker) は自分の一覧に仕事があれば眠らない。どれも静かなら眠った形になり、`running`から抜ける。worker
    /// 0のほかのworkerは、`running`を減らす前に`owed`を上げ、減らしても0にならなかったら下げ直す。`Own`は`running`、次に
    /// `owed`を読むので、減らした後に上げると、どちらも0でworker 0がまだ起こされていない瞬間が残るからである
    /// (docs/spec/scheduler.mdの「眠りと起こし」)。メインのworkerは入口`MainPark`から`Work`で入り、ほかのworkerは空きの
    /// 手順の中から入る。joinを待つworkerは項の中にいるので、誤用である。
    pub fn park(&mut self, stopping: bool) -> Parked
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let k = self.k;
        let main = k != 0 && k == self.board.main();
        let entry = if main {
            Some(idle::At::MainPark)
        } else {
            None
        };
        // 終わった欄は眠った形にならない。後で起こす者はいないからである
        let stopping = stopping || self.ended;
        let (v, x, Tracked(g)) = self.board.take_idle(k, entry, idle::Effect::Park);
        let pc = match x {
            Some((pc, _)) => pc,
            None => {
                return Parked::Misuse;
            },
        };
        // worker 0の眠った形は判定で、それは`Parked`の後にだけ来る
        if self.joining || (k == 0 && !matches!(pc.at, idle::At::Parked)) {
            self.board.place(k, v, Tracked(g));
            return Parked::Misuse;
        }
        if !self.woken && self.inbox.is_empty() && !stopping && !main && self.open.len() != 0 {
            self.board.place(k, v, Tracked(g));
            return Parked::Listed;
        }
        if self.board.owner(k, Tracked(&g)).is_some() {
            self.board.place(k, v, Tracked(g));
            return Parked::Holding;
        }
        let ghost gk = k as nat;
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked st = self.tok.borrow_mut().tracked_take();
        if self.woken || !self.inbox.is_empty() || stopping {
            self.woken = false;
            let s = idle::Seen { quiet: false, ..idle::none() };
            let r = idle::step(pc, s);
            let tracked t2;
            proof {
                let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().park_refuse(gk, st, t);
                self.tok = Tracked(Some(s2));
                t2 = h2;
                crate::proto::ipair_step(pc, s);
            }
            b.settle(k, r, Sub::None, Tracked(Some((t2, p))));
            return Parked::Awake { other: !self.inbox.is_empty() || stopping, next: r.1 };
        }
        self.sleeping = true;
        if k == 0 {
            let tracked mut st2;
            let tracked mut t2;
            let before =
                atomic_with_ghost!(
                &b.running => fetch_sub_wrapping(1);
                ghost rg => {
                    let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().park_zero(&mut rg, st, t, &p.1);
                    st2 = s2;
                    t2 = h2;
                }
            );
            proof {
                self.tok = Tracked(Some(st2));
            }
            let zero = before == 1;
            let s = idle::Seen { quiet: true, zero, ..idle::none() };
            let r = idle::step(pc, s);
            proof {
                crate::proto::ipair_step(pc, s);
            }
            b.settle(k, r, Sub::None, Tracked(Some((t2, p))));
            return if zero {
                Parked::Zero { next: r.1 }
            } else {
                Parked::Slept { next: r.1 }
            };
        }
        let tracked mut st2;
        let tracked mut t2;
        atomic_with_ghost!(
            &b.owed => fetch_add_wrapping(1);
            ghost og => {
                b.inst.borrow().owed_room(gk, &og, &t);
                let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().park_begin(gk, &mut og, st, t, &p.1);
                st2 = s2;
                t2 = h2;
            }
        );
        proof {
            self.tok = Tracked(Some(st2));
        }
        let tracked mut t3;
        let before =
            atomic_with_ghost!(
            &b.running => fetch_sub_wrapping(1);
            ghost rg => {
                t3 = b.inst.borrow().park_dec(gk, &mut rg, t2);
            }
        );
        if before == 1 {
            let s = idle::Seen { quiet: true, zero: true, ..idle::none() };
            let r = idle::step(pc, s);
            proof {
                crate::proto::ipair_step(pc, s);
            }
            b.settle(k, r, Sub::None, Tracked(Some((t3, p))));
            return Parked::Zero { next: r.1 };
        }
        let tracked mut t4;
        atomic_with_ghost!(
            &b.owed => fetch_sub_wrapping(1);
            ghost og => {
                t4 = b.inst.borrow().park_undo(gk, &mut og, t3);
            }
        );
        let s = idle::Seen { quiet: true, zero: false, ..idle::none() };
        let r = idle::step(pc, s);
        proof {
            crate::proto::ipair_step(pc, s);
        }
        b.settle(k, r, Sub::None, Tracked(Some((t4, p))));
        Parked::Slept { next: r.1 }
    }

    /// worker `k`の`WakeZero`。worker 0の欄で、`wake`と同じくworker 0を起こし、それから`owed`を下げる。答えは鳴らすもの
    /// と次の効果で、`None`は誤用である。
    #[must_use]
    pub fn wake_zero(&mut self, k: usize) -> Option<(Ring, idle::Effect)>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return None;
        }
        let (_, x, Tracked(g)) = self.board.take_idle(k, None, idle::Effect::WakeZero);
        let pc = match x {
            Some((pc, _)) => pc,
            None => {
                return None;
            },
        };
        let ring = self.rouse();
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked mut t2;
        atomic_with_ghost!(
            &b.owed => fetch_sub_wrapping(1);
            ghost og => {
                t2 = b.inst.borrow().wake_zero_lower(k as nat, &mut og, self.tok.borrow().tracked_borrow(), t);
            }
        );
        let r = idle::step(pc, idle::none());
        proof {
            crate::proto::ipair_step(pc, idle::unread());
        }
        b.settle(k, r, Sub::None, Tracked(Some((t2, p))));
        Some((ring, r.1))
    }

    /// worker 0のほかのworkerの眠りの出口。眠った形が終わっていれば`woken`を下ろす。仮想の時計では、workerは次に時計の
    /// 門を通る。`stopping`は止まりがあるかである。
    pub fn sleep_exit(&mut self, stopping: bool) -> Exit
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let k = self.k;
        if k == 0 {
            return Exit::Misuse;
        }
        let (v, x, Tracked(g)) = self.board.take_idle(k, None, idle::Effect::Sleep);
        let pc = match x {
            Some((pc, _)) => pc,
            None => {
                return Exit::Misuse;
            },
        };
        if !matches!(pc.at, idle::At::Slept) {
            self.board.place(k, v, Tracked(g));
            return Exit::Misuse;
        }
        if self.sleeping {
            self.board.place(k, v, Tracked(g));
            return Exit::Asleep;
        }
        self.woken = false;
        let r = idle::step(pc, idle::none());
        let tracked (t, p) = g.tracked_unwrap();
        let tracked t2;
        proof {
            let tracked st = self.tok.borrow_mut().tracked_take();
            let tracked (Tracked(s2), Tracked(h2)) = self.board.inst.borrow().sleep_exit(
                k as nat,
                st,
                t,
            );
            self.tok = Tracked(Some(s2));
            t2 = h2;
            crate::proto::ipair_step(pc, idle::unread());
        }
        self.board.settle(k, r, Sub::None, Tracked(Some((t2, p))));
        Exit::Woke { other: !self.inbox.is_empty() || stopping, next: r.1 }
    }

    /// driverの待ちが戻った後の区間。まだ眠った形なら、待ちは自分で戻ったので、形を終えて`running`に数える。`woken`を
    /// 下ろし、待ちが自分で戻ったか、受け箱に知らせがあるか、止まり (`stopping`) があるかを答える。worker 0のほかの
    /// workerでは眠りの出口で、次の効果を答える。そのworkerがdriverの中で眠るのは本物の時計だけなので、仮想の時計では
    /// 誤用である (docs/spec/scheduler.mdの「眠りと起こし」)。worker 0では判定の`WaitUntil`か`Advance`の待ちの後で、
    /// 位置は変わらず、次の効果はまだ`Sleep`である。
    pub fn woke(&mut self, stopping: bool) -> Exit
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let k = self.k;
        let (v, Tracked(g)) = self.board.pick(k);
        let next = match v {
            At::Idle { at: idle::At::Slept, e: idle::Effect::Sleep, .. } if k != 0
                && !self.board.virt() => idle::step(
                self.board.idle_pc(k, idle::At::Slept),
                idle::none(),
            ),
            At::Verdict { e: verdict::Effect::WaitUntil, .. } if k == 0 => (
                self.board.idle_pc(0, idle::At::Slept),
                idle::Effect::Sleep,
            ),
            At::Verdict { e: verdict::Effect::Advance, .. } if k == 0 => (
                self.board.idle_pc(0, idle::At::Slept),
                idle::Effect::Sleep,
            ),
            At::Out => {
                return Exit::Misuse;
            },
            _ => {
                self.board.place(k, v, Tracked(g));
                return Exit::Misuse;
            },
        };
        let ghost gk = k as nat;
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
            crate::proto::ipair_step(
                idle::Pc { at: idle::At::Slept, worker_0: k == 0, virtual_clock: b.virt },
                idle::unread(),
            );
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut st2;
        let tracked mut t2;
        let by_itself = self.sleeping;
        if by_itself {
            self.sleeping = false;
            atomic_with_ghost!(
                &b.running => fetch_add_wrapping(1);
                ghost rg => {
                    b.inst.borrow().running_room(gk, &rg, &st);
                    if k == 0 {
                        st2 = b.inst.borrow().zero_woke_sleeping(&mut rg, st, &t);
                        t2 = t;
                    } else {
                        let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().self_wake(gk, &mut rg, st, t);
                        st2 = s2;
                        t2 = h2;
                    }
                }
            );
        } else {
            proof {
                if k == 0 {
                    st2 = b.inst.borrow().zero_woke_awake(st, &t);
                    t2 = t;
                } else {
                    let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().sleep_exit(gk, st, t);
                    st2 = s2;
                    t2 = h2;
                }
            }
        }
        self.woken = false;
        proof {
            self.tok = Tracked(Some(st2));
        }
        if k == 0 {
            b.place(k, v, Tracked(Some((t2, p))));
        } else {
            b.settle(k, next, Sub::None, Tracked(Some((t2, p))));
        }
        Exit::Woke { other: by_itself || !self.inbox.is_empty() || stopping, next: next.1 }
    }

    /// 判定の条件変数の待ち (`Wait`と、driverのない`WaitUntil`) の出口。worker 0の欄で、眠った形が終わっていれば次の効果
    /// を答える。
    pub fn rest(&mut self) -> Rest
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return Rest::Misuse;
        }
        let (v, x, Tracked(g)) = self.board.take_verdict();
        let pc = match x {
            Some((pc, verdict::Effect::Wait, Mark::None)) => pc,
            Some((pc, verdict::Effect::WaitUntil, Mark::None)) => pc,
            Some(_) => {
                self.board.place(0, v, Tracked(g));
                return Rest::Misuse;
            },
            None => {
                return Rest::Misuse;
            },
        };
        if self.sleeping {
            self.board.place(0, v, Tracked(g));
            return Rest::Asleep;
        }
        let r = verdict::step(pc, verdict::none());
        let tracked (t, p) = g.tracked_unwrap();
        let tracked t2;
        proof {
            t2 = self.board.inst.borrow().rest(self.tok.borrow().tracked_borrow(), t);
        }
        self.board.judged(r, Mark::None, Tracked(Some((t2, p))));
        Rest::Woke(r.1)
    }

    /// メインのworkerが、`Park`が戻った後か`Pending::run`を呼んだ後に、眠りが終わったかを読む。何かが起こしたか、受け箱
    /// に知らせがあるか、`ready` (ループにすることがあるか止まりの途中) なら、眠った形にまだあれば形を終えて`running`に
    /// 数え、`woken`を下ろし、次の効果を答える。仮想の時計では次に時計の門を通る。もう眠りを終えたメインのworker (位置
    /// `Work`) には、何も変えずに`Awake`と答える。シェルは眠りの写しを持たず、`Park`の中からいつでもこれを呼ぶからである
    /// (docs/spec/scheduler.mdの「メインのworkerの待ち」)。ほかの位置からの呼び出しは誤用である。
    pub fn rise(&mut self, ready: bool) -> Rise
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let k = self.k;
        if k == 0 || k != self.board.main() {
            return Rise::Misuse;
        }
        let (v, x, Tracked(g)) = self.board.take_idle(k, None, idle::Effect::Sleep);
        let pc = match x {
            Some((pc, _)) => pc,
            // `take_idle`は位置を戻した
            None => {
                if matches!(v, At::Work) {
                    return Rise::Awake;
                }
                return Rise::Misuse;
            },
        };
        if !matches!(pc.at, idle::At::MainSlept) {
            self.board.place(k, v, Tracked(g));
            return Rise::Misuse;
        }
        let asleep = self.sleeping;
        if asleep && !self.woken && self.inbox.is_empty() && !ready {
            self.board.place(k, v, Tracked(g));
            return Rise::Asleep;
        }
        let ghost gk = k as nat;
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut st2;
        let tracked mut t2;
        if asleep {
            self.sleeping = false;
            atomic_with_ghost!(
                &b.running => fetch_add_wrapping(1);
                ghost rg => {
                    b.inst.borrow().running_room(gk, &rg, &st);
                    let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().rise_self(gk, &mut rg, st, t);
                    st2 = s2;
                    t2 = h2;
                }
            );
        } else {
            proof {
                let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().sleep_exit(gk, st, t);
                st2 = s2;
                t2 = h2;
            }
        }
        self.woken = false;
        proof {
            self.tok = Tracked(Some(st2));
        }
        let r = idle::step(pc, idle::none());
        proof {
            crate::proto::ipair_step(pc, idle::unread());
        }
        b.settle(k, r, Sub::None, Tracked(Some((t2, p))));
        Rise::Rose(r.1)
    }

    /// 時計の門。worker 0の欄で、眠りを終えたworker `k`は、worker 0が時計を持たない間だけ進む。
    pub fn pass(&mut self, k: usize) -> Gate
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 || k == 0 {
            return Gate::Misuse;
        }
        let (v, x, Tracked(g)) = self.board.take_idle(k, None, idle::Effect::Gate);
        let pc = match x {
            Some((pc, _)) => pc,
            None => {
                return Gate::Misuse;
            },
        };
        if self.advancing {
            self.board.place(k, v, Tracked(g));
            return Gate::Held;
        }
        let r = idle::step(pc, idle::none());
        let tracked (t, p) = g.tracked_unwrap();
        let tracked t2;
        proof {
            t2 = self.board.inst.borrow().pass(k as nat, self.tok.borrow().tracked_borrow(), t);
            crate::proto::ipair_step(pc, idle::unread());
        }
        self.board.settle(k, r, Sub::None, Tracked(Some((t2, p))));
        Gate::Passed(r.1)
    }

    /// 判定の`Own`の1つ目の呼び出し。worker 0の欄で、`running`、`owed`、`holds`をこの順に読み、次に欄の受け箱と
    /// `woken`を読んで覚える。`None`は誤用である。
    pub fn own_counts(&mut self) -> Option<Own>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return None;
        }
        let (x, Tracked(g)) = self.board.take_effect(verdict::Effect::Own);
        let pc = match x {
            Some(pc) => pc,
            None => {
                return None;
            },
        };
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked mut t2;
        let running =
            atomic_with_ghost!(
            &b.running => load();
            ghost rg => {
                t2 = b.inst.borrow().own_running(&rg, t);
            }
        );
        let tracked mut t3;
        let owed =
            atomic_with_ghost!(
            &b.owed => load();
            ghost og => {
                t3 = b.inst.borrow().own_owed(&og, t2);
            }
        );
        let tracked mut t4;
        let holds =
            atomic_with_ghost!(
            &b.holds => load();
            ghost hg => {
                t4 = b.inst.borrow().own_holds(&hg, t3);
            }
        );
        let tracked t5;
        proof {
            t5 = b.inst.borrow().own_slot(self.tok.borrow().tracked_borrow(), t4);
        }
        let own = Own {
            inbox: !self.inbox.is_empty(),
            woken: self.woken,
            others_running: running != 0,
            owed: owed != 0,
            holds,
        };
        b.judged((pc, verdict::Effect::Own), Mark::Counted(own), Tracked(Some((t5, p))));
        Some(own)
    }

    /// 判定の`Own`の2つ目の呼び出し。同じ区間で、シェルが読んだmail、`NOTICE`、止まりを受け取り、1つ目の呼び出しが
    /// 読んだものと合わせて判定の次の効果を決める。`None`は誤用である。
    pub fn own_facts(&mut self, mail: bool, notice: bool, stop: bool) -> Option<verdict::Effect>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return None;
        }
        let (v, x, Tracked(g)) = self.board.take_verdict();
        let (pc, own) = match x {
            Some((pc, verdict::Effect::Own, Mark::Counted(own))) => (pc, own),
            Some(_) => {
                self.board.place(0, v, Tracked(g));
                return None;
            },
            None => {
                return None;
            },
        };
        let r = verdict::step(
            pc,
            verdict::Seen {
                inbox: own.inbox,
                woken: own.woken,
                others_running: own.others_running,
                mail,
                notice,
                stop,
                holds: own.holds,
                owed: own.owed,
                ..verdict::none()
            },
        );
        let tracked (t, p) = g.tracked_unwrap();
        let tracked t2;
        proof {
            let tracked s0 = self.tok.borrow().tracked_borrow();
            t2 = self.board.inst.borrow().own_facts(mail, notice, stop, s0, t);
        }
        self.board.judged(r, Mark::None, Tracked(Some((t2, p))));
        Some(r.1)
    }

    /// `Advance`の止め。worker 0の欄で`running`を読み、どのworkerも数えられていなければ`advancing`を立てる。
    /// `Some(false)`: どれかのworkerが数えられている。判定の次の効果が`Advance`でなければ`None` (誤用) で、本物の時計の
    /// runでもそうである。
    pub fn hold(&mut self) -> Option<bool>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 || !self.board.virt() {
            return None;
        }
        let (x, Tracked(g)) = self.board.take_effect(verdict::Effect::Advance);
        let pc = match x {
            Some(pc) => pc,
            None => {
                return None;
            },
        };
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut st2;
        let tracked mut t2;
        let running =
            atomic_with_ghost!(
            &b.running => load();
            ghost rg => {
                if rg.value() == 0 {
                    let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().hold(&rg, st, t);
                    st2 = s2;
                    t2 = h2;
                } else {
                    st2 = st;
                    t2 = t;
                }
            }
        );
        if running != 0 {
            proof {
                self.tok = Tracked(Some(st2));
            }
            b.judged((pc, verdict::Effect::Advance), Mark::None, Tracked(Some((t2, p))));
            return Some(false);
        }
        self.advancing = true;
        proof {
            self.tok = Tracked(Some(st2));
        }
        b.judged((pc, verdict::Effect::Advance), Mark::Holding, Tracked(Some((t2, p))));
        Some(true)
    }

    /// `hold`の止めを終え、`advancing`を下ろす。位置は同じ`Advance`である。真なら、シェルはこの欄の条件変数で門を待つ
    /// workerを鳴らす。止めていなければ何もしない。
    #[must_use]
    pub fn free(&mut self) -> bool
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return false;
        }
        let (v, x, Tracked(g)) = self.board.take_verdict();
        let pc = match x {
            Some((pc, verdict::Effect::Advance, Mark::Holding)) => pc,
            Some(_) => {
                self.board.place(0, v, Tracked(g));
                return false;
            },
            None => {
                return false;
            },
        };
        self.advancing = false;
        let tracked (t, p) = g.tracked_unwrap();
        let tracked t2;
        proof {
            let tracked st = self.tok.borrow_mut().tracked_take();
            let tracked (Tracked(s2), Tracked(h2)) = self.board.inst.borrow().free(st, t);
            self.tok = Tracked(Some(s2));
            t2 = h2;
        }
        self.board.judged((pc, verdict::Effect::Advance), Mark::None, Tracked(Some((t2, p))));
        true
    }

    /// 判定を終える効果 (`Restart`、`RootClosed`、`Stop`、`Deadlock`) のどれでも行う。worker 0がまだ眠った形なら形を終えて
    /// `running`に数え、`woken`を下ろす。答えはworker 0の空きの手順の次の効果 (`Delist`) で、`None`は誤用である。
    /// 止まりで終えた判定もこの後の空きの手順を行い、worker 0は`Work`からループを出る (docs/spec/scheduler.mdの「判定」)。
    pub fn end(&mut self) -> Option<idle::Effect>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return None;
        }
        let (v, x, Tracked(g)) = self.board.take_verdict();
        match x {
            Some((_, verdict::Effect::Restart, Mark::None)) => {},
            Some((_, verdict::Effect::RootClosed, Mark::None)) => {},
            Some((_, verdict::Effect::Stop, Mark::None)) => {},
            Some((_, verdict::Effect::Deadlock, Mark::None)) => {},
            Some(_) => {
                self.board.place(0, v, Tracked(g));
                return None;
            },
            None => {
                return None;
            },
        }
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut st2;
        let tracked mut t2;
        if self.sleeping {
            self.sleeping = false;
            atomic_with_ghost!(
                &b.running => fetch_add_wrapping(1);
                ghost rg => {
                    b.inst.borrow().running_room(0, &rg, &st);
                    let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().end_sleeping(&mut rg, st, t);
                    st2 = s2;
                    t2 = h2;
                }
            );
        } else {
            proof {
                let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().end_awake(st, t);
                st2 = s2;
                t2 = h2;
            }
        }
        self.woken = false;
        proof {
            self.tok = Tracked(Some(st2));
        }
        let pc = b.idle_pc(0, idle::At::Slept);
        let r = idle::step(pc, idle::none());
        proof {
            crate::proto::ipair_step(pc, idle::unread());
        }
        b.settle(0, r, Sub::None, Tracked(Some((t2, p))));
        Some(r.1)
    }

    /// `holds`を下ろす。立っていたなら、同じ区間でworker 0を起こす。worker 0の欄で呼び、`None`は誤用である。
    /// `Some((before, ring))`の`before`は前の値である。
    #[must_use]
    pub fn lower_holds(&mut self) -> Option<(bool, Ring)>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 {
            return None;
        }
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let before =
            atomic_with_ghost!(
            &b.holds => swap(false);
            ghost hg => {
                b.inst.borrow().lower_holds(&mut hg);
            }
        );
        if before {
            Some((true, self.rouse()))
        } else {
            Some((false, Ring::Quiet))
        }
    }

    /// この欄を終え、区間の後に鳴らすものを答える。誰が頼んでも、この欄のworkerの位置がどこでも同じで、断ることは
    /// ない。この欄より前の欄がみな終わっていれば、終えた欄の数をこの欄の分だけ進める。ループを出るworkerは、すべての
    /// 欄をこれで順に終えてから`leave`を呼ぶ (docs/spec/scheduler.mdの「眠りと起こし」)。
    pub fn close(&mut self) -> Ring
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let t = self.k;
        let ring = self.finish();
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let _ =
            atomic_with_ghost!(
            &b.end.swept => compare_exchange(t, t + 1);
            update prev -> next;
            returning ret;
            ghost g => {
                b.inst.borrow().sweep(t as nat, self.tok.borrow().tracked_borrow(), &mut g);
            }
        );
        ring
    }

    /// ループを出るworkerを、自分の欄で`running`から抜く。答えは`Leave`のとおりで、`Left`のほかは何も変えない。終えた
    /// 欄の数を毎回読むので、すべての欄を順に終えずに出ようとしたworkerは、位置がどこでも`Unswept`になる
    /// (docs/spec/scheduler.mdの「眠りと起こし」)。
    pub fn leave(&mut self) -> Leave
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let k = self.k;
        let (v, Tracked(g)) = self.board.pick(k);
        let work = match v {
            At::Out => {
                return Leave::Misuse;
            },
            At::Left => {
                self.board.place(k, v, Tracked(g));
                return Leave::Misuse;
            },
            At::Work => true,
            _ => false,
        };
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked mut t1 = t;
        let swept =
            atomic_with_ghost!(
            &b.end.swept => load();
            ghost sg => {
                if work && sg.value() == b.inst@.n() {
                    t1 = b.inst.borrow().swept_seen(k as nat, t1, &sg);
                }
            }
        );
        if swept != b.n {
            b.place(k, v, Tracked(Some((t1, p))));
            return Leave::Unswept;
        }
        if !work {
            b.place(k, v, Tracked(Some((t1, p))));
            return Leave::Stranded;
        }
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut st2;
        let tracked mut t2;
        self.left = true;
        atomic_with_ghost!(
            &b.running => fetch_sub_wrapping(1);
            ghost rg => {
                let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().leave(k as nat, &mut rg, st, t1);
                st2 = s2;
                t2 = h2;
            }
        );
        proof {
            self.tok = Tracked(Some(st2));
        }
        b.place(k, At::Left, Tracked(Some((t2, p))));
        Leave::Left
    }

    /// worker `k`の`Wake`。このworkerは`k`の`PassOn`が眠りの集合から取り出したもので、ここで起こす。答えは鳴らすものと
    /// 次の効果で、`None`は誤用である。
    #[must_use]
    pub fn carry_wake(&mut self, k: usize) -> Option<(Ring, idle::Effect)>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let (v, x, Tracked(g)) = self.board.take_idle(k, None, idle::Effect::Wake);
        let pc = match x {
            Some((pc, Sub::To(t))) => if t as usize == self.k {
                pc
            } else {
                self.board.place(k, v, Tracked(g));
                return None;
            },
            Some(_) => {
                self.board.place(k, v, Tracked(g));
                return None;
            },
            None => {
                return None;
            },
        };
        let ring = self.ring();
        let ghost gk = k as nat;
        let ghost to = self.k as nat;
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut st2;
        let tracked mut t2;
        if self.sleeping {
            self.sleeping = false;
            atomic_with_ghost!(
                &b.running => fetch_add_wrapping(1);
                ghost rg => {
                    b.inst.borrow().running_room(to, &rg, &st);
                    let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().carry_wake_sleeping(gk, to, &mut rg, st, t);
                    st2 = s2;
                    t2 = h2;
                }
            );
        } else {
            proof {
                let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().carry_wake_awake(
                    gk,
                    to,
                    st,
                    t,
                );
                st2 = s2;
                t2 = h2;
            }
        }
        self.woken = true;
        proof {
            self.tok = Tracked(Some(st2));
        }
        let r = idle::step(pc, idle::none());
        proof {
            crate::proto::ipair_step(pc, idle::unread());
        }
        b.settle(k, r, Sub::None, Tracked(Some((t2, p))));
        Some((ring, r.1))
    }
}

} // verus!
