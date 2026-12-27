//! 広い`switch`を、Perceusの前に釣り合った`switch`の木に分ける(docs/spec/lir.mdの「`switch`の振り分け」)。
//!
//! Perceusは`switch`の行き先ごとに、そのエントリで死ぬ所有を手放す。n個の値がm本の腕の1本でだけ生きると、手放す
//! 命令はn(m−1)個になる。木に分けると、内側の節点のエントリが、その下のどの腕でも死ぬ値をまとめて手放す。分けるのは、
//! 手放す数の見積もりが`FACTOR`と(死ぬ変数の数 + 行き先の数)の積を超える`switch`だけである。

use std::collections::HashMap;

use crate::liveness::{Counted, Vars, counted, live_in};
use crate::liveset::{LiveSets, SetId};
use crate::{Atom, Block, BlockId, Case, LirFn, Program, Term, TermKind, VarId};

/// 節点を分けるのは、エントリで手放す数の見積もりが`FACTOR * (死ぬ変数の数 + 行き先の数)`を超えるときである。死ぬ変数は、
/// 少なくとも1つの行き先のエントリで死ぬ変数である。分けると、1段で手放す数は死ぬ変数の数の2倍以下になるので、
/// 見積もりがその何倍もあれば、段を1つ足す比較と分岐はそれに比べて小さい。
pub const FACTOR: u64 = 8;

/// 行き先が`NARROW`本以下の`switch`はけっして分けない。scrutineeでない死ぬ変数も、少なくとも1つの行き先で
/// 生きているので、手放す数の和は`(m − 1) * 死ぬ変数の数 + 1`以下で、m ≤ `FACTOR` + 1なら`FACTOR * (死ぬ変数の数 + m)`
/// 未満である。
/// だから生存を求める前に、広い`switch`のない関数を飛ばせる。分ける節点は`NARROW`本より多くの行き先を持つので、
/// 左の半分はいつも2つ以上のパターンを持つ。
pub const NARROW: usize = FACTOR as usize + 1;

/// プログラムのどの関数でも、広い`switch`を木に分ける。borrowの後、Perceusの前にかける。
pub fn dispatch(program: &mut Program) {
    for function in &mut program.functions {
        split_function(function);
    }
}

/// `switch`の行き先の数。`default`も1本に数える。
fn width(term: &Term) -> usize {
    match &term.kind {
        TermKind::Switch { cases, default, .. } => cases.len() + usize::from(default.is_some()),
        _ => 0,
    }
}

/// 木の節点。範囲は行き先の番号で、caseの順に数え、`default`は最後の`cases.len()`である。`Inner`の`left`と`right`は
/// 前順の節点の番号である。
enum Node {
    Leaf {
        lo: usize,
        hi: usize,
    },
    Inner {
        lo: usize,
        mid: usize,
        left: usize,
        right: usize,
    },
}

/// 子の節点から親の節点への辺。
struct Edge {
    parent: usize,
    is_left: bool,
}

