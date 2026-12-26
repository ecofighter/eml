//! 状態を渡す形の経路に入れる関数を決める、H に触れるかの判断 (docs/spec/core-ir.md の「handler への特殊化」)。

use std::collections::BTreeMap;

use crate::{Call, CoreFn, FnRef, Program, Rhs, StmtKind};
use eml_lir::FnIdx;

/// 関数が、どのエフェクトのhandlerに触れるか。Hに触れるとは、その関数か、直接の呼び出しでたどれる関数が、H宛ての
/// `perform`、`mask`の付いた呼び出し、`handle`、`resume`、`clause`、`yields`の`apply`のどれかを持つことである。
/// 触れない関数はHのevidenceを引かないので、Hのhandleを特殊化してevidenceがなくなっても、そのまま動く。最小の
/// 固定点で、触れる関数の呼び手は触れる。値は成分ごとに求める(`super::settle::settle`)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Touched {
    /// `perform`のほかの、エフェクトに依らずに触れる文を持つか、それを持つ関数を直接の呼び出しでたどれる。
    All,
    /// 触れるエフェクト。昇順で重なりがない。
    Effects(Vec<u32>),
}

impl Default for Touched {
    fn default() -> Touched {
        Touched::Effects(Vec::new())
    }
}

impl Touched {
    /// `other`が触れるエフェクトも触れるようにする。返すのは、変わったかである。
    pub(super) fn join(&mut self, other: &Touched) -> bool {
        match (&mut *self, other) {
            (Touched::All, _) => false,
            (_, Touched::All) => {
                *self = Touched::All;
                true
            }
            (Touched::Effects(own), Touched::Effects(more)) => {
                if more.iter().all(|effect| own.binary_search(effect).is_ok()) {
                    return false;
                }
                own.extend_from_slice(more);
                own.sort_unstable();
                own.dedup();
                true
            }
        }
    }
}

/// 1つのエフェクトのhandlerに触れる関数。
#[derive(Clone, Copy)]
pub(super) struct Touching<'a> {
    touches: &'a [Touched],
    effect: u32,
}

impl<'a> Touching<'a> {
    pub(super) fn new(touches: &'a [Touched], effect: u32) -> Touching<'a> {
        Touching { touches, effect }
    }

    pub(super) fn contains(self, function: FnIdx) -> bool {
        match &self.touches[function.0 as usize] {
            Touched::All => true,
            Touched::Effects(effects) => effects.binary_search(&self.effect).is_ok(),
        }
    }

    /// 状態を渡す形で、直接の呼び出し先`target`が経路の関数か。経路をたどる所、複製の結果を受けるタプルを先に足す所、
    /// 複製の呼び出しに替える所は、この1つの判断を使う。食い違うと、足していないタプルを引いて止まる。
    pub(super) fn follows(self, program: &Program, target: FnIdx) -> bool {
        program.function(target).yields && self.contains(target)
    }
}

/// プログラム全体から求め直した、関数ごとのHに触れるか。debugビルドが、パスの終わりに成分ごとに求めた値と比べる。
pub(super) fn whole(program: &Program) -> Vec<Touched> {
    let count = program.functions.len();
    let mut callers: Vec<Vec<FnIdx>> = vec![Vec::new(); count];
    let mut generic = vec![false; count];
    let mut performers: BTreeMap<u32, Vec<FnIdx>> = BTreeMap::new();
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
    let mut touched: Vec<Touched> = generic
        .iter()
        .map(|&all| {
            if all {
                Touched::All
            } else {
                Touched::default()
            }
        })
        .collect();
    for (&effect, performers) in &performers {
        let mut seen = generic.clone();
        let mut pending: Vec<FnIdx> = Vec::new();
        for &performer in performers {
            if !std::mem::replace(&mut seen[performer.0 as usize], true) {
                pending.push(performer);
            }
        }
        while let Some(callee) = pending.pop() {
            if let Touched::Effects(effects) = &mut touched[callee.0 as usize] {
                effects.push(effect);
            }
            for &caller in &callers[callee.0 as usize] {
                if !std::mem::replace(&mut seen[caller.0 as usize], true) {
                    pending.push(caller);
                }
            }
        }
    }
    touched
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
        generic |= touches || mask.is_some();
    }
    performs.sort_unstable();
    performs.dedup();
    (generic, performs)
}
