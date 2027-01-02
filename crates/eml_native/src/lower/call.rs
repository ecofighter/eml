//! 直接の呼び出し、複数の値を返す呼び出し、末尾呼び出し (docs/spec/native.md の「関数の形」)。
use cranelift_codegen::ir::{BlockArg, FuncRef, InstBuilder, Value};
use cranelift_module::Module;
use eml_lir::{Atom, BlockId, Call, FnIdx, VarId};

use super::function::FnLower;
use super::unwind::{After, Point};

impl<M: Module> FnLower<'_, '_, M> {
    /// 末尾でない呼び出し`vars = call`。結果の葉を順に`vars`に束縛し、呼ばれた側が中断を始めていないかを確かめる
    /// (docs/spec/native.md の「巻き戻しの地点」)。
    pub(super) fn call(&mut self, block: BlockId, position: usize, vars: &[VarId], call: &Call) {
        let (callee, args) = self.direct(call);
        let inst = self.b.ins().call(callee, &args);
        let results = self.b.inst_results(inst).to_vec();
        assert_eq!(
            results.len(),
            vars.len(),
            "`{}` binds as many values as the callee returns",
            self.function.name
        );
        for (&var, value) in vars.iter().zip(results) {
            self.bind(var, value);
        }
        let point = self.point(block, position);
        let after = self.after_call(call);
        self.after_unwind_point(&Point::from(point), after);
    }

    /// 着地の印のない呼び出しの後の確かめ。
    pub(super) fn after_call(&self, call: &Call) -> After {
        if eml_lir::reuse::may_yield(self.callees.program, self.function, call) {
            After::Call
        } else {
            After::Quiet
        }
    }

    /// 末尾呼び出し。呼ぶ側のフレームは呼ぶ先に置き換わるので、呼んだ後に確かめることはない。呼ぶ先が戻ったときに、
    /// 呼ぶ側の呼び手が中断を確かめる。自分への直接の末尾呼び出しは、フレームを保ったままループの頭へ跳ぶ。
    pub(super) fn tail_call(&mut self, call: &Call) {
        if let (Some(head), Call::Direct(callee, atoms)) = (self.head, call)
            && self.callees.id(*callee) == self.id
        {
            let args = self.arguments(*callee, atoms);
            let args: Vec<BlockArg> = args.into_iter().map(BlockArg::Value).collect();
            self.b.ins().jump(head, &args);
            return;
        }
        let (callee, args) = self.direct(call);
        self.b.ins().return_call(callee, &args);
    }

    /// 直接の呼び出しの呼ぶ先と、`ctx`に続く引数。引数は、呼ぶ先の引数のReprで作る。
    fn direct(&mut self, call: &Call) -> (FuncRef, Vec<Value>) {
        let Call::Direct(callee, atoms) = call else {
            panic!("the native lowering has no rule for `{call:?}`")
        };
        let mut args = vec![self.ctx];
        args.extend(self.arguments(*callee, atoms));
        let callee = self.func_ref(self.callees.id(*callee));
        (callee, args)
    }

    /// 関数`callee`の引数のReprで作る、`atoms`の値。
    fn arguments(&mut self, callee: FnIdx, atoms: &[Atom]) -> Vec<Value> {
        let function = self.callees.program.function(callee);
        self.atoms(
            atoms,
            function.params().iter().map(|&var| function.repr(var)),
        )
    }
}
