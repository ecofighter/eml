//! 正規形(docs/spec/lir.mdの「正規形」)。書き手と読み手は、テキストを書きながら、読みながら番号を振る。ここは同じ
//! 規則をメモリの上で当てる、もう1つの実装である。`eml_core_ir::lower`が最後の段として呼び、2つの実装が一致する
//! ことをテストが照らし合わせる。そのため、このファイルは書き手と読み手の部品を使わない。
//!
//! 番号は、テキストを頭から読んだときに現れる順に振る。配置の行、エフェクトの行、関数の見出し、スコープの行、本文の
//! 順である。本文は、書き手が文と終端を書く順にたどる。

use eml_extern::{CFnId, CFunction, CHandleId, CParam, CRet, ExternRef};
use rustc_hash::FxHashMap;

use crate::{
    At, Atom, Block, Call, CasePattern, Ctor, FnIdx, LayoutId, LirFn, Mark, MaskRef, Masks, OpRet,
    Prim, Program, Repr, Rhs, Scope, ScopeId, Source, SourceId, StmtKind, StructId, StructShape,
    Structs, TermKind, VarId, VarInfo,
};

/// プログラムを正規形にする。テキストが参照しない配置、`cfn`、`chandle`、文字列、構造体の形、`mask`、ファイル、ソース、
/// スコープ、変数を落とし、残ったものに正規形の番号を振り直す。関数はすべて残し、エフェクトの表の順は変えない。
pub fn canonical(program: &mut Program) {
    let used = Used::collect(program);
    let old_structs = std::mem::take(&mut program.structs);
    let mut canon = Canon::new(program, &used, &old_structs);

    // 配置の行は名前の順に並び、フィールドの構造体の形はこの順に表に入る
    let layouts = canon
        .layout_order
        .clone()
        .into_iter()
        .map(|old| {
            let mut layout = program.layouts[old].clone();
            for ctor in &mut layout.constructors {
                for field in &mut ctor.fields {
                    *field = canon.repr(*field);
                }
            }
            layout
        })
        .collect();
    // エフェクトの番号には意味があるので、すべてを表の順に残す
    for effect in &mut program.effects {
        for op in &mut effect.operations {
            for param in &mut op.params {
                *param = canon.repr(*param);
            }
            match &mut op.ret {
                OpRet::Repr(repr) => *repr = canon.repr(*repr),
                OpRet::Never => {}
            }
        }
    }
    let c_handles = canon
        .handle_order
        .iter()
        .map(|&old| program.c_handles[old].clone())
        .collect();
    let c_functions = canon
        .c_function_order
        .iter()
        .map(|&old| canon.c_function(&program.c_functions[old]))
        .collect();

    let mut slots: Vec<Option<LirFn>> = std::mem::take(&mut program.functions)
        .into_iter()
        .map(Some)
        .collect();
    program.functions = canon
        .function_order
        .clone()
        .into_iter()
        .map(|old| {
            let mut function = slots[old].take().expect("each function is taken once");
            canon.function(&mut function);
            function
        })
        .collect();
    program.entry = canon.functions[program.entry.0 as usize];
    program.root = program.root.map(|root| canon.functions[root.0 as usize]);
    program.layouts = layouts;
    program.c_handles = c_handles;
    program.c_functions = c_functions;
    program.strings = canon.strings.values;
    program.files = canon.files.values;
    program.sources = canon.sources;
    program.structs = canon.structs;
    program.masks = canon.masks;
}

/// テキストが参照する配置、Cの関数、Cのハンドルの型。書き手が行を書くものと同じ集まりである。
struct Used {
    layouts: Vec<bool>,
    c_functions: Vec<bool>,
    c_handles: Vec<bool>,
}

