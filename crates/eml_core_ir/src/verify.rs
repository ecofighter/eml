//! Core IR の不変条件の検査 (docs/spec/core-ir.md の「verifier」)。ブロックの列の形 (R1〜R4)、変数の定義と支配 (R5、R6)、
//! `unpack` の Repr、`jump` と `return` の Repr の互換、extern の引数と結果の Repr (R7)、データの配置 (R8) と、
//! 引き継いだ検査 (直接呼び出しと extern の引数の数、case の種類) を確かめる。境界 (呼び出しの引数と結果、`tobj` の
//! フィールド) は、box の挿入の後の LIR の段だけで比べる。
//! 段は2つある。translate の直後は、EP が作る基本操作、節の呼び出し、`clause` の印がまだないことと、エフェクトの
//! 命令の形 (`mask` の順、`handle` の節の数、再開できるかどうか) を確かめる (`verify_translated`)。EP の後は、
//! `handle`、`perform`、`resume`、`mask` が残っていないことと、基本操作と節の呼び出しの形を確かめる
//! (`verify_evidence`)。段の分け方は docs/spec/core-ir.md の「verifier」による。
//! 印はどちらの段でも、`jump` と `return` だけで比べる (V2)。`con` と `closure` が束縛する変数の印が、引数の印の
//! 結び以上であることも確かめる (docs/spec/lir.md の「Kind の印の検査」)。
//! LIR の verifier と共有する部品は `eml_lir::check` にある。
//!
//! R8 は、`con`、タグの `switch`、`unpack` を、その命令が指す配置と比べる。配置を持つ `switch` はタグの case を
//! 持つものだけで、リテラルの `switch` では scrutinee の Repr を比べる。値がどの配置で作られたかは追わない。それを
//! 保証するのは translate の型なので、配置の違う値を読む IR もこの検査を通りうる (docs/spec/lir.md の
//! 「データの配置」)。
//!
//! 辺の検査、支配木、本体の検査は、それぞれブロックを番号の順に1回たどるだけで、反復も生存解析も使わない。辺は
//! 前向きなので、ブロックに着いたときには入る辺がすべて出そろっている。支配木は辺1本につき深さの対数の手間で
//! 育つ (docs/spec/core-ir.md の「verifier」)。

use crate::liveness;
use crate::tail::tail_position_call;
use crate::{Block, Call, CoreFn, Program, Rhs, StmtKind, TermKind};
use eml_extern::RuntimeEntry;
use eml_lir::check::{
    BlockShape, Cases, Context, Dominators, FnSummary, Gives, MaskFault, Site, Tables, TermShape,
    shape, with_tables,
};
use eml_lir::syntax::{effect_text, operation_text, prim_text};
use eml_lir::{
    Atom, CasePattern, EffectInfo, MaskRef, OpRet, Prim, Repr, VarId, VerifyError, operation,
};

/// EP の後の IR を確かめる。変換の段と同じ形と範囲を確かめ、`handle`、`perform`、`resume`、`mask` が残っていない
/// ことと、基本操作と節の呼び出しの形を確かめる (docs/spec/core-ir.md の「verifier」)。
pub fn verify_evidence(program: &Program) -> Result<(), VerifyError> {
    verify_at(program, Level::Evidence)
}

/// translate の直後の IR を確かめる。形と範囲を確かめ、EP が作るもの (基本操作、節の呼び出し、`clause` の印) が
/// まだないことと、エフェクトの命令の形を確かめる。
pub fn verify_translated(program: &Program) -> Result<(), VerifyError> {
    verify_at(program, Level::Translated)
}

/// translateの直後の関数のうち、根のソースが範囲を持つ関数は、どの文と終端も位置を持つ (docs/spec/core-ir.mdの
/// 「位置」)。パスが作る文はまだ位置を持たないことがあるので、translateの直後にだけ確かめる。`verify_translated`は
/// 最適化の後と、位置を書かないテキストを読み直したIRにもかけるので、この検査を含めない。
pub fn verify_placed(program: &Program) -> Result<(), VerifyError> {
    for function in &program.functions {
        let spanned = function
            .scopes
            .first()
            .and_then(|root| program.sources.get(root.source.0 as usize))
            .is_some_and(|source| source.span.is_some());
        if spanned && function.ats().any(|at| at.loc.is_none()) {
            return Err(VerifyError {
                function: function.name.clone(),
                message:
                    "a statement or terminator of a function with a source range has no position"
                        .to_string(),
            });
        }
    }
    Ok(())
}

