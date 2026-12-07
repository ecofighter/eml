//! 入口の安全点 (docs/spec/native.md の「安全点」)。
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{Block, InstBuilder, types};
use cranelift_module::Module;
use eml_runtime::image::{ENTRY_AT, RAISE_NONE};

use super::function::FnLower;
use super::unwind::Point;
use crate::mem;

impl<M: Module> FnLower<'_, '_, M> {
    /// 入口のブロックに安全点を出し、関数の本体の最初のブロックを返す。速い道は止める語と`stack_limit`を読み、どちらも
    /// 何も求めなければ本体へ進む。冷たい側は、失敗を起こしうる入口では`eml$raise(ctx, self, ENTRY_AT)`で、類が
    /// `RAISE_NONE`でなければ入口で持つ引数を手放して戻る。EPの補助の関数とプログラムのエントリの関数の入口は
    /// 失敗を起こさないので、`eml_rt_safepoint(ctx, self)`を呼んで本体へ進み、後始末の道を持たない
    /// (docs/spec/native.mdの「安全点」)。
    pub(super) fn entry_safepoint(&mut self) -> Block {
        let name = &self.function.name;
        let defers = eml_lir::ep_helper(name) || eml_lir::entry_function(name);
        let slow = self.cold_block();
        let leave = (!defers).then(|| self.cold_block());
        let body = self.b.create_block();

        let bits = mem::stop_bits(&mut self.b, self.ctx);
        let zero = self.b.ins().iconst(types::I32, 0);
        let stopping = self.b.ins().icmp(IntCC::NotEqual, bits, zero);
        let deep = mem::below_stack_limit(&mut self.b, self.ctx);
        let asked = self.b.ins().bor(stopping, deep);
        self.b.ins().brif(asked, slow, &[], body, &[]);

        self.b.switch_to_block(slow);
        let me = self.func_ref(self.id);
        let me = self.b.ins().func_addr(types::I64, me);
        let Some(leave) = leave else {
            self.call_entry("eml_rt_safepoint", &[me]);
            self.b.ins().jump(body, &[]);
            return body;
        };
        // 冷たいブロックは本体へ戻るので、ここで作る定数を本体も作ると、Craneliftはそれを1つの値にし、本体の呼び出しを
        // またいでレジスタに置きうる。そこで作る定数は`ENTRY_AT`だけにし、呼び出しの前に定義した値を呼び出しの後で
        // 使わない。分岐が読むのは呼び出しの結果だけで、呼び出しをまたいで生きているのは、本体がどのみち使う`ctx`と
        // 引数だけである (docs/spec/native.mdの「安全点」)
        let at = self.b.ins().iconst(types::I64, ENTRY_AT);
        let raise = self.func_ref(self.imports.raise);
        let call = self.b.ins().call(raise, &[self.ctx, me, at]);
        let raised = self.b.inst_results(call)[0];
        // `brif`は0でない類を、上げたことと読む。比べる定数を作らないので、`RAISE_NONE`は0でなければならない
        const _: () = assert!(RAISE_NONE == 0);
        self.b.ins().brif(raised, leave, &[], body, &[]);

        // 入口では、関数は入口で持つ引数 (`Unwinds.entry`) のほかに何も持たない。上げた失敗をhandlerが捕まえれば、
        // 中断が進んでいるので、後始末がその引数を手放して戻る。捕まえるものがなければ`eml$raise`は戻らない
        let unwinds = self.unwinds;
        let point = Point {
            owned: &unwinds.entry,
            tokens: &[],
            landing: None,
        };
        self.fill_cleanup(leave, &point);
        body
    }
}