impl Used {
    fn collect(program: &mut Program) -> Used {
        let mut used = Used {
            layouts: vec![false; program.layouts.len()],
            c_functions: vec![false; program.c_functions.len()],
            c_handles: vec![false; program.c_handles.len()],
        };
        let mut pending = Vec::new();
        let structs = &program.structs;
        for function in &mut program.functions {
            let mut collect = Collect {
                structs,
                vars: &function.vars,
                used: &mut used,
                pending: &mut pending,
            };
            for &(repr, _) in &function.rets {
                collect.use_repr(repr);
            }
            params(&mut function.blocks[0], &mut collect);
            visit_body(&mut function.blocks, &mut collect);
        }
        let mut collect = Collect {
            structs,
            vars: &[],
            used: &mut used,
            pending: &mut pending,
        };
        for effect in &program.effects {
            for op in &effect.operations {
                for &param in &op.params {
                    collect.use_repr(param);
                }
                match op.ret {
                    OpRet::Repr(repr) => collect.use_repr(repr),
                    OpRet::Never => {}
                }
            }
        }
        // 書いた配置の行のフィールドが参照する配置も書く
        while let Some(id) = collect.pending.pop() {
            for ctor in &program.layouts[id].constructors {
                for &field in &ctor.fields {
                    collect.use_repr(field);
                }
            }
        }
        // `chandle`は、書いた`cfn`が受けるか返すものだけを書く
        for (function, &called) in program.c_functions.iter().zip(&used.c_functions) {
            if !called {
                continue;
            }
            let handles = function
                .params
                .iter()
                .filter_map(|&param| param_handle(param))
                .chain(ret_handle(function.ret));
            for handle in handles {
                used.c_handles[handle.0 as usize] = true;
            }
        }
        used
    }
}

fn param_handle(param: CParam) -> Option<CHandleId> {
    match param {
        CParam::Handle(id) => Some(id),
        CParam::Int(_)
        | CParam::Float
        | CParam::UnboxedArray
        | CParam::MutUnboxedArray
        | CParam::Text
        | CParam::NoArg => None,
    }
}

fn ret_handle(ret: CRet) -> Option<CHandleId> {
    match ret {
        CRet::Handle(id) => Some(id),
        CRet::Void | CRet::Int(_) | CRet::Float => None,
    }
}

/// 残す項目の古い番号を、名前のバイトの順に並べる。
fn by_name<'a>(names: impl Iterator<Item = (usize, &'a str)>) -> Vec<usize> {
    let mut items: Vec<(usize, &str)> = names.collect();
    items.sort_by(|a, b| a.1.cmp(b.1));
    items.into_iter().map(|(index, _)| index).collect()
}

/// 古い番号ごとの新しい番号。`order`は、新しい番号の順に並べた古い番号である。
fn numbers<T: Copy>(len: usize, order: &[usize], make: impl Fn(u32) -> T) -> Vec<Option<T>> {
    let mut numbers = vec![None; len];
    for (new, &old) in order.iter().enumerate() {
        numbers[old] = Some(make(new as u32));
    }
    numbers
}

/// 値で引く表。読み手は文字列とファイルを値で引くので、同じ値は1つの番号になる。
#[derive(Default)]
struct Interned {
    values: Vec<String>,
    ids: FxHashMap<String, u32>,
}

impl Interned {
    fn intern(&mut self, value: &str) -> u32 {
        if let Some(&id) = self.ids.get(value) {
            return id;
        }
        let id = self.values.len() as u32;
        self.values.push(value.to_string());
        self.ids.insert(value.to_string(), id);
        id
    }
}

