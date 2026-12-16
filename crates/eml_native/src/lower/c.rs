//! 利用者のCの関数の呼び出し (docs/spec/native.mdの「Cの関数の呼び出し」)。
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{Block, InstBuilder, MemFlagsData, Signature, Value, types};
use cranelift_module::{FuncId, Module};
use eml_extern::{CFnId, CInt, CParam, CRet, Purity};
use eml_lir::{Atom, BlockId, VarId};

use super::consts::Datum;
use super::function::FnLower;
use super::unwind::Point;
use crate::origins::{Called, Role};
use crate::{abi, mem};

/// 範囲の確かめの後の、Cの関数の引数。
#[derive(Clone, Copy)]
enum CArg {
    /// そのまま渡すスカラー。`Float`、`Int`と、32ビットに狭めた`int32_t`の値である。
    Value(Value),
    /// 借りた物体。貸すエントリがその位置をCに渡す。
    Lent(Lend, Value),
}

/// 借りた物体をCに貸すエントリ。
#[derive(Clone, Copy)]
enum Lend {
    Text,
    Unboxed,
    UnboxedMut,
    Handle,
}

impl Lend {
    fn entry(self) -> &'static str {
        match self {
            Lend::Text => "eml_rt_text_payload",
            Lend::Unboxed => "eml_rt_unboxed_ptr",
            Lend::UnboxedMut => "eml_rt_unboxed_ptr_mut",
            Lend::Handle => "eml_x_c_handle_ptr",
        }
    }
}

/// 失敗を上げうる文の巻き戻し。文の冷たい道はどれも同じ位置で上げ、文の1つの後始末へ進む。
struct Unwind<'a> {
    site: u32,
    purity: Purity,
    cleanup: Block,
    point: Point<'a>,
    filled: bool,
}

