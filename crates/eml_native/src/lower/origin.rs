//! 関数の出どころの点と、builderのソースの位置 (docs/spec/native.mdの「出どころの表」)。下ろしは文と終端の出どころを
//! ここに渡し、文の中の部分の役割と、呼び出し命令の入る先もここに渡す。表を求めたときだけ、出どころ、役割、入る先の組を
//! 点として番号を振り、その番号をbuilderのソースの位置にする。位置はCraneliftがコードのオフセットの範囲に写すだけで、
//! コードを変えない。builderの位置を置くのはここだけである。
use std::ops::Range;

use cranelift_codegen::control::ControlPlane;
use cranelift_codegen::ir::{Function, Opcode, SourceLoc};
use cranelift_codegen::isa::TargetIsa;
use cranelift_codegen::{CompiledCode, Context, MachReloc, MachSrcLoc};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::Module;
use eml_extern::ExternRef;
use eml_lir::{At, Call, Prim, Rhs, Stmt, StmtKind, Term, TermKind};
use rustc_hash::FxHashMap;

use super::function::FnLower;
use super::rows::{self, Lowering};
use crate::origins::{Called, PointKey, Role};

/// 関数の点。表を求めないときも、下ろしている文の出どころを持つ。失敗を上げる文の位置の行はそれの位置である。
pub(super) struct Points {
    on: bool,
    at: At,
    /// 今の部分の役割と、builderに置いた今の点。表を求めたときだけ意味を持つ。
    role: Role,
    current: u32,
    points: Vec<PointKey>,
    /// 番号の引き表。鍵は関数の中の点で、外から来る値でないので、衝突への備えのないFxHashで足りる。SipHashは点を1つ数えるたびに
    /// 呼ばれ、`--prof`のロードの費用の大半だった。
    interned: FxHashMap<PointKey, u32>,
}

impl Points {
    /// `on`は表を求めたかである。求めなければ何も確保しない。
    pub fn new(on: bool) -> Points {
        Points {
            on,
            at: At::NONE,
            role: Role::Code,
            current: 0,
            points: Vec::new(),
            interned: FxHashMap::default(),
        }
    }

    /// 下ろしている文か終端の出どころ。
    pub fn at(&self) -> At {
        self.at
    }

    /// 番号の順の点。表を求めなければ`None`である。
    pub fn finish(self) -> Option<Vec<PointKey>> {
        self.on.then_some(self.points)
    }

    /// 今の出どころを役割`role`の点にし、builderの位置に置く。表を求めたときだけ呼ぶ。
    fn enter(&mut self, b: &mut FunctionBuilder, role: Role) {
        self.role = role;
        self.current = self.intern(self.at, role, None);
        place(b, self.current);
    }

    /// これから出す呼び出し命令1つの点を、今の出どころ、役割`role`、入る先`callee`にする。builderを通さずに部分を出す
    /// 関数 (`rc::counted`) も使えるように、builderを横に受け取る。呼び出しの後で`after_call`を呼ぶ。
    pub fn calling(
        &mut self,
        b: &mut FunctionBuilder,
        role: Role,
        callee: impl FnOnce() -> Called,
    ) {
        if self.on {
            let point = self.intern(self.at, role, Some(callee()));
            place(b, point);
        }
    }

    /// 呼び出しの前の点に戻す。呼び出しの間にブロックを変えても、位置はbuilderが持つので、今のブロックの続きに効く。
    pub fn after_call(&mut self, b: &mut FunctionBuilder) {
        if self.on {
            place(b, self.current);
        }
    }

    /// 今の部分の役割。
    pub fn role(&self) -> Role {
        self.role
    }

    fn intern(&mut self, at: At, role: Role, callee: Option<Called>) -> u32 {
        let key = (at, role, callee);
        if let Some(&index) = self.interned.get(&key) {
            return index;
        }
        // 既定のソースの位置`0x7fff_ffff`はどの点の番号にもならない
        let index = u32::try_from(self.points.len())
            .ok()
            .filter(|&index| index < SourceLoc::default().bits())
            .expect("a function has fewer than 2^31 - 1 origin points");
        self.points.push(key.clone());
        self.interned.insert(key, index);
        index
    }
}

/// 点`point`をbuilderのソースの位置にする。Craneliftは位置を、関数で最初に置いた位置からの差で持ち、差が`0x7fff_ffff`に
/// なる位置を既定の位置と見分けられない。基準を点0に決めておけば、どの番号も置いた順によらずそのまま読み戻せる。
fn place(b: &mut FunctionBuilder, point: u32) {
    b.func.params.ensure_base_srcloc(SourceLoc::new(0));
    b.set_srcloc(SourceLoc::new(point));
}

impl<M: Module> FnLower<'_, '_, M> {
    /// これから下ろす文か終端の出どころ`at`と、その最初の命令の役割`role`。表を求めたときだけ点に番号を振り、
    /// builderのソースの位置にする。役割は表を求めたときだけ求めるので、求めない下ろしの費用は分岐1つである。
    pub(super) fn at(&mut self, at: At, role: impl FnOnce() -> Role) {
        self.origin.at = at;
        if self.origin.on {
            self.origin.enter(&mut self.b, role());
        }
    }