/// 番号を振り直す途中の状態。
struct Canon<'p> {
    old_structs: &'p Structs,
    old_strings: Vec<String>,
    old_files: Vec<String>,
    old_sources: Vec<Source>,
    old_masks: Masks,
    functions: Vec<FnIdx>,
    function_order: Vec<usize>,
    layouts: Vec<Option<LayoutId>>,
    layout_order: Vec<usize>,
    c_functions: Vec<Option<CFnId>>,
    c_function_order: Vec<usize>,
    handles: Vec<Option<CHandleId>>,
    handle_order: Vec<usize>,
    structs: Structs,
    /// 古い構造体の番号ごとの新しい番号。形の中身は配置の新しい番号で決まるので、同じ古い番号はいつも同じ形になる。
    struct_ids: Vec<Option<StructId>>,
    strings: Interned,
    files: Interned,
    sources: Vec<Source>,
    source_ids: FxHashMap<Source, SourceId>,
    masks: Masks,
    /// 古い`mask`の番号ごとの新しい番号。同じ`mask`を使う呼び出しごとに項目をハッシュしないためである。
    mask_ids: FxHashMap<MaskRef, MaskRef>,
    /// 書き直している関数の古い変数の表と、振った番号。`u32::MAX`は、まだ現れていない変数である。
    old_vars: Vec<VarInfo>,
    var_numbers: Vec<u32>,
    vars: Vec<VarInfo>,
    /// 書き直している関数のスコープの、古い番号ごとの新しい番号。
    scope_numbers: Vec<Option<ScopeId>>,
}

