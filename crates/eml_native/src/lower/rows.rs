//! ネイティブのコードが下ろすstdの行と、その下ろし方 (docs/spec/native.mdの「行の下ろし方」)。`Par`の行はexternの文に
//! ならず、`Call::Par`として下ろす (docs/spec/native.mdの「`par`」)。

use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{Block, InstBuilder, Value, types};
use cranelift_module::Module;
use eml_extern::{Extern, OpRet};
use eml_lir::{Atom, BlockId, Repr, VarId};

use super::function::FnLower;
use super::unwind::{After, Point, placeholder};
use crate::mem;
pub use crate::mem::Body;
use crate::origins::Role;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inline {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Neg,
    Cmp(IntCC),
    Compare,
    Move,
    FAdd,
    FSub,
    FMul,
    FDiv,
    FNeg,
    FCmp(FloatCC),
    BoolEq,
    BoolNe,
}

/// アトミックな命令に下ろす`std.Atomic`の行。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Atomic {
    Add,
    Load,
    Store,
}

/// 速いコードが`std.Arena.Ref`の番地を通してslotをインラインで読み書きする行。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    Get,
    Set,
    Swap,
}

/// 速いコードが見張りとインラインの速い道と遅い道のエントリの呼び出しに下ろす行の形 (docs/spec/native.mdの「行の下ろし方」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guarded {
    /// 中身の長さか数の語を読む。見張りも遅い道もない。
    Length(Body),
    /// `String`か`Bytes`の`i`番目のバイトを読む。
    Byte,
    /// `String`の`i`番目のバイトがASCIIなら、それが文字である。
    Char,
    /// 添字が`0`以上で長さ未満であることを確かめる。物体を読まない。
    Index,
    /// 配列の`i`番目の要素を読む。
    Get(Elem),
    /// ただ1つの局所の参照で持つ配列の`i`番目の要素を、その場で書き換える。
    Set(Elem),
}

/// 配列の要素の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Elem {
    /// 生の`Int`の要素 (`UnboxedArray`、`MutUnboxedArray`)。
    Int,
    /// 生の`Float`の要素 (`UnboxedArray`、`MutUnboxedArray`)。
    Float,
    /// 箱の要素 (`Array`、`MutArray`)。
    Boxed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lowering {
    Inline(Inline),
    Called,
    /// 速いコードではアトミックな命令1つ、検査モードのコードではエントリの呼び出し1つである。
    Atomic(Atomic),
    /// 速いコードでは見張りとインラインの速い道で、見張りが外れれば行のエントリを呼ぶ。検査モードのコードではエントリの
    /// 呼び出し1つである。
    Guarded(Guarded),
    /// 速いコードではslotのインラインの読み書きで、エントリを呼ばない。検査モードのコードではエントリの呼び出し1つである。
    Cell(Cell),
    /// externの文にならない`Par`の行。
    Par,
}

