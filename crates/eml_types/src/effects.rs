//! 1つの型検査が共有するエフェクトの集合と、それを使うrow。幅の広いrowを使う所がいくつあっても、ラベルの並びを写しも
//! 読み直しもしないためのものである (docs/implementation/architecture.mdの「`eml_types` の内部」)。

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use eml_hir::EffectId;
use rustc_hash::FxHashMap;

use crate::ty::Multiplicity;

/// 鍵のビットの数。集合の木の深さの上限であり、`EffectSets::plus`と`EffectSets::minus`とdrop glueの再帰を抑える。
pub(crate) const KEY_BITS: u32 = u32::BITS;

/// エフェクトの性質。
#[derive(Debug, Clone, Copy)]
pub(crate) struct EffectFacts {
    /// ラベルの正規順での番号 (docs/spec/types.mdの「推論」)。ほかの宣言で変わるので、出力に出してはならない。
    pub key: u32,
    /// 型引数の数。
    pub arity: u32,
    /// externのエフェクト。ユーザーのモジュールのextern (E1033)は、型引数がなければ含め、あればふつうのエフェクトとして
    /// 扱う。どちらも誤りを重ねないためである。
    ///
    /// `IO`の失敗は実行の時点で最も近い`try_io`に届くので、どちらの`IO`に届いても同じである
    /// (docs/spec/effects.mdの「健全性」)。そこでexternのエフェクトのラベルは、型引数が同じなら1つとみなし、`mask`に
    /// 入れない (docs/spec/types.mdの「許しのラベルを決める」)。
    pub external: bool,
    /// `var`の地点のエフェクト。深さを持ち、脱出の検査が重みを数える。
    pub scoped: bool,
    /// エフェクトがそのrowに入れる操作の上限。操作の多重度の最大で、externのエフェクトは表の行が決める (`IO`は
    /// `Once`、`Panic`は`Never`。docs/spec/types.mdの「Kind」)。
    pub multiplicity: Multiplicity,
}

impl EffectFacts {
    /// rowのラベルとしてyieldしうるか。`IO`の失敗と`never`の操作は、巻き戻しで継続を作らずに中断するので
    /// yieldしない (docs/spec/types.mdの「row の具体化の記録」)。
    fn may_yield(&self) -> bool {
        !self.external && self.multiplicity != Multiplicity::Never
    }

    /// 型引数を持つexternのエフェクトか。そのラベルは領域の集合で、並びの順では対にしない
    /// (docs/spec/types.mdの「許しのラベルを決める」)。その型引数は1つである (`Context::new`)。
    pub fn is_set(&self) -> bool {
        self.external && self.arity > 0
    }
}

/// エフェクトの多重集合。正規順の番号を鍵にした、上位のビットから分ける2分木 (Patricia木)で、変更できない。
///
/// 節は`EffectSets`だけが作り、中身が同じ集合には同じ節を返す。そこで、等しいかどうかは節が同じかどうかで決める。別の
/// `EffectSets`の集合とは、中身が同じでも等しくならない。
#[derive(Clone, Default)]
pub struct EffectSet(Option<Arc<Node>>);

/// 木の節。`kind`のほかは、部分をたどらずに答えるためのまとめである。
struct Node {
    /// 作った順の番号。推論の順で変わるので、ハッシュの値と、和の覚え書きの鍵の並べ方にだけ使う。
    id: u32,
    /// ラベルの数。重なりも数える。
    labels: u32,
    /// 異なるエフェクトの数。
    effects: u32,
    /// ラベルの型引数の数の和。
    args: u32,
    /// 1つのエフェクトの重なりの最大。
    repeat: u32,
    multiplicity: Multiplicity,
    yields: bool,
    scoped: bool,
    /// 許し (externのエフェクト) の数。
    permits: u32,
    kind: Kind,
}

enum Kind {
    Leaf(Leaf),
    Branch {
        /// 節の下の鍵に共通な、上位のビット。
        prefix: u32,
        /// 節の下の鍵の間で違ってよい、下位のビットの数。その最上位のビットで2つに分けるので、子の`width`は必ずこれより
        /// 小さい。
        width: u32,
        zero: EffectSet,
        one: EffectSet,
    },
}