impl<'p> Canon<'p> {
    fn new(program: &mut Program, used: &Used, old_structs: &'p Structs) -> Canon<'p> {
        let named = |names: Vec<(usize, &str)>, used: &[bool]| {
            by_name(names.into_iter().filter(|&(index, _)| used[index]))
        };
        let function_order = by_name(
            program
                .functions
                .iter()
                .map(|function| function.name.as_str())
                .enumerate(),
        );
        let layout_order = named(
            program
                .layouts
                .iter()
                .map(|layout| layout.name.as_str())
                .enumerate()
                .collect(),
            &used.layouts,
        );
        let c_function_order = named(
            program
                .c_functions
                .iter()
                .map(|function| function.name.as_str())
                .enumerate()
                .collect(),
            &used.c_functions,
        );
        let handle_order = named(
            program
                .c_handles
                .iter()
                .map(|handle| handle.name.as_str())
                .enumerate()
                .collect(),
            &used.c_handles,
        );
        Canon {
            old_structs,
            old_strings: std::mem::take(&mut program.strings),
            old_files: std::mem::take(&mut program.files),
            old_sources: std::mem::take(&mut program.sources),
            old_masks: std::mem::take(&mut program.masks),
            functions: numbers(program.functions.len(), &function_order, FnIdx)
                .into_iter()
                .map(|id| id.expect("every function stays"))
                .collect(),
            function_order,
            layouts: numbers(program.layouts.len(), &layout_order, LayoutId),
            layout_order,
            c_functions: numbers(program.c_functions.len(), &c_function_order, CFnId),
            c_function_order,
            handles: numbers(program.c_handles.len(), &handle_order, CHandleId),
            handle_order,
            structs: Structs::default(),
            struct_ids: vec![None; old_structs.shapes().len()],
            strings: Interned::default(),
            files: Interned::default(),
            sources: Vec::new(),
            source_ids: FxHashMap::default(),
            masks: Masks::default(),
            mask_ids: FxHashMap::default(),
            old_vars: Vec::new(),
            var_numbers: Vec::new(),
            vars: Vec::new(),
            scope_numbers: Vec::new(),
        }
    }

    fn layout_number(&self, id: LayoutId) -> LayoutId {
        self.layouts[id.0 as usize].expect("a layout the text refers to stays")
    }

    fn handle(&self, id: CHandleId) -> CHandleId {
        self.handles[id.0 as usize].expect("a handle type a kept C function uses stays")
    }

    /// 再帰は`structure`を通る形の深さだけで、表の形の深さは`MAX_STRUCT_DEPTH`以下である。
    fn repr(&mut self, repr: Repr) -> Repr {
        match repr {
            Repr::Struct(old) => Repr::Struct(self.structure(old)),
            Repr::Obj
            | Repr::TObj
            | Repr::Int
            | Repr::Float
            | Repr::Enum
            | Repr::Unit
            | Repr::Ev
            | Repr::Cev
            | Repr::Rev
            | Repr::Evv
            | Repr::Token => repr,
        }
    }

    /// 読み手は閉じる`}`を読んだときに形を表に入れるので、内側の形を先に入れる。再帰は形の深さだけで、
    /// 表の形の深さは`MAX_STRUCT_DEPTH`以下である。
    fn structure(&mut self, old: StructId) -> StructId {
        if let Some(id) = self.struct_ids[old.0 as usize] {
            return id;
        }
        let shape = self.old_structs.shape(old);
        let fields = shape
            .fields
            .iter()
            .map(|&(repr, mark)| (self.repr(repr), mark))
            .collect();
        let id = self.structs.intern(StructShape {
            layout: self.layout_number(shape.layout),
            fields,
        });
        self.struct_ids[old.0 as usize] = Some(id);
        id
    }

    fn c_function(&self, function: &CFunction) -> CFunction {
        let params = function
            .params
            .iter()
            .map(|&param| match param {
                CParam::Handle(id) => CParam::Handle(self.handle(id)),
                CParam::Int(_)
                | CParam::Float
                | CParam::UnboxedArray
                | CParam::MutUnboxedArray
                | CParam::Text
                | CParam::NoArg => param,
            })
            .collect();
        let ret = match function.ret {
            CRet::Handle(id) => CRet::Handle(self.handle(id)),
            CRet::Void | CRet::Int(_) | CRet::Float => function.ret,
        };
        CFunction::new(
            function.name.clone(),
            function.symbol.clone(),
            function.links.clone(),
            function.pure,
            function.blocking,
            params,
            ret,
        )
    }

    fn file(&mut self, old: u32) -> u32 {
        self.files.intern(&self.old_files[old as usize])
    }

    /// 出どころの位置のパスだけを付け替える。スコープは呼ぶ側が付け替える。
    fn place(&mut self, at: At) -> At {
        At {
            loc: at.loc.map(|mut loc| {
                loc.file = self.file(loc.file);
                loc
            }),
            scope: at.scope,
        }
    }

    /// 1つの関数。見出し、スコープの行、本文の順に、テキストに現れる順で番号を振る。
    fn function(&mut self, function: &mut LirFn) {
        self.old_vars = std::mem::take(&mut function.vars);
        self.var_numbers.clear();
        self.var_numbers.resize(self.old_vars.len(), u32::MAX);
        self.vars.clear();
        params(&mut function.blocks[0], self);
        for (repr, _) in &mut function.rets {
            *repr = self.repr(*repr);
        }
        self.scopes(function);
        visit_body(&mut function.blocks, self);
        function.vars = std::mem::take(&mut self.vars);
    }

    /// スコープの番号は本文の出どころが参照した順に振るが、スコープの行は本文より前にある。そこで先に出どころから
    /// 番号を決め、その順にスコープの行のパスとソースを数える。スコープの行のない関数では、根の
    /// `generated "<名前>"`のソースをここで数えることになり、読み手が見出しの所で数えるのと同じになる。
    fn scopes(&mut self, function: &mut LirFn) {
        let old = std::mem::take(&mut function.scopes);
        self.scope_numbers.clear();
        self.scope_numbers.resize(old.len(), None);
        self.scope_numbers[ScopeId::ROOT.0 as usize] = Some(ScopeId::ROOT);
        let mut order = vec![ScopeId::ROOT];
        for at in function.ats() {
            if self.scope_numbers[at.scope.0 as usize].is_some() {
                continue;
            }
            // まだ番号のない祖先に、外側のものから先に番号を振る
            let mut chain = vec![at.scope];
            let mut scope = at.scope;
            while let Some(parent) = old[scope.0 as usize].parent {
                scope = parent.scope;
                if self.scope_numbers[scope.0 as usize].is_some() {
                    break;
                }
                chain.push(scope);
            }
            for &outer in chain.iter().rev() {
                self.scope_numbers[outer.0 as usize] = Some(ScopeId(order.len() as u32));
                order.push(outer);
            }
        }
        function.scopes = order
            .iter()
            .map(|&id| {
                let scope = &old[id.0 as usize];
                // 行の中では、ソースの範囲のパス、親の位置のパスの順に現れる
                let mut source = self.old_sources[scope.source.0 as usize].clone();
                if let Some(span) = &mut source.span {
                    span.file = self.file(span.file);
                }
                let parent = scope.parent.map(|parent| {
                    let parent = self.place(parent);
                    At {
                        scope: self.scope(parent.scope),
                        ..parent
                    }
                });
                Scope {
                    source: self.source(source),
                    parent,
                }
            })
            .collect();
    }

    fn scope(&self, old: ScopeId) -> ScopeId {
        self.scope_numbers[old.0 as usize]
            .expect("a scope an origin refers to has a number, and so do its ancestors")
    }

    /// 読み手はソースを値で引くので、同じソースは1つの番号になる。
    fn source(&mut self, source: Source) -> SourceId {
        if let Some(&id) = self.source_ids.get(&source) {
            return id;
        }
        let id = SourceId(self.sources.len() as u32);
        self.sources.push(source.clone());
        self.source_ids.insert(source, id);
        id
    }

    /// 初めて現れた変数に次の番号を振る。読み手と同じく、Reprと印は束縛の位置で決める。
    fn number(&mut self, var: VarId) -> VarId {
        let slot = &mut self.var_numbers[var.0 as usize];
        if *slot == u32::MAX {
            *slot = self.vars.len() as u32;
            self.vars.push(VarInfo {
                name: self.old_vars[var.0 as usize].name.clone(),
                repr: Repr::Unit,
                mark: Mark::Unr,
            });
        }
        VarId(*slot)
    }
}

/// 関数の本文が番号で指す所。たどる関数は、これらをテキストに現れる順に呼ぶ。
trait Visit {
    /// 束縛の位置の変数。束縛の位置にはReprも書く。
    fn binder(&mut self, var: &mut VarId);
    /// 使う位置の変数。
    fn var(&mut self, var: &mut VarId);
    fn layout(&mut self, layout: &mut LayoutId);
    fn function(&mut self, function: &mut FnIdx);
    fn string(&mut self, index: &mut u32);
    fn mask(&mut self, mask: &mut MaskRef);
    fn external(&mut self, ext: &mut ExternRef);
    /// 文か終端の後ろの出どころ。
    fn origin(&mut self, at: &mut At);
}

impl Visit for Canon<'_> {
    fn binder(&mut self, var: &mut VarId) {
        let old = *var;
        *var = self.number(old);
        let info = &self.old_vars[old.0 as usize];
        let mark = info.mark;
        let repr = self.repr(info.repr);
        let slot = &mut self.vars[var.0 as usize];
        slot.repr = repr;
        slot.mark = mark;
    }

