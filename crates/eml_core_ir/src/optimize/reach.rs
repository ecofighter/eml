//! 到達できない関数の除去。後続の書き換えが元の関数を参照されないまま残すので、EP の前に落として、EP と LIR が
//! 使われない関数を運ばないようにする。

use crate::Program;
use eml_extern::RuntimeEntry;
use eml_lir::FnIdx;

/// `program.entry`、`program.root`、ランタイムが名前で呼ぶ関数 (`RuntimeEntry`) から`Call::Direct`、`Rhs::MakeClosure`、
/// `Atom::Fn`で届く関数だけを残し、元の順のまま`FnIdx`を振り直す。
pub(crate) fn retain_reachable(program: &mut Program) {
    let count = program.functions.len();
    let mut reached = vec![false; count];
    // エントリの関数と始めの関数はemlのコードから呼ばれないので、根にして残す (docs/spec/core-ir.mdの「最適化」)
    let mut pending: Vec<FnIdx> = std::iter::once(program.entry).chain(program.root).collect();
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
    if reached.iter().all(|&kept| kept) {
        return;
    }

    let mut renumber = vec![FnIdx(0); count];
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