/// 1つのエフェクトと、その重なり。
#[derive(Debug, Clone, Copy)]
pub(crate) struct Leaf {
    pub effect: EffectId,
    pub count: u32,
    pub facts: EffectFacts,
}

impl Leaf {
    /// ラベルの型引数の数の和。
    pub fn args(&self) -> usize {
        (self.count * self.facts.arity) as usize
    }
}

impl EffectSet {
    fn id(&self) -> u32 {
        self.0.as_ref().map_or(0, |node| node.id)
    }

    fn node(&self) -> &Arc<Node> {
        self.0
            .as_ref()
            .expect("a set beneath a branch is not empty")
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    /// ラベルの数。重なりも数える。
    pub fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |node| node.labels as usize)
    }

    /// 異なるエフェクトの数。
    pub(crate) fn distinct(&self) -> usize {
        self.0.as_ref().map_or(0, |node| node.effects as usize)
    }

    /// ラベルの型引数の数の和。
    pub(crate) fn args(&self) -> usize {
        self.0.as_ref().map_or(0, |node| node.args as usize)
    }

    /// 1つのエフェクトの重なりの最大。
    pub(crate) fn repeat(&self) -> usize {
        self.0.as_ref().map_or(0, |node| node.repeat as usize)
    }

    /// ラベルの多重度の上限。空の集合では`Never`である。
    pub(crate) fn multiplicity(&self) -> Multiplicity {
        self.0
            .as_ref()
            .map_or(Multiplicity::Never, |node| node.multiplicity)
    }

    /// yieldしうるラベルがあるか。
    pub(crate) fn may_yield(&self) -> bool {
        self.0.as_ref().is_some_and(|node| node.yields)
    }

    /// 許し (externのエフェクト) の数。
    pub(crate) fn permits(&self) -> usize {
        self.0.as_ref().map_or(0, |node| node.permits as usize)
    }

    /// 鍵`key`のエフェクトの重なり。
    pub(crate) fn count(&self, key: u32) -> u32 {
        self.find(key).0
    }

    /// 鍵`key`のエフェクトの重なりと、その型引数の始まりの位置。集合になければ、足すときに入る位置である。
    pub(crate) fn find(&self, key: u32) -> (u32, usize) {
        let (mut set, mut start) = (self, 0);
        while let Some(node) = &set.0 {
            let (prefix, width) = span(node);
            match &node.kind {
                Kind::Leaf(leaf) if prefix == key => return (leaf.count, start),
                Kind::Branch { zero, one, .. } if above(key, width) == prefix => {
                    if upper(key, width) {
                        start += zero.args();
                        set = one;
                    } else {
                        set = zero;
                    }
                }
                _ if key > prefix => return (0, start + set.args()),
                _ => break,
            }
        }
        (0, start)
    }

    /// 正規順の`index`番のラベルのエフェクトと、その型引数の始まりの位置と数。
    fn label(&self, index: usize) -> Option<(EffectId, usize, usize)> {
        if index >= self.len() {
            return None;
        }
        let (mut set, mut index, mut start) = (self, index as u32, 0);
        loop {
            let node = set.node();
            match &node.kind {
                Kind::Leaf(leaf) => {
                    let arity = leaf.facts.arity;
                    return Some((
                        leaf.effect,
                        (start + index * arity) as usize,
                        arity as usize,
                    ));
                }
                Kind::Branch { zero, one, .. } => {
                    let left = zero.node();
                    if index < left.labels {
                        set = zero;
                    } else {
                        index -= left.labels;
                        start += left.args;
                        set = one;
                    }
                }
            }
        }
    }

    /// `keep`の節の葉を正規順にたどる。`keep`は、部分のどれかの葉が満たせば節も満たすまとめでなければならない。
    fn select(&self, keep: fn(&Node) -> bool) -> Leaves<'_> {
        Leaves {
            stack: self
                .0
                .as_deref()
                .filter(|node| keep(node))
                .into_iter()
                .collect(),
            keep,
        }
    }

    /// 異なるエフェクトを正規順に並べる。
    pub(crate) fn leaves(&self) -> impl Iterator<Item = Leaf> + '_ {
        self.select(|_| true)
    }

    /// 型引数を持つエフェクト。
    pub(crate) fn parametric(&self) -> impl Iterator<Item = Leaf> + '_ {
        self.select(|node| node.args > 0)
    }

    /// `var`の地点のエフェクト。
    pub(crate) fn scoped(&self) -> impl Iterator<Item = Leaf> + '_ {
        self.select(|node| node.scoped)
    }

    /// 多重度が`Multi`のエフェクト。
    pub(crate) fn multi(&self) -> impl Iterator<Item = Leaf> + '_ {
        self.select(|node| node.multiplicity == Multiplicity::Multi)
    }

    /// 異なるエフェクトとその数を、正規順に並べる。
    pub fn counts(&self) -> impl Iterator<Item = (EffectId, u32)> + '_ {
        self.leaves().map(|leaf| (leaf.effect, leaf.count))
    }

    /// 異なるエフェクトを正規順に並べる。
    pub fn iter(&self) -> impl ExactSizeIterator<Item = EffectId> + '_ {
        Effects {
            leaves: self.select(|_| true),
            left: self.distinct(),
        }
    }
}

