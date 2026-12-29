//! handle、`perform`、`resume`、`mask`の変換と、節ごとのin-placeのエントリ
//! (docs/spec/core-ir.mdの「handle と `prompt$`」「再開と状態」
//! 「`perform` と節の3つの形」「`mask` の包み」)。エントリを先にすべて決めてから、関数ごとに命令を置き換える。handleの場所は
//! エントリの関数を`evidence`の命令に書くので、どの節がどの形になるかを先に知る必要があるためである。

use std::mem;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::builder::FnBuilder;
use crate::tail::tail_position_call;
use crate::{Call, CoreFn, Program, Rhs, Stmt, StmtKind, TermKind};
use eml_extern::CFunction;
use eml_lir::{
    At, Atom, BlockId, FnIdx, Mark, MaskRef, OpRet, OperationInfo, Prim, Repr, ScopeId, VarId,
    VarInfo, operation, push_var,
};

use super::split::Annotations;
use super::{Helpers, captured_mark, direct, dummy};

/// translate の節の関数 g ごとの in-place のエントリ。すぐに再開する節では g 自身を書き換えてエントリにし、ほかの節では
/// yield を始めるエントリ `g$entry` を足す。返す表は g からエントリへの対応である。
pub(super) fn entries(
    program: &mut Program,
    count: usize,
    helpers: &mut Helpers,
) -> FxHashMap<FnIdx, FnIdx> {
    let mut clauses = Vec::new();
    for function in &program.functions[..count] {
        for stmt in function.blocks.iter().flat_map(|block| &block.stmts) {
            if let Some((effect, values)) = handled(stmt) {
                for (op, &value) in values.iter().enumerate() {
                    clauses.push((clause_target(function, value), effect, op as u32));
                }
            }
        }
    }
    let mut entries = FxHashMap::default();
    for (clause, effect, op) in clauses {
        // 同じ g を2回書き換えると、エントリの引数と状態の取り出しが重なる。translate は節ごとに別の g を作る
        debug_assert!(
            !entries.contains_key(&clause),
            "a clause function is handled once"
        );
        let operation = operation(&program.effects, effect, op);
        let entry = if runs_in_place(program, program.function(clause), operation) {
            into_entry(program, clause, effect, op);
            clause
        } else {
            let entry = yielding_entry(program, helpers, clause, effect, op);
            program.functions.push(entry);
            FnIdx(program.functions.len() as u32 - 1)
        };
        entries.insert(clause, entry);
    }
    entries
}

