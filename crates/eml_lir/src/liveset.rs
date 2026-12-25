//! 生存の集合(docs/spec/lir.mdの「生存解析」)。`VarId`の上のbig-endianのPatriciaの木を、関数ごとのアリーナで
//! hash-consして持つ。集合ごとに木の形が1つに決まり、等しい節点は1つしか作らないので、等しい集合は等しい`SetId`を
//! 持つ。ブロックからブロックへ、文から文へ集合を写さずに渡せ、和と差は等しい部分木を比べずに飛ばせる。
//! どの操作も明示のスタックの上の繰り返しで、Rustのスタックを使わない。

use rustc_hash::FxHashMap;

use crate::VarId;

/// アリーナの中の集合。等しい集合は等しいIDを持つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SetId(u32);

impl SetId {
    pub const EMPTY: SetId = SetId(0);

    pub fn is_empty(self) -> bool {
        self == SetId::EMPTY
    }
}

/// 木の節点。`Branch`の`bit`は分かれる位置の1ビットで、`prefix`はそれより上のビットである。`left`はそのビットが0の
/// 変数、`right`は1の変数を持ち、どちらも空でない。big-endianなので、左から右へ読むと変数は昇る順に並ぶ。
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Node {
    Empty,
    Leaf(VarId),
    Branch {
        prefix: u32,
        bit: u32,
        left: SetId,
        right: SetId,
    },
}

/// 1つの関数の集合のアリーナ。節点は消さない。
pub struct LiveSets {
    nodes: Vec<Node>,
    intern: FxHashMap<Node, SetId>,
    /// `merge`の作業と結果のスタック。和と差はブロックごとに何度も求めるので、呼ぶたびに確保しないよう使い回す
    work: Vec<Work>,
    done: Vec<SetId>,
}

impl Default for LiveSets {
    fn default() -> Self {
        let mut intern = FxHashMap::default();
        intern.insert(Node::Empty, SetId::EMPTY);
        LiveSets {
            nodes: vec![Node::Empty],
            intern,
            work: Vec::new(),
            done: Vec::new(),
        }
    }
}

/// 木の道の1段。`insert`と`remove`は根から葉へ降りながらこれを積み、葉の側から節点を作り直す。
#[derive(Clone, Copy)]
struct Step {
    prefix: u32,
    bit: u32,
    /// 降りなかった側の子
    other: SetId,
    /// 右の子へ降りたか
    right: bool,
}

/// 枝の`bit`はどれも親の`bit`より下の位置にあるので、根から葉への道の枝は32個を超えない。
const DEPTH: usize = 32;

/// 和と差の作業。`Pair`は2つの集合の組み合わせを求めて結果を1つ積み、`Done`は決まった結果を積み、`Branch`は
/// 積んだ2つの結果を左と右の子にする。
enum Work {
    Pair(SetId, SetId),
    Done(SetId),
    Branch { prefix: u32, bit: u32 },
}

#[derive(Clone, Copy)]
enum Op {
    Union,
    Difference,
}

impl LiveSets {
    /// アリーナの節点の数。
    pub fn nodes(&self) -> usize {
        self.nodes.len()
    }

    fn node(&self, set: SetId) -> Node {
        self.nodes[set.0 as usize]
    }

    fn make(&mut self, node: Node) -> SetId {
        if let Some(&id) = self.intern.get(&node) {
            return id;
        }
        let id = SetId(
            u32::try_from(self.nodes.len()).expect("a function has fewer than 2^32 set nodes"),
        );
        self.nodes.push(node);
        self.intern.insert(node, id);
        id
    }

    /// 片方の子が空なら、もう片方がその集合である。空の子を持つ枝を作らないので、木の形は集合だけで決まる。
    fn branch(&mut self, prefix: u32, bit: u32, left: SetId, right: SetId) -> SetId {
        if left.is_empty() {
            right
        } else if right.is_empty() {
            left
        } else {
            self.make(Node::Branch {
                prefix,
                bit,
                left,
                right,
            })
        }
    }

    /// 接頭辞が`p0`の空でない集合`t0`と、接頭辞が食い違う`p1`の空でない集合`t1`を、最初に違うビットで分ける。
    fn join(&mut self, p0: u32, t0: SetId, p1: u32, t1: SetId) -> SetId {
        let bit = 1 << (31 - (p0 ^ p1).leading_zeros());
        let prefix = above(p0, bit);
        if p0 & bit == 0 {
            self.branch(prefix, bit, t0, t1)
        } else {
            self.branch(prefix, bit, t1, t0)
        }
    }