    fn var(&mut self, var: &mut VarId) {
        *var = self.number(*var);
    }

    fn layout(&mut self, layout: &mut LayoutId) {
        *layout = self.layout_number(*layout);
    }

    fn function(&mut self, function: &mut FnIdx) {
        *function = self.functions[function.0 as usize];
    }

    fn string(&mut self, index: &mut u32) {
        *index = self.strings.intern(&self.old_strings[*index as usize]);
    }

    fn mask(&mut self, mask: &mut MaskRef) {
        *mask = *self
            .mask_ids
            .entry(*mask)
            .or_insert_with(|| self.masks.intern(self.old_masks[*mask].to_vec()));
    }

    fn external(&mut self, ext: &mut ExternRef) {
        let c = |id: CFnId| self.c_functions[id.0 as usize].expect("a called C function stays");
        *ext = match *ext {
            ExternRef::Std(ext) => ExternRef::Std(ext),
            ExternRef::C(id) => ExternRef::C(c(id)),
            ExternRef::CSubmit(id) => ExternRef::CSubmit(c(id)),
            ExternRef::CTake(id) => ExternRef::CTake(c(id)),
        };
    }

    fn origin(&mut self, at: &mut At) {
        let placed = self.place(*at);
        *at = At {
            scope: self.scope(placed.scope),
            ..placed
        };
    }
}