/// 検査の段。translate の直後の IR には、EP が作るものがまだない。EP の後の IR には、エフェクトの命令がもうない。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Translated,
    Evidence,
}

fn verify_at(program: &Program, level: Level) -> Result<(), VerifyError> {
    eml_lir::check::no_context_reprs(
        &program.layouts,
        &program.structs,
        &program.effects,
        &program.c_functions,
        program
            .functions
            .iter()
            .enumerate()
            .map(|(index, function)| {
                let params = function.params().iter().map(|&param| function.repr(param));
                let name = function.name.as_str();
                (
                    name,
                    params.collect(),
                    vec![function.ret],
                    index == program.entry.0 as usize
                        || program.root.is_some_and(|root| root.0 as usize == index)
                        || RuntimeEntry::ALL.iter().any(|entry| entry.name() == name),
                )
            }),
    )?;
    // 出どころの番号は、LIRへ写す前にどの段でも確かめる(docs/spec/lir.mdの「出どころ」)
    eml_lir::origins::check(
        &program.files,
        &program.sources,
        program.functions.iter().map(|function| {
            (
                function.name.as_str(),
                function.scopes.as_slice(),
                function.ats(),
            )
        }),
    )
    .map_err(|(function, message)| VerifyError { function, message })?;
    // `clause` の印の関数の ABI と `split` は、参照ごとでなく関数ごとに1回だけ確かめる
    for function in &program.functions {
        clause_function(program, function, level)
            .and_then(|()| eml_lir::check::split(function.split, function.params().len()))
            .map_err(|message| VerifyError {
                function: function.name.clone(),
                message,
            })?;
    }
    let summaries = program.functions.iter().map(|function| FnSummary {
        name: &function.name,
        clause: function.clause,
        params: function.params().len(),
        landed: None,
    });
    with_tables(
        &program.layouts,
        &program.structs,
        &program.effects,
        &program.masks,
        &program.strings,
        &program.c_functions,
        summaries,
        |tables| {
            for function in &program.functions {
                shape(&block_shapes(function))
                    .and_then(|dominators| {
                        Checker::new(program, tables, function, level, dominators).run()
                    })
                    .map_err(|message| VerifyError {
                        function: function.name.clone(),
                        message,
                    })?;
            }
            Ok(())
        },
    )
}

/// EP より前に `clause` の印はない。印の関数の ABI は `eml_lir::check::clause_function` が確かめる。
fn clause_function(program: &Program, function: &CoreFn, level: Level) -> Result<(), String> {
    if let Some((effect, op)) = function.clause
        && level == Level::Translated
    {
        return Err(format!(
            "a clause of `{}` is defined before the evidence pass",
            operation_text(&program.effects, effect, op)
        ));
    }
    eml_lir::check::clause_function(
        &program.effects,
        &function.name,
        function.clause,
        function
            .params()
            .iter()
            .map(|&param| (param, &function.vars[param.0 as usize])),
        function.ret,
        function.ret_mark,
        false,
    )
}

/// 辺の規則の検査 (`shape`) に渡す、ブロックの形。
fn block_shapes(function: &CoreFn) -> Vec<BlockShape> {
    function
        .blocks
        .iter()
        .map(|block| BlockShape {
            params: block.params.len(),
            term: match &block.term.kind {
                TermKind::Return(_) => TermShape::Exit,
                TermKind::Jump { target, args } => TermShape::Jump {
                    target: *target,
                    args: args.len(),
                },
                TermKind::Switch { .. } => TermShape::Switch {
                    targets: block.term.kind.successors().collect(),
                },
            },
        })
        .collect()
}

struct Checker<'a> {
    program: &'a Program,
    function: &'a CoreFn,
    level: Level,
    /// 命令の型に関わらない検査の状態。
    cx: Context<'a>,
    /// 着地の印の検査が使うエントリの生存集合。印がなければ求めない。
    live_in: std::cell::OnceCell<Vec<Vec<VarId>>>,
}