/// 関数の handle、`perform`、`resume`、`mask` を置き換え、yield の地点の扱いを変える所を返す。ブロックは分けずに
/// 文を足すだけなので、ブロックの番号は変わらない。
pub(super) fn lower(
    program: &mut Program,
    index: FnIdx,
    entries: &FxHashMap<FnIdx, FnIdx>,
    helpers: &mut Helpers,
) -> Annotations {
    let mut annotations = Annotations::default();
    let source = program.function(index);
    if !source
        .blocks
        .iter()
        .flat_map(|block| &block.stmts)
        .any(lowered)
    {
        return annotations;
    }
    let handles = source
        .blocks
        .iter()
        .flat_map(|block| &block.stmts)
        .any(|stmt| handled(stmt).is_some());
    let mut function = source.clone();
    let prompt = handles.then(|| helpers.prompt(program));
    // 節の値のクロージャはhandleのためだけに作られるので、その文を消し、関数と捕獲をevidenceのエントリにする。
    // handleのほかに使いのある節の変数は内部の誤りである。translateは節の`closure`とhandleの間に、ほかの節と
    // `return`の節の`closure`しか置かないので、捕獲は呼び出しもyieldの地点もまたがない
    let clause_vars: FxHashSet<VarId> = function
        .blocks
        .iter()
        .flat_map(|block| &block.stmts)
        .filter_map(handled)
        .flat_map(|(_, values)| values)
        .filter_map(|value| match value {
            Atom::Var(var) => Some(*var),
            _ => None,
        })
        .collect();
    let mut uses = 0usize;
    for block in &function.blocks {
        let mut count = |atom: Atom| {
            if let Atom::Var(var) = atom
                && clause_vars.contains(&var)
            {
                uses += 1;
            }
        };
        block
            .stmts
            .iter()
            .for_each(|stmt| stmt.kind.for_each_atom(&mut count));
        block.term.kind.for_each_atom(&mut count);
    }
    let handled_values = function
        .blocks
        .iter()
        .flat_map(|block| &block.stmts)
        .filter_map(handled)
        .flat_map(|(_, values)| values)
        .filter(|value| matches!(value, Atom::Var(_)))
        .count();
    assert!(
        uses == handled_values && clause_vars.len() == handled_values,
        "internal error: a clause of a handle has a use other than its handle"
    );
    let clause_closures: FxHashMap<VarId, (FnIdx, Vec<Atom>)> = function
        .blocks
        .iter()
        .flat_map(|block| &block.stmts)
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::Let {
                var,
                rhs: Rhs::MakeClosure(target, captures),
            } if clause_vars.contains(var) => Some((*var, (*target, captures.clone()))),
            _ => None,
        })
        .collect();
    let yields = function.yields;
    let mut blocks = mem::take(&mut function.blocks);
    for (index, block) in blocks.iter_mut().enumerate() {
        let id = BlockId(index as u32);
        let mut out = Out {
            vars: &mut function.vars,
            stmts: Vec::with_capacity(block.stmts.len()),
            at: At::unplaced(ScopeId::ROOT),
        };
        for stmt in mem::take(&mut block.stmts) {
            out.at = stmt.at;
            let StmtKind::Let { var, rhs } = stmt.kind else {
                out.stmts.push(stmt);
                continue;
            };
            match rhs {
                Rhs::MakeClosure(..) if clause_closures.contains_key(&var) => {}
                Rhs::Call {
                    call:
                        Call::Handle {
                            effect,
                            init,
                            body,
                            clauses,
                            ret,
                        },
                    mask: _,
                } => {
                    let prompt = prompt.expect("`prompt$` is made for a function with a handle");
                    let entries = clauses
                        .iter()
                        .map(|value| {
                            let made = match value {
                                Atom::Fn(clause) => Some((*clause, Vec::new())),
                                Atom::Var(var) => clause_closures.get(var).cloned(),
                                _ => None,
                            };
                            let (clause, captures) = made.unwrap_or_else(|| {
                                panic!(
                                    "internal error: a clause of a handle is not a closure made in its function"
                                )
                            });
                            (entries[&clause], captures)
                        })
                        .collect();
                    out.handle(
                        &mut annotations,
                        id,
                        var,
                        effect,
                        init,
                        body,
                        entries,
                        ret,
                        prompt,
                    );
                }
                Rhs::Call {
                    call:
                        Call::Perform {
                            effect,
                            op,
                            resumable: _,
                            args,
                        },
                    mask: _,
                } => out.perform(var, effect, op, args),
                Rhs::Call {
                    call: Call::Resume { k, arg, state },
                    mask,
                } => {
                    // 再開した計算の yield は、`k` の外側の row、つまりこの関数の row を通る
                    let apply = Call::Apply {
                        callee: k,
                        args: vec![arg, state],
                        yields,
                        prompt: None,
                    };
                    out.masked_call(&mut annotations, id, var, apply, mask, yields);
                }
                Rhs::Call { call, mask } if mask.is_some() => {
                    out.masked_call(&mut annotations, id, var, call, mask, yields);
                }
                rhs => out.push(StmtKind::Let { var, rhs }),
            }
        }
        block.stmts = out.stmts;
    }
    function.blocks = blocks;
    program.functions[index.0 as usize] = function;
    annotations
}

/// この変換が置き換える文。
fn lowered(stmt: &Stmt) -> bool {
    match &stmt.kind {
        StmtKind::Let {
            var: _,
            rhs:
                Rhs::Call {
                    call: Call::Handle { .. } | Call::Perform { .. } | Call::Resume { .. },
                    mask: _,
                },
        } => true,
        StmtKind::Let {
            var: _,
            rhs: Rhs::Call { call: _, mask },
        } => mask.is_some(),
        _ => false,
    }
}