struct Leaves<'a> {
    stack: Vec<&'a Node>,
    keep: fn(&Node) -> bool,
}

impl Iterator for Leaves<'_> {
    type Item = Leaf;

    fn next(&mut self) -> Option<Leaf> {
        while let Some(node) = self.stack.pop() {
            match &node.kind {
                Kind::Leaf(leaf) => return Some(*leaf),
                Kind::Branch { zero, one, .. } => {
                    let children = [one.node().as_ref(), zero.node().as_ref()];
                    self.stack
                        .extend(children.into_iter().filter(|node| (self.keep)(node)));
                }
            }
        }
        None
    }
}

struct Effects<'a> {
    leaves: Leaves<'a>,
    left: usize,
}

impl Iterator for Effects<'_> {
    type Item = EffectId;

    fn next(&mut self) -> Option<EffectId> {
        let leaf = self.leaves.next()?;
        self.left -= 1;
        Some(leaf.effect)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.left, Some(self.left))
    }
}

impl ExactSizeIterator for Effects<'_> {}

impl PartialEq for EffectSet {
    fn eq(&self, other: &EffectSet) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Eq for EffectSet {}

impl Hash for EffectSet {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u32(self.id());
    }
}

impl std::fmt::Debug for EffectSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map().entries(self.counts()).finish()
    }
}

/// 集合の作り手。中身が同じ集合を1つの節にまとめ、和と差の結果を覚える。
///
/// 覚え書きの鍵は、番号ではなく集合そのものである。番号は作り手ごとに数えるので、番号を鍵にすると、別の作り手の集合に
/// 違う答えを返しうる。鍵に持つ間、節は生きているので、同じ番地がほかの節に使われることもない。
#[derive(Default)]
pub(crate) struct EffectSets {
    next: u32,
    /// 鍵は、葉の中身である正規順の番号と重なり。
    leaves: FxHashMap<(u32, u32), EffectSet>,
    branches: FxHashMap<(EffectSet, EffectSet), EffectSet>,
    sums: FxHashMap<(EffectSet, EffectSet), EffectSet>,
    differences: FxHashMap<(EffectSet, EffectSet, Cut), EffectSet>,
}

/// 引く集合にあるエフェクトのラベルを、いくつ除くか。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Cut {
    /// 引く集合にある数だけ。
    Count,
    /// すべて。
    All,
}

/// まとめの和。一回りした数は型引数の位置をずらすので、どのビルドでも止める。
fn sum(a: u32, b: u32) -> u32 {
    a.checked_add(b).expect("fewer than 2^32 labels")
}

/// 節点の鍵の範囲。葉は幅が0である。
fn span(node: &Node) -> (u32, u32) {
    match node.kind {
        Kind::Leaf(leaf) => (leaf.facts.key, 0),
        Kind::Branch { prefix, width, .. } => (prefix, width),
    }
}

/// 下位の`width`ビットを除いた鍵。
fn above(key: u32, width: u32) -> u32 {
    key & u32::MAX.checked_shl(width).unwrap_or(0)
}

/// 鍵が、幅`width`の節点の`one`の側にあるか。
fn upper(key: u32, width: u32) -> bool {
    key >> (width - 1) & 1 == 1
}

