//! workerの手: 席からkitを持ち上げ、lockを取らずにforkとjoinを行う (docs/implementation/architecture.mdの
//! 「`eml_steps`の内部」)。手は1つのworkerのもので、ほかのスレッドと分け合わない。workerを番号で名指す呼び出しの前に、
//! 手はkitを席に戻す。

use std::sync::Arc;
use vstd::atomic_ghost::*;
#[allow(unused_imports)]
use vstd::prelude::*;

use crate::board::{At, Board, Grip, SLEEPER, Sub};
use crate::deck::{Cell, Kit};
use crate::idle;
#[allow(unused_imports)]
use crate::proto::{Pos, proto};

verus! {

/// `offer`の答え。
pub enum Offer<J> {
    /// forkを載せた。`serial`はforkの通し番号で、`next`は次の効果である。眠ったworkerがいて探すworkerがいなければ、
    /// 次は起こしを渡すこと (`PassOn`) である。
    Done { serial: u64, next: idle::Effect },
    /// kitに次の段のセルがない。手を置き、自分の欄で段を足してから、また持ち上げて載せる。
    Grow(J),
    Misuse(J),
}

/// `take`の答え。
pub enum Take<J> {
    /// forkの仕事が戻った。
    Here(J),
    /// ほかのworkerがforkを取った。kitはそれを負い、その`Joined`を待つ。
    Stolen,
    Misuse,
}

/// workerの手。持ち上げている間は、kitとその権利を持つ。`at`はその間の位置である。
pub struct Hand<J> {
    board: Arc<Board<J>>,
    k: usize,
    lifted: bool,
    at: At,
    kit: Kit<J>,
    #[allow(dead_code, reason = "検証だけが読む")]
    grip: Tracked<Grip<J>>,
}

impl<J> Board<J> {
    /// worker `k`の手。kitはまだ席にある。同じworkerの2つめの手は、1つめがkitを持つ間は何も持ち上げない。
    pub fn hand(board: &Arc<Board<J>>, k: usize) -> (r: Hand<J>)
        ensures
            r.wf(),
    {
        Hand {
            board: board.clone(),
            k,
            lifted: false,
            at: At::Out,
            kit: Kit::new(),
            grip: Tracked(None),
        }
    }
}

impl<J> Hand<J> {
    pub closed spec fn wf(&self) -> bool {
        &&& self.lifted <==> self.grip@ is Some
        &&& self.lifted ==> {
            &&& !(self.at is Out)
            &&& self.board.tokened_kit(self.k as nat, self.grip@, self.kit)
            &&& Board::<J>::held(self.grip@) == self.at.pos(self.k as nat, self.board.virt)
        }
    }

    /// kitを席から持ち上げる。偽: kitは席にない。
    #[inline(always)]
    pub fn lift(&mut self) -> (r: bool)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if self.lifted {
            return true;
        }
        let k = self.k;
        let (v, Tracked(g)) = self.board.pick(k);
        if matches!(v, At::Out) {
            return false;
        }
        let b: &Board<J> = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (t, p) = g.tracked_unwrap();
        let tracked (pa, ph, po, pf, pk, free) = p;
        let tracked mut pk = pk;
        let kit = b.seats[k].kit.replace(Tracked(&mut pk), Kit::new());
        self.kit = kit;
        self.at = v;
        self.lifted = true;
        self.grip = Tracked(Some((t, (pa, ph, po, pf, pk, free))));
        true
    }

    /// kitを席に戻す。workerを番号で名指す呼び出しの前に行う。
    #[inline(always)]
    pub fn lay(&mut self)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if !self.lifted {
            return;
        }
        let k = self.k;
        let b: &Board<J> = &self.board;
        proof {
            use_type_invariant(b);
        }
        let tracked (t, p) = self.grip.borrow_mut().tracked_take();
        let tracked (pa, ph, po, pf, pk, free) = p;
        let tracked mut pk = pk;
        let mut kit = Kit::new();
        std::mem::swap(&mut self.kit, &mut kit);
        b.seats[k].kit.write(Tracked(&mut pk), kit);
        b.place(k, self.at, Tracked(Some((t, (pa, ph, po, pf, pk, free)))));
        self.lifted = false;
        self.at = At::Out;
    }

    /// kitを持ち上げているか。
    pub fn lifted(&self) -> bool {
        self.lifted
    }

    /// forkの出し方: 段`depth`のセルに通し番号と仕事を書き、deckの語への1回の`fetch_add`で載せ、それから眠ったworker
    /// がいて探すworkerがいないかを`waiting`の1回の読みで読む。lockも席も使わない。kitを持ち上げていないか、位置が
    /// `Work`でないか、負っていれば誤用である (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
    #[inline(always)]
    pub fn offer(&mut self, job: J) -> (r: Offer<J>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if !self.lifted || !matches!(self.at, At::Work) || self.kit.owing || self.kit.next
            == u64::MAX {
            return Offer::Misuse(job);
        }
        if self.kit.depth >= self.kit.cells.len() {
            return Offer::Grow(job);
        }
        let k = self.k;
        let b: &Board<J> = &self.board;
        proof {
            use_type_invariant(b);
        }
        let (pc, e) = idle::step(b.idle_pc(k, idle::At::Publish), idle::none());
        if !matches!(e, idle::Effect::Push) {
            return Offer::Misuse(job);
        }
        let serial = self.kit.next;
        let d = self.kit.depth;
        let tracked (t, p) = self.grip.borrow_mut().tracked_take();
        let tracked (pa, ph, po, pf, pk, free) = p;
        let tracked mut free = free;
        let ghost f0 = free;
        proof {
            crate::deck::kit_facts(pf.value(), self.kit, f0);
            assert(free.dom().contains(d as nat));
        }
        let tracked mut q = free.tracked_remove(d as nat);
        assert(q.value() is None);
        self.kit.next = serial + 1;
        let cell: &Cell<J> = &self.kit.cells[d];
        cell.write(Tracked(&mut q), Some((serial, job)));
        let (Tracked(t2), Tracked(pf2)) = b.deck_offer(
            k,
            Ghost(d),
            Tracked(t),
            Tracked(pf),
            Tracked(q),
        );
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
        self.kit.depth = d + 1;
        self.at = match r.1 {
            idle::Effect::Work => At::Work,
            e => At::Idle { at: r.0.at, e, sub: Sub::None },
        };
        proof {
            assert forall|i: nat|
                free.dom().contains(i) <==> crate::deck::low(pf2.value().depth, false) <= i
                    < pf2.value().cells.len() by {
                assert(f0.dom().contains(i) <==> d <= i < pf2.value().cells.len());
            }
            assert forall|i: nat| #[trigger] free.dom().contains(i) implies free[i].id()
                == pf2.value().cells[i as int] && free[i].value() is None by {
                assert(f0.dom().contains(i));
            }
            crate::deck::kit_made(pf2.value(), self.kit, free);
            self.grip = Tracked(Some((t3, (pa, ph, po, pf2, pk, free))));
        }
        Offer::Done { serial, next: r.1 }
    }

    /// joinが最も新しいforkを取り戻す: deckの語への1回の`fetch_sub`。前の語にその段が載っていれば、仕事をセルから
    /// 出し、その通し番号が`serial`なら`Here`である。そうでなければ`Misuse`で、kitはその段を取り戻したまま整っていて、
    /// 仕事は返らない。段が盗まれていれば、kitはそれを負い、`Stolen`である。kitを持ち上げていないか、位置が`Work`で
    /// ないか、forkがないか、もう負っていれば、何も変えずに`Misuse`である。
    #[inline(always)]
    pub fn take(&mut self, serial: u64) -> (r: Take<J>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        if !self.lifted || !matches!(self.at, At::Work) || self.kit.depth == 0 || self.kit.owing {
            return Take::Misuse;
        }
        let k = self.k;
        let b: &Board<J> = &self.board;
        proof {
            use_type_invariant(b);
        }
        let d = self.kit.depth - 1;
        let tracked (t, p) = self.grip.borrow_mut().tracked_take();
        let tracked (pa, ph, po, pf, pk, free) = p;
        let tracked mut free = free;
        let ghost f0 = free;
        proof {
            crate::deck::kit_facts(pf.value(), self.kit, f0);
        }
        let (here, Tracked(pf2), Tracked(got)) = b.deck_take(k, Tracked(&t), Tracked(pf));
        self.kit.depth = d;
        if here {
            let tracked mut q = got.tracked_unwrap();
            let cell: &Cell<J> = &self.kit.cells[d];
            let x = cell.replace(Tracked(&mut q), None);
            proof {
                free.tracked_insert(d as nat, q);
                assert forall|i: nat|
                    free.dom().contains(i) <==> crate::deck::low(pf2.value().depth, false) <= i
                        < pf2.value().cells.len() by {
                    assert(f0.dom().contains(i) <==> d + 1 <= i < pf2.value().cells.len());
                }
                assert forall|i: nat| #[trigger] free.dom().contains(i) implies free[i].id()
                    == pf2.value().cells[i as int] && free[i].value() is None by {
                    if i != d as nat {
                        assert(f0.dom().contains(i));
                    }
                }
                crate::deck::kit_made(pf2.value(), self.kit, free);
                self.grip = Tracked(Some((t, (pa, ph, po, pf2, pk, free))));
            }
            match x {
                Some((s, job)) => if s == serial {
                    Take::Here(job)
                } else {
                    Take::Misuse
                },
                None => Take::Misuse,
            }
        } else {
            self.kit.owing = true;
            self.kit.owed = serial;
            proof {
                assert forall|i: nat|
                    free.dom().contains(i) <==> crate::deck::low(pf2.value().depth, true) <= i
                        < pf2.value().cells.len() by {
                    assert(f0.dom().contains(i) <==> d + 1 <= i < pf2.value().cells.len());
                }
                crate::deck::kit_made(pf2.value(), self.kit, free);
                self.grip = Tracked(Some((t, (pa, ph, po, pf2, pk, free))));
            }
            Take::Stolen
        }
    }
}

} // verus!
