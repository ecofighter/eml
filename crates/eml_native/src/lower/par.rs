//! `par`のforkとjoin (docs/spec/native.mdの「`par`」)。
use cranelift_codegen::ir::{InstBuilder, Value, condcodes::IntCC, types};
use cranelift_module::Module;
use eml_lir::{Atom, Ctor, Repr, VarId};

use super::function::FnLower;
use crate::mem;

impl<M: Module> FnLower<'_, '_, M> {
    /// `var = par pair(left, right)`。`eml_nrt_fork`、左の子の`eml$apply$1`、`eml_nrt_left`、右の子がまだ取られて
    /// いなければその`eml$apply$1`、`eml_nrt_join`の順に呼ぶ。どの呼び出しの後も`abort`のバイトを確かめない。子は全域で
    /// 中断を起こさず、子の誤りは致命的な誤りの道でフレームを切るので、`par`は巻き戻しの地点でない
    /// (`eml_lir::unwind::point`)。記録はこのフレームのスタックの領域で、forkからjoinまで親の`evv`の参照を持つ。
    pub(super) fn par(&mut self, var: VarId, left: Atom, right: Atom, pair: Ctor) {
        let left = self.atom(left, Repr::TObj);
        let right = self.atom(right, Repr::TObj);
        let (_, record) = mem::out_words(&mut self.b, eml_nrt::PAR_RECORD_BYTES / 8);
        self.call_entry("eml_nrt_fork", &[right, record]);
        let unit = self.b.ins().iconst(types::I64, mem::UNIT);
        let l = self.apply_one(left, unit);
        let g = self
            .call_entry("eml_nrt_left", &[record])
            .expect("`eml_nrt_left` returns the right child");
        // 右の子がほかのworkerに取られていれば、`eml_nrt_left`は`()`を返す。閉包はいつも箱なので、`()`と見分けられる
        let run = self.b.create_block();
        let join = self.b.create_block();
        let r = self.b.append_block_param(join, types::I64);
        let taken = self.b.ins().icmp(IntCC::Equal, g, unit);
        self.b.ins().brif(taken, join, &[unit.into()], run, &[]);
        self.b.switch_to_block(run);
        let value = self.apply_one(g, unit);
        self.b.ins().jump(join, &[value.into()]);
        self.b.switch_to_block(join);
        let tag = self.b.ins().iconst(types::I64, i64::from(pair.tag));
        let result = self
            .call_entry("eml_nrt_join", &[l, r, tag, record])
            .expect("`eml_nrt_join` returns the pair");
        self.bind(var, result);
    }

    /// 関数の値`f`を`()`に適用する。参照は呼ぶ先へ移る。
    fn apply_one(&mut self, f: Value, unit: Value) -> Value {
        let helper = self.func_ref(self.imports.apply(1));
        let call = self.b.ins().call(helper, &[self.ctx, f, unit]);
        self.b.inst_results(call)[0]
    }
}