impl EffectSets {
    /// 節のただ1つの作り手。呼ぶのは、中身が同じ節がないことを確かめた`leaf`と`branch`だけである。
    fn make(&mut self, kind: Kind) -> EffectSet {
        // 番号が一回りすると、2つの集合の番号が重なり、和の覚え書きの鍵の並べ方が決まらなくなる
        self.next = self.next.checked_add(1).expect("fewer than 2^32 sets");
        let id = self.next;
        let node = match &kind {
            Kind::Leaf(leaf) => {
                let facts = leaf.facts;
                Node {
                    id,
                    labels: leaf.count,
                    effects: 1,
                    args: leaf
                        .count
                        .checked_mul(facts.arity)
                        .expect("fewer than 2^32 arguments"),
                    repeat: leaf.count,
                    multiplicity: facts.multiplicity,
                    yields: facts.may_yield(),
                    scoped: facts.scoped,
                    permits: facts.external.into(),
                    kind,
                }
            }
            Kind::Branch { zero, one, .. } => {
                let (a, b) = (zero.node(), one.node());
                Node {
                    id,
                    labels: sum(a.labels, b.labels),
                    effects: a.effects + b.effects,
                    args: sum(a.args, b.args),
                    repeat: a.repeat.max(b.repeat),
                    multiplicity: a.multiplicity.max(b.multiplicity),
                    yields: a.yields || b.yields,
                    scoped: a.scoped || b.scoped,
                    permits: a.permits + b.permits,
                    kind,
                }
            }
        };
        EffectSet(Some(Arc::new(node)))
    }

    fn leaf(&mut self, leaf: Leaf) -> EffectSet {
        if leaf.count == 0 {
            return EffectSet::default();
        }
        let key = (leaf.facts.key, leaf.count);
        if let Some(found) = self.leaves.get(&key) {
            return found.clone();
        }
        let made = self.make(Kind::Leaf(leaf));
        self.leaves.insert(key, made.clone());
        made
    }

    /// 節の2つの側をつなぐ。片方が空ならもう片方である。
    fn branch(&mut self, prefix: u32, width: u32, zero: EffectSet, one: EffectSet) -> EffectSet {
        if zero.is_empty() {
            return one;
        }
        if one.is_empty() {
            return zero;
        }
        assert!(
            width <= KEY_BITS && span(zero.node()).1 < width && span(one.node()).1 < width,
            "a branch is wider than its children"
        );
        let key = (zero.clone(), one.clone());
        if let Some(found) = self.branches.get(&key) {
            return found.clone();
        }
        let made = self.make(Kind::Branch {
            prefix,
            width,
            zero,
            one,
        });
        self.branches.insert(key, made.clone());
        made
    }

    /// 鍵の範囲が重ならない2つをつなぐ。
    fn join(&mut self, a: EffectSet, b: EffectSet) -> EffectSet {
        let (x, y) = (span(a.node()).0, span(b.node()).0);
        let width = KEY_BITS - (x ^ y).leading_zeros();
        let prefix = above(x, width);
        if x < y {
            self.branch(prefix, width, a, b)
        } else {
            self.branch(prefix, width, b, a)
        }
    }

    /// `effect`を`count`回持つ集合。
    pub fn single(&mut self, effect: EffectId, facts: EffectFacts, count: u32) -> EffectSet {
        // 型引数を持つラベルは型引数を見ないと重なりが分からないので、対にするときにまとめる (`Table::match_equal`)
        let once = facts.external && facts.arity == 0;
        let count = if once { count.min(1) } else { count };
        self.leaf(Leaf {
            effect,
            count,
            facts,
        })
    }