/// handle の文なら、そのエフェクトと節の値。
fn handled(stmt: &Stmt) -> Option<(u32, &Vec<Atom>)> {
    match &stmt.kind {
        StmtKind::Let {
            var: _,
            rhs:
                Rhs::Call {
                    call:
                        Call::Handle {
                            effect,
                            init: _,
                            body: _,
                            clauses,
                            ret: _,
                        },
                    mask: _,
                },
        } => Some((*effect, clauses)),
        _ => None,
    }
}

/// 節の値 `&g` か、同じ関数の中の `closure g(..)` の変数から g を読む。translate はほかの形で節を渡さない。
fn clause_target(function: &CoreFn, value: Atom) -> FnIdx {
    let closure = match value {
        Atom::Fn(target) => Some(target),
        Atom::Var(value) => function
            .blocks
            .iter()
            .flat_map(|block| &block.stmts)
            .find_map(|stmt| match &stmt.kind {
                StmtKind::Let {
                    var,
                    rhs: Rhs::MakeClosure(target, _),
                } if *var == value => Some(*target),
                _ => None,
            }),
        Atom::Int(_) | Atom::Float(_) | Atom::Unit | Atom::Tag(_) | Atom::Mask(_) => None,
    };
    closure.unwrap_or_else(|| {
        panic!(
            "internal error: a clause of a handler in `{}` is neither `&g` nor a closure of the same function",
            function.name
        )
    })
}

/// すぐに再開し、本体に yield の地点がない節か (docs/spec/core-ir.md の
/// 「`perform` と節の3つの形」)。EP の前の命令で、yield の地点になるものがないことを確かめる。`k` の使いが末尾の
/// `resume` の呼ばれる値だけなら、どの道でも `k` を1回だけ、最後に再開する。IO の extern と `never` の操作は、
/// 巻き戻しで κ を作らずに中断するので、yield の地点に数えない。その場で動く節の本体は under の形で handler の
/// 外側の `evv` で動くので、中断は handle の外の handler に届く。
fn runs_in_place(program: &Program, clause: &CoreFn, operation: &OperationInfo) -> bool {
    if !operation.resumable {
        return false;
    }
    let params = clause.params();
    let k = params[params.len() - 2];
    let mut returns = 0;
    for block in &clause.blocks {
        let tail = tail_position_call(block, &program.c_functions);
        match block.term.kind {
            TermKind::Return(_) => {
                let resumed = matches!(
                    tail,
                    Some((_, Call::Resume { k: Atom::Var(var), .. })) if *var == k
                );
                if !resumed {
                    return false;
                }
                returns += 1;
            }
            TermKind::Jump { .. } | TermKind::Switch { .. } => {}
        }
        let tail = tail.map(|(at, _)| at);
        for (at, stmt) in block.stmts.iter().enumerate() {
            let yield_point = match &stmt.kind {
                StmtKind::Let {
                    var: _,
                    rhs: Rhs::Call { call, mask },
                } => {
                    mask.is_some()
                        || match call {
                            // 末尾の位置の `resume` は、上で `k` の再開だと確かめた
                            Call::Resume { .. } => tail != Some(at),
                            Call::Perform {
                                effect: _,
                                op: _,
                                resumable,
                                args: _,
                            } => *resumable,
                            Call::Clause { .. } => true,
                            Call::Handle { .. } => clause.yields,
                            Call::Direct(target, _) => program.function(*target).yields,
                            Call::Apply {
                                callee: _,
                                args: _,
                                yields,
                                prompt: _,
                            } => *yields,
                            Call::Par { .. } => false,
                        }
                }
                _ => continue,
            };
            if yield_point {
                return false;
            }
        }
    }
    let mut uses = 0;
    let mut count = |atom: Atom| uses += usize::from(atom == Atom::Var(k));
    for block in &clause.blocks {
        block
            .stmts
            .iter()
            .for_each(|stmt| stmt.kind.for_each_atom(&mut count));
        block.term.kind.for_each_atom(&mut count);
    }
    uses == returns
}