    pub fn contains(&self, set: SetId, var: VarId) -> bool {
        let mut at = set;
        loop {
            match self.node(at) {
                Node::Empty => return false,
                Node::Leaf(leaf) => return leaf == var,
                Node::Branch {
                    prefix,
                    bit,
                    left,
                    right,
                } => {
                    if above(var.0, bit) != prefix {
                        return false;
                    }
                    at = if var.0 & bit == 0 { left } else { right };
                }
            }
        }
    }

    pub fn insert(&mut self, set: SetId, var: VarId) -> SetId {
        let mut path = [Step {
            prefix: 0,
            bit: 0,
            other: SetId::EMPTY,
            right: false,
        }; DEPTH];
        let mut depth = 0;
        let mut at = set;
        let built = loop {
            match self.node(at) {
                Node::Empty => break self.make(Node::Leaf(var)),
                Node::Leaf(leaf) if leaf == var => return set,
                Node::Leaf(leaf) => {
                    let new = self.make(Node::Leaf(var));
                    break self.join(var.0, new, leaf.0, at);
                }
                Node::Branch {
                    prefix,
                    bit,
                    left,
                    right,
                } => {
                    if above(var.0, bit) != prefix {
                        let new = self.make(Node::Leaf(var));
                        break self.join(var.0, new, prefix, at);
                    }
                    let to_right = var.0 & bit != 0;
                    path[depth] = Step {
                        prefix,
                        bit,
                        other: if to_right { left } else { right },
                        right: to_right,
                    };
                    depth += 1;
                    at = if to_right { right } else { left };
                }
            }
        };
        self.rebuild(&path[..depth], built)
    }

    pub fn remove(&mut self, set: SetId, var: VarId) -> SetId {
        let mut path = [Step {
            prefix: 0,
            bit: 0,
            other: SetId::EMPTY,
            right: false,
        }; DEPTH];
        let mut depth = 0;
        let mut at = set;
        loop {
            match self.node(at) {
                Node::Leaf(leaf) if leaf == var => break,
                Node::Empty | Node::Leaf(_) => return set,
                Node::Branch {
                    prefix,
                    bit,
                    left,
                    right,
                } => {
                    if above(var.0, bit) != prefix {
                        return set;
                    }
                    let to_right = var.0 & bit != 0;
                    path[depth] = Step {
                        prefix,
                        bit,
                        other: if to_right { left } else { right },
                        right: to_right,
                    };
                    depth += 1;
                    at = if to_right { right } else { left };
                }
            }
        }
        self.rebuild(&path[..depth], SetId::EMPTY)
    }

    /// 道の下の端を`built`に替えた木を、葉の側から作り直す。
    fn rebuild(&mut self, path: &[Step], mut built: SetId) -> SetId {
        for step in path.iter().rev() {
            built = if step.right {
                self.branch(step.prefix, step.bit, step.other, built)
            } else {
                self.branch(step.prefix, step.bit, built, step.other)
            };
        }
        built
    }

    pub fn union(&mut self, a: SetId, b: SetId) -> SetId {
        self.merge(Op::Union, a, b)
    }

    /// `a`から`b`の変数を除いた集合。
    pub fn difference(&mut self, a: SetId, b: SetId) -> SetId {
        self.merge(Op::Difference, a, b)
    }

    /// 2つの木を根から同時にたどる。等しいIDの部分木と空の部分木はその場で答えが決まるので、たどるのは2つの集合が
    /// 違う所だけである。
    fn merge(&mut self, op: Op, a: SetId, b: SetId) -> SetId {
        let mut work = std::mem::take(&mut self.work);
        let mut done = std::mem::take(&mut self.done);
        work.push(Work::Pair(a, b));
        while let Some(item) = work.pop() {
            match item {
                Work::Done(set) => done.push(set),
                Work::Branch { prefix, bit } => {
                    let right = done.pop().expect("a branch has its right result");
                    let left = done.pop().expect("a branch has its left result");
                    let set = self.branch(prefix, bit, left, right);
                    done.push(set);
                }
                Work::Pair(s, t) => {
                    let set = match op {
                        Op::Union => self.union_step(s, t, &mut work),
                        Op::Difference => self.difference_step(s, t, &mut work),
                    };
                    done.extend(set);
                }
            }
        }
        let result = done.pop().expect("a merge has one result");
        debug_assert!(done.is_empty());
        self.work = work;
        self.done = done;
        result
    }