    /// 多重集合の和。externのエフェクトは1つにまとめる。呼ぶたびに木を1段下りるので、再帰の深さは`KEY_BITS`までである。
    pub fn plus(&mut self, a: &EffectSet, b: &EffectSet) -> EffectSet {
        let (Some(x), Some(y)) = (&a.0, &b.0) else {
            return if a.is_empty() { b.clone() } else { a.clone() };
        };
        let key = if x.id <= y.id {
            (a.clone(), b.clone())
        } else {
            (b.clone(), a.clone())
        };
        if let Some(found) = self.sums.get(&key) {
            return found.clone();
        }
        let ((p, m), (q, n)) = (span(x), span(y));
        let sum = match (&x.kind, &y.kind) {
            (Kind::Leaf(l), Kind::Leaf(r)) if p == q => {
                self.single(l.effect, l.facts, sum(l.count, r.count))
            }
            (
                Kind::Branch { zero, one, .. },
                Kind::Branch {
                    zero: zero_b,
                    one: one_b,
                    ..
                },
            ) if (p, m) == (q, n) => {
                let low = self.plus(zero, zero_b);
                let high = self.plus(one, one_b);
                self.branch(p, m, low, high)
            }
            (Kind::Branch { zero, one, .. }, _) if m > n && above(q, m) == p => {
                let (low, high) = if upper(q, m) {
                    (zero.clone(), self.plus(one, b))
                } else {
                    (self.plus(zero, b), one.clone())
                };
                self.branch(p, m, low, high)
            }
            (_, Kind::Branch { zero, one, .. }) if n > m && above(p, n) == q => {
                let (low, high) = if upper(p, n) {
                    (zero.clone(), self.plus(one, a))
                } else {
                    (self.plus(zero, a), one.clone())
                };
                self.branch(q, n, low, high)
            }
            _ => self.join(a.clone(), b.clone()),
        };
        self.sums.insert(key, sum.clone());
        sum
    }

    /// `a`から`b`のエフェクトのラベルを`cut`の数だけ除いた集合。再帰の深さは`plus`と同じく
    /// `KEY_BITS`までである。
    pub fn minus(&mut self, a: &EffectSet, b: &EffectSet, cut: Cut) -> EffectSet {
        let (Some(x), Some(y)) = (&a.0, &b.0) else {
            return a.clone();
        };
        if a == b {
            return EffectSet::default();
        }
        let key = (a.clone(), b.clone(), cut);
        if let Some(found) = self.differences.get(&key) {
            return found.clone();
        }
        let ((p, m), (q, n)) = (span(x), span(y));
        let left = match (&x.kind, &y.kind) {
            (Kind::Leaf(l), Kind::Leaf(r)) if p == q => {
                let left = match cut {
                    Cut::Count => l.count.saturating_sub(r.count),
                    Cut::All => 0,
                };
                self.single(l.effect, l.facts, left)
            }
            (
                Kind::Branch { zero, one, .. },
                Kind::Branch {
                    zero: zero_b,
                    one: one_b,
                    ..
                },
            ) if (p, m) == (q, n) => {
                let low = self.minus(zero, zero_b, cut);
                let high = self.minus(one, one_b, cut);
                self.branch(p, m, low, high)
            }
            (Kind::Branch { zero, one, .. }, _) if m > n && above(q, m) == p => {
                let (low, high) = if upper(q, m) {
                    (zero.clone(), self.minus(one, b, cut))
                } else {
                    (self.minus(zero, b, cut), one.clone())
                };
                self.branch(p, m, low, high)
            }
            (_, Kind::Branch { zero, one, .. }) if n > m && above(p, n) == q => {
                let beneath = if upper(p, n) { one } else { zero };
                self.minus(a, beneath, cut)
            }
            _ => a.clone(),
        };
        self.differences.insert(key, left.clone());
        left
    }

    /// 並べたエフェクトの集合。隣り合う2つを足すことを繰り返すので、並びの前から順に伸ばした集合を1つずつは作らない。
    pub fn collect(
        &mut self,
        effects: impl IntoIterator<Item = (EffectId, EffectFacts)>,
    ) -> EffectSet {
        let mut leaves: Vec<(EffectId, EffectFacts)> = effects.into_iter().collect();
        leaves.sort_by_key(|(_, facts)| facts.key);
        let mut round: Vec<EffectSet> = Vec::with_capacity(leaves.len());
        let mut index = 0;
        while let Some(&(effect, facts)) = leaves.get(index) {
            let count = leaves[index..]
                .iter()
                .take_while(|(_, other)| other.key == facts.key)
                .count();
            let repeat = u32::try_from(count).expect("fewer than 2^32 labels");
            round.push(self.single(effect, facts, repeat));
            index += count;
        }
        while round.len() > 1 {
            round = round
                .chunks(2)
                .map(|pair| match pair {
                    [a, b] => self.plus(a, b),
                    _ => pair[0].clone(),
                })
                .collect();
        }
        round.pop().unwrap_or_default()
    }
}

