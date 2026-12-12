//! `CSignature`ごとの橋渡しの関数`eml$bridge$<引数>$<結果>`のコード (docs/spec/native.mdの「橋渡しの関数」)。
//! 橋渡しは`args`の語だけを読み、`Ctx`、ヒープ、スレッドローカル、記号の名前のどれにも触れない。だからpoolの
//! スレッドからもネイティブのコードからも呼べる。どのmoduleに置くかはホストが決める。

use cranelift_codegen::ir::{AbiParam, Function, InstBuilder, MemFlagsData, Signature, types};
use cranelift_codegen::isa::CallConv;
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{FuncId, Module};
use eml_extern::{CSignature, CType};

use crate::abi::Built;

fn clif(ty: CType) -> types::Type {
    match ty {
        CType::I32 => types::I32,
        CType::I64 => types::I64,
        CType::F64 => types::F64,
    }
}

/// Cの型どおりの型を持つ素の`AbiParam`の署名。`I32`にも拡張の印を付けないので、呼び手は`ireduce`で絞った値を渡し、
/// `I32`の結果は明示の`sextend`で広げる。対応する対象 (x86_64のSysV、Win64、Appleのものを含むAAPCS64) では、上の
/// 32 bitの中身をCのABIが決めないためである。32 bitの整数に符号の拡張を求めるriscv64とs390xは、対応する対象ではない。
/// 橋渡しとネイティブのコードが同じ署名で呼ぶ。
pub fn c_signature(signature: &CSignature, call_conv: CallConv) -> Signature {
    let mut sig = Signature::new(call_conv);
    sig.params
        .extend(signature.params.iter().map(|&ty| AbiParam::new(clif(ty))));
    sig.returns
        .extend(signature.ret.map(|ty| AbiParam::new(clif(ty))));
    sig
}

/// 橋渡しの関数のシグネチャ`fn(callee, args) -> u64`。対象のCの既定の呼び出し規約である (`eml_cabi::Bridge`)。
/// ホストはこれで橋渡しを宣言し、`define`に渡す。
pub fn signature<M: Module>(module: &M) -> Signature {
    let pointer = module.isa().pointer_type();
    let mut bridge = Signature::new(module.isa().default_call_conv());
    bridge.params.push(AbiParam::new(pointer));
    bridge.params.push(AbiParam::new(pointer));
    bridge.returns.push(AbiParam::new(types::I64));
    bridge
}

/// `signature`で宣言した関数`id`に、`signature`のCの関数を呼ぶ橋渡しの本体を定義する。slot kは`args`のoffset
/// `8*k`の語である。
pub fn define<M: Module>(module: &mut M, id: FuncId, signature: &CSignature) -> Built<()> {
    let mut context = module.make_context();
    context.func.signature = self::signature(module);
    let mut builder_context = FunctionBuilderContext::new();
    build(module, &mut context.func, &mut builder_context, signature);
    module.define_function(id, &mut context)?;
    module.clear_context(&mut context);
    Ok(())
}

/// `func`に、`signature`のCの関数を呼ぶ橋渡しの本体を書く。`func`のシグネチャは`self::signature`である。組んだアプリの
/// objectの下ろしが、橋渡しをほかの関数と同じ手順で定義するためにある。
pub(crate) fn build<M: Module>(
    module: &M,
    func: &mut Function,
    builder_context: &mut FunctionBuilderContext,
    signature: &CSignature,
) {
    let callee_signature = c_signature(signature, module.isa().default_call_conv());
    let mut b = FunctionBuilder::new(func, builder_context);
    let entry = b.create_block();
    b.append_block_params_for_function_params(entry);
    b.switch_to_block(entry);
    b.seal_block(entry);
    let callee = b.block_params(entry)[0];
    let args = b.block_params(entry)[1];
    let callee_ref = b.import_signature(callee_signature);
    // 呼び手はslotの数だけの、8で揃った語の列を渡す
    let trusted = MemFlagsData::trusted();
    let mut values = Vec::with_capacity(signature.params.len());
    for (k, &param) in signature.params.iter().enumerate() {
        let offset = i32::try_from(8 * k).expect("a C signature has few parameters");
        values.push(match param {
            CType::I64 => b.ins().load(types::I64, trusted, args, offset),
            // 呼び手に語の上の32 bitの中身を求めない。下の32 bitだけを使う
            CType::I32 => {
                let word = b.ins().load(types::I64, trusted, args, offset);
                b.ins().ireduce(types::I32, word)
            }
            CType::F64 => b.ins().load(types::F64, trusted, args, offset),
        });
    }
    let call = b.ins().call_indirect(callee_ref, callee, &values);
    let result = match signature.ret {
        None => b.ins().iconst(types::I64, 0),
        Some(CType::I64) => b.inst_results(call)[0],
        Some(CType::I32) => {
            let value = b.inst_results(call)[0];
            b.ins().sextend(types::I64, value)
        }
        Some(CType::F64) => {
            let value = b.inst_results(call)[0];
            b.ins().bitcast(types::I64, MemFlagsData::new(), value)
        }
    };
    b.ins().return_(&[result]);
    b.finalize(module.target_config());
}
