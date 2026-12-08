//! workerの欄のうち、シェルのlockの下にあるもの: 受け箱、開いた一覧、眠った形の印 (docs/implementation/architecture.md
//! の「`eml_steps`の内部」)。

use std::sync::Arc;
use vstd::atomic_ghost::*;
#[allow(unused_imports)]
use vstd::prelude::*;

use crate::board::{At, Board, Mark, SLEEPER, Sub};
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
    inbox: Vec<N>,
    open: Open<J>,
    /// 機械の欄`k`のトークン。値はこの欄の眠った形の印、`woken`、`joining`、`advancing`、`left`、受け箱の長さ、開いた
    /// 一覧の長さである。
    #[allow(dead_code, reason = "検証だけが読む")]
    tok: Tracked<Option<proto::slots>>,
}

impl<N, J> Slot<N, J> {
    pub closed spec fn wf(&self) -> bool {
        self.wf_at(self.open_count())
    }

    /// 機械の欄のトークンが、`open`を引数の長さとするほかは、この欄に等しい。
    pub(crate) closed spec fn wf_at(&self, open: nat) -> bool {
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
            inbox: self.inbox@.len(),
            open,
        })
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
            inbox: Vec::new(),
            open: Open::new(),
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

    /// 持ち主が自分の一覧から仕事を1つ取った後、同じ区間で一覧の長さを`listed`に書く。
    #[inline(always)]
    fn took(&mut self)
        requires
            old(self).wf_at(old(self).open_count() + 1),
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
                let tracked (Tracked(l2), Tracked(s2)) = b.inst.borrow().take(k as nat, l, st);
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

    /// 受け箱の知らせを、届いた順にすべて取る。
    pub fn take_notices(&mut self) -> Vec<N>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let mut out = Vec::new();
        std::mem::swap(&mut self.inbox, &mut out);
        proof {
            let tracked st = self.tok.borrow_mut().tracked_take();
            self.tok = Tracked(Some(self.board.inst.borrow().drain(self.k as nat, st)));
        }
        out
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

    /// `wait_join`の待ちに入る。眠った形のworkerとループを出たworkerは項を動かしていないので、偽 (誤用) である。
    pub fn join_begin(&mut self) -> bool
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.sleeping || self.left {
            return false;
        }
        self.joining = true;
        proof {
            let tracked st = self.tok.borrow_mut().tracked_take();
            self.tok = Tracked(Some(self.board.inst.borrow().join_begin(self.k as nat, st)));
        }
        true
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

    /// `wait_join`の待ちを、受け箱の`at`番目の知らせを取って出る。`None`: そこに知らせはない。
    pub fn join_take(&mut self, at: usize) -> Option<N>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if at >= self.inbox.len() {
            return None;
        }
        self.joining = false;
        let n = self.inbox.remove(at);
        proof {
            let tracked st = self.tok.borrow_mut().tracked_take();
            self.tok = Tracked(Some(self.board.inst.borrow().join_take(self.k as nat, st)));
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
            self.took();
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
            self.took();
        }
        r
    }

    /// worker `k`の走査がこの欄を訪れ、最も古い仕事を取る。空きの手順の`Scan`では、走査はほかの欄を最初に訪れた欄から
    /// 番号の巡る順に訪れ、仕事を取った訪問が走査を終える。ループの`Foreign`は`Work`から訪れ、位置は変わらない。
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
        let (pc, start, done) = match v {
            At::Work => {
                let taken = self.open.take_oldest();
                return match taken {
                    Some((serial, job)) => {
                        let len = self.open.len();
                        let b: &Board = &self.board;
                        proof {
                            use_type_invariant(b);
                        }
                        let tracked st = self.tok.borrow_mut().tracked_take();
                        let tracked mut st2;
                        atomic_with_ghost!(
                            &b.seats[j].listed => store(len);
                            ghost l => {
                                let tracked (Tracked(l2), Tracked(s2)) = b.inst.borrow().foreign(
                                    k as nat,
                                    j as nat,
                                    l,
                                    st,
                                    &g.tracked_borrow().0,
                                );
                                l = l2;
                                st2 = s2;
                            }
                        );
                        proof {
                            self.tok = Tracked(Some(st2));
                        }
                        b.place(k, v, Tracked(g));
                        Visit::Took { serial, job, next: idle::Effect::Work }
                    },
                    None => {
                        self.board.place(k, v, Tracked(g));
                        Visit::Empty
                    },
                };
            },
            At::Idle { at, e: idle::Effect::Scan, sub } => {
                let pc = self.board.idle_pc(k, at);
                match sub {
                    Sub::None => (pc, j, 0usize),
                    Sub::Scan { start, done } => (pc, start as usize, done as usize),
                    Sub::To(_) => {
                        self.board.place(k, v, Tracked(g));
                        return Visit::Misuse;
                    },
                }
            },
            At::Out => {
                return Visit::Misuse;
            },
            _ => {
                self.board.place(k, v, Tracked(g));
                return Visit::Misuse;
            },
        };
        let due = match self.board.scan_slot(k, start, done) {
            Some(x) => x == j,
            None => false,
        };
        if !due || start > u32::MAX as usize || done >= u32::MAX as usize {
            self.board.place(k, v, Tracked(g));
            return Visit::Misuse;
        }
        let taken = self.open.take_oldest();
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked mut t2;
        match taken {
            Some((serial, job)) => {
                let len = self.open.len();
                let tracked st = self.tok.borrow_mut().tracked_take();
                let tracked mut st2;
                atomic_with_ghost!(
                    &b.seats[j].listed => store(len);
                    ghost l => {
                        let tracked (Tracked(l2), Tracked(s2), Tracked(h2)) = b.inst.borrow().scan_take(
                            k as nat,
                            j as nat,
                            l,
                            st,
                            t,
                        );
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
            },
            None => {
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
                Visit::Empty
            },
        }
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
        let pushed = if join {
            self.open.push_join(job)
        } else {
            self.open.push_cell(job)
        };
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
                let tracked (Tracked(l2), Tracked(s2), Tracked(h2)) = b.inst.borrow().push(k as nat, l, st, t);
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
                    let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().park_zero(&mut rg, st, t);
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
                let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().park_begin(gk, &mut og, st, t);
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
    /// 数え、`woken`を下ろし、次の効果を答える。仮想の時計では次に時計の門を通る。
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
            None => {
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

    /// worker `k`がループを出る前に、worker 0の欄でworker 0を起こす。`k`は項と項の間 (`Work`) にいなければならず、
    /// `None`は誤用である。
    #[must_use]
    pub fn bye(&mut self, k: usize) -> Option<Ring>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.k != 0 || k == 0 {
            return None;
        }
        let (v, Tracked(g)) = self.board.pick(k);
        match v {
            At::Out => {
                return None;
            },
            At::Work => {},
            _ => {
                self.board.place(k, v, Tracked(g));
                return None;
            },
        }
        let ring = self.ring();
        let ghost gk = k as nat;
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
                    let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().bye_sleeping(gk, &mut rg, st, t);
                    st2 = s2;
                    t2 = h2;
                }
            );
        } else {
            proof {
                let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().bye_awake(gk, st, t);
                st2 = s2;
                t2 = h2;
            }
        }
        self.woken = true;
        proof {
            self.tok = Tracked(Some(st2));
        }
        b.place(k, At::Leaving, Tracked(Some((t2, p))));
        Some(ring)
    }

    /// ループを出たworkerを、自分の欄で`running`から抜き、`left`を立てる。worker 0のほかのworkerは`bye`の後
    /// (`Leaving`) から、worker 0は項と項の間 (`Work`) から出る。どちらでもworkerは眠った形になく、worker 0は時計を持
    /// たないので、眠った形の印も`advancing`も変えない。joinで待つworkerは項の中にいるので、その`leave`は偽 (誤用)
    /// である。
    pub fn leave(&mut self) -> bool
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let k = self.k;
        if self.joining {
            return false;
        }
        let (v, Tracked(g)) = self.board.pick(k);
        let accepted = match v {
            At::Out => {
                return false;
            },
            At::Leaving => k != 0,
            At::Work => k == 0,
            _ => false,
        };
        if !accepted {
            self.board.place(k, v, Tracked(g));
            return false;
        }
        let b: &Board = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked st = self.tok.borrow_mut().tracked_take();
        let tracked mut st2;
        let tracked mut t2;
        self.left = true;
        atomic_with_ghost!(
            &b.running => fetch_sub_wrapping(1);
            ghost rg => {
                if k == 0 {
                    let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().leave_zero(&mut rg, st, t);
                    st2 = s2;
                    t2 = h2;
                } else {
                    let tracked (Tracked(s2), Tracked(h2)) = b.inst.borrow().leave_peer(k as nat, &mut rg, st, t);
                    st2 = s2;
                    t2 = h2;
                }
            }
        );
        proof {
            self.tok = Tracked(Some(st2));
        }
        b.place(k, At::Left, Tracked(Some((t2, p))));
        true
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