fn split_function(function: &mut LirFn) {
    if !function
        .blocks
        .iter()
        .any(|block| width(&block.term) > NARROW)
    {
        return;
    }
    let counted = counted(function);
    let mut sets = LiveSets::default();
    let live = live_in(function, Vars::Counted(&counted), &mut sets);
    let trees: Vec<Option<Vec<Node>>> = function
        .blocks
        .iter()
        .map(|block| plan(block, &counted, &live, &mut sets))
        .collect();
    if trees.iter().all(Option::is_none) {
        return;
    }
    // 元のブロックは順を保ち、分けた`switch`の節点は元のブロックのすぐ後に前順で並ぶ。節点の番号は元のブロックと
    // その次のブロックの間にあり、行き先はどれも元のブロックの後なので、辺は番号の大きいブロックへ向かう(R2)
    let mut remap = Vec::with_capacity(function.blocks.len());
    let mut next = 0u32;
    for tree in &trees {
        remap.push(next);
        next += tree.as_ref().map_or(1, |nodes| nodes.len() as u32);
    }
    let old = std::mem::take(&mut function.blocks);
    let mut blocks = Vec::with_capacity(next as usize);
    for ((mut block, tree), base) in old.into_iter().zip(trees).zip(remap.iter().copied()) {
        block
            .term
            .kind
            .for_each_successor_mut(|target| *target = BlockId(remap[target.0 as usize]));
        let Some(nodes) = tree else {
            blocks.push(block);
            continue;
        };
        let at = block.term.at;
        let TermKind::Switch {
            scrutinee,
            layout,
            cases,
            default,
        } = std::mem::replace(&mut block.term.kind, TermKind::Return(Atom::Unit))
        else {
            unreachable!("only a switch is split")
        };
        let node = |index: usize| BlockId(base + index as u32);
        let mut terms = nodes.iter().map(|node_of| {
            let kind = match *node_of {
                // 元の`default`を持つのは右端の葉だけである。ほかの葉に来るのは自分のcaseの値だけなので、合うcaseの
                // ない辺は通らない
                Node::Leaf { lo, hi } => TermKind::Switch {
                    scrutinee,
                    layout,
                    cases: cases[lo..hi.min(cases.len())].to_vec(),
                    default: if hi > cases.len() { default } else { None },
                },
                Node::Inner {
                    lo,
                    mid,
                    left,
                    right,
                } => {
                    let patterns: Vec<_> = cases[lo..mid]
                        .iter()
                        .flat_map(|case| case.patterns.iter().copied())
                        .collect();
                    // パターンが1つのタグのcaseはフィールドをすべて束縛する(R8)ので、左の半分を1つのパターンに
                    // しない(`NARROW`)
                    debug_assert!(patterns.len() >= 2, "a left half has several patterns");
                    TermKind::Switch {
                        scrutinee,
                        layout,
                        cases: vec![Case {
                            patterns,
                            fields: Vec::new(),
                            target: node(left),
                        }],
                        default: Some(node(right)),
                    }
                }
            };
            // 分けてできた`switch`は、分けた`switch`の出どころを持つ(docs/spec/lir.mdの「出どころ」)
            Term { at, kind }
        });
        block.term = terms.next().expect("a tree has a root");
        blocks.push(block);
        blocks.extend(terms.map(|term| Block {
            params: Vec::new(),
            borrowed: Vec::new(),
            stmts: Vec::new(),
            term,
        }));
    }
    function.blocks = blocks;
}

/// `block`の`switch`の木を前順で返す。分けないなら`None`である。木は明示のスタックで作り、深さは行き先の数の対数で
/// ある。
fn plan(
    block: &Block,
    counted: &Counted,
    live: &[SetId],
    sets: &mut LiveSets,
) -> Option<Vec<Node>> {
    if width(&block.term) <= NARROW {
        return None;
    }
    let TermKind::Switch {
        scrutinee,
        cases,
        default,
        ..
    } = &block.term.kind
    else {
        return None;
    };
    let mut arms = Arms {
        cases,
        default: *default,
        scrutinee: match *scrutinee {
            Atom::Var(var) if counted.contains(var) => Some(var),
            _ => None,
        },
        live,
        spans: HashMap::new(),
    };
    arms.measure(sets);
    if !arms.wide(0, arms.len(), sets) {
        return None;
    }
    let mut nodes: Vec<Node> = Vec::new();
    // (範囲、親の節点への辺)。根はもう分けると決めた
    let mut stack: Vec<(usize, usize, Option<Edge>)> = vec![(0, arms.len(), None)];
    while let Some((lo, hi, parent)) = stack.pop() {
        let index = nodes.len();
        if let Some(Edge { parent, is_left }) = parent
            && let Node::Inner { left, right, .. } = &mut nodes[parent]
        {
            *(if is_left { left } else { right }) = index;
        }
        if parent.is_none() || arms.wide(lo, hi, sets) {
            let mid = half(lo, hi);
            nodes.push(Node::Inner {
                lo,
                mid,
                left: 0,
                right: 0,
            });
            stack.push((
                mid,
                hi,
                Some(Edge {
                    parent: index,
                    is_left: false,
                }),
            ));
            stack.push((
                lo,
                mid,
                Some(Edge {
                    parent: index,
                    is_left: true,
                }),
            ));
        } else {
            nodes.push(Node::Leaf { lo, hi });
        }
    }
    Some(nodes)
}

/// 範囲`lo..hi`を分ける位置。左の半分が大きいほうになる。`default`は最後の行き先なので、いつも右端の範囲に入る。
fn half(lo: usize, hi: usize) -> usize {
    lo + (hi - lo).div_ceil(2)
}

/// 1つの`switch`の行き先。生存は数える変数の上で求めてある。
struct Arms<'a> {
    cases: &'a [Case],
    default: Option<BlockId>,
    /// 数える変数ならscrutinee
    scrutinee: Option<VarId>,
    live: &'a [SetId],
    /// `NARROW`本より広い範囲ごとの生存。`half`で分けてできるどの範囲も持つ
    spans: HashMap<(usize, usize), Span>,
}

