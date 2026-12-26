//! 関数の到達。書き換えは元の関数を参照されないまま残すので、融合は届く関数だけを書き換え、`optimize`の終わりに届かない
//! 関数を落として、EPとLIRが使われない関数を運ばないようにする。

use crate::Program;
use eml_extern::RuntimeEntry;
use eml_lir::FnIdx;

/// `program.entry`、`program.root`、ランタイムが名前で呼ぶ関数 (`RuntimeEntry`)、`also`から`Call::Direct`、
/// `Rhs::MakeClosure`、`Atom::Fn`で届くかを、関数ごとに返す。
pub(crate) fn reachable(program: &Program, also: impl IntoIterator<Item = FnIdx>) -> Vec<bool> {
    let mut reached = vec![false; program.functions.len()];
    // エントリの関数と始めの関数はemlのコードから呼ばれないので、根にする (docs/spec/core-ir.mdの「最適化」)
    let mut pending: Vec<FnIdx> = also.into_iter().collect();
    pending.push(program.entry);
    pending.extend(program.root);
    pending.extend(
        program
            .functions
            .iter()
            .enumerate()
            .filter(|(_, function)| {
                RuntimeEntry::ALL
                    .iter()
                    .any(|runtime| runtime.name() == function.name)
            })
            .map(|(index, _)| FnIdx(index as u32)),
    );
    while let Some(function) = pending.pop() {
        if std::mem::replace(&mut reached[function.0 as usize], true) {
            continue;
        }
        program.functions[function.0 as usize].for_each_fn_ref(|target, _| pending.push(target));
    }
    reached
}

/// 届く関数 (`reachable`) だけを残し、元の順のまま`FnIdx`を振り直す。
pub(crate) fn retain_reachable(program: &mut Program) {
    let reached = reachable(program, []);
    if reached.iter().all(|&kept| kept) {
        return;
    }

    let mut renumber = vec![FnIdx(0); reached.len()];
    let mut next = 0;
    for (index, &kept) in reached.iter().enumerate() {
        if kept {
            renumber[index] = FnIdx(next);
            next += 1;
        }
    }
    let mut index = 0;
    program.functions.retain(|_| {
        index += 1;
        reached[index - 1]
    });
    program.entry = renumber[program.entry.0 as usize];
    program.root = program.root.map(|root| renumber[root.0 as usize]);
    for function in &mut program.functions {
        function.for_each_fn_ref_mut(|target| *target = renumber[target.0 as usize]);
    }
}