/// 参照した項目に印を付ける`Visit`。番号は書き換えない。ブロックの引数をたどる`params`は貸された引数を引数の順に
/// 並べ直すが、振り直す段も同じ順に並べるので、結果は変わらない。
struct Collect<'a> {
    structs: &'a Structs,
    vars: &'a [VarInfo],
    used: &'a mut Used,
    /// 参照したが、まだフィールドを数えていない配置。
    pending: &'a mut Vec<usize>,
}

impl Collect<'_> {
    fn use_layout(&mut self, id: LayoutId) {
        let slot = &mut self.used.layouts[id.0 as usize];
        if !*slot {
            *slot = true;
            self.pending.push(id.0 as usize);
        }
    }

    /// 構造体のReprが書く配置。再帰は形の深さだけで、表の形の深さは`MAX_STRUCT_DEPTH`以下である。
    fn use_repr(&mut self, repr: Repr) {
        if let Repr::Struct(id) = repr {
            let shape = self.structs.shape(id);
            self.use_layout(shape.layout);
            for &(field, _) in &shape.fields {
                self.use_repr(field);
            }
        }
    }
}

impl Visit for Collect<'_> {
    fn binder(&mut self, var: &mut VarId) {
        self.use_repr(self.vars[var.0 as usize].repr);
    }

    fn var(&mut self, _: &mut VarId) {}

    fn layout(&mut self, layout: &mut LayoutId) {
        self.use_layout(*layout);
    }

    fn function(&mut self, _: &mut FnIdx) {}

    fn string(&mut self, _: &mut u32) {}

    fn mask(&mut self, _: &mut MaskRef) {}

    fn external(&mut self, ext: &mut ExternRef) {
        match *ext {
            ExternRef::Std(_) => {}
            ExternRef::C(id) | ExternRef::CSubmit(id) | ExternRef::CTake(id) => {
                self.used.c_functions[id.0 as usize] = true;
            }
        }
    }

    fn origin(&mut self, _: &mut At) {}
}

/// ブロックの引数。読み手は貸された引数を引数の順に集めるので、その順に並べ直す。
fn params(block: &mut Block, v: &mut impl Visit) {
    let lent: Vec<bool> = block
        .params
        .iter()
        .map(|param| block.borrowed.contains(param))
        .collect();
    for param in &mut block.params {
        v.binder(param);
    }
    block.borrowed = block
        .params
        .iter()
        .zip(lent)
        .filter_map(|(&param, lent)| lent.then_some(param))
        .collect();
}

/// 本文。エントリのブロックの引数は見出しに書くので、ここではほかのブロックの引数だけをたどる。
fn visit_body(blocks: &mut [Block], v: &mut impl Visit) {
    for (index, block) in blocks.iter_mut().enumerate() {
        if index != 0 {
            params(block, v);
        }
        for stmt in &mut block.stmts {
            visit_stmt(&mut stmt.kind, v);
            v.origin(&mut stmt.at);
        }
        visit_term(&mut block.term.kind, v);
        v.origin(&mut block.term.at);
    }
}

fn visit_atom(atom: &mut Atom, v: &mut impl Visit) {
    match atom {
        Atom::Var(var) => v.var(var),
        Atom::Fn(function) => v.function(function),
        Atom::Int(_) | Atom::Float(_) | Atom::Unit | Atom::Tag(_) => {}
    }
}

fn visit_atoms(atoms: &mut [Atom], v: &mut impl Visit) {
    for atom in atoms {
        visit_atom(atom, v);
    }
}

fn visit_ctor(ctor: &mut Ctor, v: &mut impl Visit) {
    v.layout(&mut ctor.layout);
}

