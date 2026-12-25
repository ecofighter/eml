//! Core IRのテキストの書き手と読み手(docs/spec/core-ir.mdの「テキストの形」)。LIRと同じ字句と正規形を使い、
//! 書いたものを読むと同じプログラムに戻り、書き直すと同じテキストになる。出どころはいつも書く。手で書くIRのテストも
//! この形で書く。読み手は構文だけを検査する。後ろ向きの`jump`、引数の数の誤り、見えない変数の使用などはverifierに
//! 報告させるため読める。ブロックも文も平らに並ぶので、書くのも読むのもループだけで、プログラムの大きさに比例して
//! 再帰しない。字句と、2つのIRに共通する形は`eml_lir::syntax`の部品で書いて読み、ここは命令の列だけを扱う。

use std::fmt::Write as _;

use crate::{Block, Call, CoreFn, Program, Rhs, Stmt, StmtKind, Term, TermKind};
use eml_lir::syntax::{
    self, FnHeader, FnState, Reader, Writer, effect_text, error, mask_text, operation_name,
    operation_text,
};
use eml_lir::{BlockId, MaskItem, ReadError, VarId};

/// テキストを`Program`に読む。構文と名前だけを確かめ、プログラムの規則はverifierが確かめる
/// (docs/spec/lir.mdの「読み戻し」)。
pub fn read(text: &str) -> Result<Program, ReadError> {
    let tokens = syntax::lex(text)?;
    let mut parser = Parser {
        reader: Reader::new(&tokens),
    };
    parser.reader.declarations()?;
    let mut functions = Vec::new();
    while !parser.reader.at_end() {
        functions.push(parser.function()?);
    }
    let tables = parser.reader.finish()?;
    Ok(Program {
        functions,
        entry: tables.entry,
        root: tables.root,
        strings: tables.strings,
        layouts: tables.layouts,
        structs: tables.structs,
        effects: tables.effects,
        files: tables.files,
        sources: tables.sources,
        c_functions: tables.c_functions,
        c_handles: tables.c_handles,
    })
}

/// プログラムをテキストに書く。出どころはいつも書く(docs/spec/core-ir.mdの「テキストの形」)。
pub fn write(program: &Program) -> String {
    Printer::new(program).program()
}

struct Printer<'p> {
    program: &'p Program,
    writer: Writer<'p>,
}

impl<'p> Printer<'p> {
    fn new(program: &'p Program) -> Printer<'p> {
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
            ),
        }
    }

    fn program(&self) -> String {
        self.writer
            .program(self.program.entry, self.program.root, |index, out| {
                self.function(&self.program.functions[index.0 as usize], out);
            })
    }

    fn function(&self, function: &'p CoreFn, out: &mut String) {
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
        self.writer.function(
            &header,
            &function.vars,
            &function.scopes,
            |out| {
                for (index, block) in function.blocks.iter().enumerate() {
                    if index != BlockId::ENTRY.0 as usize {
                        self.writer
                            .label(index, &block.params, &[], &function.vars, out);
                    }
                    self.block(function, block, out);
                }
            },
            out,
        );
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
                    "unpack {} {}{}",
                    w.var(vars, *value),
                    w.ctor(*ctor),
                    w.unpack_fields(vars, fields)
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
                // 変数の番号はテキストに現れた順に振るので、書く順に作る
                let head = format!(
                    "handle {}({}, {})",
                    effect_text(&self.program.effects, *effect),
                    w.atom(vars, init),
                    w.atom(vars, body)
                );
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
                format!("{head} {clauses} return {}", w.atom(vars, ret))
            }
            Call::Perform {
                effect,
                op,
                resumable,
                args,
            } => {
                // 再開するかどうかはテキストに書き、エフェクトの表と合うかはverifierが確かめる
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

    /// 空の`mask`は書かない。
    fn mask(&self, mask: &[MaskItem]) -> String {
        if mask.is_empty() {
            return String::new();
        }
        format!("mask [{}] ", mask_text(&self.program.effects, mask))
    }
}

struct Parser<'t> {
    reader: Reader<'t>,
}

