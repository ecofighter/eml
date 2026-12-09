//! 関数の出どころの点と、builderのソースの位置 (docs/spec/native.mdの「出どころの表」)。下ろしは文と終端の出どころを
//! ここに渡す。表を求めたときだけ、出どころと役割の組を点として番号を振り、その番号をbuilderのソースの位置にする。
//! 位置はCraneliftがコードのオフセットの範囲に写すだけで、コードを変えない。builderの位置を置くのはここだけである。
use std::collections::HashMap;
use std::ops::Range;

use cranelift_codegen::control::ControlPlane;
use cranelift_codegen::ir::{Function, SourceLoc};
use cranelift_codegen::isa::TargetIsa;
use cranelift_codegen::{CompiledCode, Context, MachReloc, MachSrcLoc};
use cranelift_module::Module;
use eml_extern::ExternRef;
use eml_lir::{At, Call, Prim, Rhs, Stmt, StmtKind, Term, TermKind};

use super::function::FnLower;
use super::rows::{self, Lowering};
use crate::origins::Role;

/// 関数の点。表を求めないときも、下ろしている文の出どころを持つ。失敗を上げる文の位置の行はそれの位置である。
pub(super) struct Points {
    on: bool,
    at: At,
    points: Vec<(At, Role)>,
    interned: HashMap<(At, Role), u32>,
}

impl Points {
    /// `on`は表を求めたかである。求めなければ何も確保しない。
    pub fn new(on: bool) -> Points {
        Points {
            on,
            at: At::NONE,
            points: Vec::new(),
            interned: HashMap::new(),
        }
    }

    /// 下ろしている文か終端の出どころ。
    pub fn at(&self) -> At {
        self.at
    }

    /// 番号の順の点。表を求めなければ`None`である。
    pub fn finish(self) -> Option<Vec<(At, Role)>> {
        self.on.then_some(self.points)
    }

    fn intern(&mut self, at: At, role: Role) -> u32 {
        let points = &mut self.points;
        *self.interned.entry((at, role)).or_insert_with(|| {
            points.push((at, role));
            // 既定のソースの位置`0x7fff_ffff`はどの点の番号にもならない
            u32::try_from(points.len() - 1)
                .ok()
                .filter(|&index| index < SourceLoc::default().bits())
                .expect("a function has fewer than 2^31 - 1 origin points")
        })
    }
}

impl<M: Module> FnLower<'_, '_, M> {
    /// これから下ろす文か終端の出どころ`at`と、その最初の命令の役割`role`。表を求めたときだけ点に番号を振り、
    /// builderのソースの位置にする。役割は表を求めたときだけ求めるので、求めない下ろしの費用は分岐1つである。
    pub(super) fn at(&mut self, at: At, role: impl FnOnce() -> Role) {
        self.origin.at = at;
        if self.origin.on {
            // Craneliftは位置を、関数で最初に置いた位置からの差で持ち、差が`0x7fff_ffff`になる位置を既定の位置と
            // 見分けられない。基準を点0に決めておけば、どの番号も置いた順によらずそのまま読み戻せる
            self.b.func.params.ensure_base_srcloc(SourceLoc::new(0));
            let point = self.origin.intern(at, role());
            self.b.set_srcloc(SourceLoc::new(point));
        }
    }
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
                Lowering::Inline(_) | Lowering::Atomic(_) => Role::Code,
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
    use super::same_code;

    #[test]
    fn differing_code_is_not_the_same() {
        let code = [0x90u8, 0xc3];
        assert!(same_code((&code, &[]), (&code, &[])));
        assert!(!same_code((&code, &[]), (&[0x90, 0x90], &[])));
        assert!(!same_code((&code, &[]), (&code[..1], &[])));
    }
}