    /// `s`と`t`の和の1段。答えが決まれば返し、決まらなければ子の作業を積む。積む順は、右の結果を左の結果の後に
    /// 積むように、`Branch`、右、左である。
    fn union_step(&mut self, s: SetId, t: SetId, work: &mut Vec<Work>) -> Option<SetId> {
        if s == t || t.is_empty() {
            return Some(s);
        }
        if s.is_empty() {
            return Some(t);
        }
        match (self.node(s), self.node(t)) {
            (Node::Leaf(var), _) => Some(self.insert(t, var)),
            (_, Node::Leaf(var)) => Some(self.insert(s, var)),
            (
                Node::Branch {
                    prefix: p,
                    bit: m,
                    left: s0,
                    right: s1,
                },
                Node::Branch {
                    prefix: q,
                    bit: n,
                    left: t0,
                    right: t1,
                },
            ) => {
                if m == n && p == q {
                    work.extend([
                        Work::Branch { prefix: p, bit: m },
                        Work::Pair(s1, t1),
                        Work::Pair(s0, t0),
                    ]);
                } else if m > n && above(q, m) == p {
                    work.push(Work::Branch { prefix: p, bit: m });
                    if q & m == 0 {
                        work.extend([Work::Done(s1), Work::Pair(s0, t)]);
                    } else {
                        work.extend([Work::Pair(s1, t), Work::Done(s0)]);
                    }
                } else if n > m && above(p, n) == q {
                    work.push(Work::Branch { prefix: q, bit: n });
                    if p & n == 0 {
                        work.extend([Work::Done(t1), Work::Pair(s, t0)]);
                    } else {
                        work.extend([Work::Pair(s, t1), Work::Done(t0)]);
                    }
                } else {
                    return Some(self.join(p, s, q, t));
                }
                None
            }
            (Node::Empty, _) | (_, Node::Empty) => unreachable!("empty sets are handled above"),
        }
    }

    /// `s`から`t`を除く1段。返し方と積み方は`union_step`と同じである。
    fn difference_step(&mut self, s: SetId, t: SetId, work: &mut Vec<Work>) -> Option<SetId> {
        if s == t || s.is_empty() {
            return Some(SetId::EMPTY);
        }
        if t.is_empty() {
            return Some(s);
        }
        match (self.node(s), self.node(t)) {
            (Node::Leaf(var), _) => Some(if self.contains(t, var) {
                SetId::EMPTY
            } else {
                s
            }),
            (_, Node::Leaf(var)) => Some(self.remove(s, var)),
            (
                Node::Branch {
                    prefix: p,
                    bit: m,
                    left: s0,
                    right: s1,
                },
                Node::Branch {
                    prefix: q,
                    bit: n,
                    left: t0,
                    right: t1,
                },
            ) => {
                if m == n && p == q {
                    work.extend([
                        Work::Branch { prefix: p, bit: m },
                        Work::Pair(s1, t1),
                        Work::Pair(s0, t0),
                    ]);
                } else if m > n && above(q, m) == p {
                    work.push(Work::Branch { prefix: p, bit: m });
                    if q & m == 0 {
                        work.extend([Work::Done(s1), Work::Pair(s0, t)]);
                    } else {
                        work.extend([Work::Pair(s1, t), Work::Done(s0)]);
                    }
                } else if n > m && above(p, n) == q {
                    // `s`は`t`の片側の子の範囲にだけある
                    work.push(Work::Pair(s, if p & n == 0 { t0 } else { t1 }));
                } else {
                    return Some(s);
                }
                None
            }
            (Node::Empty, _) | (_, Node::Empty) => unreachable!("empty sets are handled above"),
        }
    }

    pub fn from_vars(&mut self, vars: impl IntoIterator<Item = VarId>) -> SetId {
        vars.into_iter()
            .fold(SetId::EMPTY, |set, var| self.insert(set, var))
    }

    /// 変数を昇る順に回る。
    pub fn iter(&self, set: SetId) -> Iter<'_> {
        Iter {
            sets: self,
            stack: vec![set],
        }
    }
}

/// `key`のうち`bit`より上のビット。`bit`が最上位のビットなら0である。
fn above(key: u32, bit: u32) -> u32 {
    key & !(bit.wrapping_mul(2).wrapping_sub(1))
}

pub struct Iter<'s> {
    sets: &'s LiveSets,
    stack: Vec<SetId>,
}

