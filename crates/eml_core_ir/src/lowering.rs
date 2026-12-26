//! Core IR から LIR への変換 (docs/spec/core-ir.md の「Core IR から LIR への変換」)。
//! EPの後のCore IRを、番号と名前を変えずにLIRの型に写す。命令を足しも消しもせず、文と終端の出どころ、関数の
//! スコープの表、ソースの表もそのまま写す(docs/spec/lir.mdの「出どころ」)。

use crate::{Block, Call, CoreFn, Program, Rhs, Stmt, StmtKind, Term, TermKind};

pub fn to_lir(program: Program) -> eml_lir::Program {
    let Program {
        functions,
        entry,
        root,
        strings,
        layouts,
        structs,
        masks,
        effects,
        files,
        sources,
        c_functions,
        c_handles,
    } = program;
    eml_lir::Program {
        functions: functions.into_iter().map(function).collect(),
        entry,
        root,
        strings,
        layouts,
        structs,
        masks,
        effects,
        files,
        sources,
        c_functions,
        c_handles,
    }
}

fn function(function: CoreFn) -> eml_lir::LirFn {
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
        scopes,
    } = function;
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
        term: terminator(term),
    }
}

fn stmt(stmt: Stmt) -> eml_lir::Stmt {
    let kind = match stmt.kind {
        StmtKind::Let { var, rhs: value } => eml_lir::StmtKind::Let {
            var,
            rhs: rhs(value),
        },
        StmtKind::Unpack {
            value,
            ctor,
            fields,
        } => eml_lir::StmtKind::Unpack {
            value,
            ctor,
            fields,
        },
    };
    eml_lir::Stmt::new(stmt.at, kind)
}

fn terminator(term: Term) -> eml_lir::Term {
    let kind = match term.kind {
        TermKind::Return(atom) => eml_lir::TermKind::Return(atom),
        TermKind::Jump { target, args } => eml_lir::TermKind::Jump { target, args },
        TermKind::Switch {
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
    };
    eml_lir::Term::new(term.at, kind)
}

fn rhs(rhs: Rhs) -> eml_lir::Rhs {
    match rhs {
        Rhs::Call { call: value, mask } => {
            assert!(
                mask.is_none(),
                "internal error: a mask reaches the lowering to LIR"
            );
            eml_lir::Rhs::Call(call(value))
        }
        Rhs::MakeClosure(function, args) => eml_lir::Rhs::MakeClosure(function, args),
        Rhs::Extern { ext, args } => eml_lir::Rhs::Extern { ext, args },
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
    }
}

fn call(call: Call) -> eml_lir::Call {
    match call {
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
        Call::Par { left, right, pair } => eml_lir::Call::Par { left, right, pair },
        Call::Handle { .. } | Call::Perform { .. } | Call::Resume { .. } => {
            panic!("internal error: an effect instruction reaches the lowering to LIR")
        }
    }
}