impl<'a> Checker<'a> {
    fn new(
        program: &'a Program,
        tables: Tables<'a>,
        function: &'a CoreFn,
        level: Level,
        dominators: Dominators,
    ) -> Self {
        Checker {
            program,
            function,
            level,
            cx: Context::new(tables, &function.vars, false, dominators),
            live_in: std::cell::OnceCell::new(),
        }
    }

    fn run(mut self) -> Result<(), String> {
        let function = self.function;
        for (index, block) in function.blocks.iter().enumerate() {
            let index = index as u32;
            self.cx.at = Site::entry(index);
            for &param in &block.params {
                self.cx.define(param, self.cx.at)?;
            }
            self.check_block(index, block)?;
        }
        Ok(())
    }

    fn check_block(&mut self, index: u32, block: &Block) -> Result<(), String> {
        for (at, stmt) in block.stmts.iter().enumerate() {
            self.cx.at = Site {
                block: index,
                index: at as i64,
            };
            self.check_stmt(&stmt.kind)?;
        }
        self.cx.at = Site {
            block: index,
            index: block.stmts.len() as i64,
        };
        self.check_term(&block.term.kind)
    }

    fn check_stmt(&mut self, stmt: &StmtKind) -> Result<(), String> {
        match stmt {
            StmtKind::Let { var, rhs } => {
                self.check_rhs(*var, rhs)?;
                match rhs {
                    Rhs::Call { call, mask: _ } => {
                        let never = self.never_returns(call);
                        self.cx.note_never(*var, never);
                    }
                    Rhs::MakeClosure(target, args) => {
                        self.cx.note_closure(*var, *target, args.len());
                    }
                    Rhs::Extern { ext, args: _ } => {
                        self.cx
                            .note_never(*var, self.program.row(*ext).ret == OpRet::Never);
                    }
                    Rhs::Prim(_, _)
                    | Rhs::Evidence { .. }
                    | Rhs::ConstString(_)
                    | Rhs::Con { ctor: _, args: _ }
                    | Rhs::Drop(_) => {}
                }
                self.cx.define(*var, self.cx.at)
            }
            StmtKind::Unpack {
                value,
                ctor,
                fields,
            } => {
                self.cx.check_unpack(*value, *ctor, fields)?;
                self.cx.visible(*value)?;
                self.define_all(fields.vars(), self.cx.at)
            }
        }
    }

    fn check_term(&mut self, term: &TermKind) -> Result<(), String> {
        match term {
            TermKind::Return(atom) => {
                self.use_atom(*atom)?;
                self.cx
                    .check_returned(*atom, self.function.ret, self.function.ret_mark)
            }
            TermKind::Jump { target, args } => {
                let params = &self.function.block(*target).params;
                for (&arg, &param) in args.iter().zip(params) {
                    self.cx.check_passed(*target, arg, param)?;
                }
                for &arg in args {
                    self.use_atom(arg)?;
                }
                Ok(())
            }
            TermKind::Switch {
                scrutinee,
                layout,
                cases,
                default,
            } => {
                self.cx
                    .check_switch(*scrutinee, *layout, cases, *default, Cases::Core)?;
                self.use_atom(*scrutinee)?;
                // 行き先は辺を1本しか持たないので (R3)、フィールドはここで行き先の先頭に定義する
                for case in cases {
                    let site = Site::entry(case.target.0);
                    // 配置とタグは `switch_layout` が確かめた
                    if let (Atom::Var(_), Some(_), &[CasePattern::Tag(_)]) =
                        (*scrutinee, *layout, &case.patterns[..])
                    {
                        self.define_all(&case.fields, site)?;
                    }
                }
                Ok(())
            }
        }
    }

    fn define_all(&mut self, vars: &[VarId], site: Site) -> Result<(), String> {
        for &var in vars {
            self.cx.binding(var, Gives::Own)?;
            self.cx.define(var, site)?;
        }
        Ok(())
    }

