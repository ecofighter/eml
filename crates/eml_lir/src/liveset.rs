//! 生存の集合(docs/spec/lir.mdの「生存解析」)、verifierの所有の多重集合(docs/spec/lir.mdの「verifier」)、reuseのパスの
//! 道ごとの状態(docs/spec/lir.mdの「reuse」)。`VarId`の上のbig-endianのPatriciaの木を、関数ごとのアリーナでhash-consして
//! 持つ。集合ごとに木の形が1つに決まり、等しい節点は1つしか作らないので、等しい集合は等しい`SetId`を持つ。ブロックから
//! ブロックへ、文から文へ集合を写さずに渡せ、和と差は等しい部分木を比べずに飛ばせる。どの操作も明示のスタックの上の
//! 繰り返しで、Rustのスタックを使わない。
//!
//! 葉は変数と1以上の数を持つ。生存の集合では数はいつも1で、`insert`と`union`はこの集合のための操作である。数を持つ
//! 集合(変数から数への写像)は`count`、`put`、`remove`で読み書きし、`difference`で変数を除き、`meet`で共通部分をとる。
//! 数は、verifierでは所有の参照の数と分かっている構築子の番号(`CtorNumbers`)に使い、reuseのパスでは分かっている
//! 構築子の番号に使う。

use std::cmp::Ordering;

use rustc_hash::FxHashMap;

use crate::{Ctor, VarId};

/// 数を持つ集合に構築子を入れるための番号。番号は1から始まり、等しい構築子は1つの番号を持つので、等しい事実の集合は
/// 等しい`SetId`を持つ。
#[derive(Default)]
pub struct CtorNumbers {
    ctors: Vec<Ctor>,
    numbers: FxHashMap<Ctor, u32>,
}

impl CtorNumbers {
    pub fn number(&mut self, ctor: Ctor) -> u32 {
        // 番号は違う構築子ごとに1つで、関数の中の構築子の数は文の数を越えないので、2^32に届く関数は読み込めない。
        // 2^32個の構築子はテストで作れないので、この道のテストはない
        let next = u32::try_from(self.ctors.len() + 1)
            .expect("a function knows fewer than 2^32 constructors");
        let number = *self.numbers.entry(ctor).or_insert(next);
        if number == next {
            self.ctors.push(ctor);
        }
        number
    }

    /// 番号の指す構築子。0は、どの構築子でもない。
    pub fn ctor(&self, number: u32) -> Option<Ctor> {
        match number {
            0 => None,
            number => Some(self.ctors[number as usize - 1]),
        }
    }
}

/// アリーナの中の集合。等しい集合は等しいIDを持つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SetId(u32);

impl SetId {
    pub const EMPTY: SetId = SetId(0);

    pub fn is_empty(self) -> bool {
        self == SetId::EMPTY
    }
}

