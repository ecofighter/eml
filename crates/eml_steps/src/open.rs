//! workerの開いた仕事の一覧 (docs/implementation/architecture.mdの「`eml_steps`の内部」)。セルの仕事を、出した順に
//! 通し番号とともに持つ。forkの仕事はここでなくworkerのdeckにある。

use std::collections::VecDeque;
#[allow(unused_imports)]
use vstd::prelude::*;

verus! {

pub open spec fn increasing<J>(s: Seq<(u64, J)>) -> bool {
    forall|i: int, j: int| 0 <= i < j < s.len() ==> #[trigger] s[i].0 < #[trigger] s[j].0
}

pub open spec fn below<J>(s: Seq<(u64, J)>, n: u64) -> bool {
    forall|i: int| 0 <= i < s.len() ==> #[trigger] s[i].0 < n
}

/// 仕事は値で返すので、取られるのは高々1回である。
pub struct Open<J> {
    cells: VecDeque<(u64, J)>,
    next: u64,
}

impl<J> Open<J> {
    pub closed spec fn cells(&self) -> Seq<(u64, J)> {
        self.cells@
    }

    pub closed spec fn next(&self) -> u64 {
        self.next
    }

    /// `new`が満たし、どの操作も保つので、どの値もこれを満たす。長さの上限があるので、`len`はどのポインタの幅でも`u64`で
    /// 数えられる。
    pub open spec fn wf(&self) -> bool {
        &&& increasing(self.cells())
        &&& below(self.cells(), self.next())
        &&& self.cells().len() <= self.next()
    }

    pub fn new() -> (r: Self)
        ensures
            r.wf(),
            r.cells().len() == 0,
            r.next() == 0,
    {
        Open { cells: VecDeque::new(), next: 0 }
    }

    /// `None`: 通し番号を使い切っていて、何も変えなかった。
    pub fn push_cell(&mut self, j: J) -> (r: Option<u64>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            match r {
                Some(s) => {
                    &&& s == old(self).next()
                    &&& final(self).next() == s + 1
                    &&& final(self).cells() == old(self).cells().push((s, j))
                },
                None => {
                    &&& old(self).next() == u64::MAX
                    &&& final(self).next() == old(self).next()
                    &&& final(self).cells() == old(self).cells()
                },
            },
    {
        if self.next == u64::MAX {
            return None;
        }
        let s = self.next;
        self.next = s + 1;
        self.cells.push_back((s, j));
        Some(s)
    }

    pub fn take_detached(&mut self) -> (r: Option<J>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).next() == old(self).next(),
            match r {
                Some(j) => {
                    &&& old(self).cells().len() > 0
                    &&& old(self).cells()[0].1 == j
                    &&& final(self).cells() == old(self).cells().subrange(
                        1,
                        old(self).cells().len() as int,
                    )
                },
                None => {
                    &&& old(self).cells().len() == 0
                    &&& final(self).cells() == old(self).cells()
                },
            },
    {
        match self.cells.pop_front() {
            Some((_, j)) => Some(j),
            None => None,
        }
    }

    /// 最も古い仕事を、その通し番号とともに取る。
    pub fn take_oldest(&mut self) -> (r: Option<(u64, J)>)
        requires
            old(self).wf(),
        ensures
            final(self).wf(),
            final(self).next() == old(self).next(),
            match r {
                Some(j) => {
                    &&& old(self).cells().len() > 0
                    &&& old(self).cells()[0] == j
                    &&& final(self).cells() == old(self).cells().subrange(
                        1,
                        old(self).cells().len() as int,
                    )
                },
                None => {
                    &&& old(self).cells().len() == 0
                    &&& final(self).cells() == old(self).cells()
                },
            },
    {
        self.cells.pop_front()
    }

    pub fn len(&self) -> (r: u64)
        requires
            self.wf(),
        ensures
            r == self.cells().len(),
    {
        self.cells.len() as u64
    }

    /// `i`番目の仕事と通し番号。古い順で、末尾を過ぎれば`None`。
    pub fn nth_cell(&self, i: usize) -> (r: Option<(u64, J)>) where J: Copy
        ensures
            r == if i < self.cells().len() {
                Some(self.cells()[i as int])
            } else {
                None::<(u64, J)>
            },
    {
        if i < self.cells.len() {
            Some(self.cells[i])
        } else {
            None
        }
    }
}

fn copy_list<J: Copy>(from: &VecDeque<(u64, J)>) -> (r: VecDeque<(u64, J)>)
    ensures
        r@ == from@,
{
    let mut to = VecDeque::new();
    let mut i = 0;
    while i < from.len()
        invariant
            0 <= i <= from@.len(),
            to@ == from@.subrange(0, i as int),
        decreases from@.len() - i,
    {
        to.push_back(from[i]);
        i += 1;
    }
    assert(to@ =~= from@);
    to
}

/// `VecDeque::clone`は各要素が複製であることしか約束しないので、viewを保つ写しをここに書く。
impl<J: Copy> Clone for Open<J> {
    fn clone(&self) -> (r: Self)
        ensures
            r.cells() == self.cells(),
            r.next() == self.next(),
    {
        Open { cells: copy_list(&self.cells), next: self.next }
    }
}

} // verus!

#[cfg(test)]
mod tests {
    use super::Open;

    #[test]
    fn detached_jobs_leave_oldest_first() {
        let mut open = Open::new();
        open.push_cell('a').unwrap();
        open.push_cell('b').unwrap();
        assert_eq!(open.take_detached(), Some('a'));
        assert_eq!(open.take_detached(), Some('b'));
        assert_eq!(open.take_detached(), None);
        assert_eq!(open.len(), 0);
    }
}