/// CLIFの演算に下ろす行。算術と比較の行から`FloatMod`を除いたものである。Craneliftの`LibCall`には
/// `fmod`がないので、`FloatMod`は呼ぶ行にする。
pub const INLINE: &[(Extern, Inline)] = &[
    (Extern::IntAdd, Inline::Add),
    (Extern::IntSub, Inline::Sub),
    (Extern::IntMul, Inline::Mul),
    (Extern::IntDiv, Inline::Div),
    (Extern::ByteDiv, Inline::Div),
    (Extern::IntMod, Inline::Rem),
    (Extern::ByteMod, Inline::Rem),
    (Extern::IntNeg, Inline::Neg),
    (Extern::IntEq, Inline::Cmp(IntCC::Equal)),
    (Extern::IntNe, Inline::Cmp(IntCC::NotEqual)),
    (Extern::IntLt, Inline::Cmp(IntCC::SignedLessThan)),
    (Extern::IntLe, Inline::Cmp(IntCC::SignedLessThanOrEqual)),
    (Extern::IntGt, Inline::Cmp(IntCC::SignedGreaterThan)),
    (Extern::IntGe, Inline::Cmp(IntCC::SignedGreaterThanOrEqual)),
    (Extern::CharEq, Inline::Cmp(IntCC::Equal)),
    (Extern::CharNe, Inline::Cmp(IntCC::NotEqual)),
    (Extern::CharLt, Inline::Cmp(IntCC::SignedLessThan)),
    (Extern::CharLe, Inline::Cmp(IntCC::SignedLessThanOrEqual)),
    (Extern::CharGt, Inline::Cmp(IntCC::SignedGreaterThan)),
    (Extern::CharGe, Inline::Cmp(IntCC::SignedGreaterThanOrEqual)),
    (Extern::ByteEq, Inline::Cmp(IntCC::Equal)),
    (Extern::ByteNe, Inline::Cmp(IntCC::NotEqual)),
    (Extern::ByteLt, Inline::Cmp(IntCC::SignedLessThan)),
    (Extern::ByteLe, Inline::Cmp(IntCC::SignedLessThanOrEqual)),
    (Extern::ByteGt, Inline::Cmp(IntCC::SignedGreaterThan)),
    (Extern::ByteGe, Inline::Cmp(IntCC::SignedGreaterThanOrEqual)),
    (Extern::IntCompare, Inline::Compare),
    (Extern::CharCompare, Inline::Compare),
    (Extern::ByteCompare, Inline::Compare),
    (Extern::CharToInt, Inline::Move),
    (Extern::ByteToInt, Inline::Move),
    (Extern::CharOfByte, Inline::Move),
    (Extern::ChanToCell, Inline::Move),
    (Extern::AsyncJobCell, Inline::Move),
    // 順序だけを決める行で、語はそのままである
    (Extern::HeapArenaAfter, Inline::Move),
    (Extern::FloatAdd, Inline::FAdd),
    (Extern::FloatSub, Inline::FSub),
    (Extern::FloatMul, Inline::FMul),
    (Extern::FloatDiv, Inline::FDiv),
    (Extern::FloatNeg, Inline::FNeg),
    (Extern::FloatEq, Inline::FCmp(FloatCC::Equal)),
    (Extern::FloatNe, Inline::FCmp(FloatCC::NotEqual)),
    (Extern::FloatLt, Inline::FCmp(FloatCC::LessThan)),
    (Extern::FloatLe, Inline::FCmp(FloatCC::LessThanOrEqual)),
    (Extern::FloatGt, Inline::FCmp(FloatCC::GreaterThan)),
    (Extern::FloatGe, Inline::FCmp(FloatCC::GreaterThanOrEqual)),
    (Extern::BoolEq, Inline::BoolEq),
    (Extern::BoolNe, Inline::BoolNe),
    // `Ref`の2つの番地を比べる。記憶は読まない
    (Extern::HeapRefEq, Inline::Cmp(IntCC::Equal)),
];

/// 速いコードがアトミックな命令に下ろす行。語は`Counter`の欄の番地で、どれも`TypeRow.address`の`used_by`の行である
/// (docs/spec/native.mdの「行の下ろし方」)。
pub const ATOMIC: &[(Extern, Atomic)] = &[
    (Extern::AtomicAdd, Atomic::Add),
    (Extern::AtomicLoad, Atomic::Load),
    (Extern::AtomicStore, Atomic::Store),
];

/// 速いコードがslotのインラインの読み書きに下ろす行。語は`Ref`のslotの番地で、どれも`TypeRow.address`の`used_by`の
/// 行である (docs/spec/native.mdの「行の下ろし方」)。
pub const CELL: &[(Extern, Cell)] = &[
    (Extern::HeapGet, Cell::Get),
    (Extern::HeapSet, Cell::Set),
    (Extern::HeapSwap, Cell::Swap),
];

