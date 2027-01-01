//! LIRの関数1つをCLIFにする。ブロック、ブロックの引数、文、終端、atomである (docs/spec/native.md の「関数の形」)。
use std::collections::HashMap;

use cranelift_codegen::ir::{
    Block, BlockArg, ExtFuncData, ExternalName, FuncRef, GlobalValue, InstBuilder, Signature,
    UserExternalName, Value, types,
};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{DataId, FuncId, Module};
use eml_extern::ExternRef;
use eml_lir::unwind::Unwinds;
use eml_lir::{
    At, Atom, BlockId, Call, EP_PROMPT, LirFn, Prim, Repr, Rhs, ScopeId, Stmt, StmtKind, Term,
    TermKind, VarId, ep_prompt,
};

use super::apply::ClosureEntries;
use super::consts::{Data, Datum};
use super::data::CaseFields;
use super::names::Symbols;
use super::origin::{self, Points};
use super::rows::{self, Lowering};
use super::unwind::Chains;
use super::{Callees, Imports, kind};
use crate::abi::clif;
use crate::image::Site;
use crate::mem;
use crate::origins::{Called, PointKey, Role};

/// `function`を下ろし、その位置の行 (`FnRow.sites`) と、`origins`なら番号の順に並べた出どころの点と、`hoist`の根を返す。
#[allow(clippy::too_many_arguments)]
pub(super) fn lower<M: Module>(
    b: FunctionBuilder,
    module: &mut M,
    symbols: &mut Symbols,
    data: &mut Data,
    closures: &mut ClosureEntries,
    imports: &Imports,
    callees: &Callees,
    id: FuncId,
    function: &LirFn,
    unwinds: &Unwinds,
    origins: bool,
) -> (Vec<Site>, Option<Vec<PointKey>>, Vec<Block>) {
    let config = module.target_config();
    let mut fx = FnLower::new(
        b, module, symbols, data, closures, imports, callees, id, function, unwinds, origins,
    );
    for (index, lir) in function.blocks.iter().enumerate() {
        fx.b.switch_to_block(fx.blocks[index]);
        fx.case_fields(BlockId(index as u32));
        let mut landed = None;
        for (position, stmt) in lir.stmts.iter().enumerate() {
            fx.at(stmt.at, || origin::stmt_role(stmt));
            landed = fx.landing_after(landed, Step::of(stmt));
            fx.stmt(BlockId(index as u32), position, stmt);
        }
        fx.at(lir.term.at, || origin::term_role(&lir.term));
        let landed = fx.landing_after(landed, Step::of_term(&lir.term));
        fx.landing_after(landed, Step::End);
        fx.term(&lir.term);
    }
    fx.fill_chains();
    // 値をfrontendの変数でなくブロックの引数に置くので、すべてのブロックを下ろした後で1回sealすれば足りる
    fx.b.seal_all_blocks();
    let entry = fx.b.func.layout.entry_block();
    let roots = entry.into_iter().chain(fx.head).collect();
    fx.b.finalize(config);
    (fx.sites, fx.origin.finish(), roots)
}

/// 着地の印の確かめ (`FnLower::landing_after`) から見た、ブロックの文か終端。
enum Step<'c> {
    /// 呼び出し。末尾呼び出しも含む。
    Call(&'c Call),
    /// externの行、`yield_to`、`yield_abort`。
    Barrier,
    /// ほかの文。
    Other,
    /// ブロックの終わり。
    End,
}