impl<'a, M: Module> FnLower<'a, '_, M> {
    /// Cの関数`id`の文`let var = extern f(args)`。まず時計を確かめ、`BEAT`以下なら`eml_rt_flush`で昇格前のforkを
    /// すべて昇格する。次に範囲の確かめをすべて済ませ、借りた物体を貸して関数を呼び、最後に結果を値にする。Cの関数は
    /// 時計を数えないので、その前に昇格すれば、長く走るCの関数の間も右の子をほかのworkerが取れる
    /// (docs/spec/native.mdの「Cの関数の呼び出し」)。
    pub(super) fn c_row(
        &mut self,
        block: BlockId,
        position: usize,
        var: VarId,
        id: CFnId,
        args: &[Atom],
    ) {
        self.flush_latent();
        let program = self.callees.program;
        let function = &program.c_functions[id.0 as usize];
        let row = function.row();
        let mut unwind = row.faults.then(|| Unwind {
            site: self.site(),
            purity: row.purity,
            cleanup: self.cold_block(),
            point: Point::from(self.point(block, position)),
            filled: false,
        });
        let values: Vec<Value> = args
            .iter()
            .zip(row.params)
            .map(|(&arg, &repr)| self.atom(arg, repr))
            .collect();
        let mut c_args = Vec::with_capacity(values.len());
        for (k, (&param, &v)) in function.params.iter().zip(&values).enumerate() {
            let c_arg = match param {
                CParam::Int(CInt::I32) => {
                    let low = self.b.ins().ireduce(types::I32, v);
                    let back = self.b.ins().sextend(types::I64, low);
                    let out = self.b.ins().icmp(IntCC::NotEqual, back, v);
                    self.narrow(&mut unwind, &function.name, k, CInt::I32, v, out);
                    CArg::Value(low)
                }
                CParam::Int(CInt::SizeT) => {
                    let out = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, v, 0);
                    self.narrow(&mut unwind, &function.name, k, CInt::SizeT, v, out);
                    CArg::Value(v)
                }
                CParam::Int(CInt::I64) | CParam::Float => CArg::Value(v),
                CParam::Text => CArg::Lent(Lend::Text, v),
                CParam::UnboxedArray => CArg::Lent(Lend::Unboxed, v),
                CParam::MutUnboxedArray => CArg::Lent(Lend::UnboxedMut, v),
                CParam::Handle(_) => CArg::Lent(Lend::Handle, v),
                CParam::NoArg => continue,
            };
            c_args.push(c_arg);
        }
        let callee = self.imports.c_functions[id.0 as usize];
        let signature = abi::c_signature_of(self.module, function);
        let result = self.lend_and_call(callee, signature, &function.name, &c_args);
        let returned = || result.expect("a C function with a result returns it");
        let value = match function.ret {
            CRet::Void => self.b.ins().iconst(types::I64, mem::UNIT),
            CRet::Int(CInt::I32) => self.b.ins().sextend(types::I64, returned()),
            CRet::Int(CInt::I64 | CInt::SizeT) | CRet::Float => returned(),
            CRet::Handle(handle) => {
                let name = self.datum_word(Datum::String(function.name.clone()), types::I64);
                // dtorのアドレスは、そのimportを指す読み取り専用の語`d:<記号>`から読む。importのアドレスを命令で
                // 取らないので、どのリンカも同じ1つの形で結ぶ
                let dtor = match &program.c_handles[handle.0 as usize].dtor {
                    Some(symbol) => self.datum_word(Datum::Dtor(symbol.clone()), types::I64),
                    None => self.b.ins().iconst(types::I64, 0),
                };
                let w = self
                    .call_entry("eml_x_c_handle_new", &[name, dtor, returned()])
                    .expect("a handle is a word");
                self.check_fault(&mut unwind);
                w
            }
        };
        self.bind(var, value);
    }

    /// 時計が`BEAT`以下なら、冷たい側で`eml_rt_flush`を呼んで元の道へ戻る。確かめは引数の範囲の確かめと貸し出しより前に
    /// 置くので、昇格は文の境目で起こり、貸した物体を持たない (docs/spec/native.mdの「Cの関数の呼び出し」)。
    fn flush_latent(&mut self) {
        let flush = self.cold_block();
        let call = self.b.create_block();
        let due = mem::clock_due(&mut self.b, self.ctx);
        self.b.ins().brif(due, flush, &[], call, &[]);
        self.b.switch_to_block(flush);
        self.call_entry("eml_rt_flush", &[]);
        self.b.ins().jump(call, &[]);
        self.b.switch_to_block(call);
    }

    /// `blocking`のCの関数`id`の受け付けの文`let var = extern submit f(args)`。同期の呼び出しと同じく範囲の確かめを
    /// すべて済ませ、それから引数の語を並べた列と関数の行の番地で`eml_x_c_submit`を呼び、記録の番号を束縛する。
    /// 物体の引数は借りたまま渡し、貸すか写すかはエントリが決める (docs/spec/native.mdの「Cの関数の呼び出し」)。
    pub(super) fn c_submit(
        &mut self,
        block: BlockId,
        position: usize,
        var: VarId,
        id: CFnId,
        args: &[Atom],
    ) {
        let program = self.callees.program;
        let function = &program.c_functions[id.0 as usize];
        let row = function
            .submit_row()
            .expect("a submitted C function is blocking");
        let mut unwind = row.faults.then(|| Unwind {
            site: self.site(),
            purity: row.purity,
            cleanup: self.cold_block(),
            point: Point::from(self.point(block, position)),
            filled: false,
        });
        let values: Vec<Value> = args
            .iter()
            .zip(row.params)
            .map(|(&arg, &repr)| self.atom(arg, repr))
            .collect();
        let mut words = Vec::with_capacity(values.len());
        for (k, (&param, &v)) in function.params.iter().zip(&values).enumerate() {
            match param {
                CParam::Int(CInt::I32) => {
                    let low = self.b.ins().ireduce(types::I32, v);
                    let back = self.b.ins().sextend(types::I64, low);
                    let out = self.b.ins().icmp(IntCC::NotEqual, back, v);
                    self.narrow(&mut unwind, &function.name, k, CInt::I32, v, out);
                }
                CParam::Int(CInt::SizeT) => {
                    let out = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, v, 0);
                    self.narrow(&mut unwind, &function.name, k, CInt::SizeT, v, out);
                }
                _ => {}
            }
            words.push(match param {
                CParam::Float => self.b.ins().bitcast(types::I64, MemFlagsData::new(), v),
                _ => v,
            });
        }
        let argv = self.word_list(&words);
        let cfn = self.datum_word(Datum::C(id), types::I64);
        let token = self
            .call_entry("eml_x_c_submit", &[cfn, argv])
            .expect("a submit returns a token");
        self.bind(var, token);
    }

    /// `blocking`のCの関数`id`の取り出しの文`let var = extern take f(op, w, o1, …, om)`。物体の引数の語を並べた列と
    /// 書ける1語で`eml_x_c_take`を呼び、faultの語を確かめてから、書かれた結果の語を束縛する。取り出しはいつも失敗を
    /// 上げうる (docs/spec/native.mdの「Cの関数の呼び出し」)。
    pub(super) fn c_take(
        &mut self,
        block: BlockId,
        position: usize,
        var: VarId,
        id: CFnId,
        args: &[Atom],
    ) {
        let program = self.callees.program;
        let function = &program.c_functions[id.0 as usize];
        let row = function.take_row().expect("a taken C function is blocking");
        let mut unwind = Some(Unwind {
            site: self.site(),
            purity: row.purity,
            cleanup: self.cold_block(),
            point: Point::from(self.point(block, position)),
            filled: false,
        });
        let values: Vec<Value> = args
            .iter()
            .zip(row.params)
            .map(|(&arg, &repr)| self.atom(arg, repr))
            .collect();
        let (token, wake, objects) = (values[0], values[1], &values[2..]);
        let argv = self.word_list(objects);
        let (slot, out) = mem::out_words(&mut self.b, 1);
        let cfn = self.datum_word(Datum::C(id), types::I64);
        self.call_entry("eml_x_c_take", &[cfn, token, wake, argv, out]);
        self.check_fault(&mut unwind);
        let word = mem::load_out(&mut self.b, slot, 0);
        let value = match function.ret {
            CRet::Float => self.b.ins().bitcast(types::F64, MemFlagsData::new(), word),
            _ => word,
        };
        self.bind(var, value);
    }

    /// 語`words`を順に並べたスタックの列のアドレス。語がなければ0で、エントリはそこから何も読まない。
    fn word_list(&mut self, words: &[Value]) -> Value {
        if words.is_empty() {
            self.b.ins().iconst(types::I64, 0)
        } else {
            mem::spill(&mut self.b, words)
        }
    }

    /// エントリが置いたfaultの語を確かめ、立っていれば冷たい道で上げる。builderは熱い続きに置いて戻る。確かめと上げる道は
    /// `Check`の部分である。
    fn check_fault(&mut self, unwind: &mut Option<Unwind<'a>>) {
        self.in_role(Role::Check, |fx| {
            let fault = mem::fault(&mut fx.b, fx.ctx);
            let raise = fx.cold_block();
            let hot = fx.b.create_block();
            fx.b.ins().brif(fault, raise, &[], hot, &[]);
            fx.b.switch_to_block(raise);
            fx.raise_to_cleanup(unwind);
            fx.b.switch_to_block(hot);
        });
    }

    /// Cの関数`name`の引数`k` (0から数える) の範囲の確かめ。`out`が真なら、冷たい道で範囲のpanicを置いて上げる。
    /// builderは熱い続きに置いて戻る。冷たい道は`Check`の部分である。
    fn narrow(
        &mut self,
        unwind: &mut Option<Unwind<'a>>,
        name: &str,
        k: usize,
        int: CInt,
        v: Value,
        out: Value,
    ) {
        let cold = self.cold_block();
        let hot = self.b.create_block();
        self.b.ins().brif(out, cold, &[], hot, &[]);
        self.b.switch_to_block(cold);
        self.in_role(Role::Check, |fx| {
            let name = fx.datum_word(Datum::String(name.to_string()), types::I64);
            // 引数は、引数のない関数のUnitの引数も含めて1から数える
            let arg = fx.b.ins().iconst(types::I64, k as i64 + 1);
            let code = fx.b.ins().iconst(types::I64, int.code());
            fx.call_entry("eml_x_c_narrow", &[name, arg, code, v]);
            fx.raise_to_cleanup(unwind);
        });
        self.b.switch_to_block(hot);
    }

    /// 今のブロックで置いた失敗を上げ、文の後始末へ進む。後始末は初めて使うときに埋める。
    fn raise_to_cleanup(&mut self, unwind: &mut Option<Unwind<'a>>) {
        let unwind = unwind
            .as_mut()
            .expect("a C function that can raise has an unwind point");
        self.raise(unwind.site, unwind.purity, unwind.cleanup);
        if !std::mem::replace(&mut unwind.filled, true) {
            self.fill_cleanup(unwind.cleanup, &unwind.point);
        }
    }

    /// 借りた物体をCに貸し、Cの関数`callee`を呼ぶ。呼び手は範囲の確かめをすべて済ませてあるので、最初の貸すエントリから
    /// 呼び出しまでの間に冷たい道は出ない。本体は、貸すエントリの呼び出しと`callee`の呼び出しのほかに何も出さない。
    /// 貸すエントリは借りた物体をヒープから1度読むだけで、確保も解放もせず、参照の数も変えない。`eml_x_c_handle_ptr`は
    /// 中身が`CHandle`であることも確かめ、違えば内部の誤りを記録し、Cが走る前に致命的な誤りの道からrunを終える。間に安全点も巻き戻しの地点もないので、
    /// 貸した位置はどれもCが戻るまで有効である。文は物体の引数をどれも借りるので、呼び手の参照が呼び出しの間それを
    /// 生かし、`MutUnboxedArray`は一意でこのworkerのものである。これで、ポインタのエントリと`eml_x_c_handle_ptr`の
    /// 約束を守る。`eml_x_c_handle_ptr`は、ポインタをCに渡す者に、Cがそのポインタを使う間ハンドルを生かしておくことを
    /// 求める (docs/spec/native.mdの「Cの関数の呼び出し」、docs/spec/object-model.mdの「`unsafe` の核」のT16)。
    /// 呼び出しの入る先は、Cの関数の正規の名前`name`である。`callee`はCの記号の宣言で、呼び出しはこの宣言の
    /// シグネチャ`signature`で取り込む。1つの記号を別のシグネチャで宣言した関数も、それぞれのシグネチャで呼ぶ。
    fn lend_and_call(
        &mut self,
        callee: FuncId,
        signature: Signature,
        name: &str,
        args: &[CArg],
    ) -> Option<Value> {
        let mut values = Vec::with_capacity(args.len());
        for &arg in args {
            values.push(match arg {
                CArg::Value(v) => v,
                CArg::Lent(lend, w) => self
                    .call_entry(lend.entry(), &[w])
                    .expect("a lending entry returns a position"),
            });
        }
        let callee = self.c_func_ref(callee, signature);
        let call = self.calling(
            || Called::C(name.to_string()),
            |fx| fx.b.ins().call(callee, &values),
        );
        self.b.inst_results(call).first().copied()
    }
}
