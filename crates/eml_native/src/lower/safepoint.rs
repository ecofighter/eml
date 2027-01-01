//! 入口とループの頭の安全点 (docs/spec/native.md の「安全点」)。
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{Block, BlockArg, InstBuilder, Value, types};
use cranelift_module::Module;
use eml_runtime::image::{ENTRY_AT, RAISE_NONE};

use super::function::FnLower;
use super::unwind::Point;
use crate::mem;

impl<M: Module> FnLower<'_, '_, M> {
    /// 入口のブロックに安全点を出し、関数の本体の最初のブロックを返す。速い道は時計を数え、止める語と`stack_limit`を
    /// 読み、どれも何も求めなければ本体へ進む (docs/spec/native.mdの「安全点」)。
    pub(super) fn entry_safepoint(&mut self) -> Block {
        let slow = self.cold_block();
        let leave = self.raises_at_entry().then(|| self.cold_block());
        let body = self.b.create_block();

        let stopping = self.clock_and_stop(slow);
        let stack = self.b.create_block();
        self.b.ins().brif(stopping, slow, &[], stack, &[]);

        self.b.switch_to_block(stack);
        let deep = mem::below_stack_limit(&mut self.b, self.ctx);
        self.b.ins().brif(deep, slow, &[], body, &[]);

        self.entry_slow(slow, leave, body, &[]);
        body
    }

    /// 自分を直接呼ぶ末尾呼び出しを持つ関数の安全点を出し、関数の本体の最初のブロックを返す。フレームは周の間に動かない
    /// ので、スタックは入口で1回だけ確かめる。ループの頭は、入るときと回るたびに時計と止める語を確かめる。頭の冷たい側は
    /// 失敗を起こさないので、後始末の道を持たない (docs/spec/native.mdの「安全点」)。
    pub(super) fn loop_safepoint(&mut self) -> Block {
        let slow = self.cold_block();
        let leave = self.raises_at_entry().then(|| self.cold_block());
        let head = self.b.create_block();
        let deep = mem::below_stack_limit(&mut self.b, self.ctx);
        let args = self.entry_args();
        self.b.ins().brif(deep, slow, &[], head, &args);
        self.entry_slow(slow, leave, head, &args);

        // `leave`は入口の引数を手放すので、束縛し直すのは`entry_slow`の後である
        self.rebind_params(head);
        self.head = Some(head);
        self.b.switch_to_block(head);
        let poll = self.cold_block();
        let body = self.b.create_block();
        let stopping = self.clock_and_stop(poll);
        self.b.ins().brif(stopping, poll, &[], body, &[]);
        self.b.switch_to_block(poll);
        self.safepoint_service(body, &[]);
        body
    }

    /// 入口で上限の失敗を起こしうるか。EPの補助の関数とプログラムのエントリの関数の入口は起こさない
    /// (docs/spec/native.mdの「安全点」)。
    fn raises_at_entry(&self) -> bool {
        let name = &self.function.name;
        !(eml_lir::ep_helper(name) || eml_lir::entry_function(name))
    }

    /// ループの頭へ渡す、入口の引数。
    fn entry_args(&self) -> Vec<BlockArg> {
        self.function
            .params()
            .iter()
            .map(|&var| BlockArg::Value(self.var(var)))
            .collect()
    }

    /// 関数自身のコードのアドレス。
    fn me(&mut self) -> Value {
        let me = self.func_ref(self.id);
        self.b.ins().func_addr(types::I64, me)
    }

    /// 今のブロックで`eml_rt_safepoint(ctx, self)`を呼び、`next`へ進む。
    fn safepoint_service(&mut self, next: Block, args: &[BlockArg]) {
        let me = self.me();
        self.call_entry("eml_rt_safepoint", &[me]);
        self.b.ins().jump(next, args);
    }

    /// 時計を1つ数え、尽きていれば`slow`へ分岐する。続く新しいブロックで止める語を読み、0でないかを返す。
    ///
    /// 確かめはそれぞれ自分の分岐で冷たい側へ行く。時計のストアと次のロードを`bor`で1つの分岐にまとめると、ストアから
    /// ロードへの依存が熱い道に入る。分岐を分ければ、その依存は分岐の予測の後ろに隠れる
    /// (docs/spec/native.mdの「安全点」)。
    fn clock_and_stop(&mut self, slow: Block) -> Value {
        let stop = self.b.create_block();
        let beat = mem::tick(&mut self.b, self.ctx);
        self.b.ins().brif(beat, slow, &[], stop, &[]);

        self.b.switch_to_block(stop);
        let bits = mem::stop_bits(&mut self.b, self.ctx);
        let zero = self.b.ins().iconst(types::I32, 0);
        self.b.ins().icmp(IntCC::NotEqual, bits, zero)
    }

    /// 入口の冷たい側。失敗を起こしうる入口では`eml$raise(ctx, self, ENTRY_AT)`を呼び、類が`RAISE_NONE`でなければ、
    /// `leave`で入口で持つ引数を手放して戻る。失敗を起こさない入口では`eml_rt_safepoint(ctx, self)`を呼ぶ。どちらも、
    /// 戻らなければ`next(args)`へ進む (docs/spec/native.mdの「安全点」)。
    fn entry_slow(&mut self, slow: Block, leave: Option<Block>, next: Block, args: &[BlockArg]) {
        self.b.switch_to_block(slow);
        let Some(leave) = leave else {
            return self.safepoint_service(next, args);
        };
        // 冷たいブロックは本体へ戻るので、ここで作る定数を本体も作ると、Craneliftはそれを1つの値にし、本体の呼び出しを
        // またいでレジスタに置きうる。そこで作る定数は`ENTRY_AT`だけにし、呼び出しの前に定義した値を呼び出しの後で
        // 使わない。分岐が読むのは呼び出しの結果だけで、呼び出しをまたいで生きているのは、本体がどのみち使う`ctx`と
        // 引数だけである (docs/spec/native.mdの「安全点」)
        let me = self.me();
        let at = self.b.ins().iconst(types::I64, ENTRY_AT);
        let raised = self.call_raise(&[self.ctx, me, at]);
        // `brif`は0でない類を、上げたことと読む。比べる定数を作らないので、`RAISE_NONE`は0でなければならない
        const _: () = assert!(RAISE_NONE == 0);
        self.b.ins().brif(raised, leave, &[], next, args);

        // 入口では、関数は入口で持つ引数 (`Unwinds.entry`) のほかに何も持たない。上げた失敗をhandlerが捕まえれば、
        // 中断が進んでいるので、後始末がその引数を手放して戻る。捕まえるものがなければ`eml$raise`は戻らない
        let unwinds = self.unwinds;
        let point = Point {
            owned: &unwinds.entry,
            tokens: &[],
            node: None,
            landing: None,
        };
        self.fill_cleanup(leave, &point);
    }
}
