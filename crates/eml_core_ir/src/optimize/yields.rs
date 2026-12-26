//! 書き換えた後の `yields` の印の付け直し (docs/spec/core-ir.md の「`yields` の印」と
//! docs/spec/core-ir.md の「`yields` の付け直し」)。

use crate::{Call, CoreFn, FnRef, Program, Rhs, StmtKind};
use eml_lir::{Atom, FnIdx, MaskItem, VerifyError};
use rustc_hash::{FxHashMap, FxHashSet};

use super::known::{known_closures, wrapper};

/// 印を付け直さない関数。handle の本体、節、`return` の節の関数は、印の規則が本体の中身でなく handle で決まる
/// (docs/spec/core-ir.md の「`yields` の印」)。包む関数の形の関数は、値として使われる間だけ印を保つ。値はどの文脈
/// からも呼ばれ、ABI は名前で決まるためである。handle を特殊化した後の `return` の節のように、直接呼ばれるだけに
/// なった関数は、ほかの関数と同じく固定点で印を決める。
pub(super) fn kept_marks(program: &Program) -> FxHashSet<FnIdx> {
    let values = value_references(program);
    let mut keep = FxHashSet::default();
    for (index, function) in program.functions.iter().enumerate() {
        let idx = FnIdx(index as u32);
        if wrapper(function).is_some() && values.contains(&idx) {
            keep.insert(idx);
        }
        handled(function, |target| {
            keep.insert(target);
        });
    }
    keep
}

/// `function`の中の`handle`が本体、節、`return`の節として使う関数。
pub(super) fn handled(function: &CoreFn, mut f: impl FnMut(FnIdx)) {
    let known = known_closures(function);
    let target = |atom: Atom| match atom {
        Atom::Fn(target) => Some(target),
        Atom::Var(var) => known.get(&var).map(|closure| closure.function),
        _ => None,
    };
    for stmt in function.blocks.iter().flat_map(|block| &block.stmts) {
        if let StmtKind::Let {
            var: _,
            rhs:
                Rhs::Call {
                    call:
                        Call::Handle {
                            effect: _,
                            init: _,
                            body,
                            clauses,
                            ret,
                        },
                    mask: _,
                },
        } = &stmt.kind
        {
            let atoms = std::iter::once(*body).chain(clauses.iter().copied());
            atoms.chain([*ret]).filter_map(target).for_each(&mut f);
        }
    }
}

/// 値として使われる関数。`closure f(..)` と `&f` の関数で、直接の呼び出しの呼ぶ相手は含めない。
fn value_references(program: &Program) -> FxHashSet<FnIdx> {
    let mut values = FxHashSet::default();
    for function in &program.functions {
        function.for_each_fn_ref(|target, kind| {
            if kind == FnRef::Value {
                values.insert(target);
            }
        });
    }
    values
}

/// `yields` を最小の固定点で付け直す。translate の印が立ち、本体に yield の地点 (再開できる `perform`、`yields` の
/// `apply`、`resume`、`handle`、yield しうる関数の直接の呼び出し) が残る関数だけが yield しうる。印を付け直さない
/// 関数は translate の印のままにする (`kept_marks`)。印は立つ方へだけ動くので、呼ばれる側が立つたびに呼ぶ側を見直せば、関数と呼び出しの
/// 数に比例する手間で済む。
pub(crate) fn recompute_yields(program: &mut Program) {
    let yields = fixpoint(program);
    for (function, yields) in program.functions.iter_mut().zip(yields) {
        function.yields = yields;
    }
    drop_masks(program);
}

