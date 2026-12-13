//! ガードした行の下ろし方 (docs/spec/native.mdの「行の下ろし方」)。速いコードは見張りとインラインの速い道で行の結果を
//! 作り、見張りが外れたときだけ行のエントリを呼ぶ。エントリの結果は、ブロックの引数で速い道の結果と合流する。見張りは
//! 十分であればよく、外れた値の扱い (失敗も含む) はどれもエントリが決める。検査モードのコードは、呼ぶ行と同じに
//! エントリを呼ぶ (docs/spec/native.mdの「検査モード」)。
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{Block, InstBuilder, Value, types};
use cranelift_module::Module;
use eml_extern::{Extern, OpRet};
use eml_lir::{Atom, BlockId, Repr, VarId};

use super::function::FnLower;
use super::rows::Guarded;
use crate::mem::{self, Body};
use crate::origins::Role;

impl<M: Module> FnLower<'_, '_, M> {
    /// ガードした行`ext`の文`let var = extern ext(args)`。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn guarded_row(
        &mut self,
        block: BlockId,
        position: usize,
        var: VarId,
        ext: Extern,
        guarded: Guarded,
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
        // 行は型の合う物体を受け取るので (docs/spec/lir.mdの「実行の前提」)、長さの語を読むのに見張りは要らない。
        // ブロックも巻き戻しの地点も持たない
        let (i, s) = match (guarded, &values[..]) {
            (Guarded::Length(body), &[obj]) => {
                let length = mem::length(&mut self.b, obj, body);
                self.bind(var, length);
                return;
            }
            (Guarded::Byte, &[i, s]) => (i, s),
            _ => unreachable!("`{ext:?}` has a row of another arity"),
        };
        let slow = self.cold_block();
        let join = self.b.create_block();
        let ty = match row.ret {
            OpRet::Repr(Repr::Float) => types::F64,
            _ => types::I64,
        };
        let joined = self.b.append_block_param(join, ty);
        // 負の`i`は符号なしで長さ以上になるので、比較1回で範囲の外を見分ける
        let length = mem::length(&mut self.b, s, Body::Text);
        let outside = self
            .b
            .ins()
            .icmp(IntCC::UnsignedGreaterThanOrEqual, i, length);
        self.guard(outside, slow);
        let fast = mem::load_byte(&mut self.b, s, i);
        self.b.ins().jump(join, &[fast.into()]);
        self.b.switch_to_block(slow);
        let result = self.in_role(Role::Call, |fx| fx.row_entry(block, position, ext, &values));
        if row.faults {
            // `row_entry`はfaultの語を確かめた後の熱い続きにbuilderを置く。ここではそれも遅い道の一部である
            let back = self.b.current_block().expect("the builder is in a block");
            self.b.set_cold_block(back);
        }
        self.b.ins().jump(join, &[result.into()]);
        self.b.switch_to_block(join);
        self.bind(var, joined);
    }

    /// `failed`が真なら`slow`へ分岐し、偽なら新しいブロックへ進んでbuilderをそこに置く。
    fn guard(&mut self, failed: Value, slow: Block) {
        let next = self.b.create_block();
        self.b.ins().brif(failed, slow, &[], next, &[]);
        self.b.switch_to_block(next);
    }
}