    /// 文の中の部分の役割を`role`にし、前の役割を返す。出どころは変わらない。部分を出し終えた呼び手は、返った役割を
    /// 渡して戻す。表を求めなければ何もせず、`role`をそのまま返す。
    pub(super) fn role(&mut self, role: Role) -> Role {
        if !self.origin.on {
            return role;
        }
        let previous = self.origin.role;
        self.origin.enter(&mut self.b, role);
        previous
    }

    /// `emit`が出す呼び出し命令1つを、今の役割と入る先`callee`の点に置き、その後で前の点に戻す。`emit`はブロックを
    /// 変えてもよい。表を求めなければ`callee`を求めない。
    pub(super) fn calling<R>(
        &mut self,
        callee: impl FnOnce() -> Called,
        emit: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let role = self.origin.role;
        self.origin.calling(&mut self.b, role, callee);
        let result = emit(self);
        self.origin.after_call(&mut self.b);
        result
    }

    /// `emit`が出す部分を役割`role`にし、その後で前の役割に戻す。
    pub(super) fn in_role<R>(&mut self, role: Role, emit: impl FnOnce(&mut Self) -> R) -> R {
        let previous = self.role(role);
        let result = emit(self);
        self.role(previous);
        result
    }
}

/// コンパイルした関数`func`の呼び出しの命令 (`call`、`call_indirect`、`return_call`、`return_call_indirect`) が、
/// Craneliftが記録した呼び出しの地点の数`sites`と同じだけあるか。地点が欠けると、戻りアドレスの確かめは欠けた
/// 呼び出しを見ない。debugビルドで表を作る読み込みだけが呼ぶ (docs/spec/native.mdの「出どころの表」)。
pub(super) fn every_call_is_recorded(func: &Function, sites: usize) -> bool {
    let calls = func
        .layout
        .blocks()
        .flat_map(|block| func.layout.block_insts(block))
        .filter(|&inst| {
            matches!(
                func.dfg.insts[inst].opcode(),
                Opcode::Call
                    | Opcode::CallIndirect
                    | Opcode::ReturnCall
                    | Opcode::ReturnCallIndirect
            )
        })
        .count();
    calls == sites
}

/// 戻りアドレス`returns` (コードのオフセット) のどれもが、その1つ前のバイトで、役割が`Call`か入る先のある点の行に
/// あるか。行はオフセットの昇順で重ならない。debugビルドで表を作る読み込みだけが呼ぶ (docs/spec/native.mdの
/// 「出どころの表」)。
pub(super) fn calls_resolve(
    returns: impl IntoIterator<Item = u32>,
    rows: &[(Range<u32>, u32)],
    points: &[PointKey],
) -> bool {
    returns.into_iter().all(|ret| {
        let Some(offset) = ret.checked_sub(1) else {
            return false;
        };
        let index = rows.partition_point(|(range, _)| range.end <= offset);
        match rows.get(index) {
            Some((range, point)) if range.contains(&offset) => matches!(
                points.get(*point as usize),
                Some((_, Role::Call, _) | (_, _, Some(_)))
            ),
            _ => false,
        }
    })
}

/// 文の最初の命令の役割。文の種類が名指す命令の役割である。
pub(super) fn stmt_role(stmt: &Stmt) -> Role {
    match &stmt.kind {
        StmtKind::Let { rhs, .. } => match rhs {
            Rhs::Call(_) => Role::Call,
            Rhs::Extern {
                ext: ExternRef::Std(ext),
                ..
            } => match rows::lowering(*ext) {
                Lowering::Inline(_)
                | Lowering::Atomic(_)
                | Lowering::Guarded(_)
                | Lowering::Cell(_) => Role::Code,
                Lowering::Called | Lowering::Par => Role::Call,
            },
            Rhs::Extern { .. } => Role::Call,
            Rhs::MakeClosure(..) | Rhs::Con { .. } | Rhs::Evidence { .. } => Role::Alloc,
            Rhs::ConstString(_) | Rhs::Prim(Prim::EmptyMutArray, _) => Role::Code,
            Rhs::Drop(_) => Role::Rc,
            Rhs::Box(_) | Rhs::Unbox(_) => Role::Box,
            Rhs::Prim(
                Prim::Yielding
                | Prim::YieldStatus
                | Prim::YieldTo
                | Prim::YieldAbort
                | Prim::YieldContTake
                | Prim::YieldContSet
                | Prim::YieldFinish,
                _,
            ) => Role::Yield,
            Rhs::Prim(..) => Role::Ev,
        },
        StmtKind::LetMany { .. } => Role::Call,
        StmtKind::Unpack { .. } => Role::Code,
        StmtKind::UnboxStruct { .. } => Role::Box,
        StmtKind::Dup(_)
        | StmtKind::Decref(_)
        | StmtKind::Release { .. }
        | StmtKind::DropToken(_) => Role::Rc,
    }
}

