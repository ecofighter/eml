//! 眠りの集合のうち、シェルのlockの下にあるもの (docs/implementation/architecture.mdの「`eml_steps`の内部」)。

use std::sync::Arc;
#[allow(unused_imports)]
use vstd::prelude::*;

use crate::board::{Board, Sub};
use crate::idle;
use crate::sleepers::Sleepers;

verus! {

/// 起こしを渡す先の、眠りの集合。シェルは自分の`Mutex`に入れて持つ。
pub struct Set {
    board: Arc<Board>,
    set: Sleepers,
}

impl Set {
    pub closed spec fn wf(&self) -> bool {
        self.set.wf()
    }

    pub(crate) fn fresh(board: Arc<Board>) -> (r: Self)
        ensures
            r.wf(),
    {
        Set { board, set: Sleepers::new() }
    }

    /// worker `k`の`Enlist`。答えは次の効果で、`None`は誤用である。
    pub fn enlist(&mut self, k: usize) -> Option<idle::Effect>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let (v, x, Tracked(po)) = self.board.take_idle(k, None, idle::Effect::Enlist);
        let pc = match x {
            Some((pc, _)) => pc,
            None => {
                return None;
            },
        };
        if k > u32::MAX as usize {
            self.board.place(k, v, Tracked(po));
            return None;
        }
        self.set.enlist(k as u32);
        let r = idle::step(pc, idle::none());
        let tracked (t, p) = po.tracked_unwrap();
        let tracked t2;
        proof {
            t2 = self.board.inst.borrow().enlist(k as nat, t);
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
        let (v, x, Tracked(po)) = self.board.take_idle(k, None, idle::Effect::Delist);
        let pc = match x {
            Some((pc, _)) => pc,
            None => {
                return None;
            },
        };
        if k > u32::MAX as usize {
            self.board.place(k, v, Tracked(po));
            return None;
        }
        let present = self.set.delist(k as u32);
        let r = idle::step(pc, idle::Seen { other, present, ..idle::none() });
        let tracked (t, p) = po.tracked_unwrap();
        let tracked t2;
        proof {
            t2 = self.board.inst.borrow().delist(k as nat, other, present, t);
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
        let popped = self.set.pop();
        let r = idle::step(pc, idle::Seen { popped: popped.is_some(), ..idle::none() });
        let sub = match popped {
            Some(t) => Sub::To(t),
            None => Sub::None,
        };
        let ghost to: nat = match popped {
            Some(t) => t as nat,
            None => 0,
        };
        let tracked (t, p) = po.tracked_unwrap();
        let tracked t2;
        proof {
            t2 = self.board.inst.borrow().pass_on(k as nat, popped is Some, to, t);
        }
        self.board.settle(k, r, sub, Tracked(Some((t2, p))));
        Some((r.1, popped))
    }
}

} // verus!