    /// 値を使う。変数は見えていて、関数の値は表にある関数を指す。
    fn use_atom(&self, atom: Atom) -> Result<(), String> {
        match atom {
            Atom::Var(var) => self.cx.visible(var),
            Atom::Fn(target) => self.cx.function_value(target),
            Atom::Int(_) | Atom::Float(_) | Atom::Unit | Atom::Tag(_) => Ok(()),
        }
    }

    fn use_all(&self, for_each: impl FnOnce(&mut dyn FnMut(Atom))) -> Result<(), String> {
        let mut result = Ok(());
        for_each(&mut |atom| {
            if result.is_ok() {
                result = self.use_atom(atom);
            }
        });
        result
    }

    fn check_rhs(&self, var: VarId, rhs: &Rhs) -> Result<(), String> {
        self.cx.binding(
            var,
            match rhs {
                Rhs::ConstString(_) => Gives::Const,
                Rhs::MakeClosure(target, _) => Gives::Closure(*target),
                Rhs::Drop(_) => Gives::Drop,
                Rhs::Prim(prim, _) => Gives::Context(prim.row().ret),
                Rhs::Evidence { .. } => Gives::Context(Repr::Ev),
                Rhs::Call { .. } | Rhs::Extern { .. } | Rhs::Con { .. } => Gives::Own,
            },
        )?;
        match rhs {
            Rhs::Call { call, mask } => {
                self.check_mask(call, *mask)?;
                self.check_call(call)?;
                return self.check_prompt(call);
            }
            Rhs::MakeClosure(index, args) => {
                self.cx.closure_arity(*index, args.len())?;
                self.cx.context_captures(*index, args)?;
                let target = self.cx.function(*index)?;
                self.cx.check_built(
                    var,
                    args,
                    || format!("a closure of `{}`", target.name),
                    "captures",
                )?;
            }
            Rhs::Extern { ext, args } => self.cx.check_extern(var, *ext, args)?,
            Rhs::Prim(prim, args) => {
                // 根の基本操作と、`var` の節の空の配列は translate が作る (docs/spec/lir.md の「基本操作」)
                if self.level == Level::Translated
                    && !matches!(
                        prim,
                        Prim::RootGet(_) | Prim::RootSet(_) | Prim::EmptyMutArray
                    )
                {
                    return Err(format!(
                        "`prim {}` is used before the evidence pass",
                        prim_text(&self.program.effects, &self.program.masks, prim)
                    ));
                }
                self.cx.check_prim(var, prim, args)?
            }
            Rhs::Evidence {
                effect,
                state: _,
                outer: _,
                entries,
            } => {
                if self.level == Level::Translated {
                    return Err("an evidence is made before the evidence pass".to_string());
                }
                self.cx.check_evidence(*effect, entries)?;
            }
            Rhs::ConstString(index) => self.cx.const_string(*index)?,
            Rhs::Con { ctor, args } => self.cx.check_con(var, *ctor, args)?,
            Rhs::Drop(_) => {}
        }
        self.use_all(|f| rhs.for_each_atom(f))
    }