/// 速いコードが見張りとインラインの速い道に下ろす行。どの行も、見張りが外れたときと検査モードのコードでは、エントリを呼ぶ。
pub const GUARDED: &[(Extern, Guarded)] = &[
    (Extern::StrByteLength, Guarded::Length(Body::Text)),
    (Extern::BytesLength, Guarded::Length(Body::Text)),
    (Extern::ShowBytesLength, Guarded::Length(Body::Text)),
    (Extern::ArrayLength, Guarded::Length(Body::Array)),
    (Extern::MutArrayLength, Guarded::Length(Body::Array)),
    (Extern::UnboxedArrayLength, Guarded::Length(Body::Unboxed)),
    (
        Extern::MutUnboxedArrayLength,
        Guarded::Length(Body::Unboxed),
    ),
    (Extern::StrByteAt, Guarded::Byte),
    (Extern::BytesGet, Guarded::Byte),
    (Extern::ShowBytesGet, Guarded::Byte),
    (Extern::StrCharAt, Guarded::Char),
    (Extern::CheckIndex, Guarded::Index),
    (Extern::UnboxedArrayGetInt, Guarded::Get(Elem::Int)),
    (Extern::MutUnboxedArrayReadInt, Guarded::Get(Elem::Int)),
    (Extern::UnboxedArrayGetFloat, Guarded::Get(Elem::Float)),
    (Extern::MutUnboxedArrayReadFloat, Guarded::Get(Elem::Float)),
    (Extern::ArrayGet, Guarded::Get(Elem::Boxed)),
    (Extern::MutArrayRead, Guarded::Get(Elem::Boxed)),
    (Extern::UnboxedArraySetInt, Guarded::Set(Elem::Int)),
    (Extern::MutUnboxedArrayWriteInt, Guarded::Set(Elem::Int)),
    (Extern::UnboxedArraySetFloat, Guarded::Set(Elem::Float)),
    (Extern::MutUnboxedArrayWriteFloat, Guarded::Set(Elem::Float)),
    (Extern::ArraySet, Guarded::Set(Elem::Boxed)),
    (Extern::MutArrayWrite, Guarded::Set(Elem::Boxed)),
];

/// `INLINE`の行はCLIFの演算に、`ATOMIC`の行はアトミックな命令に、`GUARDED`の行は見張りと速い道に、`CELL`の行は
/// slotの読み書きに下ろし、`Par`の行は`Par`である。ほかのどの行も、エントリ`eml_x_<Variant>`の呼び出しに下ろす。どの行も`Par`のほかはエントリを1つだけ持つ (docs/spec/native.mdの
/// 「行の下ろし方」)。
pub fn lowering(ext: Extern) -> Lowering {
    if let Some(&(_, inline)) = INLINE.iter().find(|(row, _)| *row == ext) {
        Lowering::Inline(inline)
    } else if let Some(&(_, atomic)) = ATOMIC.iter().find(|(row, _)| *row == ext) {
        Lowering::Atomic(atomic)
    } else if let Some(&(_, guarded)) = GUARDED.iter().find(|(row, _)| *row == ext) {
        Lowering::Guarded(guarded)
    } else if let Some(&(_, cell)) = CELL.iter().find(|(row, _)| *row == ext) {
        Lowering::Cell(cell)
    } else if ext == Extern::Par {
        Lowering::Par
    } else {
        Lowering::Called
    }
}