/// エフェクトのrow。推論の表、`Shape`、`TypeStore`が、違う型引数で使う。
///
/// ラベルの型引数は、集合に入れずに、正規順に平らに並べて持つ。解く前の型が等しいかどうかは、後の束縛で変わるからで
/// ある。並びは変更せずにrowの間で共有する。1つのrowの引数の型は、そのrow変数を使う型のすべてに入るので、写せば型の数と
/// ラベルの数の積の大きさになる。同じエフェクトのラベルの型引数は、内側のものから並べる
/// (docs/spec/types.mdの「推論」)。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EffectRow<A, T> {
    effects: EffectSet,
    args: Arc<[A]>,
    pub tail: T,
}

/// 型引数の並びを共有する形にする。空の並びは、rowごとに確保せず、標準ライブラリが持つ1つを指す。
pub(crate) fn share<A>(args: Vec<A>) -> Arc<[A]> {
    if args.is_empty() {
        Arc::default()
    } else {
        args.into()
    }
}

impl<A, T> EffectRow<A, T> {
    /// `args`は、`effects`のラベルの型引数を正規順に並べたものである。型引数の数の合わないラベルは、HIRが誤りのrowに
    /// する (E1015)ので、ここには来ない。
    pub(crate) fn new(effects: EffectSet, args: Arc<[A]>, tail: T) -> EffectRow<A, T> {
        debug_assert_eq!(
            args.len(),
            effects.args(),
            "a row holds its labels' arguments"
        );
        EffectRow {
            effects,
            args,
            tail,
        }
    }

    pub fn effects(&self) -> &EffectSet {
        &self.effects
    }

    /// ラベルの型引数を正規順に平らに並べたもの。
    pub fn args(&self) -> &[A] {
        &self.args
    }

    /// `args`を写さずに持つためのもの。
    pub(crate) fn shared_args(&self) -> Arc<[A]> {
        Arc::clone(&self.args)
    }

    /// 型引数と末尾を写したrow。エフェクトの集合は共有する。
    pub fn map<B, U>(&self, arg: impl FnMut(&A) -> B, tail: U) -> EffectRow<B, U> {
        EffectRow {
            effects: self.effects.clone(),
            args: if self.args.is_empty() {
                Arc::default()
            } else {
                self.args.iter().map(arg).collect()
            },
            tail,
        }
    }

    pub fn with_tail<U>(self, tail: U) -> EffectRow<A, U> {
        EffectRow {
            effects: self.effects,
            args: self.args,
            tail,
        }
    }

    /// 正規順の`index`番のラベル。
    pub fn label(&self, index: usize) -> Option<(EffectId, &[A])> {
        let (effect, start, arity) = self.effects.label(index)?;
        Some((effect, &self.args[start..start + arity]))
    }

    /// ラベルを正規順に並べる。
    pub fn labels(&self) -> impl Iterator<Item = (EffectId, &[A])> {
        self.with_args(self.effects.leaves())
    }

    /// 型引数を持つラベルを正規順に並べる。
    pub(crate) fn parametric(&self) -> impl Iterator<Item = (EffectId, &[A])> {
        self.with_args(self.effects.parametric())
    }

    /// `leaves`のラベルとその型引数。`leaves`が飛ばしてよいのは型引数を持たないエフェクトだけなので、型引数は前から順に
    /// 取れる。
    fn with_args<'a>(
        &'a self,
        leaves: impl Iterator<Item = Leaf> + 'a,
    ) -> impl Iterator<Item = (EffectId, &'a [A])> {
        let mut args = &self.args[..];
        leaves
            .flat_map(|leaf| std::iter::repeat_n(leaf, leaf.count as usize))
            .map(move |leaf| {
                let (own, rest) = args.split_at(leaf.facts.arity as usize);
                args = rest;
                (leaf.effect, own)
            })
    }
}

