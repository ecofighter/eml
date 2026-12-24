//! handlerへの特殊化が関数を扱う順と、成分ごとの`yields`の印とHに触れるかの求め直し
//! (docs/spec/core-ir.mdの「入れ子の handler」)。

use rustc_hash::{FxHashMap, FxHashSet};

use super::super::yields::{handled, yields_locally};
use super::touch::{self, Touched};
use crate::{FnRef, Program};
use eml_lir::FnIdx;

/// 関数ごとの、依る関数の番号。直接呼ぶ関数と、各`handle`の本体、節、`return`の節である。handleを決めるときに
/// 読むのは、この依存でたどれる関数のコードと印だけである。
pub(super) fn dependencies(program: &Program) -> Vec<Vec<usize>> {
    program
        .functions
        .iter()
        .map(|function| {
            let mut next = Vec::new();
            function.for_each_fn_ref(|target, kind| {
                if kind == FnRef::Direct {
                    next.push(target.0 as usize);
                }
            });
            handled(function, |target| next.push(target.0 as usize));
            next
        })
        .collect()
}

/// `members`(番号の順)の`yields`の印とHに触れるかを、`members`の中の最小の固定点で求め直す。`members`の外の
/// 関数の値は、もう変わらない値として読む。
///
/// 印は「`yields` の付け直し」の規則に従う。`kept`の関数は今の印を保ち、今の印が立っていない関数は立たない。ほかの
/// 関数は、yieldの地点を持つか、直接呼ぶ関数の印が立てば立つ。Hに触れるかは、エフェクトに依らずに触れる文を持てば
/// どのエフェクトにも触れ、そうでなければ自分が`perform`するエフェクトと、直接呼ぶ関数が触れるエフェクトに触れる。
pub(super) fn settle(
    program: &mut Program,
    kept: &FxHashSet<FnIdx>,
    touches: &mut [Touched],
    members: &[FnIdx],
) {
    let at: FxHashMap<FnIdx, usize> = members
        .iter()
        .enumerate()
        .map(|(index, &function)| (function, index))
        .collect();
    // `members`の中の関数ごとの、それを直接呼ぶ`members`の関数
    let mut callers: Vec<Vec<usize>> = vec![Vec::new(); members.len()];
    let mut open = Vec::with_capacity(members.len());
    let mut marks = Vec::with_capacity(members.len());
    let mut sets = Vec::with_capacity(members.len());
    for (index, &member) in members.iter().enumerate() {
        let function = program.function(member);
        let keeps = kept.contains(&member);
        let opened = !keeps && function.yields;
        let mut mark = if keeps {
            function.yields
        } else {
            opened && yields_locally(function)
        };
        let (generic, performs) = touch::local(function);
        let mut set = if generic {
            Touched::All
        } else {
            Touched::Effects(performs)
        };
        function.for_each_fn_ref(|callee, kind| {
            if kind != FnRef::Direct {
                return;
            }
            match at.get(&callee) {
                Some(&local) => callers[local].push(index),
                None => {
                    mark |= opened && program.function(callee).yields;
                    set.join(&touches[callee.0 as usize]);
                }
            }
        });
        open.push(opened);
        marks.push(mark);
        sets.push(set);
    }
    let mut pending: Vec<usize> = (0..members.len()).filter(|&index| marks[index]).collect();
    while let Some(callee) = pending.pop() {
        for &caller in &callers[callee] {
            if open[caller] && !std::mem::replace(&mut marks[caller], true) {
                pending.push(caller);
            }
        }
    }
    let mut pending: Vec<usize> = (0..members.len()).collect();
    while let Some(callee) = pending.pop() {
        for &caller in &callers[callee] {
            if caller != callee {
                let set = sets[callee].clone();
                if sets[caller].join(&set) {
                    pending.push(caller);
                }
            }
        }
    }
    for ((&member, mark), set) in members.iter().zip(marks).zip(sets) {
        program.functions[member.0 as usize].yields = mark;
        touches[member.0 as usize] = set;
    }
}