impl Iterator for Iter<'_> {
    type Item = VarId;

    fn next(&mut self) -> Option<VarId> {
        while let Some(set) = self.stack.pop() {
            match self.sets.node(set) {
                Node::Empty => {}
                Node::Leaf(var) => return Some(var),
                Node::Branch { left, right, .. } => self.stack.extend([right, left]),
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// 種で決まる疑似乱数(xorshift)。テストを毎回同じ操作の列にする。
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    /// 小さな範囲の変数と、上のビットまで使う変数を混ぜる。分かれる位置が最上位のビットになる節点も作るためである
    fn var(rng: &mut Rng) -> VarId {
        match rng.below(8) {
            0 => VarId(u32::MAX - rng.below(64) as u32),
            1 => VarId(rng.next() as u32),
            _ => VarId(rng.below(300) as u32),
        }
    }

    fn elements(sets: &LiveSets, set: SetId) -> Vec<VarId> {
        sets.iter(set).collect()
    }

    #[test]
    fn seeded_operations_agree_with_btree_sets() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        let mut sets = LiveSets::default();
        let mut pool: Vec<(SetId, BTreeSet<VarId>)> = vec![(SetId::EMPTY, BTreeSet::new())];
        for _ in 0..10_000 {
            let (a, a_ref) = pool[rng.below(pool.len() as u64) as usize].clone();
            let (b, b_ref) = pool[rng.below(pool.len() as u64) as usize].clone();
            let made = match rng.below(5) {
                0 | 1 => {
                    let v = var(&mut rng);
                    let mut expected = a_ref.clone();
                    expected.insert(v);
                    (sets.insert(a, v), expected)
                }
                2 => {
                    // 半分は集合にある変数を除く
                    let v = match a_ref.iter().nth(rng.below(a_ref.len() as u64 + 1) as usize) {
                        Some(&v) => v,
                        None => var(&mut rng),
                    };
                    let mut expected = a_ref.clone();
                    expected.remove(&v);
                    (sets.remove(a, v), expected)
                }
                3 => (sets.union(a, b), a_ref.union(&b_ref).copied().collect()),
                _ => (
                    sets.difference(a, b),
                    a_ref.difference(&b_ref).copied().collect(),
                ),
            };
            let (set, expected) = made;
            assert_eq!(
                elements(&sets, set),
                expected.iter().copied().collect::<Vec<_>>()
            );
            let probe = var(&mut rng);
            assert_eq!(sets.contains(set, probe), expected.contains(&probe));
            for &v in expected.iter().take(3) {
                assert!(sets.contains(set, v));
            }
            if pool.len() < 64 {
                pool.push((set, expected));
            } else {
                let slot = rng.below(64) as usize;
                pool[slot] = (set, expected);
            }
        }
        // 等しい集合は等しいIDを持つ。作った順によらない
        for (set, expected) in &pool {
            let mut rebuilt = SetId::EMPTY;
            for &v in expected.iter().rev() {
                rebuilt = sets.insert(rebuilt, v);
            }
            assert_eq!(*set, rebuilt);
            assert_eq!(set.is_empty(), expected.is_empty());
        }
    }

    #[test]
    fn equal_sets_built_in_different_orders_share_an_id() {
        let mut sets = LiveSets::default();
        let vars = [5, 1, 9, 1 << 31, 3, 0, 17].map(VarId);
        let forward = sets.from_vars(vars);
        let backward = sets.from_vars(vars.into_iter().rev());
        assert_eq!(forward, backward);
        let without = sets.remove(forward, VarId(9));
        let other = sets.from_vars([0, 1, 3, 5, 17, 1 << 31].map(VarId));
        assert_eq!(without, other);
        let all = sets.union(without, forward);
        assert_eq!(all, forward);
        assert_eq!(sets.difference(forward, forward), SetId::EMPTY);
        assert_eq!(
            sets.difference(forward, without),
            sets.from_vars([VarId(9)])
        );
    }

    #[test]
    fn a_set_iterates_in_ascending_order() {
        let mut sets = LiveSets::default();
        let set = sets.from_vars([u32::MAX, 7, 1 << 31, 0, 6, 1 << 30].map(VarId));
        assert_eq!(
            elements(&sets, set),
            [0, 6, 7, 1 << 30, 1 << 31, u32::MAX].map(VarId)
        );
    }

    #[test]
    fn inserting_a_present_variable_and_removing_an_absent_one_keep_the_set() {
        let mut sets = LiveSets::default();
        let set = sets.from_vars([1, 2, 40].map(VarId));
        let nodes = sets.nodes();
        assert_eq!(sets.insert(set, VarId(2)), set);
        assert_eq!(sets.remove(set, VarId(3)), set);
        assert_eq!(sets.nodes(), nodes);
    }
}