/// 前提を作らずに型の表だけを使う単体テストのrow。集合はスレッドごとの1つの作り手が作る。
#[cfg(test)]
pub(crate) fn test_row(
    labels: Vec<crate::store::EffectLabel>,
    tail: Option<crate::store::RowTail>,
) -> crate::store::RowType {
    thread_local! {
        static SETS: std::cell::RefCell<EffectSets> = std::cell::RefCell::default();
    }
    let facts = |label: &crate::store::EffectLabel| EffectFacts {
        key: (u32::from(label.id.module.into_raw()) << 16) + u32::from(label.id.local.into_raw()),
        arity: label.args.len() as u32,
        external: false,
        scoped: false,
        multiplicity: Multiplicity::Once,
    };
    let effects = labels.iter().map(|label| (label.id, facts(label)));
    let effects = SETS.with_borrow_mut(|sets| sets.collect(effects));
    let mut labels = labels;
    labels.sort_by_key(|label| facts(label).key);
    let args = labels.into_iter().flat_map(|label| label.args).collect();
    EffectRow::new(effects, share(args), tail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn facts(key: u32) -> EffectFacts {
        EffectFacts {
            key,
            arity: key % 3,
            external: key.is_multiple_of(5),
            scoped: key.is_multiple_of(7),
            multiplicity: Multiplicity::Once,
        }
    }

    /// 和と差を、エフェクトごとの重なりの表の上の素朴な計算と比べる。中身が同じ集合は、作り方によらず同じ節である。
    #[test]
    fn sums_and_differences_match_counts() {
        let program = crate::test_program("");
        let (effect, _) = program.effects().next().unwrap();
        let mut sets = EffectSets::default();
        let mut seed = 7u32;
        let mut next = |below: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % below
        };
        let mut known: Vec<(EffectSet, BTreeMap<u32, u32>)> =
            vec![(EffectSet::default(), BTreeMap::new())];
        for _ in 0..4_000 {
            let (a, counts_a) = known[next(known.len() as u32) as usize].clone();
            let (b, counts_b) = known[next(known.len() as u32) as usize].clone();
            let mut counts = counts_a.clone();
            let made = match next(4) {
                0 => {
                    let key = next(200);
                    let one = sets.single(effect, facts(key), 1);
                    *counts.entry(key).or_default() += 1;
                    sets.plus(&one, &a)
                }
                1 => {
                    for (key, count) in counts_b {
                        *counts.entry(key).or_default() += count;
                    }
                    sets.plus(&a, &b)
                }
                2 => {
                    counts.retain(|key, _| !counts_b.contains_key(key));
                    sets.minus(&a, &b, Cut::All)
                }
                _ => {
                    for (key, count) in counts_b {
                        if let Some(left) = counts.get_mut(&key) {
                            *left = left.saturating_sub(count);
                        }
                    }
                    counts.retain(|_, count| *count > 0);
                    sets.minus(&a, &b, Cut::Count)
                }
            };
            for (key, count) in &mut counts {
                if facts(*key).external && facts(*key).arity == 0 {
                    *count = (*count).min(1);
                }
            }
            if made.repeat() > 1_000 {
                continue;
            }
            let found: BTreeMap<u32, u32> = made
                .leaves()
                .map(|leaf| (leaf.facts.key, leaf.count))
                .collect();
            assert_eq!(found, counts);
            assert!(found.iter().all(|(&key, &count)| made.count(key) == count));
            for key in 0..200 {
                let before = counts.range(..key).map(|(&k, &n)| n * facts(k).arity);
                assert_eq!(made.find(key).1 as u32, before.sum::<u32>());
            }
            assert_eq!(made.len() as u32, counts.values().sum::<u32>());
            for (other, other_counts) in &known {
                assert_eq!(*other == made, *other_counts == counts);
            }
            known.push((made, counts));
        }
    }

    /// 別の作り手の集合は、番号が同じでも等しくならず、差と和は中身から求まる。
    #[test]
    fn sets_of_two_makers_are_never_taken_for_each_other() {
        let program = crate::test_program("");
        let (effect, _) = program.effects().next().unwrap();
        let (mut sets, mut other) = (EffectSets::default(), EffectSets::default());
        let mine = sets.single(effect, facts(1), 1);
        let theirs = other.single(effect, facts(2), 1);
        assert_eq!(mine.id(), theirs.id());
        assert_ne!(mine, theirs);
        for _ in 0..2 {
            assert_eq!(sets.minus(&mine, &theirs, Cut::Count), mine);
            assert_eq!(sets.plus(&mine, &theirs).len(), 2);
            let same = other.single(effect, facts(1), 1);
            assert_ne!(mine, same);
            assert!(sets.minus(&mine, &same, Cut::Count).is_empty());
        }
    }
}
