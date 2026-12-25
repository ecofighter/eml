//! `par`のforkとjoin (docs/spec/native.mdの「`par`」)。
use cranelift_codegen::ir::{InstBuilder, Value, condcodes::IntCC, types};
use cranelift_module::Module;
use eml_extern::Purity;
use eml_lir::{Atom, BlockId, Ctor, Repr, VarId};

use super::data::header_tag;
use super::function::FnLower;
use super::unwind::{After, Point};
use crate::mem;

impl<M: Module> FnLower<'_, '_, M> {
    /// `var = par pair(left, right)`。`eml_rt_fork`、左の子の`eml$apply$1`、`eml_rt_left`、右の子がまだ取られて
    /// いなければその`eml$apply$1`、`eml_rt_join`の順に呼ぶ。`par`は着地の印のない巻き戻しの地点で、確かめは
    /// `eml_rt_join`の後のfaultの語の1つだけである。子の中断は親へ届かず、親に届くのは`eml_rt_join`が置く失敗だけ
    /// なので、子の適用と`eml_rt_left`の後には確かめが要らない (docs/spec/native.mdの「巻き戻しの地点」)。記録は
    /// このフレームのスタックの領域で、forkからjoinまで親の`evv`の参照を持つ。
    pub(super) fn par(
        &mut self,
        block: BlockId,
        position: usize,
        var: VarId,
        left: Atom,
        right: Atom,
        pair: Ctor,
    ) {
        let left = self.atom(left, Repr::TObj);
        let right = self.atom(right, Repr::TObj);
        let (_, record) = mem::out_words(&mut self.b, eml_runtime::PAR_RECORD_BYTES / 8);
        self.call_entry("eml_rt_fork", &[right, record]);
        let unit = self.b.ins().iconst(types::I64, mem::UNIT);
        let l = self.apply_one(left, unit);
        let g = self
            .call_entry("eml_rt_left", &[record])
            .expect("`eml_rt_left` returns the right child");
        // 右の子がほかのworkerに取られていれば、`eml_rt_left`は`()`を返す。閉包はいつも箱なので、`()`と見分けられる
        let run = self.b.create_block();
        let join = self.b.create_block();
        let r = self.b.append_block_param(join, types::I64);
        let taken = self.b.ins().icmp(IntCC::Equal, g, unit);
        self.b.ins().brif(taken, join, &[unit.into()], run, &[]);
        self.b.switch_to_block(run);
        let value = self.apply_one(g, unit);
        self.b.ins().jump(join, &[value.into()]);
        self.b.switch_to_block(join);
        let tag = self.b.ins().iconst(types::I64, header_tag(pair.tag));
        let result = self
            .call_entry("eml_rt_join", &[l, r, tag, record])
            .expect("`eml_rt_join` returns the pair");
        self.bind(var, result);
        let site = self.site();
        let point = self.point(block, position);
        let after = After::Faults {
            site,
            purity: Purity::Panics,
        };
        self.after_unwind_point(&Point::from(point), after);
    }

    /// 関数の値`f`を`()`に適用する。参照は呼ぶ先へ移る。
    fn apply_one(&mut self, f: Value, unit: Value) -> Value {
        let helper = self.func_ref(self.imports.apply(1));
        let call = self.b.ins().call(helper, &[self.ctx, f, unit]);
        self.b.inst_results(call)[0]
    }
}