fn visit_call(call: &mut Call, v: &mut impl Visit) {
    match call {
        Call::Direct(callee, args) => {
            v.function(callee);
            visit_atoms(args, v);
        }
        Call::Apply {
            callee,
            args,
            yields: _,
            prompt,
        } => {
            visit_atom(callee, v);
            visit_atoms(args, v);
            if let Some(prompt) = prompt {
                v.var(prompt);
            }
        }
        Call::Clause {
            effect: _,
            op: _,
            args,
        } => visit_atoms(args, v),
        // `par L #t(left, right)`
        Call::Par { left, right, pair } => {
            visit_ctor(pair, v);
            visit_atom(left, v);
            visit_atom(right, v);
        }
    }
}

fn visit_rhs(rhs: &mut Rhs, v: &mut impl Visit) {
    match rhs {
        Rhs::Call(call) => visit_call(call, v),
        Rhs::MakeClosure(target, args) => {
            v.function(target);
            visit_atoms(args, v);
        }
        Rhs::Evidence {
            effect: _,
            state,
            outer,
            entries,
        } => {
            visit_atom(state, v);
            visit_atom(outer, v);
            for (target, captures) in entries {
                v.function(target);
                visit_atoms(captures, v);
            }
        }
        Rhs::Extern { ext, args } => {
            v.external(ext);
            visit_atoms(args, v);
        }
        Rhs::ConstString(index) => v.string(index),
        Rhs::Con { ctor, args, reuse } => {
            visit_ctor(ctor, v);
            visit_atoms(args, v);
            if let Some(reuse) = reuse {
                v.var(&mut reuse.token);
            }
        }
        Rhs::Drop(atom) | Rhs::Box(atom) | Rhs::Unbox(atom) => visit_atom(atom, v),
        Rhs::Prim(prim, args) => {
            if let Prim::EvvMask(mask) = prim {
                v.mask(mask);
            }
            visit_atoms(args, v);
        }
    }
}

/// 文の部品は、書き手が書く順にたどる。
fn visit_stmt(kind: &mut StmtKind, v: &mut impl Visit) {
    match kind {
        StmtKind::Let { var, rhs } => {
            v.binder(var);
            visit_rhs(rhs, v);
        }
        StmtKind::LetMany { vars, call } => {
            for var in vars {
                v.binder(var);
            }
            visit_call(call, v);
        }
        // `let (fields) = unbox value L`
        StmtKind::UnboxStruct {
            value,
            ctor,
            fields,
        } => {
            for field in fields.iter_mut().flatten() {
                v.binder(field);
            }
            v.var(value);
            visit_ctor(ctor, v);
        }
        // `unpack value L #t(fields)`
        StmtKind::Unpack {
            value,
            ctor,
            fields,
        } => {
            v.var(value);
            visit_ctor(ctor, v);
            for field in fields.vars_mut() {
                v.binder(field);
            }
        }
        StmtKind::Dup(var) | StmtKind::Decref(var) | StmtKind::DropToken(var) => v.var(var),
        // `let token = release value L #t(kept)`
        StmtKind::Release {
            value,
            ctor,
            fields,
            token,
            unboxed: _,
        } => {
            if let Some(token) = token {
                v.binder(token);
            }
            v.var(value);
            visit_ctor(ctor, v);
            for field in fields.iter_mut().flatten() {
                v.var(field);
            }
        }
    }
}

fn visit_term(kind: &mut TermKind, v: &mut impl Visit) {
    match kind {
        TermKind::Return(atom) => visit_atom(atom, v),
        TermKind::ReturnMany(atoms) => visit_atoms(atoms, v),
        TermKind::TailCall(call) => visit_call(call, v),
        TermKind::Jump { target: _, args } => visit_atoms(args, v),
        TermKind::Switch {
            scrutinee,
            layout,
            cases,
            default: _,
        } => {
            visit_atom(scrutinee, v);
            if let Some(layout) = layout {
                v.layout(layout);
            }
            for case in cases {
                for pattern in &mut case.patterns {
                    match pattern {
                        CasePattern::String(index) => v.string(index),
                        CasePattern::Tag(_) | CasePattern::Int(_) => {}
                    }
                }
                for field in &mut case.fields {
                    v.binder(field);
                }
            }
        }
    }
}