/// 何も飛ばさない`mask`の項目を除く (docs/spec/core-ir.mdの「`mask`の項目の除去」)。残すと、特殊化で消えたhandlerの
/// evidenceを`evv_mask`が探すことになる。
///
/// handlerを決めながら印を下げる`handlers::settle`は、これを呼ばない。そこで残る項目は、handlerを特殊化させないだけで
/// 誤りにはならない。呼ぶようにするなら、docs/spec/core-ir.mdの「handler の特殊化で意味が変わらない理由」を確かめ直す。
fn drop_masks(program: &mut Program) {
    let idle = Idle::new(program);
    for stmt in program
        .functions
        .iter_mut()
        .flat_map(|function| &mut function.blocks)
        .flat_map(|block| &mut block.stmts)
    {
        if let StmtKind::Let {
            var: _,
            rhs: Rhs::Call { call, mask },
        } = &mut stmt.kind
        {
            mask.retain(|item| !idle.holds(call, item));
        }
    }
}

/// `drop_masks`が除く項目が残っていないことを確かめる。
pub(crate) fn verify_masks(program: &Program) -> Result<(), VerifyError> {
    let idle = Idle::new(program);
    for function in &program.functions {
        for stmt in function.blocks.iter().flat_map(|block| &block.stmts) {
            if let StmtKind::Let {
                var: _,
                rhs: Rhs::Call { call, mask },
            } = &stmt.kind
                && let Some(item) = mask.iter().find(|item| idle.holds(call, item))
            {
                let effect = &program.effects[item.effect as usize].name;
                return Err(VerifyError {
                    function: function.name.clone(),
                    message: format!("a call that does not yield masks `{effect}`"),
                });
            }
        }
    }
    Ok(())
}

/// 何も飛ばさない`mask`の項目の見分け方。
struct Idle {
    /// 関数ごとの`yields`の印。
    marks: Vec<bool>,
    /// エフェクトごとの、どの操作も再開するか。
    resumes: Vec<bool>,
}

impl Idle {
    fn new(program: &Program) -> Self {
        let functions = program.functions.iter();
        let effects = program.effects.iter();
        Self {
            marks: functions.map(|function| function.yields).collect(),
            resumes: effects
                .map(|effect| effect.operations.iter().all(|op| op.resumable))
                .collect(),
        }
    }

    fn holds(&self, call: &Call, item: &MaskItem) -> bool {
        self.resumes[item.effect as usize]
            && !call_yields(call, |target| self.marks[target.0 as usize])
    }
}

/// 呼び出しがyieldの地点か。直接の呼び出しは、呼ぶ相手がyieldしうるか (`marked`) で決まる。
fn call_yields(call: &Call, marked: impl FnOnce(FnIdx) -> bool) -> bool {
    match call {
        Call::Direct(target, _) => marked(*target),
        Call::Perform { resumable, .. } => *resumable,
        Call::Apply { yields, .. } => *yields,
        Call::Resume { .. } | Call::Handle { .. } => true,
        Call::Clause { .. } | Call::Par { .. } => false,
    }
}

/// 付け直した後の、関数ごとの印。
fn fixpoint(program: &Program) -> Vec<bool> {
    let keep = kept_marks(program);
    let count = program.functions.len();
    let mut yields = vec![false; count];
    let mut callers: FxHashMap<FnIdx, Vec<FnIdx>> = FxHashMap::default();
    let mut pending = Vec::new();
    for (index, function) in program.functions.iter().enumerate() {
        let idx = FnIdx(index as u32);
        let starts = if keep.contains(&idx) {
            function.yields
        } else if function.yields {
            function.for_each_fn_ref(|callee, kind| {
                if kind == FnRef::Direct {
                    callers.entry(callee).or_default().push(idx);
                }
            });
            yields_locally(function)
        } else {
            false
        };
        if starts {
            yields[index] = true;
            pending.push(idx);
        }
    }
    while let Some(callee) = pending.pop() {
        for &caller in callers.get(&callee).into_iter().flatten() {
            if !std::mem::replace(&mut yields[caller.0 as usize], true) {
                pending.push(caller);
            }
        }
    }
    yields
}

/// 呼ぶ相手を見ずに分かる yield の地点を持つか。
pub(super) fn yields_locally(function: &CoreFn) -> bool {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.stmts)
        .any(|stmt| match &stmt.kind {
            StmtKind::Let {
                var: _,
                rhs: Rhs::Call { call, mask: _ },
            } => call_yields(call, |_| false),
            _ => false,
        })
}