impl<M: Module> FnLower<'_, '_, M> {
    /// 呼ぶ行`ext`の文`let var = extern ext(args)`。引数を行の引数のReprで作り、`eml_x_<Variant>`を呼ぶ。`faults`の
    /// 行は呼び出しの後でfaultの語を確かめ、戻らない行は無条件に後始末へ進む (docs/spec/native.md の「externの失敗」)。
    pub(super) fn called_row(
        &mut self,
        block: BlockId,
        position: usize,
        var: VarId,
        ext: Extern,
        args: &[Atom],
    ) {
        let row = ext.row();
        let values: Vec<Value> = args
            .iter()
            .zip(row.params)
            .map(|(&arg, &repr)| self.atom(arg, repr))
            .collect();
        match row.ret {
            OpRet::Repr(_) => {
                let result = self.row_entry(block, position, ext, &values);
                self.bind(var, result);
            }
            OpRet::Never => {
                self.call_entry(&format!("eml_x_{ext:?}"), &values);
                // `exit`は中断を始めるだけで失敗を置かない。ほかの戻らない行は置いた失敗を上げる
                let raise = match ext {
                    Extern::Exit => None,
                    _ => Some((self.site(), row.purity)),
                };
                let point = self.point(block, position);
                self.after_unwind_point(&Point::from(point), After::Never { raise });
                let value = placeholder(&mut self.b, self.function.repr(var));
                self.bind(var, value);
            }
        }
    }

    /// 結果を持つ行`ext`のエントリを`values`で呼び、結果を返す。`faults`の行は、呼び出しの後でfaultの語を確かめる。
    /// builderは熱い続きに残る。呼ぶ行と、ガードした行の遅い道が使う (docs/spec/native.mdの「externの失敗」)。
    pub(super) fn row_entry(
        &mut self,
        block: BlockId,
        position: usize,
        ext: Extern,
        values: &[Value],
    ) -> Value {
        let row = ext.row();
        let result = self
            .call_entry(&format!("eml_x_{ext:?}"), values)
            .expect("a row with a result returns a word");
        if row.faults {
            let site = self.site();
            let point = self.point(block, position);
            let after = After::Faults {
                site,
                purity: row.purity,
            };
            self.after_unwind_point(&Point::from(point), after);
        }
        result
    }
}

impl<M: Module> FnLower<'_, '_, M> {
    /// `ATOMIC`の行`ext`の文`let var = extern ext(args)`。速いコードは語を確かめずに番地として使い、呼び出しも巻き戻しの
    /// 地点も持たない。語が`new`の作った欄を指すことは、verifierとstdの型が守る (docs/spec/lir.mdの「実行の前提」)。
    /// 検査モードのコードは、ほかの呼ぶ行と同じくエントリを呼び、エントリが語を表で探す。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn atomic_row(
        &mut self,
        block: BlockId,
        position: usize,
        var: VarId,
        ext: Extern,
        atomic: Atomic,
        args: &[Atom],
    ) {
        if self.imports.checked {
            self.called_row(block, position, var, ext, args);
            return;
        }
        let row = ext.row();
        let values: Vec<Value> = args
            .iter()
            .zip(row.params)
            .map(|(&arg, &repr)| self.atom(arg, repr))
            .collect();
        let value = match (atomic, &values[..]) {
            (Atomic::Add, &[n, counter]) => mem::counter_add(&mut self.b, counter, n),
            (Atomic::Load, &[counter]) => mem::counter_load(&mut self.b, counter),
            (Atomic::Store, &[n, counter]) => {
                mem::counter_store(&mut self.b, counter, n);
                self.b.ins().iconst(types::I64, mem::UNIT)
            }
            _ => unreachable!("`{ext:?}` has a row of another arity"),
        };
        self.bind(var, value);
    }
}