/// すぐに再開する節の関数 g を、その場でエントリにする。引数を「捕獲、evidence、操作の引数」にし、状態はエントリの先頭で
/// evidence の欄から取り出す。末尾の `resume k(v, s)` は、状態を欄に戻して v を返す形にする。本体が何かを呼ぶなら
/// under の形にし、エントリの先頭で `evv` を evidence の外側に替え、`return` の前に戻す。節の本体は handler の外側で
/// 動くので、本体の中の中断と `perform` が handle の本体の中の handler に届かないようにするためである。何も呼ばず、
/// `faults` でない extern だけを使う節では `evv` を読む命令がないので、替えない (docs/spec/core-ir.md の
/// 「`perform` と節の3つの形」)。
fn into_entry(program: &mut Program, clause: FnIdx, effect: u32, op: u32) {
    let operation = operation(&program.effects, effect, op);
    let operation_params = operation.params.len();
    let ret_mark = operation.ret_mark;
    let resumes: Vec<(usize, usize)> = program
        .function(clause)
        .blocks
        .iter()
        .enumerate()
        .filter_map(|(index, block)| {
            tail_position_call(block, &program.c_functions).map(|(at, _)| (index, at))
        })
        .collect();
    let function = &mut program.functions[clause.0 as usize];
    let under = calls_anything(function, &resumes, &program.c_functions);
    let params = function.params().to_vec();
    let captures = params.len() - operation_params - 2;
    let state = params[params.len() - 1];
    let evidence = fresh(&mut function.vars, "e", Repr::Cev, Mark::Unr);
    let outer_evv = under.then(|| {
        let w = fresh(
            &mut function.vars,
            "w",
            Prim::EvvGet.row().ret,
            Prim::EvvGet.row().ret_mark,
        );
        let o = fresh(
            &mut function.vars,
            "o",
            Prim::EvEvv.row().ret,
            Prim::EvEvv.row().ret_mark,
        );
        (w, o)
    });
    let mut values = Vec::new();
    for (index, at) in resumes {
        let unit = fresh(
            &mut function.vars,
            "u",
            Repr::Unit,
            Prim::EvSetState.row().ret_mark,
        );
        let restore = outer_evv.map(|(w, _)| {
            let unit = fresh(
                &mut function.vars,
                "u",
                Repr::Unit,
                Prim::EvvSet.row().ret_mark,
            );
            (unit, w)
        });
        let block = &mut function.blocks[index];
        let StmtKind::Let {
            var: result,
            rhs:
                Rhs::Call {
                    call:
                        Call::Resume {
                            k: _,
                            arg,
                            state: resumed,
                        },
                    mask: _,
                },
        } = block.stmts[at].kind
        else {
            unreachable!("every return of a clause run in place returns a tail resume");
        };
        // 末尾の位置の呼び出しの後には、結果を読まない純粋な `let` だけが残りうる。結果の変数は下で消えるので、
        // 後ろの文が読んでいれば変換の誤りである
        debug_assert!(
            block.stmts[at + 1..].iter().all(|stmt| {
                let mut reads = false;
                stmt.kind
                    .for_each_atom(|atom| reads |= atom == Atom::Var(result));
                !reads
            }),
            "no statement after the tail resume reads its result"
        );
        // `resume`に代わる文は`resume`の出どころを保ち、足す`evv`の戻しはそれを受ける
        // (docs/spec/core-ir.mdの「`perform` と節の3つの形」)
        let stmt = &mut block.stmts[at];
        stmt.kind = StmtKind::Let {
            var: unit,
            rhs: Rhs::Prim(Prim::EvSetState, vec![Atom::Var(evidence), resumed]),
        };
        let resumed_at = stmt.at;
        if let Some((unit, w)) = restore {
            block.stmts.insert(
                at + 1,
                Stmt::new(
                    resumed_at,
                    StmtKind::Let {
                        var: unit,
                        rhs: Rhs::Prim(Prim::EvvSet, vec![Atom::Var(w)]),
                    },
                ),
            );
        }
        block.term.kind = TermKind::Return(arg);
        values.push(arg);
    }
    // 返す値の Repr は操作の結果の型から決まる。定数より変数の Repr を選ぶのは、`#N` が `enum` にも `tobj` にも
    // 収まるためである。操作の ABI に合わせるのは box の挿入である。印は Repr と違って操作の表から直接写す。取り出す
    // 状態の変数は、translate が節の状態の引数に付けた印のままにする。その印は `poly` より正確で、`poly` と互換なので、
    // ほかの状態の変数と同じ `poly` に揃えなくても V2 を通る (docs/spec/core-ir.md の「EP が足す変数の印」)
    let ret = values
        .iter()
        .find_map(|value| match value {
            Atom::Var(var) => Some(function.repr(*var)),
            _ => None,
        })
        .unwrap_or_else(|| atom_repr(values[0]));
    let mut prologue = Vec::new();
    if let Some((w, o)) = outer_evv {
        let unit = fresh(
            &mut function.vars,
            "u",
            Repr::Unit,
            Prim::EvvSet.row().ret_mark,
        );
        prologue.extend([
            StmtKind::Let {
                var: w,
                rhs: Rhs::Prim(Prim::EvvGet, Vec::new()),
            },
            StmtKind::Let {
                var: o,
                rhs: Rhs::Prim(Prim::EvEvv, vec![Atom::Var(evidence)]),
            },
            StmtKind::Let {
                var: unit,
                rhs: Rhs::Prim(Prim::EvvSet, vec![Atom::Var(o)]),
            },
        ]);
    }
    prologue.push(StmtKind::Let {
        var: state,
        rhs: Rhs::Prim(Prim::EvTakeState, vec![Atom::Var(evidence)]),
    });
    let mut entry_params = params[..captures].to_vec();
    entry_params.push(evidence);
    entry_params.extend_from_slice(&params[captures..captures + operation_params]);
    let entry = &mut function.blocks[BlockId::ENTRY.0 as usize];
    entry.params = entry_params;
    // 先頭に足す文は、ブロックの最初の文か、文がなければ終端の出どころを持つ (docs/spec/lir.mdの「出どころ」)
    let first = entry.stmts.first().map_or(entry.term.at, |stmt| stmt.at);
    entry.stmts.splice(
        0..0,
        prologue.into_iter().map(|kind| Stmt::new(first, kind)),
    );
    function.ret = ret;
    function.ret_mark = ret_mark;
    function.name.push_str("$entry");
    function.clause = Some((effect, op));
    // エントリは操作の ABI で呼ばれ、`prompt$` に呼ばれる節の `split` を持たない
    // (docs/spec/lir.md の「関数の ABI」)
    function.split = None;
}