/// 木の節点。`Leaf`は変数とその数(1以上)を持つ。`Branch`の`bit`は分かれる位置の1ビットで、`prefix`はそれより上の
/// ビットである。`left`はそのビットが0の変数、`right`は1の変数を持ち、どちらも空でない。big-endianなので、左から右へ
/// 読むと変数は昇る順に並ぶ。
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Node {
    Empty,
    Leaf(VarId, u32),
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
    /// 節点の下の葉の数がどれも1か。`union`の入力が生存の集合であることを、debugのビルドで定数の手間で確かめる
    plain: Vec<bool>,
    /// 節点の下の葉の数。集合の変数の数を定数の手間で読む(`dispatch`の見積もり)
    len: Vec<u32>,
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
            plain: vec![true],
            len: vec![0],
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

/// 和と差と共通部分の作業。`Pair`は2つの集合の組み合わせを求めて結果を1つ積み、`Done`は決まった結果を積み、`Branch`は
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
    Meet,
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
        let plain = match node {
            Node::Empty => true,
            Node::Leaf(_, count) => count == 1,
            Node::Branch { left, right, .. } => {
                self.plain[left.0 as usize] && self.plain[right.0 as usize]
            }
        };
        let len = match node {
            Node::Empty => 0,
            Node::Leaf(..) => 1,
            Node::Branch { left, right, .. } => {
                self.len[left.0 as usize] + self.len[right.0 as usize]
            }
        };
        self.nodes.push(node);
        self.plain.push(plain);
        self.len.push(len);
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

    /// 集合の変数の数。
    pub fn len(&self, set: SetId) -> u32 {
        self.len[set.0 as usize]
    }

    pub fn contains(&self, set: SetId, var: VarId) -> bool {
        self.count(set, var) != 0
    }

    /// `var`の数。集合にない変数は0である。
    pub fn count(&self, set: SetId, var: VarId) -> u32 {
        let mut at = set;
        loop {
            match self.node(at) {
                Node::Empty => return 0,
                Node::Leaf(leaf, count) => return if leaf == var { count } else { 0 },
                Node::Branch {
                    prefix,
                    bit,
                    left,
                    right,
                } => {
                    if above(var.0, bit) != prefix {
                        return 0;
                    }
                    at = if var.0 & bit == 0 { left } else { right };
                }
            }
        }
    }

    pub fn insert(&mut self, set: SetId, var: VarId) -> SetId {
        self.put(set, var, 1)
    }

    /// `var`の数を`count`(1以上)にする。
    pub fn put(&mut self, set: SetId, var: VarId, count: u32) -> SetId {
        // 数0の葉があれば、等しい集合が違う形を持ちうる。IDの比べはその形が1つであることに頼る
        assert!(count > 0, "a leaf has a positive count");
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
                Node::Empty => break self.make(Node::Leaf(var, count)),
                Node::Leaf(leaf, old) if leaf == var => {
                    if old == count {
                        return set;
                    }
                    break self.make(Node::Leaf(var, count));
                }
                Node::Leaf(leaf, _) => {
                    let new = self.make(Node::Leaf(var, count));
                    break self.join(var.0, new, leaf.0, at);
                }
                Node::Branch {
                    prefix,
                    bit,
                    left,
                    right,
                } => {
                    if above(var.0, bit) != prefix {
                        let new = self.make(Node::Leaf(var, count));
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
                Node::Leaf(leaf, _) if leaf == var => break,
                Node::Empty | Node::Leaf(..) => return set,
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

    /// 生存の集合の和。葉の数を見ないので、数を持つ集合には使えない。
    pub fn union(&mut self, a: SetId, b: SetId) -> SetId {
        debug_assert!(
            self.plain[a.0 as usize] && self.plain[b.0 as usize],
            "a union takes sets whose counts are all 1"
        );
        self.merge(Op::Union, a, b)
    }

    /// `a`から`b`の変数を除いた集合。
    pub fn difference(&mut self, a: SetId, b: SetId) -> SetId {
        self.merge(Op::Difference, a, b)
    }

    /// `a`と`b`の両方に同じ数である変数の集合。
    pub fn meet(&mut self, a: SetId, b: SetId) -> SetId {
        self.merge(Op::Meet, a, b)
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
                        Op::Meet => self.meet_step(s, t, &mut work),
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
            (Node::Leaf(var, _), _) => Some(self.insert(t, var)),
            (_, Node::Leaf(var, _)) => Some(self.insert(s, var)),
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
            (Node::Leaf(var, _), _) => Some(if self.contains(t, var) {
                SetId::EMPTY
            } else {
                s
            }),
            (_, Node::Leaf(var, _)) => Some(self.remove(s, var)),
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

    /// `s`と`t`の共通部分の1段。返し方と積み方は`union_step`と同じである。
    fn meet_step(&mut self, s: SetId, t: SetId, work: &mut Vec<Work>) -> Option<SetId> {
        if s == t {
            return Some(s);
        }
        if s.is_empty() || t.is_empty() {
            return Some(SetId::EMPTY);
        }
        match (self.node(s), self.node(t)) {
            (Node::Leaf(var, count), _) => Some(if self.count(t, var) == count {
                s
            } else {
                SetId::EMPTY
            }),
            (_, Node::Leaf(var, count)) => Some(if self.count(s, var) == count {
                t
            } else {
                SetId::EMPTY
            }),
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
                    // `t`は`s`の片側の子の範囲にだけある
                    work.push(Work::Pair(if q & m == 0 { s0 } else { s1 }, t));
                } else if n > m && above(p, n) == q {
                    work.push(Work::Pair(s, if p & n == 0 { t0 } else { t1 }));
                } else {
                    return Some(SetId::EMPTY);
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
    pub fn iter(&self, set: SetId) -> impl Iterator<Item = VarId> + '_ {
        self.entries(set).map(|(var, _)| var)
    }

    /// 変数とその数を、変数の昇る順に回る。
    pub fn entries(&self, set: SetId) -> Entries<'_> {
        Entries {
            sets: self,
            stack: vec![set],
        }
    }

    /// `key`以上の最も小さい要素。
    pub fn first_from(&self, set: SetId, key: VarId) -> Option<VarId> {
        // 降りなかった右の子のうち、いちばん近いもの。降りた先に答えがなければ、その最初の要素が答えである
        let mut later = SetId::EMPTY;
        let mut at = set;
        loop {
            match self.node(at) {
                Node::Empty => return None,
                Node::Leaf(var, _) if var >= key => return Some(var),
                Node::Leaf(..) => return self.iter(later).next(),
                Node::Branch {
                    prefix,
                    bit,
                    left,
                    right,
                } => match above(key.0, bit).cmp(&prefix) {
                    Ordering::Less => return self.iter(at).next(),
                    Ordering::Greater => return self.iter(later).next(),
                    Ordering::Equal if key.0 & bit == 0 => {
                        later = right;
                        at = left;
                    }
                    Ordering::Equal => at = right,
                },
            }
        }
    }

    /// `key`以下の最も大きい要素。
    pub fn last_to(&self, set: SetId, key: VarId) -> Option<VarId> {
        let mut earlier = SetId::EMPTY;
        let mut at = set;
        loop {
            match self.node(at) {
                Node::Empty => return None,
                Node::Leaf(var, _) if var <= key => return Some(var),
                Node::Leaf(..) => return self.last(earlier),
                Node::Branch {
                    prefix,
                    bit,
                    left,
                    right,
                } => match above(key.0, bit).cmp(&prefix) {
                    Ordering::Greater => return self.last(at),
                    Ordering::Less => return self.last(earlier),
                    Ordering::Equal if key.0 & bit != 0 => {
                        earlier = left;
                        at = right;
                    }
                    Ordering::Equal => at = left,
                },
            }
        }
    }

    fn last(&self, set: SetId) -> Option<VarId> {
        let mut at = set;
        loop {
            match self.node(at) {
                Node::Empty => return None,
                Node::Leaf(var, _) => return Some(var),
                Node::Branch { right, .. } => at = right,
            }
        }
    }
}

/// `key`のうち`bit`より上のビット。`bit`が最上位のビットなら0である。
fn above(key: u32, bit: u32) -> u32 {
    key & !(bit.wrapping_mul(2).wrapping_sub(1))
}

pub struct Entries<'s> {
    sets: &'s LiveSets,
    stack: Vec<SetId>,
}

impl Iterator for Entries<'_> {
    type Item = (VarId, u32);

    fn next(&mut self) -> Option<(VarId, u32)> {
        while let Some(set) = self.stack.pop() {
            match self.sets.node(set) {
                Node::Empty => {}
                Node::Leaf(var, count) => return Some((var, count)),
                Node::Branch { left, right, .. } => self.stack.extend([right, left]),
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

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
            assert_eq!(
                sets.first_from(set, probe),
                expected.range(probe..).next().copied()
            );
            assert_eq!(
                sets.last_to(set, probe),
                expected.range(..=probe).next_back().copied()
            );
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
    fn seeded_maps_agree_with_btree_maps() {
        let mut rng = Rng(0x2545_f491_4f6c_dd1d);
        let mut sets = LiveSets::default();
        let mut pool: Vec<(SetId, BTreeMap<VarId, u32>)> = vec![(SetId::EMPTY, BTreeMap::new())];
        for _ in 0..10_000 {
            let (set, mut expected) = pool[rng.below(pool.len() as u64) as usize].clone();
            // 半分は多重集合にある変数を選ぶ
            let v = match expected
                .keys()
                .nth(rng.below(expected.len() as u64 + 1) as usize)
            {
                Some(&v) => v,
                None => var(&mut rng),
            };
            let set = match rng.below(4) {
                0 => {
                    expected.remove(&v);
                    sets.remove(set, v)
                }
                1 => {
                    let (other, other_ref) = pool[rng.below(pool.len() as u64) as usize].clone();
                    expected.retain(|var, count| other_ref.get(var) == Some(count));
                    sets.meet(set, other)
                }
                _ => {
                    let count = 1 + rng.below(3) as u32;
                    expected.insert(v, count);
                    sets.put(set, v, count)
                }
            };
            assert_eq!(
                sets.entries(set).collect::<Vec<_>>(),
                expected.iter().map(|(&v, &c)| (v, c)).collect::<Vec<_>>()
            );
            let probe = var(&mut rng);
            assert_eq!(
                sets.count(set, probe),
                expected.get(&probe).copied().unwrap_or(0)
            );
            if pool.len() < 64 {
                pool.push((set, expected));
            } else {
                let slot = rng.below(64) as usize;
                pool[slot] = (set, expected);
            }
        }
        // 等しい多重集合は等しいIDを持つ。数の違う多重集合は違うIDを持つ
        for (set, expected) in &pool {
            let mut rebuilt = SetId::EMPTY;
            for (&v, &c) in expected.iter().rev() {
                rebuilt = sets.put(rebuilt, v, c);
            }
            assert_eq!(*set, rebuilt);
            if let Some((&v, &c)) = expected.iter().next() {
                assert_ne!(sets.put(*set, v, c + 1), *set);
            }
        }
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "a union takes sets whose counts are all 1")]
    fn a_union_rejects_a_counted_set_in_debug_builds() {
        let mut sets = LiveSets::default();
        let counted = sets.put(SetId::EMPTY, VarId(3), 2);
        let plain = sets.from_vars([VarId(1)]);
        sets.union(plain, counted);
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