impl<M: Module> FnLower<'_, '_, M> {
    /// `CELL`の行`ext`の文`let var = extern ext(args)`。速いコードは語を確かめずにslotの番地として読み書きし、エントリを
    /// 呼ばず、巻き戻しの地点も持たない。slotが生きていて、それを今のworkerだけが触ることは、型の規則が守る
    /// (docs/spec/object-model.mdの「`unsafe` の核」のT19)。`get`のロードから`dup`の終わりまでの呼び出しは`dup`の遅い道
    /// だけで、それはemlのコードを走らせず、slotに書かない。検査モードのコードはエントリを呼び、エントリが番地を確かめる
    /// (docs/spec/object-model.mdの「領域とchunk」)。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn cell_row(
        &mut self,
        block: BlockId,
        position: usize,
        var: VarId,
        ext: Extern,
        cell: Cell,
        args: &[Atom],
    ) {
        if self.imports.checked {
            self.called_row(block, position, var, ext, args);
            return;
        }
        let row = ext.row();
        let values: Vec<Value> = args
            .iter()
            .zip(row.params)
            .map(|(&arg, &repr)| self.atom(arg, repr))
            .collect();
        let value = match (cell, &values[..]) {
            (Cell::Get, &[slot]) => {
                // 行は持つ値を返し、slotも自分の参照を持ち続ける
                let v = mem::slot_load(&mut self.b, slot);
                self.in_role(Role::Rc, |fx| fx.dup(v, Repr::TObj));
                v
            }
            (Cell::Set | Cell::Swap, &[slot, x]) => {
                // `x`の参照をslotに移す。`set`は上書きした値の参照を手放し、`swap`はそれを数えずに呼び手に移す。
                // エントリと同じ順である
                let old = mem::slot_load(&mut self.b, slot);
                mem::slot_store(&mut self.b, slot, x);
                if cell == Cell::Set {
                    self.in_role(Role::Rc, |fx| fx.decref(old, Repr::TObj));
                    self.b.ins().iconst(types::I64, mem::UNIT)
                } else {
                    old
                }
            }
            _ => unreachable!("`{ext:?}` has a row of another arity"),
        };
        self.bind(var, value);
    }
}