/// 節の本体が、末尾の `resume` のほかに呼び出しか、中断を始めうる (`faults` の) extern を持つか。`resumes` は末尾の
/// `resume` の位置である。IO の失敗と `Panic` は handle の外の `try_io` と `try_panic` が捕まえるので、そうした extern
/// を持つ節も under の形にする (docs/spec/core-ir.md の「`perform` と節の3つの形」)。
fn calls_anything(clause: &CoreFn, resumes: &[(usize, usize)], c_functions: &[CFunction]) -> bool {
    clause.blocks.iter().enumerate().any(|(index, block)| {
        block
            .stmts
            .iter()
            .enumerate()
            .any(|(at, stmt)| match &stmt.kind {
                StmtKind::Let {
                    var: _,
                    rhs: Rhs::Call { .. },
                } => !resumes.contains(&(index, at)),
                StmtKind::Let {
                    var: _,
                    rhs: Rhs::Extern { ext, args: _ },
                } => ext.row(c_functions).faults,
                _ => false,
            })
    })
}

/// 再開する節と `never` の節のエントリ `g$entry`。節のクロージャを作って yield か中断を始め、ダミーを返す。`prompt$` が
/// 後でそのクロージャを、再開する節なら `(k, st)`、`never` の節なら `(st)` で呼ぶ。
fn yielding_entry(
    program: &mut Program,
    helpers: &mut Helpers,
    clause: FnIdx,
    effect: u32,
    op: u32,
) -> CoreFn {
    let id = helpers.id(program);
    let operation = operation(&program.effects, effect, op).clone();
    let function = program.function(clause);
    // g は捕獲と操作の引数の後に、再開する節なら `k` と状態を、`never` の節なら状態だけを受ける
    let trailing = if operation.resumable { 2 } else { 1 };
    let params = function.params();
    let captures = params.len() - operation.params.len() - trailing;
    let mut b = FnBuilder::new();
    let mut args = Vec::new();
    for &param in &params[..captures] {
        args.push(Atom::Var(b.param(function.vars[param.0 as usize].clone())));
    }
    let evidence = b.param(VarInfo::new("e", Repr::Cev, Mark::Unr));
    for (&param, &repr) in params[captures..].iter().zip(&operation.params) {
        let VarInfo { name, mark, .. } = &function.vars[param.0 as usize];
        args.push(Atom::Var(b.param(VarInfo::new(name, repr, *mark))));
    }
    // `closure` は引数を1つ以上とるので、捕獲も操作の引数もなければ関数の値にする
    let body = if args.is_empty() {
        Atom::Fn(clause)
    } else {
        let mark = captured_mark(|var| b.mark(var), &args);
        Atom::Var(b.bind(
            VarInfo::new("c", Repr::TObj, mark),
            Rhs::MakeClosure(clause, args),
        ))
    };
    // 中断は継続を組み立てずに巻き戻すので、最初の κ `id$` を渡すのは yield だけである
    // (docs/spec/core-ir.md の「`perform` と節の3つの形」)
    let (start, args) = if operation.resumable {
        (Prim::YieldTo, vec![Atom::Var(evidence), body, Atom::Fn(id)])
    } else {
        (Prim::YieldAbort, vec![Atom::Var(evidence), body])
    };
    b.bind(
        VarInfo::new("u", Repr::Unit, start.row().ret_mark),
        Rhs::Prim(start, args),
    );
    let ret = match operation.ret {
        OpRet::Repr(repr) => repr,
        OpRet::Never => Repr::Obj,
    };
    let value = dummy(ret, |info, rhs| b.bind(info, rhs));
    b.terminate(TermKind::Return(value));
    // `yield_to` のエントリはいつも yield を始めるので、g の印によらず `yields` を立てる。`never` のエントリは中断を始めるだけで、
    // 中断は継続を作らずに巻き戻すので立てない (docs/spec/core-ir.md の「`perform` と節の3つの形」)。
    // 戻り値の印は操作の表から写す。`never` の操作の表の印は `poly` である
    // エントリは節の宣言から作る関数なので、gの根のソースを持ち、文は位置を持たない (docs/spec/core-ir.mdの
    // 「`perform` と節の3つの形」)
    let name = format!("{}$entry", function.name);
    let root = function.scopes[0].source;
    let mut entry = b.finish(
        name,
        true,
        operation.resumable,
        ret,
        operation.ret_mark,
        root,
    );
    entry.clause = Some((effect, op));
    entry
}

