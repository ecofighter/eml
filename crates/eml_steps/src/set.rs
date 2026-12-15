//! 眠りの集合のうち、シェルのlockの下にあるもの (docs/implementation/architecture.mdの「`eml_steps`の内部」)。

use std::sync::Arc;
#[allow(unused_imports)]
use vstd::prelude::*;

use crate::board::{Board, Sub};
use crate::idle;
use crate::proto::proto;
use crate::sleepers::Sleepers;

verus! {

/// 起こしを渡す先の、眠りの集合。シェルは自分の`Mutex`に入れて持つ。
pub struct Set<J> {
    board: Arc<Board<J>>,
    set: Sleepers,
    /// 機械の眠りの集合のトークン。値は`set`の並びである。
    #[allow(dead_code, reason = "検証だけが読む")]
    tok: Tracked<proto::set>,
}

/// 集合の並びを、機械の並びとして見る。
spec fn nats(w: Seq<u32>) -> Seq<nat> {
    w.map_values(|x: u32| x as nat)
}

proof fn nats_contains(w: Seq<u32>, k: u32)
    ensures
        nats(w).contains(k as nat) == w.contains(k),
{
    if w.contains(k) {
        let i = choose|i: int| 0 <= i < w.len() && w[i] == k;
        assert(nats(w)[i] == k as nat);
    }
    if nats(w).contains(k as nat) {
        let i = choose|i: int| 0 <= i < nats(w).len() && nats(w)[i] == k as nat;
        assert(w[i] == k);
    }
}

proof fn nats_push(w: Seq<u32>, k: u32)
    ensures
        nats(w.push(k)) == nats(w).push(k as nat),
{
    assert(nats(w.push(k)) =~= nats(w).push(k as nat));
}

proof fn nats_drop_last(w: Seq<u32>)
    requires
        w.len() > 0,
    ensures
        nats(w.drop_last()) == nats(w).drop_last(),
        nats(w).last() == w.last() as nat,
{
    assert(nats(w.drop_last()) =~= nats(w).drop_last());
}

proof fn nats_unlist(w: Seq<u32>, k: u32)
    requires
        w.no_duplicates(),
        w.contains(k),
    ensures
        nats(w.remove(w.index_of(k))) == crate::proto::unlist(nats(w), k as nat),
{
    nats_contains(w, k);
    let i = w.index_of(k);
    let j = nats(w).index_of(k as nat);
    assert(w[j] == k);
    assert(i == j);
    assert(nats(w.remove(i)) =~= nats(w).remove(j));
}

impl<J> Set<J> {
    pub closed spec fn wf(&self) -> bool {
        &&& self.set.wf()
        &&& self.tok@.instance_id() == self.board.id()
        &&& self.tok@.value() == nats(self.set.workers())
    }

    pub(crate) fn fresh(board: Arc<Board<J>>, Tracked(tok): Tracked<proto::set>) -> (r: Self)
        requires
            tok.instance_id() == board.id(),
            tok.value() == Seq::<nat>::empty(),
        ensures
            r.wf(),
    {
        let r = Set { board, set: Sleepers::new(), tok: Tracked(tok) };
        assert(nats(r.set.workers()) =~= Seq::<nat>::empty());
        r
    }

    /// worker `k`の`Enlist`。答えは次の効果で、`None`は誤用である。
    pub fn enlist(&mut self, k: usize) -> Option<idle::Effect>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let (_, x, Tracked(po)) = self.board.take_idle(k, None, idle::Effect::Enlist);
        let pc = match x {
            Some((pc, _)) => pc,
            None => {
                return None;
            },
        };
        proof {
            use_type_invariant(&*self.board);
        }
        let ghost before = self.set.workers();
        self.set.enlist(k as u32);
        let r = idle::step(pc, idle::none());
        let tracked (t, p) = po.tracked_unwrap();
        let tracked t2;
        proof {
            broadcast use Seq::to_set_ensures;

            nats_contains(before, k as u32);
            nats_push(before, k as u32);
            t2 = self.board.inst.borrow().enlist(k as nat, self.tok.borrow_mut(), t);
        }
        self.board.settle(k, r, Sub::None, Tracked(Some((t2, p))));
        Some(r.1)
    }

    /// worker `k`の`Delist`。`k`がまだ集合にいたかを読み、シェルの事実`other` (ループにすることがある) と合わせて次の
    /// 効果を決める。`None`は誤用である。
    pub fn delist(&mut self, k: usize, other: bool) -> Option<idle::Effect>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let (_, x, Tracked(po)) = self.board.take_idle(k, None, idle::Effect::Delist);
        let pc = match x {
            Some((pc, _)) => pc,
            None => {
                return None;
            },
        };
        proof {
            use_type_invariant(&*self.board);
        }
        let ghost before = self.set.workers();
        let present = self.set.delist(k as u32);
        let r = idle::step(pc, idle::Seen { other, present, ..idle::none() });
        let tracked (t, p) = po.tracked_unwrap();
        let tracked t2;
        proof {
            broadcast use Seq::to_set_ensures;

            nats_contains(before, k as u32);
            if present {
                nats_unlist(before, k as u32);
            }
            t2 = self.board.inst.borrow().delist(k as nat, other, self.tok.borrow_mut(), t);
        }
        self.board.settle(k, r, Sub::None, Tracked(Some((t2, p))));
        Some(r.1)
    }

    /// worker `k`の`PassOn`。集合からworkerを1つ取り出す。答えは次の効果と取り出したworkerで、`k`はその起こし
    /// (`Slot::carry_wake`) を次の効果`Wake`として行う。`None`は誤用である。
    pub fn pass_on(&mut self, k: usize) -> Option<(idle::Effect, Option<u32>)>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let (_, x, Tracked(po)) = self.board.take_idle(k, None, idle::Effect::PassOn);
        let pc = match x {
            Some((pc, _)) => pc,
            None => {
                return None;
            },
        };
        let ghost before = self.set.workers();
        let popped = self.set.pop();
        let r = idle::step(pc, idle::Seen { popped: popped.is_some(), ..idle::none() });
        let sub = match popped {
            Some(t) => Sub::To(t),
            None => Sub::None,
        };
        let tracked (t, p) = po.tracked_unwrap();
        let tracked t2;
        proof {
            broadcast use Seq::to_set_ensures;

            if before.len() > 0 {
                nats_drop_last(before);
                assert(before.to_set().contains(before[0]));
            }
            t2 = self.board.inst.borrow().pass_on(k as nat, self.tok.borrow_mut(), t);
        }
        self.board.settle(k, r, sub, Tracked(Some((t2, p))));
        Some((r.1, popped))
    }
}

} // verus!