    /// 呼び出しは、形を確かめた後に範囲を確かめる (docs/spec/lir.md の「verifier」)。
    fn check_call(&self, call: &Call) -> Result<(), String> {
        // EP は `handle`、`perform`、`resume` を基本操作と節の呼び出しに置き換える
        // (docs/spec/core-ir.md の「verifier」)
        if self.level != Level::Translated {
            let remains = match call {
                Call::Handle { .. } => Some("a handler"),
                Call::Perform { .. } => Some("a perform"),
                Call::Resume { .. } => Some("a resume"),
                Call::Direct(_, _)
                | Call::Apply { .. }
                | Call::Clause { .. }
                | Call::Par { .. } => None,
            };
            if let Some(remains) = remains {
                return Err(format!("{remains} remains after the evidence pass"));
            }
        }
        match call {
            Call::Direct(target, args) => self.cx.direct_call(*target, args.len())?,
            Call::Handle {
                effect,
                init: _,
                body: _,
                clauses,
                ret,
            } => {
                let info = self.cx.effect(*effect)?;
                if clauses.len() != info.operations.len() {
                    return Err(format!(
                        "a handler of `{}` has clauses for {} operations, but the effect has {}",
                        info.name,
                        clauses.len(),
                        info.operations.len()
                    ));
                }
                // 節の引数の数は範囲の外の `closure` からも数えられるので、先に節が見えることを確かめる
                for &atom in clauses.iter().chain([ret]) {
                    if let Atom::Var(var) = atom {
                        self.cx.visible(var)?;
                    }
                }
                self.check_clause_arities(info, clauses, *ret)?;
            }
            Call::Perform {
                effect,
                op,
                resumable,
                args: _,
            } => {
                let info = self.cx.effect(*effect)?;
                let Some(operation) = info.operations.get(*op as usize) else {
                    return Err(format!(
                        "`perform` names operation {op} of `{}`, which has {} operations",
                        info.name,
                        info.operations.len()
                    ));
                };
                if operation.resumable != *resumable {
                    let (table, call) = if operation.resumable {
                        ("resumes", "never resumes")
                    } else {
                        ("never resumes", "resumes")
                    };
                    return Err(format!(
                        "`{}.{}` {table}, but this perform {call}",
                        info.name, operation.name
                    ));
                }
            }
            Call::Clause { effect, op, args } => {
                if self.level == Level::Translated {
                    return Err("a clause call is used before the evidence pass".to_string());
                }
                let info = self.cx.effect(*effect)?;
                let Some(operation) = info.operations.get(*op as usize) else {
                    return Err(format!(
                        "a clause names operation {op} of `{}`, which has {} operations",
                        info.name,
                        info.operations.len()
                    ));
                };
                if args.len() != operation.params.len() {
                    return Err(format!(
                        "a clause of `{}` is given {} arguments, but the operation takes {}",
                        operation_text(&self.program.effects, *effect, *op),
                        args.len(),
                        operation.params.len()
                    ));
                }
            }
            Call::Par { pair, .. } => self.cx.check_par_pair(*pair)?,
            Call::Apply { args, .. } => {
                self.cx.apply_arguments(args, || "an apply".to_string())?;
            }
            Call::Resume {
                k: _,
                arg: _,
                state: _,
            } => {}
        }
        self.use_all(|f| call.for_each_atom(f))
    }

    /// 着地の印`prompt v`の検査。印はEPだけが出し、末尾の位置の呼び出しには付かず、`v`は呼び出しの後も
    /// 生きている`ev`の変数、つまりフレーム自身のevidenceでなければならない (docs/spec/lir.mdの「着地の印」)。
    fn check_prompt(&self, call: &Call) -> Result<(), String> {
        let Some(marker) = call.prompt() else {
            return Ok(());
        };
        if self.level == Level::Translated {
            return Err("a prompt marker appears before the evidence pass".to_string());
        }
        self.cx.visible(marker)?;
        let block = &self.function.blocks[self.cx.at.block as usize];
        if tail_position_call(block, &self.program.c_functions)
            .is_some_and(|(at, _)| at as i64 == self.cx.at.index)
        {
            return Err(format!(
                "an apply with the prompt marker `{}` is in a tail position, which leaves no frame to land on",
                self.cx.name(marker)
            ));
        }
        let repr = self.function.repr(marker);
        if repr != Repr::Ev {
            return Err(format!(
                "`{}` is the prompt marker of an apply, but it is {}, not ev",
                self.cx.name(marker),
                repr.name()
            ));
        }
        if !self.used_after(marker) {
            return Err(format!(
                "`{}` is the prompt marker of an apply, but it is not used after the call",
                self.cx.name(marker)
            ));
        }
        Ok(())
    }

    /// 呼び出しの直後で `var` が生きているか。生存解析のエントリの集合から、終端と後ろの文を逆にたどって求める。
    fn used_after(&self, var: VarId) -> bool {
        let function = self.function;
        let live_in = self.live_in.get_or_init(|| liveness::live_in(function));
        let block = &function.blocks[self.cx.at.block as usize];
        let mut live = liveness::live_before_term(function, block, live_in);
        let first = (self.cx.at.index + 1) as usize;
        for stmt in block.stmts[first..].iter().rev() {
            liveness::step_back(stmt, &mut live);
        }
        live.contains(&var)
    }