fn fresh(vars: &mut Vec<VarInfo>, name: &str, repr: Repr, mark: Mark) -> VarId {
    push_var(vars, VarInfo::new(name, repr, mark))
}

/// 定数がそのまま収まる Repr。
fn atom_repr(atom: Atom) -> Repr {
    match atom {
        Atom::Int(_) => Repr::Int,
        Atom::Float(_) => Repr::Float,
        Atom::Unit => Repr::Unit,
        Atom::Tag(_) => Repr::Enum,
        Atom::Mask(_) => Repr::Mask,
        Atom::Fn(_) | Atom::Var(_) => Repr::TObj,
    }
}

/// 置き換えた後のブロックの文。
struct Out<'a> {
    vars: &'a mut Vec<VarInfo>,
    stmts: Vec<Stmt>,
    /// 置き換えている文の出どころ。置き換えた文はこれを持つ(docs/spec/lir.mdの「出どころ」)。
    at: At,
}

impl Out<'_> {
    fn push(&mut self, kind: StmtKind) {
        self.stmts.push(Stmt::new(self.at, kind));
    }

    fn bind(&mut self, name: &str, repr: Repr, mark: Mark, rhs: Rhs) -> VarId {
        let var = fresh(self.vars, name, repr, mark);
        self.push(StmtKind::Let { var, rhs });
        var
    }

    /// 結果のReprと印は基本操作の表の行のものである。evidenceは`lin`の`ev`、`evv`は`unr`になる。
    fn prim(&mut self, name: &str, prim: Prim, args: Vec<Atom>) -> VarId {
        let row = prim.row();
        self.bind(name, row.ret, row.ret_mark, Rhs::Prim(prim, args))
    }

    /// エントリを持つ新しいevidenceを1つの命令で作って`evv`の先頭に足し、本体を呼んで、その結果を`prompt$`に渡す。
    /// 本体の`apply`はyieldの地点にしない。yieldしたかは`prompt$`が見る。
    #[expect(clippy::too_many_arguments, reason = "the parts of one handle")]
    fn handle(
        &mut self,
        annotations: &mut Annotations,
        block: BlockId,
        result: VarId,
        effect: u32,
        init: Atom,
        body: Atom,
        entries: Vec<(FnIdx, Vec<Atom>)>,
        ret: Atom,
        prompt: FnIdx,
    ) {
        let outer = self.prim("w", Prim::EvvGet, Vec::new());
        let evidence = self.bind(
            "ev",
            Repr::Ev,
            Mark::Lin,
            Rhs::Evidence {
                effect,
                state: init,
                outer: Atom::Var(outer),
                entries,
            },
        );
        let pushed = self.prim(
            "w",
            Prim::EvvEnter,
            vec![Atom::Var(outer), Atom::Var(evidence)],
        );
        self.prim("u", Prim::EvvSet, vec![Atom::Var(pushed)]);
        annotations
            .not_yield_points
            .insert((block, self.stmts.len()));
        // 本体の結果は `FileIn` でありうる
        let value = self.bind(
            "x",
            Repr::TObj,
            Mark::Poly,
            Rhs::call(Call::Apply {
                callee: body,
                args: vec![Atom::Unit],
                yields: true,
                prompt: Some(evidence),
            }),
        );
        self.push(StmtKind::Let {
            var: result,
            rhs: direct(prompt, vec![Atom::Var(evidence), ret, Atom::Var(value)]),
        });
    }

    /// 節の呼び出しは、今の`evv`からevidenceを探し、そのエントリを呼ぶ (docs/spec/core-ir.mdの「`perform` と節の3つの形」)。
    fn perform(&mut self, result: VarId, effect: u32, op: u32, args: Vec<Atom>) {
        self.push(StmtKind::Let {
            var: result,
            rhs: Rhs::call(Call::Clause { effect, op, args }),
        });
    }

    /// `mask`のある呼び出しは、`evv`から項目が飛ばすevidenceを除いてから呼び、戻ったら元の`evv`に戻す。呼ばれる関数が
    /// `yields`でなくてもyieldの地点にするのは、遅い道でκを`mask$`で包むためである。囲む関数が`yields`でなければ、
    /// 呼び出しもyieldしないので、地点にしない(docs/spec/core-ir.mdの「`mask`の包み」)。
    fn masked_call(
        &mut self,
        annotations: &mut Annotations,
        block: BlockId,
        result: VarId,
        target: Call,
        mask: Option<MaskRef>,
        yields: bool,
    ) {
        let Some(mask) = mask else {
            self.push(StmtKind::Let {
                var: result,
                rhs: Rhs::call(target),
            });
            return;
        };
        let outer = self.prim("w", Prim::EvvGet, Vec::new());
        let masked = self.prim("w", Prim::EvvMask, vec![Atom::Mask(mask), Atom::Var(outer)]);
        self.prim("u", Prim::EvvSet, vec![Atom::Var(masked)]);
        // 子は親へyieldせず、子の`Panic`の中断もyieldでないので、`mask`があっても`par`を地点にしない (docs/spec/core-ir.mdの「yield の地点」)
        if yields && !matches!(target, Call::Par { .. }) {
            let at = (block, self.stmts.len());
            annotations.masked.insert(at, mask);
            annotations.forced.insert(at);
        }
        self.push(StmtKind::Let {
            var: result,
            rhs: Rhs::call(target),
        });
        self.prim("u", Prim::EvvSet, vec![Atom::Var(outer)]);
    }
}
