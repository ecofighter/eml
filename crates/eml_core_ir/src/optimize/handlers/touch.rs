//! 状態を渡す形の経路に入れる関数を決める、H に触れるかの判断 (docs/spec/core-ir.md の「handler への特殊化」)。

use super::graph::Graph;
use crate::{Call, CoreFn, FnRef, Program, Rhs, StmtKind};
use eml_lir::FnIdx;
use rustc_hash::{FxHashMap, FxHashSet};

/// 回の初めのコードについての、関数ごとの、エフェクトHのhandlerに触れるか。Hに触れるとは、その関数か、直接の
/// 呼び出しでたどれる関数が、H宛ての`perform`、`mask`の付いた呼び出し、`handle`、`resume`、`clause`、`yields`の
/// `apply`のどれかを持つことである。触れない関数はHのevidenceを引かないので、Hのhandleを特殊化してevidenceが
/// なくなっても、そのまま動く。最小の固定点で、触れる関数の呼び手は触れる。
///
/// `perform`のほかの文はエフェクトに依らないので、それから届くかは表(`Graph::reaches`)が回をまたいで持つ。
/// エフェクトごとには、その`perform`を持つ関数から呼び手をたどり、表で触れると分かっている関数の手前で止める。
/// 手間はたどった関数と呼び出しの数で決まり、エフェクトごとにプログラム全体を見直さない。
pub(super) struct Touch<'a> {
    graph: &'a Graph,
    effects: FxHashMap<u32, FxHashSet<FnIdx>>,
    /// debugビルドで確かめる回の、プログラム全体から求め直した値。
    whole: Option<Whole>,
}

impl<'a> Touch<'a> {
    /// `whole`があれば、表の値と、求めるエフェクトごとの値をそれと比べる。
    pub(super) fn new(graph: &'a Graph, whole: Option<Whole>) -> Touch<'a> {
        debug_assert!(
            whole.as_ref().is_none_or(|whole| whole
                .generic
                .iter()
                .enumerate()
                .all(|(index, &reaches)| graph.reaches(FnIdx(index as u32)) == reaches)),
            "the touching of a round differs from a whole recompute"
        );
        Touch {
            graph,
            effects: FxHashMap::default(),
            whole,
        }
    }

    /// `effect`の分を求めておく。`of`の前に呼ぶ。
    pub(super) fn prepare(&mut self, effect: u32) {
        if self.effects.contains_key(&effect) {
            return;
        }
        let graph = self.graph;
        let own = own(
            graph.performers(effect),
            |function| graph.callers(function),
            |function| graph.reaches(function),
        );
        debug_assert!(
            self.whole
                .as_ref()
                .is_none_or(|whole| whole.own(effect) == own),
            "the touching of an effect differs from a whole recompute"
        );
        self.effects.insert(effect, own);
    }

    /// `effect`のhandlerに触れる関数。
    pub(super) fn of(&self, effect: u32) -> Touching<'_> {
        Touching {
            graph: self.graph,
            own: &self.effects[&effect],
        }
    }
}

/// `performers`から呼び手をたどって届く関数のうち、エフェクトに依らずに触れる関数(`generic`)でないもの。
fn own<'a>(
    performers: impl Iterator<Item = FnIdx>,
    callers: impl Fn(FnIdx) -> &'a [FnIdx],
    generic: impl Fn(FnIdx) -> bool,
) -> FxHashSet<FnIdx> {
    let mut pending: Vec<FnIdx> = performers.filter(|&function| !generic(function)).collect();
    let mut own: FxHashSet<FnIdx> = pending.iter().copied().collect();
    while let Some(callee) = pending.pop() {
        for &caller in callers(callee) {
            if !generic(caller) && own.insert(caller) {
                pending.push(caller);
            }
        }
    }
    own
}

/// プログラム全体から求め直した、Hに触れるかの判断。debugビルドで、回ごとに変わった所だけを求め直した値
/// (`Graph::reaches`、`Touch::of`)と比べる。
pub(super) struct Whole {
    callers: Vec<Vec<FnIdx>>,
    generic: Vec<bool>,
    performers: FxHashMap<u32, Vec<FnIdx>>,
}

impl Whole {
    pub(super) fn new(program: &Program) -> Whole {
        let count = program.functions.len();
        let mut callers: Vec<Vec<FnIdx>> = vec![Vec::new(); count];
        let mut generic = vec![false; count];
        let mut performers: FxHashMap<u32, Vec<FnIdx>> = FxHashMap::default();
        let mut pending = Vec::new();
        for (index, function) in program.functions.iter().enumerate() {
            let idx = FnIdx(index as u32);
            function.for_each_fn_ref(|callee, kind| {
                if kind == FnRef::Direct {
                    callers[callee.0 as usize].push(idx);
                }
            });
            let (touches, performs) = local(function);
            for effect in performs {
                performers.entry(effect).or_default().push(idx);
            }
            if touches {
                generic[index] = true;
                pending.push(idx);
            }
        }
        while let Some(callee) = pending.pop() {
            for &caller in &callers[callee.0 as usize] {
                if !std::mem::replace(&mut generic[caller.0 as usize], true) {
                    pending.push(caller);
                }
            }
        }
        Whole {
            callers,
            generic,
            performers,
        }
    }

    fn own(&self, effect: u32) -> FxHashSet<FnIdx> {
        own(
            self.performers.get(&effect).into_iter().flatten().copied(),
            |function| &self.callers[function.0 as usize],
            |function| self.generic[function.0 as usize],
        )
    }
}

/// 1つのエフェクトのhandlerに触れる関数(`Touch::of`)。
#[derive(Clone, Copy)]
pub(super) struct Touching<'a> {
    graph: &'a Graph,
    own: &'a FxHashSet<FnIdx>,
}

impl Touching<'_> {
    pub(super) fn contains(self, function: FnIdx) -> bool {
        self.graph.reaches(function) || self.own.contains(&function)
    }
}

/// 呼ぶ相手を見ずに分かる、Hに触れる文。エフェクトに依らずに触れる文を持つかと、`perform`するエフェクト
/// (昇順、重なりなし)を返す。
pub(super) fn local(function: &CoreFn) -> (bool, Vec<u32>) {
    let mut generic = false;
    let mut performs = Vec::new();
    for stmt in function.blocks.iter().flat_map(|block| &block.stmts) {
        let StmtKind::Let {
            var: _,
            rhs: Rhs::Call { call, mask },
        } = &stmt.kind
        else {
            continue;
        };
        let touches = match call {
            Call::Perform { effect, .. } => {
                performs.push(*effect);
                false
            }
            Call::Handle { .. } | Call::Resume { .. } | Call::Clause { .. } => true,
            Call::Apply { yields, .. } => *yields,
            // 子の`evv`は空で、子の`Panic`の中断はyieldでないので、Hに触れない(docs/spec/core-ir.mdの「yield の地点」)
            Call::Direct(..) | Call::Par { .. } => false,
        };
        generic |= touches || !mask.is_empty();
    }
    performs.sort_unstable();
    performs.dedup();
    (generic, performs)
}
