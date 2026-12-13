//! ガードした行の下ろし方 (docs/spec/native.mdの「行の下ろし方」)。速いコードは見張りとインラインの速い道で行の結果を
//! 作り、見張りが外れたときだけ行のエントリを呼ぶ。エントリの結果は、ブロックの引数で速い道の結果と合流する。見張りは
//! 十分であればよく、外れた値の扱い (失敗も含む) はどれもエントリが決める。検査モードのコードは、呼ぶ行と同じに
//! エントリを呼ぶ (docs/spec/native.mdの「検査モード」)。
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{Block, InstBuilder, Type, Value, types};
use cranelift_module::Module;
use eml_extern::{Extern, OpRet};
use eml_lir::{Atom, BlockId, Repr, VarId};

use super::function::FnLower;
use super::rows::{Elem, Guarded};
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
        if let (Guarded::Length(body), &[obj]) = (guarded, &values[..]) {
            let length = mem::length(&mut self.b, obj, body);
            self.bind(var, length);
            return;
        }
        let slow = self.cold_block();
        let join = self.b.create_block();
        let ty = match row.ret {
            OpRet::Repr(Repr::Float) => types::F64,
            _ => types::I64,
        };
        let joined = self.b.append_block_param(join, ty);
        let fast = self.fast_path(ext, guarded, &values, slow);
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

    /// 形`guarded`の見張りを順に置き、どれかが外れれば`slow`へ分岐する。見張りがすべて成り立った後の速い道の結果を返す。
    fn fast_path(&mut self, ext: Extern, guarded: Guarded, values: &[Value], slow: Block) -> Value {
        match (guarded, values) {
            (Guarded::Byte, &[i, s]) => self.byte(i, s, slow),
            (Guarded::Char, &[i, s]) => {
                // ASCIIのバイトはそれだけで1つの文字で、文字の境目に立つので、その値が文字である。ほかのバイトの扱い
                // (続きのバイトの失敗も含む) はエントリが決める
                let byte = self.byte(i, s, slow);
                let wide = self
                    .b
                    .ins()
                    .icmp_imm_u(IntCC::UnsignedGreaterThanOrEqual, byte, 0x80);
                self.guard(wide, slow);
                byte
            }
            (Guarded::Index, &[i, len]) => {
                // 長さは負でもよいので、符号なしの比較1回ではなく、符号付きの比較を2つ合わせる
                let negative = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, i, 0);
                let beyond = self.b.ins().icmp(IntCC::SignedGreaterThanOrEqual, i, len);
                let outside = self.b.ins().bor(negative, beyond);
                self.guard(outside, slow);
                self.b.ins().iconst(types::I64, mem::UNIT)
            }
            (Guarded::Get(elem), &[a, i]) => {
                let body = elem.body();
                self.in_range(i, a, body, slow);
                let word = mem::load_word(&mut self.b, a, body, i, elem.ty());
                if elem == Elem::Boxed {
                    // 行は借りた配列の要素を`dup`して返す。配列の参照はそのまま残る
                    self.in_role(Role::Rc, |fx| fx.dup(word, Repr::TObj));
                }
                word
            }
            (Guarded::Set(elem), &[a, i, x]) => {
                let body = elem.body();
                self.in_range(i, a, body, slow);
                // その場で書いてよいのは、配列の参照がただ1つの局所の参照のときだけである。数は32ビットで比べる。
                // 64ビットで比べると`meta`の語まで含んでしまう。不死 (0)、共有 (負)、2以上の数はどれも外れる
                // (docs/spec/native.mdの「行の下ろし方」)
                let rc = mem::load_rc(&mut self.b, a);
                let unique = mem::is_one_ref(&mut self.b, rc);
                self.guard_holds(unique, slow);
                // 行は`x`の参照を配列に移し、箱の要素なら上書きした要素の参照を手放す。エントリの一意な腕と同じ順である
                let old = (elem == Elem::Boxed)
                    .then(|| mem::load_word(&mut self.b, a, body, i, types::I64));
                mem::store_word(&mut self.b, a, body, i, x);
                if let Some(old) = old {
                    self.in_role(Role::Rc, |fx| fx.decref(old, Repr::TObj));
                }
                a
            }
            _ => unreachable!("`{ext:?}` has a row of another arity"),
        }
    }

    /// `String`か`Bytes`の`s`の`i`番目のバイト。範囲の外なら`slow`へ分岐する。
    fn byte(&mut self, i: Value, s: Value, slow: Block) -> Value {
        self.in_range(i, s, Body::Text, slow);
        mem::load_byte(&mut self.b, s, i)
    }

    /// `i`が種類`body`の物体`obj`の長さか数より小さくなければ`slow`へ分岐する。
    fn in_range(&mut self, i: Value, obj: Value, body: Body, slow: Block) {
        // 負の`i`は符号なしで長さ以上になるので、比較1回で範囲の外を見分ける
        let length = mem::length(&mut self.b, obj, body);
        let outside = self
            .b
            .ins()
            .icmp(IntCC::UnsignedGreaterThanOrEqual, i, length);
        self.guard(outside, slow);
    }

    /// `failed`が真なら`slow`へ分岐し、偽なら新しいブロックへ進んでbuilderをそこに置く。
    fn guard(&mut self, failed: Value, slow: Block) {
        let next = self.b.create_block();
        self.b.ins().brif(failed, slow, &[], next, &[]);
        self.b.switch_to_block(next);
    }

    /// `held`が偽なら`slow`へ分岐し、真なら新しいブロックへ進んでbuilderをそこに置く。
    fn guard_holds(&mut self, held: Value, slow: Block) {
        let next = self.b.create_block();
        self.b.ins().brif(held, next, &[], slow, &[]);
        self.b.switch_to_block(next);
    }
}

impl Elem {
    /// その要素を持つ配列の物体の種類。
    fn body(self) -> Body {
        match self {
            Elem::Int | Elem::Float => Body::Unboxed,
            Elem::Boxed => Body::Array,
        }
    }

    /// 要素の語の型。
    fn ty(self) -> Type {
        match self {
            Elem::Float => types::F64,
            Elem::Int | Elem::Boxed => types::I64,
        }
    }
}