impl<'c> Step<'c> {
    fn of(stmt: &'c Stmt) -> Step<'c> {
        match &stmt.kind {
            StmtKind::Let {
                var: _,
                rhs: Rhs::Call(call),
            }
            | StmtKind::LetMany { vars: _, call } => Step::Call(call),
            StmtKind::Let {
                var: _,
                rhs: Rhs::Extern { .. } | Rhs::Prim(Prim::YieldTo | Prim::YieldAbort, _),
            } => Step::Barrier,
            _ => Step::Other,
        }
    }

    fn of_term(term: &'c Term) -> Step<'c> {
        match &term.kind {
            TermKind::TailCall(call) => Step::Call(call),
            _ => Step::Other,
        }
    }
}

pub(super) struct FnLower<'a, 'b, M: Module> {
    pub b: FunctionBuilder<'b>,
    pub function: &'a LirFn,
    pub(super) module: &'a mut M,
    /// moduleの名前と記号の対応。追記をまたいでマシンが持つ。
    pub(super) symbols: &'a mut Symbols,
    /// moduleの読み込み時の値のデータの物。関数をまたいで共有する。
    pub(super) data: &'a mut Data,
    /// moduleのクロージャのエントリ。関数をまたいで共有する。
    pub(super) closures: &'a mut ClosureEntries,
    pub imports: &'a Imports,
    pub callees: &'a Callees<'a>,
    /// 下ろしている関数自身。
    pub id: FuncId,
    pub unwinds: &'a Unwinds,
    /// `ctx`の語。関数の最初の引数である。
    pub ctx: Value,
    /// 関数の位置の行。添字が`eml$raise`に渡す`site`である。巻き戻しの地点のうち、失敗を上げるものだけが行を持つ。
    pub sites: Vec<Site>,
    /// 下ろしている文か終端の出どころと、関数の出どころの点。
    pub(super) origin: Points,
    /// `VarId`ごとのCLIFの値。LIRは変数を1回だけ束縛する。
    vars: Vec<Option<Value>>,
    pub(super) blocks: Vec<Block>,
    /// 自分への直接の末尾呼び出しが跳ぶループの頭。そういう末尾呼び出しを持つ関数だけが持つ。
    pub(super) head: Option<Block>,
    /// 関数ごとに1回だけ取り込む、呼ぶ関数の参照。
    refs: HashMap<FuncId, FuncRef>,
    /// 関数ごとに、Cの記号とシグネチャの組ごとに1回だけ取り込む、Cの関数の参照。
    c_refs: HashMap<(FuncId, Signature), FuncRef>,
    /// 関数ごとに1回だけ取り込む、データの物の参照。
    pub(super) slots: HashMap<DataId, GlobalValue>,
    /// ブロックごとの、そこを行き先とする`switch`のcaseの欄。
    pub(super) cases: Vec<Option<CaseFields<'a>>>,
    /// 巻き戻しの鎖のブロック。
    pub(super) chains: Chains,
}

impl<'a, 'b, M: Module> FnLower<'a, 'b, M> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        mut b: FunctionBuilder<'b>,
        module: &'a mut M,
        symbols: &'a mut Symbols,
        data: &'a mut Data,
        closures: &'a mut ClosureEntries,
        imports: &'a Imports,
        callees: &'a Callees<'a>,
        id: FuncId,
        function: &'a LirFn,
        unwinds: &'a Unwinds,
        origins: bool,
    ) -> Self {
        // CLIFの入口のブロックは安全点だけを持ち、LIRの入口のブロックへ進む。LIRの入口のブロックはどの辺の行き先でも
        // ないので、引数は入口のブロックの値のまま、どのブロックからも使える。ループの頭を持つ関数では、本体の使う引数は
        // 頭の引数である (`rebind_params`)
        let entry = b.create_block();
        b.append_block_params_for_function_params(entry);
        let params = b.block_params(entry).to_vec();
        b.switch_to_block(entry);
        let mut fx = FnLower {
            b,
            function,
            module,
            symbols,
            data,
            closures,
            imports,
            callees,
            id,
            unwinds,
            ctx: params[0],
            sites: Vec::new(),
            origin: Points::new(origins),
            vars: vec![None; function.vars.len()],
            blocks: Vec::with_capacity(function.blocks.len()),
            head: None,
            refs: HashMap::new(),
            c_refs: HashMap::new(),
            slots: HashMap::new(),
            cases: CaseFields::of(function),
            chains: Chains::new(unwinds),
        };
        for (&var, &value) in function.params().iter().zip(&params[1..]) {
            fx.bind(var, value);
        }
        // 入口とループの頭の安全点は、どの文の出どころも持たない
        fx.at(At::unplaced(ScopeId::ROOT), || Role::Check);
        let body = if fx.loops() {
            fx.loop_safepoint()
        } else {
            fx.entry_safepoint()
        };
        fx.blocks.push(body);
        for lir in function.blocks.iter().skip(1) {
            let block = fx.b.create_block();
            for &var in &lir.params {
                let value =
                    fx.b.append_block_param(block, clif(kind(function.repr(var))));
                fx.bind(var, value);
            }
            fx.blocks.push(block);
        }
        fx
    }

    /// 自分への直接の末尾呼び出しを持つか。
    fn loops(&self) -> bool {
        self.function.blocks.iter().any(|block| {
            matches!(&block.term.kind, TermKind::TailCall(Call::Direct(callee, _))
                if self.callees.id(*callee) == self.id)
        })
    }