/// 範囲の行き先ごとの(エントリの生存 − フィールド)の、和と共通部分。和は、scrutineeを除く終端の前の生存である。
/// 共通部分の変数は、どの行き先でも死なない。
#[derive(Clone, Copy)]
struct Span {
    any: SetId,
    all: SetId,
}

impl Span {
    fn join(self, other: Span, sets: &mut LiveSets) -> Span {
        Span {
            any: sets.union(self.any, other.any),
            all: sets.meet(self.all, other.all),
        }
    }
}

impl Arms<'_> {
    fn len(&self) -> usize {
        self.cases.len() + usize::from(self.default.is_some())
    }

    /// 行き先`arm`のエントリの生存と、そこで束縛するフィールド。
    fn entry(&self, arm: usize) -> (SetId, &[VarId]) {
        match self.cases.get(arm) {
            Some(case) => (self.live[case.target.0 as usize], &case.fields),
            None => (
                self.live[self.default.expect("the last arm is the default").0 as usize],
                &[],
            ),
        }
    }

    /// 行き先`arm`だけの`Span`。
    fn arm(&self, arm: usize, sets: &mut LiveSets) -> Span {
        let (entry, fields) = self.entry(arm);
        let bound = sets.from_vars(fields.iter().copied());
        let passed = sets.difference(entry, bound);
        Span {
            any: passed,
            all: passed,
        }
    }

    /// `half`で分けてできる広い範囲のどれにも、`Span`を求める。子の範囲のものを下から1回ずつ合わせるので、集合の操作の
    /// 数は行き先の数に比例する。上から範囲ごとに行き先の集合を合わせ直すと、段の数だけ同じ集合を作り直す。木は明示の
    /// スタックでたどる。
    fn measure(&mut self, sets: &mut LiveSets) {
        // (範囲、子を済ませたか)
        let mut stack = vec![(0, self.len(), false)];
        while let Some((lo, hi, done)) = stack.pop() {
            let mid = half(lo, hi);
            if done {
                let left = self.span(lo, mid, sets);
                let right = self.span(mid, hi, sets);
                let span = left.join(right, sets);
                self.spans.insert((lo, hi), span);
                continue;
            }
            stack.push((lo, hi, true));
            for (lo, hi) in [(lo, mid), (mid, hi)] {
                if hi - lo > NARROW {
                    stack.push((lo, hi, false));
                }
            }
        }
    }

    /// 範囲`lo..hi`の`Span`。広い範囲は`measure`が求めてある。狭い範囲は`NARROW`本以下の行き先を合わせる。
    fn span(&self, lo: usize, hi: usize, sets: &mut LiveSets) -> Span {
        if let Some(&span) = self.spans.get(&(lo, hi)) {
            return span;
        }
        let mut span = self.arm(lo, sets);
        for arm in lo + 1..hi {
            let next = self.arm(arm, sets);
            span = span.join(next, sets);
        }
        span
    }

    /// 行き先`lo..hi`を1つの`switch`にしたとき、エントリで手放す数の見積もりが`FACTOR * (死ぬ変数の数 + 行き先の数)`
    /// を超えるか。終端の前の生存Lは、行き先ごとの(エントリの生存 − フィールド)とscrutineeの和である。行き先tで手放す
    /// 数は|L − tのエントリの生存|で、tのエントリの生存のうちLにないのはフィールドだけなので、
    /// |L| − |tのエントリの生存| + |フィールド ∩ tのエントリの生存|である。どの行き先でもフィールドの数だけの手間で
    /// 求まり、値と腕の組を歩かない。死ぬ変数は、Lからどの行き先でも生きている変数を除いたものである。
    fn wide(&self, lo: usize, hi: usize, sets: &mut LiveSets) -> bool {
        if hi - lo <= NARROW {
            return false;
        }
        let Span { any, all } = self.spans[&(lo, hi)];
        let mut before = any;
        if let Some(var) = self.scrutinee {
            before = sets.insert(before, var);
        }
        let total = u64::from(sets.len(before));
        let mut drops = 0u64;
        for arm in lo..hi {
            let (entry, fields) = self.entry(arm);
            let bound = fields
                .iter()
                .filter(|&&field| sets.contains(entry, field))
                .count() as u64;
            drops += total + bound - u64::from(sets.len(entry));
        }
        let dying = total - u64::from(sets.len(all));
        drops > FACTOR * (dying + (hi - lo) as u64)
    }
}