impl<M: Module> FnLower<'_, '_, M> {
    /// インラインの行`ext`の文`let var = extern ext(args)`。結果は行の本体が呼ぶ`eml_heap::externs`の関数の結果と
    /// ビット単位で等しい。失敗する行は、失敗の条件で冷たい`arith`のブロックへ分岐する (docs/spec/native.mdの
    /// 「行の下ろし方」)。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn inline_row(
        &mut self,
        block: BlockId,
        position: usize,
        var: VarId,
        ext: Extern,
        inline: Inline,
        args: &[Atom],
    ) {
        let row = ext.row();
        let values: Vec<Value> = args
            .iter()
            .zip(row.params)
            .map(|(&arg, &repr)| self.atom(arg, repr))
            .collect();
        let value = match (inline, &values[..]) {
            (Inline::Add | Inline::Sub | Inline::Mul, &[a, b]) => {
                let (r, overflowed) = match inline {
                    Inline::Add => self.b.ins().sadd_overflow(a, b),
                    Inline::Sub => self.b.ins().ssub_overflow(a, b),
                    _ => self.b.ins().smul_overflow(a, b),
                };
                let overflow = self.cold_block();
                let hot = self.branch_out(overflowed, overflow);
                self.arith_point(block, position, overflow, None, hot);
                r
            }
            (Inline::Div | Inline::Rem, &[a, b]) => {
                // `sdiv`と`srem`は0で割るとtrapし、`sdiv`は`MIN / -1`でもtrapするので、先に分岐する。`srem`は
                // `MIN % -1`を0にするが、`eml_heap::externs`の関数はそれを桁あふれにする
                let zero = self.b.ins().iconst(types::I64, 0);
                let by_zero = self.b.ins().icmp(IntCC::Equal, b, zero);
                let zero_block = self.cold_block();
                let next = self.branch_out(by_zero, zero_block);
                self.b.switch_to_block(next);
                let min = self.b.ins().iconst(types::I64, i64::MIN);
                let minus_one = self.b.ins().iconst(types::I64, -1);
                let a_min = self.b.ins().icmp(IntCC::Equal, a, min);
                let b_minus_one = self.b.ins().icmp(IntCC::Equal, b, minus_one);
                let overflowed = self.b.ins().band(a_min, b_minus_one);
                let overflow = self.cold_block();
                let hot = self.branch_out(overflowed, overflow);
                self.arith_point(block, position, overflow, Some(zero_block), hot);
                match inline {
                    Inline::Div => self.b.ins().sdiv(a, b),
                    _ => self.b.ins().srem(a, b),
                }
            }
            (Inline::Neg, &[a]) => {
                let min = self.b.ins().iconst(types::I64, i64::MIN);
                let overflowed = self.b.ins().icmp(IntCC::Equal, a, min);
                let overflow = self.cold_block();
                let hot = self.branch_out(overflowed, overflow);
                self.arith_point(block, position, overflow, None, hot);
                self.b.ins().ineg(a)
            }
            (Inline::Cmp(cc), &[a, b]) => {
                let r = self.b.ins().icmp(cc, a, b);
                self.b.ins().uextend(types::I64, r)
            }
            (Inline::Compare, &[a, b]) => {
                // `LT`、`EQ`、`GT`は0、1、2なので、`(a > b) + (a >= b)`がそのタグである
                let gt = self.b.ins().icmp(IntCC::SignedGreaterThan, a, b);
                let ge = self.b.ins().icmp(IntCC::SignedGreaterThanOrEqual, a, b);
                let gt = self.b.ins().uextend(types::I64, gt);
                let ge = self.b.ins().uextend(types::I64, ge);
                self.b.ins().iadd(gt, ge)
            }
            (Inline::Move, &[a]) => a,
            (Inline::FAdd | Inline::FSub | Inline::FMul | Inline::FDiv, &[a, b]) => {
                let r = match inline {
                    Inline::FAdd => self.b.ins().fadd(a, b),
                    Inline::FSub => self.b.ins().fsub(a, b),
                    Inline::FMul => self.b.ins().fmul(a, b),
                    _ => self.b.ins().fdiv(a, b),
                };
                self.canonical_nan(r)
            }
            (Inline::FNeg, &[a]) => {
                let r = self.b.ins().fneg(a);
                self.canonical_nan(r)
            }
            (Inline::FCmp(cc), &[a, b]) => {
                let r = self.b.ins().fcmp(cc, a, b);
                self.b.ins().uextend(types::I64, r)
            }
            (Inline::BoolEq | Inline::BoolNe, &[a, b]) => {
                let cc = match inline {
                    Inline::BoolEq => IntCC::Equal,
                    _ => IntCC::NotEqual,
                };
                let r = self.b.ins().icmp(cc, a, b);
                self.b.ins().uextend(types::I64, r)
            }
            _ => unreachable!("`{ext:?}` has a row of another arity"),
        };
        self.bind(var, value);
    }

    /// `condition`が真なら`exit`へ、偽なら新しいブロックへ分岐し、その新しいブロックを返す。
    fn branch_out(&mut self, condition: Value, exit: Block) -> Block {
        let next = self.b.create_block();
        self.b.ins().brif(condition, exit, &[], next, &[]);
        next
    }

    /// 失敗するインラインの行の巻き戻しの地点。今のブロックは`hot`への分岐で終わっている。
    fn arith_point(
        &mut self,
        block: BlockId,
        position: usize,
        overflow: Block,
        zero: Option<Block>,
        hot: Block,
    ) {
        let site = self.site();
        let point = self.point(block, position);
        self.after_unwind_point(
            &Point::from(point),
            After::Arith {
                site,
                overflow,
                zero,
                hot,
            },
        );
    }

    /// NaNを正のquiet NaN (`f64::NAN`) にそろえる。`eml_heap::externs`の`canonical_nan`と同じく、どの対象でも結果の
    /// ビットが決まる。
    fn canonical_nan(&mut self, r: Value) -> Value {
        let nan = self.b.ins().fcmp(FloatCC::Unordered, r, r);
        let canonical = self.b.ins().f64const(f64::NAN);
        self.b.ins().select(nan, canonical, r)
    }
}