    /// 関数の引数を、ループの頭`head`に足した引数に束縛し直す。入口の値を読むのは入口の安全点だけなので、それを出し終えて
    /// から呼ぶ。そうすれば、本体と巻き戻しの鎖が読む値は、変数ごとに1つのままである
    /// (docs/spec/native.mdの「巻き戻しの地点」)。
    pub(super) fn rebind_params(&mut self, head: Block) {
        let function = self.function;
        for &var in function.params() {
            let value = self
                .b
                .append_block_param(head, clif(kind(function.repr(var))));
            self.vars[var.0 as usize] = Some(value);
        }
    }

    /// `id`の関数をこの関数から呼ぶ参照。
    pub fn func_ref(&mut self, id: FuncId) -> FuncRef {
        if let Some(&r) = self.refs.get(&id) {
            return r;
        }
        let r = self.module.declare_func_in_func(id, self.b.func);
        self.refs.insert(id, r);
        r
    }

    /// Cの記号の宣言`id`を、シグネチャ`signature`で呼ぶ参照。`Module::declare_func_in_func`と同じ取り込み方で、
    /// シグネチャだけを宣言のものから呼ぶ宣言のものに替える。1つの記号を2つのシグネチャで宣言したプログラムも、moduleには
    /// 記号を1度だけ宣言するためである (docs/spec/native.mdの「Cの関数の呼び出し」)。
    pub fn c_func_ref(&mut self, id: FuncId, signature: Signature) -> FuncRef {
        if let Some(&r) = self.c_refs.get(&(id, signature.clone())) {
            return r;
        }
        let func = &mut *self.b.func;
        let sig = func.import_signature(signature.clone());
        let name = func.declare_imported_user_function(UserExternalName {
            namespace: 0,
            index: id.as_u32(),
        });
        let r = func.import_function(ExtFuncData {
            name: ExternalName::user(name),
            signature: sig,
            colocated: false,
            patchable: false,
        });
        self.c_refs.insert((id, signature), r);
        r
    }

    /// エントリ`symbol`を`args`で呼び、結果を返す。呼び出しの点は今の役割で、入る先はそのエントリである。
    pub fn call_entry(&mut self, symbol: &str, args: &[Value]) -> Option<Value> {
        let id = self.imports.entry(self.module, symbol);
        let callee = self.func_ref(id);
        let mut all = Vec::with_capacity(args.len() + 1);
        all.push(self.ctx);
        all.extend_from_slice(args);
        let call = self.calling(
            || Called::Entry(symbol.to_string()),
            |fx| fx.b.ins().call(callee, &all),
        );
        self.b.inst_results(call).first().copied()
    }

    /// `var`を`value`に束縛する。巻き戻しの節点のブロックは、それを通るどの地点からも同じ値を読むので、変数ごとに
    /// 値は1つでなければならない。どのビルドでも確かめる(docs/spec/native.mdの「巻き戻しの地点」)。
    pub fn bind(&mut self, var: VarId, value: Value) {
        let slot = &mut self.vars[var.0 as usize];
        assert!(
            slot.is_none(),
            "`{}` binds `{}` twice",
            self.function.name,
            self.function.vars[var.0 as usize].name
        );
        *slot = Some(value);
    }

    pub fn var(&self, var: VarId) -> Value {
        self.vars[var.0 as usize].unwrap_or_else(|| {
            panic!(
                "`{}` uses an unbound variable",
                self.function.vars[var.0 as usize].name
            )
        })
    }

    /// `dup`か`decref`の変数の語とRepr。verifierはそれらを数えるReprの変数にだけ許す。
    fn counted_var(&self, var: VarId) -> (Value, Repr) {
        let repr = self.function.repr(var);
        debug_assert!(
            repr.is_rc(),
            "`{}` is counted but its Repr is not",
            self.function.vars[var.0 as usize].name
        );
        (self.var(var), repr)
    }

    /// `repr`の位置での`atom`の値。定数は使う所ごとに作る。`unit`の変数は、束縛した語によらず定数`()`と読む。束縛した語は
    /// 所有を数えない`tobj`の物体でありうるので、使うと数えていない参照が渡る (docs/spec/lir.md の「値の表現」)。
    pub fn atom(&mut self, atom: Atom, repr: Repr) -> Value {
        match atom {
            Atom::Var(var) if self.function.repr(var) == Repr::Unit => {
                self.b.ins().iconst(types::I64, mem::UNIT)
            }
            Atom::Var(var) => self.var(var),
            Atom::Int(n) => self.b.ins().iconst(types::I64, n),
            Atom::Float(bits) => self.b.ins().f64const(bits.value()),
            Atom::Unit => self.b.ins().iconst(types::I64, mem::UNIT),
            Atom::Tag(n) => match repr {
                Repr::Enum => self.b.ins().iconst(types::I64, i64::from(n)),
                Repr::TObj => self.b.ins().iconst(types::I64, mem::imm_bits(i64::from(n))),
                _ => unreachable!("a tag sits in an `enum` or a `tobj` position"),
            },
            Atom::Fn(function) => self.fn_value(function),
            Atom::Mask(mask) => self.datum_word(Datum::Mask(mask), types::I64),
        }
    }

