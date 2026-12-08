//! 眠りの集合のうち、シェルのlockの下にあるもの (docs/implementation/architecture.mdの「`eml_steps`の内部」)。

use std::sync::Arc;
#[allow(unused_imports)]
use vstd::prelude::*;

use crate::board::{At, Board};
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

    /// worker `k`が`Work`にいれば、その番号を返す。いなければ位置を戻して`None`である。
    fn at_work(&self, k: usize) -> (r: Option<u32>) {
        let (v, Tracked(po)) = self.board.pick(k);
        match v {
            At::Work => {
                self.board.place(k, At::Work, Tracked(po));
                if k <= u32::MAX as usize {
                    Some(k as u32)
                } else {
                    None
                }
            },
            At::Out => None,
            other => {
                self.board.place(k, other, Tracked(po));
                None
            },
        }
    }

    /// worker `k`の`Enlist`。偽は誤用である。
    pub fn enlist(&mut self, k: usize) -> bool
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        match self.at_work(k) {
            Some(w) => {
                self.set.enlist(w);
                true
            },
            None => false,
        }
    }

    /// worker `k`の`Delist`。`k`がまだ集合にいたかを返し、`None`は誤用である。
    pub fn delist(&mut self, k: usize) -> Option<bool>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        match self.at_work(k) {
            Some(w) => Some(self.set.delist(w)),
            None => None,
        }
    }

    /// worker `k`の`PassOn`。集合からworkerを1つ取り出して返す。`k`はその起こし (`Slot::carry_wake`) を負う。`None`は
    /// 誤用で、`Some(None)`は集合が空だった。
    pub fn pass_on(&mut self, k: usize) -> Option<Option<u32>>
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
    {
        let (v, Tracked(po)) = self.board.pick(k);
        match v {
            At::Work => {},
            At::Out => {
                return None;
            },
            other => {
                self.board.place(k, other, Tracked(po));
                return None;
            },
        }
        let popped = self.set.pop();
        let to = match popped {
            Some(t) => At::Carry { t: t as usize },
            None => At::Work,
        };
        self.board.place(k, to, Tracked(po));
        Some(popped)
    }
}

} // verus!