    /// 結果を受けない呼び出し。`never` の操作の `perform` と `clause` は戻らない。
    fn never_returns(&self, call: &Call) -> bool {
        match call {
            Call::Perform { resumable, .. } => !resumable,
            Call::Clause { effect, op, .. } => {
                operation(&self.program.effects, *effect, *op).ret == OpRet::Never
            }
            Call::Direct(_, _)
            | Call::Apply { .. }
            | Call::Handle { .. }
            | Call::Resume { .. }
            | Call::Par { .. } => false,
        }
    }

    /// `mask` はエフェクトの表にある番号を真に昇順に並べた項目で、どの項目も 1 つ以上の handler を飛ばす。extern のエフェクトは表にないので、`mask` にも
    /// 現れない。`handle`、`perform`、`clause` は `mask` を持たない (docs/spec/core-ir.md)。
    fn check_mask(&self, call: &Call, mask: Option<MaskRef>) -> Result<(), String> {
        let Some(mask) = mask else {
            return Ok(());
        };
        // EP は `mask` を `evv_mask` に置き換える (docs/spec/core-ir.md の
        // 「`mask` の包み」)
        if self.level != Level::Translated {
            return Err("a mask remains after the evidence pass".to_string());
        }
        match call {
            Call::Clause { .. } => return Err("a mask on clause".to_string()),
            Call::Handle {
                effect: _,
                init: _,
                body: _,
                clauses: _,
                ret: _,
            } => return Err("a mask on handle".to_string()),
            Call::Perform {
                effect: _,
                op: _,
                resumable: _,
                args: _,
            } => return Err("a mask on perform".to_string()),
            Call::Direct(_, _)
            | Call::Apply { .. }
            | Call::Par { .. }
            | Call::Resume {
                k: _,
                arg: _,
                state: _,
            } => {}
        }
        match self.cx.tables.mask_faults.get(mask.0 as usize) {
            Some(None) => Ok(()),
            None => Err(format!("unknown mask #{}", mask.0)),
            Some(Some(MaskFault::UnknownEffect(effect))) => {
                Err(format!("a mask names an unknown effect #{effect}"))
            }
            Some(Some(MaskFault::Empty)) => Err("an empty mask".to_string()),
            Some(Some(MaskFault::Unordered)) => Err("a mask is not in ascending order".to_string()),
            Some(Some(MaskFault::SkipsNone(effect))) => Err(format!(
                "a mask item of `{}` skips no handler",
                effect_text(&self.program.effects, *effect)
            )),
        }
    }

    /// 節は捕獲の後に「操作の引数 + `k` (再開する操作) + 状態」を、`return` の節は値と状態を受ける
    /// (docs/spec/core-ir.md)。関数が静的に分からない節は確かめない。
    fn check_clause_arities(
        &self,
        info: &EffectInfo,
        clauses: &[Atom],
        ret: Atom,
    ) -> Result<(), String> {
        for (op, &clause) in info.operations.iter().zip(clauses) {
            let Some(has) = self.parameters_left(clause) else {
                continue;
            };
            let needs = op.params.len() + usize::from(op.resumable) + 1;
            if has != needs {
                let receives = if op.resumable {
                    "for the arguments, `k`, and the state"
                } else {
                    "for the arguments and the state"
                };
                return Err(format!(
                    "the clause for `{}` needs {needs} parameters after its captures ({} {receives}), but it has {has}",
                    op.name,
                    op.params.len()
                ));
            }
        }
        match self.parameters_left(ret) {
            Some(has) if has != 2 => Err(format!(
                "the `return` clause needs 2 parameters after its captures (the value and the state), but it has {has}"
            )),
            _ => Ok(()),
        }
    }

    /// 呼ばれる値の関数が、すでに渡した引数の後にまだ受ける引数の数。関数の値か、同じ関数の中で `closure` で作った
    /// 値のときだけ分かる。変数は1回だけ定義されるので、`closure` の記録は関数全体で引ける。
    fn parameters_left(&self, atom: Atom) -> Option<usize> {
        let (function, passed) = match atom {
            Atom::Fn(function) => (function, 0),
            Atom::Var(var) => self.cx.closure(var)?,
            Atom::Int(_) | Atom::Float(_) | Atom::Unit | Atom::Tag(_) => return None,
        };
        let params = self.cx.function(function).ok()?.params;
        Some(params.saturating_sub(passed))
    }
}