impl Parser<'_> {
    /// 関数の頭に、エントリのブロックとラベルの付いたブロックの列が続く。
    fn function(&mut self) -> Result<CoreFn, ReadError> {
        let mut state = FnState::default();
        let line = self.reader.line();
        let header = self.reader.function_header(&mut state)?;
        self.reader.scopes(&header.name)?;
        // Core IRの関数は値を1つ返す。構造体は1つの変数のまま扱い、葉に開くのはLIRの開くパスである
        // (docs/spec/lir.mdの「開く」)
        let [(ret, ret_mark)] = header.rets[..] else {
            return Err(syntax::error(line, "a Core IR function returns one value"));
        };
        if !header.borrowed.is_empty() {
            return Err(syntax::error(line, "Core IR has no `borrowed` parameters"));
        }
        let mut blocks = vec![self.block(&mut state, header.params)?];
        while !self.reader.end_function() {
            if self.reader.peek_word().is_none() {
                return Err(self.reader.error_here("expected `}`"));
            }
            let line = self.reader.line();
            let (params, borrowed) = self.reader.label(&mut state, blocks.len() as u32)?;
            if !borrowed.is_empty() {
                return Err(syntax::error(line, "Core IR has no `borrowed` parameters"));
            }
            blocks.push(self.block(&mut state, params)?);
        }
        let vars = self.reader.function_vars(state, blocks.len())?;
        let scopes = self.reader.function_scopes();
        Ok(CoreFn {
            name: header.name,
            internal: header.internal,
            split: header.split,
            yields: header.yields,
            clause: header.clause,
            vars,
            ret,
            ret_mark,
            blocks,
            scopes,
        })
    }

    /// 文の並びと、それを終える終端。文と終端はそれぞれ後置きの出どころを持てる。
    fn block(&mut self, state: &mut FnState, params: Vec<VarId>) -> Result<Block, ReadError> {
        let mut stmts = Vec::new();
        let term = loop {
            let line = self.reader.line();
            let keyword = match self.reader.peek_word() {
                Some(word) => word,
                _ => {
                    return Err(self.reader.error_here(
                        "expected a statement; a block ends with return, jump or switch",
                    ));
                }
            };
            self.reader.bump();
            let stmt = match keyword {
                "let" => {
                    let var = self.reader.binder(state)?;
                    self.reader.expect_word("=")?;
                    let rhs = self.rhs(state)?;
                    StmtKind::Let { var, rhs }
                }
                "unpack" => {
                    let (value, ctor, fields) = self.reader.unpack(state)?;
                    StmtKind::Unpack {
                        value,
                        ctor,
                        fields,
                    }
                }
                "return" => {
                    let term = TermKind::Return(self.reader.atom(state)?);
                    break Term::new(self.reader.origin()?, term);
                }
                "jump" => {
                    let (target, args) = self.reader.jump(state)?;
                    break Term::new(self.reader.origin()?, TermKind::Jump { target, args });
                }
                "switch" => {
                    let (scrutinee, layout, cases, default) = self.reader.switch(state)?;
                    if cases.iter().any(|case| case.patterns.len() > 1) {
                        return Err(error(line, "Core IR has no case of several patterns"));
                    }
                    let term = TermKind::Switch {
                        scrutinee,
                        layout,
                        cases,
                        default,
                    };
                    break Term::new(self.reader.origin()?, term);
                }
                other => {
                    return Err(error(
                        line,
                        format!("expected a statement, found `{other}`"),
                    ));
                }
            };
            stmts.push(Stmt::new(self.reader.origin()?, stmt));
        };
        Ok(Block {
            params,
            stmts,
            term,
        })
    }

    fn rhs(&mut self, state: &mut FnState) -> Result<Rhs, ReadError> {
        let line = self.reader.line();
        let keyword = match self.reader.peek_word() {
            Some(word) => word,
            _ => return Err(self.reader.error_here("expected a right-hand side")),
        };
        if matches!(
            keyword,
            "mask"
                | "call"
                | "yields"
                | "uniform"
                | "apply"
                | "handle"
                | "perform"
                | "resume"
                | "clause"
                | "par"
        ) {
            let (mask, call) = self.masked_call(state)?;
            return Ok(Rhs::Call { call, mask });
        }
        self.reader.bump();
        let rhs = match keyword {
            "closure" => {
                let (target, args) = self.reader.closure(state)?;
                Rhs::MakeClosure(target, args)
            }
            "extern" => {
                let (ext, args) = self.reader.extern_call(state)?;
                Rhs::Extern { ext, args }
            }
            "prim" => {
                let (prim, args) = self.reader.prim_call(state)?;
                Rhs::Prim(prim, args)
            }
            "evidence" => {
                let parts = self.reader.evidence(state)?;
                Rhs::Evidence {
                    effect: parts.effect,
                    state: parts.state,
                    outer: parts.outer,
                    entries: parts.entries,
                }
            }
            "const" => Rhs::ConstString(self.reader.const_string()?),
            "con" => {
                let ctor = self.reader.ctor()?;
                Rhs::Con {
                    ctor,
                    args: self.reader.list('(', ')', |p| p.atom(state))?,
                }
            }
            "drop" => Rhs::Drop(self.reader.atom(state)?),
            other => {
                return Err(error(
                    line,
                    format!("expected a right-hand side, found `{other}`"),
                ));
            }
        };
        Ok(rhs)
    }

    /// `mask [E1, E2@1*2]`を読む。項目のエフェクトはエフェクトの行の名前か`#N`で書く。`#N`は表にない番号を書いて、
    /// 誤りを含むIRをverifierに渡すためにある。並びの順はverifierが確かめる。
    fn mask(&mut self) -> Result<Vec<MaskItem>, ReadError> {
        if !self.reader.at_word("mask") {
            return Ok(Vec::new());
        }
        let line = self.reader.line();
        self.reader.bump();
        let mask = self.reader.list('[', ']', |p| {
            let line = p.line();
            let word = p.word()?;
            p.mask_item(&word, line)
        })?;
        // 書き手は空の`mask`を書かない。`mask []`を受け入れると、書き手が書かない綴りを読んでしまう
        if mask.is_empty() {
            return Err(error(line, "an empty mask"));
        }
        Ok(mask)
    }

    /// `mask`を前に付けてよい呼び出し。`mask`はcall、apply、resume、parにだけ付く(docs/spec/core-ir.md)。
    fn masked_call(&mut self, state: &mut FnState) -> Result<(Vec<MaskItem>, Call), ReadError> {
        let line = self.reader.line();
        let mask = self.mask()?;
        if !mask.is_empty()
            && !["call", "yields", "apply", "resume", "par"]
                .iter()
                .any(|w| self.reader.at_word(w))
        {
            return Err(error(line, "a mask is only on call, apply, resume and par"));
        }
        Ok((mask, self.call(state)?))
    }

    /// `let`の右辺の呼び出し。どれもキーワードで始まるので、関数の名前とぶつからない。
    fn call(&mut self, state: &mut FnState) -> Result<Call, ReadError> {
        let line = self.reader.line();
        let word = self.reader.word()?;
        if let Some(yields) = self.reader.apply_head(&word)? {
            let parts = self.reader.apply(state)?;
            return Ok(Call::Apply {
                callee: parts.callee,
                args: parts.args,
                yields,
                prompt: parts.prompt,
            });
        }
        match word.as_str() {
            "call" => {
                let callee = self.reader.function_name()?;
                let args = self.reader.list('(', ')', |p| p.atom(state))?;
                Ok(Call::Direct(callee, args))
            }
            "handle" => self.handle(state),
            "perform" => {
                let never = self.reader.eat_never();
                let line = self.reader.line();
                let word = self.reader.word()?;
                // エフェクトの名前はモジュールの名前で修飾されて`.`を含むが、操作の名前は含まない
                let (effect, op) = word.rsplit_once('.').ok_or_else(|| {
                    error(line, format!("expected `Effect.operation`, found `{word}`"))
                })?;
                let effect = self.reader.effect_id(effect, line)?;
                let op = self.reader.operation(effect, op, line)?;
                let args = self.reader.list('(', ')', |p| p.atom(state))?;
                Ok(Call::Perform {
                    effect,
                    op,
                    resumable: !never,
                    args,
                })
            }
            "resume" => {
                let k = self.reader.atom(state)?;
                self.reader.expect_punct('(')?;
                let arg = self.reader.atom(state)?;
                self.reader.expect_punct(',')?;
                let next = self.reader.atom(state)?;
                self.reader.expect_punct(')')?;
                Ok(Call::Resume {
                    k,
                    arg,
                    state: next,
                })
            }
            "clause" => {
                let (effect, op) = self.reader.operation_ref()?;
                let args = self.reader.list('(', ')', |p| p.atom(state))?;
                Ok(Call::Clause { effect, op, args })
            }
            "par" => {
                let pair = self.reader.ctor()?;
                self.reader.expect_punct('(')?;
                let left = self.reader.atom(state)?;
                self.reader.expect_punct(',')?;
                let right = self.reader.atom(state)?;
                self.reader.expect_punct(')')?;
                Ok(Call::Par { left, right, pair })
            }
            _ => Err(error(line, format!("expected a call, found `{word}`"))),
        }
    }

    /// `handle E(init, body) { op: clause, .. } return ret`。
    fn handle(&mut self, state: &mut FnState) -> Result<Call, ReadError> {
        let line = self.reader.line();
        let name = self.reader.word()?;
        let effect = self.reader.effect_id(&name, line)?;
        self.reader.expect_punct('(')?;
        let init = self.reader.atom(state)?;
        self.reader.expect_punct(',')?;
        let body = self.reader.atom(state)?;
        self.reader.expect_punct(')')?;
        self.reader.expect_punct('{')?;
        let mut clauses = Vec::new();
        if !self.reader.at_punct('}') {
            loop {
                let line = self.reader.line();
                let word = self.reader.word()?;
                let op = word
                    .strip_suffix(':')
                    .ok_or_else(|| error(line, format!("expected `operation:`, found `{word}`")))?;
                let index = self.reader.operation(effect, op, line)?;
                // 節はエフェクトの操作の順に並ぶ(`Call::Handle`)。書いた順と番号が違うと、表示し直したときに違う
                // 操作の名前が付くので、順に書かせる。
                if index as usize != clauses.len() {
                    return Err(error(
                        line,
                        format!(
                            "the clause for `{op}` is out of order; clauses follow the operations of `{name}`"
                        ),
                    ));
                }
                clauses.push(self.reader.atom(state)?);
                if !self.reader.eat_punct(',') {
                    break;
                }
            }
        }
        let close = self.reader.line();
        self.reader.expect_punct('}')?;
        // 次の行の`return`は終端なので、`return`の節は`}`と同じ行にあるときだけ読む
        if !(self.reader.at_word("return") && self.reader.line() == close) {
            return Err(error(
                close,
                "expected `return` after the clauses of `handle`",
            ));
        }
        self.reader.bump();
        let ret = self.reader.atom(state)?;
        Ok(Call::Handle {
            effect,
            init,
            body,
            clauses,
            ret,
        })
    }
}
