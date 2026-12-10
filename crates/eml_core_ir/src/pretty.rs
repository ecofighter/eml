//! テストで Core IR を確かめるための表示。`text.rs` の `parse` が同じ形を読む
//! (docs/implementation/testing.md の「Core IR のテキストの形」)。ブロックの列も文の列も平らなので、ループだけで書く。
//! 2つの IR に共通する形は `eml_lir::syntax` の部品で書き、ここは命令の列だけを書く。

use std::fmt::Write;

use crate::{Block, Call, CoreFn, Program, Rhs, StmtKind, TermKind};
use eml_lir::syntax::{FnHeader, Writer, effect_text, mask_text, operation_name, operation_text};
use eml_lir::{BlockId, MaskItem};

/// 出どころを出さない表示。translateのテストの多くは出どころを見ないので、既定では出さない。
pub fn pretty(program: &Program) -> String {
    Printer::new(program, false).program()
}

/// 関数のスコープの行と、文と終端の後置きの出どころを付ける表示(docs/spec/lir.mdの「出どころ」)。
pub fn pretty_with_origins(program: &Program) -> String {
    Printer::new(program, true).program()
}

struct Printer<'p> {
    program: &'p Program,
    writer: Writer<'p>,
}

impl<'p> Printer<'p> {
    fn new(program: &'p Program, origins: bool) -> Printer<'p> {
        let names = program
            .functions
            .iter()
            .map(|function| function.name.as_str())
            .collect();
        Printer {
            program,
            writer: Writer::new(
                &program.layouts,
                &program.structs,
                &program.effects,
                &program.strings,
                &program.files,
                &program.sources,
                &program.c_functions,
                &program.c_handles,
                names,
                origins,
            ),
        }
    }

    fn program(&self) -> String {
        let mut out = String::new();
        self.writer.declarations(&mut out);
        self.writer.root(self.program.root, &mut out);
        for function in &self.program.functions {
            self.function(function, &mut out);
        }
        out
    }

    fn function(&self, function: &CoreFn, out: &mut String) {
        let header = FnHeader {
            name: function.name.clone(),
            internal: function.internal,
            yields: function.yields,
            clause: function.clause,
            split: function.split,
            params: function.params().to_vec(),
            borrowed: Vec::new(),
            rets: vec![(function.ret, function.ret_mark)],
        };
        self.writer.function_head(&header, &function.vars, out);
        self.writer.scopes(&function.name, &function.scopes, out);
        for (index, block) in function.blocks.iter().enumerate() {
            if index != BlockId::ENTRY.0 as usize {
                self.writer
                    .label(index, &block.params, &[], &function.vars, out);
            }
            self.block(function, block, out);
        }
        out.push_str("}\n");
    }

    fn block(&self, function: &CoreFn, block: &Block, out: &mut String) {
        let w = &self.writer;
        let vars = &function.vars[..];
        for stmt in &block.stmts {
            let text = match &stmt.kind {
                StmtKind::Let { var, rhs } => {
                    format!("let {} = {}", w.binder(vars, *var), self.rhs(function, rhs))
                }
                StmtKind::Unpack {
                    value,
                    ctor,
                    fields,
                } => format!(
                    "unpack {} {}({})",
                    w.var(vars, *value),
                    w.ctor(*ctor),
                    w.binders(vars, fields)
                ),
            };
            writeln!(out, "  {text}{}", w.origin(stmt.at)).unwrap();
        }
        let text = match &block.term.kind {
            TermKind::Return(a) => format!("return {}", w.atom(vars, a)),
            TermKind::Jump { target, args } => {
                format!("jump b{}({})", target.0, w.atoms(vars, args))
            }
            TermKind::Switch {
                scrutinee,
                layout,
                cases,
                default,
            } => w.switch(vars, scrutinee, *layout, cases, *default),
        };
        writeln!(out, "  {text}{}", w.origin(block.term.at)).unwrap();
    }

    fn rhs(&self, function: &CoreFn, rhs: &Rhs) -> String {
        let w = &self.writer;
        let vars = &function.vars[..];
        match rhs {
            Rhs::Call { call, mask } => {
                format!("{}{}", self.mask(mask), self.call(function, call))
            }
            Rhs::MakeClosure(target, args) => w.closure(vars, *target, args),
            Rhs::Extern { ext, args } => w.extern_call(vars, *ext, args),
            Rhs::ConstString(index) => format!("const {}", w.string(*index)),
            Rhs::Con { ctor, args } => {
                format!("con {}({})", w.ctor(*ctor), w.atoms(vars, args))
            }
            Rhs::Drop(a) => format!("drop {}", w.atom(vars, a)),
            Rhs::Prim(prim, args) => w.prim_call(vars, prim, args),
            Rhs::Evidence {
                effect,
                state,
                outer,
                entries,
            } => w.evidence(vars, *effect, *state, *outer, entries),
        }
    }

    fn call(&self, function: &CoreFn, call: &Call) -> String {
        let w = &self.writer;
        let vars = &function.vars[..];
        match call {
            Call::Direct(callee, args) => {
                format!("call {}({})", w.callee(*callee), w.atoms(vars, args))
            }
            Call::Apply {
                callee,
                args,
                yields,
                prompt,
            } => w.apply(vars, (callee, args), *yields, *prompt),
            Call::Handle {
                effect,
                init,
                body,
                clauses,
                ret,
            } => {
                let clauses: Vec<String> = clauses
                    .iter()
                    .enumerate()
                    .map(|(op, clause)| {
                        format!(
                            "{}: {}",
                            operation_name(&self.program.effects, *effect, op as u32),
                            w.atom(vars, clause)
                        )
                    })
                    .collect();
                let clauses = if clauses.is_empty() {
                    "{}".to_string()
                } else {
                    format!("{{ {} }}", clauses.join(", "))
                };
                format!(
                    "handle {}({}, {}) {clauses} return {}",
                    effect_text(&self.program.effects, *effect),
                    w.atom(vars, init),
                    w.atom(vars, body),
                    w.atom(vars, ret)
                )
            }
            Call::Perform {
                effect,
                op,
                resumable,
                args,
            } => {
                // 再開するかどうかはテキストに書き、エフェクトの表と合うかは verifier が確かめる
                let never = if *resumable { "" } else { "never " };
                format!(
                    "perform {never}{}({})",
                    operation_text(&self.program.effects, *effect, *op),
                    w.atoms(vars, args)
                )
            }
            Call::Resume { k, arg, state } => format!(
                "resume {}({})",
                w.atom(vars, k),
                w.atoms(vars, &[*arg, *state])
            ),
            Call::Clause { effect, op, args } => format!(
                "clause {}({})",
                operation_text(&self.program.effects, *effect, *op),
                w.atoms(vars, args)
            ),
            Call::Par { left, right, pair } => format!(
                "par {}({}, {})",
                w.ctor(*pair),
                w.atom(vars, left),
                w.atom(vars, right)
            ),
        }
    }

    /// 空の `mask` は書かない。
    fn mask(&self, mask: &[MaskItem]) -> String {
        if mask.is_empty() {
            return String::new();
        }
        format!("mask [{}] ", mask_text(&self.program.effects, mask))
    }
}