    pub(super) fn atoms(
        &mut self,
        atoms: &[Atom],
        reprs: impl IntoIterator<Item = Repr>,
    ) -> Vec<Value> {
        atoms
            .iter()
            .zip(reprs)
            .map(|(&atom, repr)| self.atom(atom, repr))
            .collect()
    }

    fn stmt(&mut self, block: BlockId, position: usize, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Let {
                var,
                rhs:
                    Rhs::Extern {
                        ext: ExternRef::Std(ext),
                        args,
                    },
            } if rows::lowering(*ext) == Lowering::Called => {
                self.called_row(block, position, *var, *ext, args);
            }
            StmtKind::Let {
                var,
                rhs:
                    Rhs::Extern {
                        ext: ExternRef::Std(ext),
                        args,
                    },
            } if let Lowering::Inline(inline) = rows::lowering(*ext) => {
                self.inline_row(block, position, *var, *ext, inline, args);
            }
            StmtKind::Let {
                var,
                rhs:
                    Rhs::Extern {
                        ext: ExternRef::Std(ext),
                        args,
                    },
            } if let Lowering::Atomic(atomic) = rows::lowering(*ext) => {
                self.atomic_row(block, position, *var, *ext, atomic, args);
            }
            StmtKind::Let {
                var,
                rhs:
                    Rhs::Extern {
                        ext: ExternRef::Std(ext),
                        args,
                    },
            } if let Lowering::Guarded(guarded) = rows::lowering(*ext) => {
                self.guarded_row(block, position, *var, *ext, guarded, args);
            }
            StmtKind::Let {
                var,
                rhs:
                    Rhs::Extern {
                        ext: ExternRef::Std(ext),
                        args,
                    },
            } if let Lowering::Cell(cell) = rows::lowering(*ext) => {
                self.cell_row(block, position, *var, *ext, cell, args);
            }
            StmtKind::Let {
                var,
                rhs:
                    Rhs::Extern {
                        ext: ExternRef::C(id),
                        args,
                    },
            } => self.c_row(block, position, *var, *id, args),
            StmtKind::Let {
                var,
                rhs:
                    Rhs::Extern {
                        ext: ExternRef::CSubmit(id),
                        args,
                    },
            } => self.c_submit(block, position, *var, *id, args),
            StmtKind::Let {
                var,
                rhs:
                    Rhs::Extern {
                        ext: ExternRef::CTake(id),
                        args,
                    },
            } => self.c_take(block, position, *var, *id, args),
            StmtKind::Let {
                var,
                rhs: Rhs::Call(Call::Par { left, right, pair }),
            } => self.par(block, position, *var, *left, *right, *pair),
            StmtKind::Let {
                var,
                rhs: Rhs::Call(call @ Call::Apply { .. }),
            } => self.apply(block, position, *var, call),
            StmtKind::Let {
                var,
                rhs: Rhs::Call(call @ Call::Clause { .. }),
            } => self.clause(call, Some((block, position, std::slice::from_ref(var)))),
            StmtKind::LetMany {
                vars,
                call: call @ Call::Clause { .. },
            } => self.clause(call, Some((block, position, vars))),
            StmtKind::Let {
                var,
                rhs: Rhs::Call(call),
            } => self.call(block, position, std::slice::from_ref(var), call),
            StmtKind::LetMany { vars, call } => self.call(block, position, vars, call),
            StmtKind::Let {
                var,
                rhs: Rhs::MakeClosure(function, args),
            } => self.make_closure(*var, *function, args),
            StmtKind::Let {
                var,
                rhs:
                    Rhs::Evidence {
                        effect,
                        state,
                        outer,
                        entries,
                    },
            } => self.evidence(*var, *effect, *state, *outer, entries),
            StmtKind::Let {
                var,
                rhs: Rhs::ConstString(index),
            } => self.const_string(*var, *index),
            StmtKind::Let {
                var,
                rhs: Rhs::Prim(Prim::EmptyMutArray, _),
            } => {
                let w = self.datum_word(Datum::EmptyMutArray, types::I64);
                self.bind(*var, w);
            }
            StmtKind::Let {
                var,
                rhs: Rhs::Prim(prim, args),
            } => self.prim(block, position, *var, prim, args),
            StmtKind::Let {
                var,
                rhs: Rhs::Con { ctor, args, reuse },
            } => self.con(*var, *ctor, args, reuse.as_ref()),
            StmtKind::Let {
                var,
                rhs: Rhs::Box(atom),
            } => self.boxed(*var, *atom),
            StmtKind::Let {
                var,
                rhs: Rhs::Unbox(atom),
            } => self.unbox(*var, *atom),
            StmtKind::Unpack {
                value,
                ctor,
                fields,
            } => self.unpack(*value, *ctor, fields),
            StmtKind::UnboxStruct {
                value,
                ctor,
                fields,
            } => self.unbox_struct(*value, *ctor, fields),
            StmtKind::Release {
                value,
                ctor,
                fields,
                token,
                unboxed,
            } => self.release(*value, *ctor, fields, *token, *unboxed),
            StmtKind::DropToken(token) => self.drop_token(*token),
            StmtKind::Dup(var) => {
                let (w, repr) = self.counted_var(*var);
                self.dup(w, repr);
            }
            StmtKind::Decref(var) => {
                let (w, repr) = self.counted_var(*var);
                self.decref(w, repr);
            }
            StmtKind::Let {
                var,
                rhs: Rhs::Drop(atom),
            } => {
                // 数える変数なら参照を1つ手放す。ほかの値は持つものがない。結果は`()`である
                if let Atom::Var(dropped) = *atom
                    && self.function.repr(dropped).is_rc()
                {
                    let w = self.var(dropped);
                    self.decref(w, self.function.repr(dropped));
                }
                let unit = self.b.ins().iconst(types::I64, mem::UNIT);
                self.bind(*var, unit);
            }
            _ => panic!("the native lowering has no rule for `{stmt:?}`"),
        }
    }

    /// `step`の前に着地の印`landed`が待っていたときの、`step`の後に待っている着地の印。着地の印を持つ`apply`から、
    /// 最初の引数が印である`prompt$`の直接の呼び出しまで、ブロックは呼び出しもexternの行も`yield_to`も`yield_abort`も
    /// 下ろさず、印を待ったまま終わらない。呼び出しの後の確かめは、その呼び出しが始めたyieldや中断かを
    /// 見分けないので、着地から`yield_finish`までの間に呼び出しの巻き戻しの地点を通ってはならないからである。LIRの
    /// verifierの規則だが、コードがそれに頼るので、ここでどのビルドでも確かめる (docs/spec/native.mdの「巻き戻しの地点」)。
    fn landing_after(&self, landed: Option<VarId>, step: Step) -> Option<VarId> {
        let Some(marker) = landed else {
            return match step {
                Step::Call(call) => call.prompt(),
                _ => None,
            };
        };
        match step {
            Step::Call(Call::Direct(callee, args))
                if ep_prompt(&self.callees.program.function(*callee).name)
                    && args.first() == Some(&Atom::Var(marker)) =>
            {
                None
            }
            Step::Other => Some(marker),
            Step::Call(_) | Step::Barrier | Step::End => panic!(
                "the apply with the prompt marker `{}.{}` is not followed by `{EP_PROMPT}` in `{}`",
                self.function.vars[marker.0 as usize].name, marker.0, self.function.name
            ),
        }
    }

    fn term(&mut self, term: &Term) {
        let function = self.function;
        match &term.kind {
            TermKind::Return(atom) => {
                let value = self.atom(*atom, function.rets[0].0);
                self.b.ins().return_(&[value]);
            }
            TermKind::ReturnMany(atoms) => {
                let values = self.atoms(atoms, function.rets.iter().map(|&(repr, _)| repr));
                self.b.ins().return_(&values);
            }
            TermKind::Jump { target, args } => {
                let params = &function.block(*target).params;
                let values = self.atoms(args, params.iter().map(|&var| function.repr(var)));
                let args: Vec<BlockArg> = values.into_iter().map(BlockArg::Value).collect();
                self.b.ins().jump(self.blocks[target.0 as usize], &args);
            }
            TermKind::Switch {
                scrutinee,
                layout,
                cases,
                default,
            } => self.switch(*scrutinee, *layout, cases, *default),
            TermKind::TailCall(Call::Apply {
                callee,
                args,
                yields: _,
                prompt: None,
            }) => self.tail_apply(*callee, args),
            TermKind::TailCall(call @ Call::Clause { .. }) => self.clause(call, None),
            TermKind::TailCall(call) => self.tail_call(call),
        }
    }
}
