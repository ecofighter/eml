//! LIRのテキストの書き手と読み手(docs/spec/lir.mdの「テキストの形」)。書き手と読み手は1つずつで、書いたものを
//! 読むと同じプログラムに戻り、書き直すと同じテキストになる。出どころはいつも書く。手で書くIRのテストもこの形で書く。
//! 読み手は構文だけを検査する。後ろ向きの`jump`、引数の数の誤り、見えない変数の使用などはverifierに報告させるため
//! 読める。ブロックも文も平らに並ぶので、書くのも読むのもループだけで、プログラムの大きさに比例して再帰しない。
//! 字句と、2つのIRに共通する形は`syntax`の部品で書いて読み、ここは命令の列だけを扱う。

use std::fmt::Write as _;

use crate::syntax::{self, FnHeader, FnState, Reader, Writer, error, operation_text};
use crate::{
    Atom, Block, BlockId, Call, Ctor, LirFn, Program, ReadError, Reuse, Rhs, Stmt, StmtKind, Term,
    TermKind, VarId,
};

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
        masks: tables.masks,
    })
}

/// プログラムをテキストに書く。出どころはいつも書く(docs/spec/lir.mdの「テキストの形」)。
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
                &program.masks,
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

    fn function(&self, function: &'p LirFn, out: &mut String) {
        let header = FnHeader {
            name: function.name.clone(),
            internal: function.internal,
            yields: function.yields,
            clause: function.clause,
            split: function.split,
            params: function.params().to_vec(),
            borrowed: function.blocks[BlockId::ENTRY.0 as usize].borrowed.clone(),
            rets: function.rets.clone(),
        };
        self.writer.function(
            &header,
            &function.vars,
            &function.scopes,
            |out| {
                for (index, block) in function.blocks.iter().enumerate() {
                    if index != BlockId::ENTRY.0 as usize {
                        self.writer.label(
                            index,
                            &block.params,
                            &block.borrowed,
                            &function.vars,
                            out,
                        );
                    }
                    self.block(function, block, out);
                }
            },
            out,
        );
    }

    fn block(&self, function: &LirFn, block: &Block, out: &mut String) {
        let w = &self.writer;
        let vars = &function.vars[..];
        for stmt in &block.stmts {
            let text = match &stmt.kind {
                StmtKind::Let { var, rhs } => {
                    format!("let {} = {}", w.binder(vars, *var), self.rhs(function, rhs))
                }
                StmtKind::LetMany { vars: bound, call } => format!(
                    "let ({}) = {}",
                    w.binders(vars, bound),
                    self.call(function, call)
                ),
                StmtKind::UnboxStruct {
                    value,
                    ctor,
                    fields,
                } => {
                    let fields: Vec<String> = fields
                        .iter()
                        .map(|field| field.map_or_else(|| "_".to_string(), |v| w.binder(vars, v)))
                        .collect();
                    format!(
                        "let ({}) = unbox {} {}",
                        fields.join(", "),
                        w.var(vars, *value),
                        w.layout(ctor.layout)
                    )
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
                StmtKind::Dup(v) => format!("dup {}", w.var(vars, *v)),
                StmtKind::Decref(v) => format!("decref {}", w.var(vars, *v)),
                StmtKind::Release {
                    value,
                    ctor,
                    fields,
                    token,
                    unboxed,
                } => {
                    // 変数の番号はテキストに現れた順に振るので、書く順に作る
                    let binder =
                        token.map_or_else(String::new, |r| format!("let {} = ", w.binder(vars, r)));
                    let head = format!(
                        "{binder}release {}{} {}",
                        if *unboxed { "unboxed " } else { "" },
                        w.var(vars, *value),
                        w.ctor(*ctor)
                    );
                    let kept: Vec<String> = fields
                        .iter()
                        .map(|field| field.map_or_else(|| "_".to_string(), |v| w.var(vars, v)))
                        .collect();
                    format!("{head}({})", kept.join(", "))
                }
                StmtKind::DropToken(r) => format!("drop_token {}", w.var(vars, *r)),
            };
            writeln!(out, "  {text}{}", w.origin(stmt.at)).unwrap();
        }
        let text = match &block.term.kind {
            TermKind::Return(a) => format!("return {}", w.atom(vars, a)),
            TermKind::ReturnMany(values) => format!("return ({})", w.atoms(vars, values)),
            TermKind::TailCall(call) => format!("tail {}", self.call(function, call)),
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

    fn rhs(&self, function: &LirFn, rhs: &Rhs) -> String {
        let w = &self.writer;
        let vars = &function.vars[..];
        match rhs {
            Rhs::Call(call) => self.call(function, call),
            Rhs::MakeClosure(target, args) => w.closure(vars, *target, args),
            Rhs::Evidence {
                effect,
                state,
                outer,
                entries,
            } => w.evidence(vars, *effect, *state, *outer, entries),
            Rhs::Extern { ext, args } => w.extern_call(vars, *ext, args),
            Rhs::ConstString(index) => format!("const {}", w.string(*index)),
            Rhs::Con {
                ctor,
                args,
                reuse: None,
            } => format!("con {}({})", w.ctor(*ctor), w.atoms(vars, args)),
            Rhs::Con {
                ctor,
                args,
                reuse: Some(reuse),
            } => {
                // 印の数が引数の数と違うIRも、verifierが報告する前に表示できるように、引数をすべて書く
                let args: Vec<String> = args
                    .iter()
                    .enumerate()
                    .map(|(index, arg)| {
                        let skip = reuse.skip.get(index) == Some(&true);
                        format!("{}{}", if skip { "=" } else { "" }, w.atom(vars, arg))
                    })
                    .collect();
                format!(
                    "con {}({}) reuse {}{}",
                    w.ctor(*ctor),
                    args.join(", "),
                    w.var(vars, reuse.token),
                    if reuse.in_place { " in place" } else { "" }
                )
            }
            Rhs::Drop(a) => format!("drop {}", w.atom(vars, a)),
            Rhs::Box(a) => format!("box {}", w.atom(vars, a)),
            Rhs::Unbox(a) => format!("unbox {}", w.atom(vars, a)),
            Rhs::Prim(prim, args) => w.prim_call(vars, prim, args),
        }
    }

    /// `let`の右辺と`tail`の後で同じ書き方をする。
    fn call(&self, function: &LirFn, call: &Call) -> String {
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
}

struct Parser<'t> {
    reader: Reader<'t>,
}

impl Parser<'_> {
    /// 関数の頭に、エントリのブロックとラベルの付いたブロックの列が続く。
    fn function(&mut self) -> Result<LirFn, ReadError> {
        let mut state = FnState::default();
        let header = self.reader.function_header(&mut state)?;
        self.reader.scopes(&header.name)?;
        self.reader.masks()?;
        let mut blocks = vec![self.block(&mut state, header.params, header.borrowed)?];
        while !self.reader.end_function() {
            if self.reader.peek_word().is_none() {
                return Err(self.reader.error_here("expected `}`"));
            }
            let (params, borrowed) = self.reader.label(&mut state, blocks.len() as u32)?;
            blocks.push(self.block(&mut state, params, borrowed)?);
        }
        let vars = self.reader.function_vars(state, blocks.len())?;
        let scopes = self.reader.function_scopes();
        Ok(LirFn {
            name: header.name,
            internal: header.internal,
            split: header.split,
            yields: header.yields,
            clause: header.clause,
            vars,
            rets: header.rets,
            blocks,
            scopes,
        })
    }

    /// 文の並びと、それを終える終端。文と終端はそれぞれ後置きの出どころを持てる。
    fn block(
        &mut self,
        state: &mut FnState,
        params: Vec<VarId>,
        borrowed: Vec<VarId>,
    ) -> Result<Block, ReadError> {
        let mut stmts = Vec::new();
        let term = loop {
            let line = self.reader.line();
            let keyword = match self.reader.peek_word() {
                Some(word) => word,
                _ => {
                    return Err(self.reader.error_here(
                        "expected a statement; a block ends with return, tail, jump or switch",
                    ));
                }
            };
            self.reader.bump();
            let stmt = match keyword {
                "let" if self.reader.at_punct('(') => self.let_many(state, line)?,
                "let" => {
                    let var = self.reader.binder(state)?;
                    self.reader.expect_word("=")?;
                    // tokenを定義する`release`は文で、右辺でない
                    if self.reader.at_word("release") {
                        self.reader.bump();
                        self.release(state, line, Some(var))?
                    } else {
                        let rhs = self.rhs(state)?;
                        StmtKind::Let { var, rhs }
                    }
                }
                "unpack" => {
                    let (value, ctor, fields) = self.reader.unpack(state)?;
                    StmtKind::Unpack {
                        value,
                        ctor,
                        fields,
                    }
                }
                "dup" => StmtKind::Dup(self.reader.var(state)?),
                "decref" => StmtKind::Decref(self.reader.var(state)?),
                "release" => self.release(state, line, None)?,
                "drop_token" => StmtKind::DropToken(self.reader.var(state)?),
                other => {
                    let term = self.terminator(state, other, line)?;
                    break Term::new(self.reader.origin()?, term);
                }
            };
            stmts.push(Stmt::new(self.reader.origin()?, stmt));
        };
        Ok(Block {
            params,
            borrowed,
            stmts,
            term,
        })
    }

    /// `keyword`で始まる終端。
    fn terminator(
        &mut self,
        state: &mut FnState,
        keyword: &str,
        line: usize,
    ) -> Result<TermKind, ReadError> {
        Ok(match keyword {
            // `()`は`unit`の値なので、括弧の中に値があるときだけ値の並びと読む
            "return" if self.reader.at_punct('(') && !self.reader.at_unit() => {
                let values = self.reader.list('(', ')', |p| p.atom(state))?;
                if values.len() < 2 {
                    return Err(error(line, "one value is returned without parentheses"));
                }
                TermKind::ReturnMany(values)
            }
            "return" => TermKind::Return(self.reader.atom(state)?),
            "tail" => TermKind::TailCall(self.call(state)?),
            "jump" => {
                let (target, args) = self.reader.jump(state)?;
                TermKind::Jump { target, args }
            }
            "switch" => {
                let (scrutinee, layout, cases, default) = self.reader.switch(state)?;
                TermKind::Switch {
                    scrutinee,
                    layout,
                    cases,
                    default,
                }
            }
            other => {
                return Err(error(
                    line,
                    format!("expected a statement, found `{other}`"),
                ));
            }
        })
    }

    /// `let (..) =`の後の、複数の値の呼び出しか構造体の`unbox`。`unbox`は読まないフィールドを`_`と書き、配置の
    /// 名前だけを書く。構造体の配置のコンストラクタは1つだからである。
    fn let_many(&mut self, state: &mut FnState, line: usize) -> Result<StmtKind, ReadError> {
        let binders = self.reader.list('(', ')', |p| {
            if p.at_word("_") {
                p.bump();
                Ok(None)
            } else {
                p.binder(state).map(Some)
            }
        })?;
        self.reader.expect_word("=")?;
        if self.reader.at_word("unbox") {
            self.reader.bump();
            let value = self.reader.var(state)?;
            let layout = self.reader.layout_ref()?;
            return Ok(StmtKind::UnboxStruct {
                value,
                ctor: Ctor { layout, tag: 0 },
                fields: binders,
            });
        }
        let Some(vars) = binders.into_iter().collect::<Option<Vec<VarId>>>() else {
            return Err(error(
                line,
                "a call binds every value; only an unbox skips one",
            ));
        };
        if vars.len() < 2 {
            return Err(error(line, "one value is bound without parentheses"));
        }
        Ok(StmtKind::LetMany {
            vars,
            call: self.call(state)?,
        })
    }

    /// `release`の後の値と、残す位置の並び。残す位置のない`release`は`decref`と同じなので、tokenを定義する形でだけ
    /// 書ける(docs/spec/object-model.mdの「reuse」)。
    fn release(
        &mut self,
        state: &mut FnState,
        line: usize,
        token: Option<VarId>,
    ) -> Result<StmtKind, ReadError> {
        let unboxed = self.reader.at_word("unboxed");
        if unboxed {
            self.reader.bump();
        }
        let value = self.reader.var(state)?;
        let ctor = self.reader.ctor()?;
        let fields = self.reader.list('(', ')', |p| {
            if p.at_word("_") {
                p.bump();
                Ok(None)
            } else {
                p.var(state).map(Some)
            }
        })?;
        if token.is_none() && fields.iter().all(Option::is_none) {
            return Err(error(line, "a release keeps no field; write `decref`"));
        }
        Ok(StmtKind::Release {
            value,
            ctor,
            fields,
            token,
            unboxed,
        })
    }

    /// `con`の後のコンストラクタと引数と、省略できる`reuse r` (`in place`)。書かない引数の印`=`は`reuse`の
    /// 後でしか意味を持たない。
    fn con(&mut self, state: &mut FnState) -> Result<Rhs, ReadError> {
        let ctor = self.reader.ctor()?;
        let line = self.reader.line();
        let (args, skip): (Vec<Atom>, Vec<bool>) = self
            .reader
            .list('(', ')', |p| p.con_arg(state))?
            .into_iter()
            .unzip();
        let reuse = if self.reader.at_word("reuse") {
            self.reader.bump();
            let token = self.reader.var(state)?;
            let in_place = self.reader.at_word("in");
            if in_place {
                self.reader.bump();
                self.reader.expect_word("place")?;
            }
            Some(Reuse {
                token,
                in_place,
                skip,
            })
        } else if skip.contains(&true) {
            return Err(error(line, "a skipped argument `=` needs `reuse`"));
        } else {
            None
        };
        Ok(Rhs::Con { ctor, args, reuse })
    }

    fn rhs(&mut self, state: &mut FnState) -> Result<Rhs, ReadError> {
        let line = self.reader.line();
        let keyword = match self.reader.peek_word() {
            Some(word) => word,
            _ => return Err(self.reader.error_here("expected a right-hand side")),
        };
        if matches!(keyword, "call" | "yields" | "apply" | "clause" | "par") {
            return Ok(Rhs::Call(self.call(state)?));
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
            "con" => self.con(state)?,
            "drop" => Rhs::Drop(self.reader.atom(state)?),
            // オペランドがスカラーか参照かはverifierが報告する。誤りを含むIRも読み戻してverifierに渡すためである
            "box" => Rhs::Box(self.reader.atom(state)?),
            "unbox" => Rhs::Unbox(self.reader.atom(state)?),
            other => {
                return Err(error(
                    line,
                    format!("expected a right-hand side, found `{other}`"),
                ));
            }
        };
        Ok(rhs)
    }

    /// `let`の右辺と`tail`の後の呼び出し。どれもキーワードで始まるので、関数の名前とぶつからない。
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
}
