//! Core IR から LIR への変換 (docs/spec/core-ir.md の「Core IR から LIR への変換」)。
//! EP の後の Core IR を、番号と名前を変えずに LIR の型に写す。命令を足しも消しもしない。

use eml_lir::origins::{self, At, ScopeId, Source};

use crate::{Block, Call, CoreFn, Loc, Program, Rhs, Stmt, Term};

pub fn to_lir(program: Program) -> eml_lir::Program {
    let Program {
        functions,
        entry,
        root,
        strings,
        layouts,
        structs,
        effects,
        files,
        c_functions,
        c_handles,
    } = program;
    let mut sources = Vec::with_capacity(functions.len());
    let functions = functions
        .into_iter()
        .map(|core| function(core, &mut sources))
        .collect();
    eml_lir::Program {
        functions,
        entry,
        root,
        strings,
        layouts,
        structs,
        effects,
        files,
        sources,
        c_functions,
        c_handles,
    }
}

/// 関数は読み込みと同じ既定のスコープの表を持つ (docs/spec/lir.mdの「出どころ」)。
fn function(function: CoreFn, sources: &mut Vec<Source>) -> eml_lir::LirFn {
    let CoreFn {
        name,
        internal,
        split,
        yields,
        clause,
        vars,
        ret,
        ret_mark,
        blocks,
    } = function;
    let scopes = origins::default_scopes(sources, &name);
    eml_lir::LirFn {
        name,
        internal,
        split,
        yields,
        clause,
        vars,
        rets: vec![(ret, ret_mark)],
        blocks: blocks.into_iter().map(block).collect(),
        scopes,
    }
}

fn block(block: Block) -> eml_lir::Block {
    let Block {
        params,
        stmts,
        term,
    } = block;
    eml_lir::Block {
        params,
        borrowed: Vec::new(),
        stmts: stmts.into_iter().map(stmt).collect(),
        term: eml_lir::Term::new(At::NONE, terminator(term)),
    }
}

/// `extern` と `par` の位置は、文の出どころの位置になる (docs/spec/lir.mdの「出どころ」)。
fn stmt(stmt: Stmt) -> eml_lir::Stmt {
    let (at, kind) = match stmt {
        Stmt::Let { var, rhs: value } => {
            let (at, rhs) = rhs(value);
            (at, eml_lir::StmtKind::Let { var, rhs })
        }
        Stmt::Unpack {
            value,
            ctor,
            fields,
        } => (
            None,
            eml_lir::StmtKind::Unpack {
                value,
                ctor,
                fields,
            },
        ),
    };
    eml_lir::Stmt::new(at.map_or(At::NONE, |loc| At::at(loc, ScopeId::ROOT)), kind)
}

fn terminator(term: Term) -> eml_lir::TermKind {
    match term {
        Term::Return(atom) => eml_lir::TermKind::Return(atom),
        Term::Jump { target, args } => eml_lir::TermKind::Jump { target, args },
        Term::Switch {
            scrutinee,
            layout,
            cases,
            default,
        } => eml_lir::TermKind::Switch {
            scrutinee,
            layout,
            cases,
            default,
        },
    }
}

/// 右辺と、それが持つ位置。
fn rhs(rhs: Rhs) -> (Option<Loc>, eml_lir::Rhs) {
    let lir = match rhs {
        Rhs::Call { call: value, mask } => {
            assert!(
                mask.is_empty(),
                "internal error: a mask reaches the lowering to LIR"
            );
            let (at, call) = call(value);
            return (at, eml_lir::Rhs::Call(call));
        }
        Rhs::MakeClosure(function, args) => eml_lir::Rhs::MakeClosure(function, args),
        Rhs::Extern { ext, args, at } => return (at, eml_lir::Rhs::Extern { ext, args }),
        Rhs::ConstString(index) => eml_lir::Rhs::ConstString(index),
        Rhs::Con { ctor, args } => eml_lir::Rhs::Con {
            ctor,
            args,
            reuse: None,
        },
        Rhs::Drop(atom) => eml_lir::Rhs::Drop(atom),
        Rhs::Prim(prim, args) => eml_lir::Rhs::Prim(prim, args),
        Rhs::Evidence {
            effect,
            state,
            outer,
            entries,
        } => eml_lir::Rhs::Evidence {
            effect,
            state,
            outer,
            entries,
        },
    };
    (None, lir)
}

/// 呼び出しと、`par` が持つ位置。
fn call(call: Call) -> (Option<Loc>, eml_lir::Call) {
    let lir = match call {
        Call::Direct(function, args) => eml_lir::Call::Direct(function, args),
        Call::Apply {
            callee,
            args,
            yields,
            prompt,
        } => eml_lir::Call::Apply {
            callee,
            args,
            yields,
            prompt,
        },
        Call::Clause { effect, op, args } => eml_lir::Call::Clause { effect, op, args },
        Call::Par {
            left,
            right,
            pair,
            at,
        } => return (at, eml_lir::Call::Par { left, right, pair }),
        Call::Handle { .. } | Call::Perform { .. } | Call::Resume { .. } => {
            panic!("internal error: an effect instruction reaches the lowering to LIR")
        }
    };
    (None, lir)
}