/// 終端の最初の命令の役割。
pub(super) fn term_role(term: &Term) -> Role {
    match &term.kind {
        TermKind::TailCall(
            Call::Direct(..) | Call::Apply { .. } | Call::Clause { .. } | Call::Par { .. },
        ) => Role::Call,
        TermKind::Return(_)
        | TermKind::ReturnMany(_)
        | TermKind::Jump { .. }
        | TermKind::Switch { .. } => Role::Code,
    }
}

/// コンパイルしたコードのソースの位置から作る行。既定の位置と空の範囲は行にせず、隣り合う同じ点の範囲は1つにする。
pub(super) fn rows(srclocs: &[MachSrcLoc]) -> Vec<(Range<u32>, u32)> {
    let mut rows: Vec<(Range<u32>, u32)> = Vec::new();
    for srcloc in srclocs {
        if srcloc.start >= srcloc.end || !srcloc.loc.is_abs() {
            continue;
        }
        let loc = srcloc.loc.as_abs();
        if loc.is_default() {
            continue;
        }
        match rows.last_mut() {
            Some((range, point)) if *point == loc.bits() && range.end == srcloc.start => {
                range.end = srcloc.end;
            }
            _ => rows.push((srcloc.start..srcloc.end, loc.bits())),
        }
    }
    rows
}

/// `bare`は、`compiled`にしたCLIFの関数のソースの位置を消した写しである。それをもう一度コンパイルし、コードのバイトと
/// 再配置が`compiled`と同じかを返す。debugビルドで表を作る読み込みだけが呼ぶ (docs/spec/native.mdの「出どころの表」)。
pub(super) fn same_code_without_origins(
    isa: &dyn TargetIsa,
    bare: Function,
    compiled: &CompiledCode,
) -> bool {
    let mut ctx = Context::for_function(bare);
    match ctx.compile(isa, &mut ControlPlane::default()) {
        Ok(without) => same_code(
            (compiled.code_buffer(), compiled.buffer.relocs()),
            (without.code_buffer(), without.buffer.relocs()),
        ),
        Err(_) => false,
    }
}

/// 2つのコンパイルの結果の、コードのバイトと再配置が同じか。
fn same_code(with: (&[u8], &[MachReloc]), without: (&[u8], &[MachReloc])) -> bool {
    with == without
}

/// `func`の、ソースの位置を消した写し。
pub(super) fn without_origins(func: &Function) -> Function {
    let mut bare = func.clone();
    bare.srclocs.clear();
    bare
}

#[cfg(test)]
mod tests {
    use cranelift_codegen::cursor::{Cursor, FuncCursor};
    use cranelift_codegen::ir::{
        AbiParam, ExtFuncData, ExternalName, Function, InstBuilder, Signature, UserFuncName, types,
    };
    use cranelift_codegen::isa::CallConv;
    use eml_lir::At;

    use super::{calls_resolve, every_call_is_recorded, same_code};
    use crate::origins::{Called, Role};

    #[test]
    fn differing_code_is_not_the_same() {
        let code = [0x90u8, 0xc3];
        assert!(same_code((&code, &[]), (&code, &[])));
        assert!(!same_code((&code, &[]), (&[0x90, 0x90], &[])));
        assert!(!same_code((&code, &[]), (&code[..1], &[])));
    }

    #[test]
    fn a_call_site_under_a_code_point_is_refused() {
        let points = [
            (At::NONE, Role::Code, None),
            (At::NONE, Role::Call, None),
            (
                At::NONE,
                Role::Alloc,
                Some(Called::Entry("eml_rt_alloc_data".into())),
            ),
        ];
        let rows = [(0..4, 0), (4..9, 1), (9..12, 2), (12..16, 0)];
        assert!(calls_resolve([9, 12], &rows, &points));
        assert!(!calls_resolve([13], &rows, &points));
        assert!(!calls_resolve([5, 3], &rows, &points));
        // 行のない所と、オフセット0の戻りアドレス
        assert!(!calls_resolve([17], &rows, &points));
        assert!(!calls_resolve([0], &rows, &points));
    }

    #[test]
    fn a_missing_call_site_is_refused() {
        let mut sig = Signature::new(CallConv::SystemV);
        sig.returns.push(AbiParam::new(types::I64));
        let mut func = Function::with_name_signature(UserFuncName::default(), sig.clone());
        let signature = func.import_signature(sig);
        let callee = func.import_function(ExtFuncData {
            name: ExternalName::testcase("g"),
            signature,
            colocated: true,
            patchable: false,
        });
        let block = func.dfg.make_block();
        let mut cursor = FuncCursor::new(&mut func);
        cursor.insert_block(block);
        let call = cursor.ins().call(callee, &[]);
        let result = cursor.func.dfg.inst_results(call)[0];
        cursor.ins().return_(&[result]);
        assert!(every_call_is_recorded(&func, 1));
        assert!(!every_call_is_recorded(&func, 0));
        assert!(!every_call_is_recorded(&func, 2));
    }
}
