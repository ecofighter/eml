//! エントリのstubが呼ぶthunk (docs/spec/native.md の「`eml_enter`」)。emlのコードは`tail`の規約で、stubはそれを直接呼べない。
use cranelift_codegen::ir::{AbiParam, Function, InstBuilder, MemFlagsData, Signature, types};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{FuncId, Module};
use eml_runtime::Kind;

use crate::abi::{Built, clif, tail_signature};

/// thunkのシグネチャ`(ctx, entry, argv)`。ホストはこれでthunkの関数を宣言し、`define_thunk`か`define_job_thunk`に渡す。
pub fn signature<M: Module>(module: &M) -> Signature {
    let mut sig = Signature::new(module.isa().default_call_conv());
    for _ in 0..3 {
        sig.params.push(AbiParam::new(types::I64));
    }
    sig
}

/// `thunk(ctx, entry, argv)`。引数を`argv`から読み、`tail`の関数`entry`を呼び、結果を`argv`に書く。thunkは引数の数ごとで
/// なく、種類の並びごとに1つ作る。`id`は`signature`で宣言した関数である。JITのホストの記号の表のために、thunkの
/// コードのバイト数を返す。
pub fn define_thunk<M: Module>(
    module: &mut M,
    id: FuncId,
    params: &[Kind],
    rets: &[Kind],
) -> Built<u32> {
    define(module, id, params, rets, false)
}

/// `job`の`Door`のthunk。`argv[0]`の閉包を`eml$apply$1`に`()`と渡し、結果を`argv[0]`に書く。`Door`の`params`の1は
/// thunkが`argv`から読む語の数で、呼ぶ先の引数の数ではない (docs/spec/native.mdの「`Image`」)。
pub fn define_job_thunk<M: Module>(module: &mut M, id: FuncId) -> Built<u32> {
    define(module, id, &[Kind::I64], &[Kind::I64], true)
}

/// thunkを定義する。`unit`なら、`argv`から読んだ引数の後に`()`を渡す。
fn define<M: Module>(
    module: &mut M,
    id: FuncId,
    params: &[Kind],
    rets: &[Kind],
    unit: bool,
) -> Built<u32> {
    let mut ctx = module.make_context();
    let mut fctx = FunctionBuilderContext::new();
    build(module, &mut ctx.func, &mut fctx, params, rets, unit);
    module.define_function(id, &mut ctx)?;
    let size = ctx
        .compiled_code()
        .expect("a defined thunk has its code")
        .code_buffer()
        .len();
    module.clear_context(&mut ctx);
    Ok(u32::try_from(size).expect("a thunk's code fits in 4 GiB"))
}

/// `func`に、種類の並び`params -> rets`のthunkの本体を書く。`unit`なら`job`のthunkである。下ろしがthunkを
/// ほかの関数と同じ手順で定義するためにある。
pub(crate) fn build<M: Module>(
    module: &M,
    func: &mut Function,
    fctx: &mut FunctionBuilderContext,
    params: &[Kind],
    rets: &[Kind],
    unit: bool,
) {
    func.signature = signature(module);
    let mut b = FunctionBuilder::new(func, fctx);
    let block = b.create_block();
    b.append_block_params_for_function_params(block);
    b.switch_to_block(block);
    let (c, entry, argv) = (
        b.block_params(block)[0],
        b.block_params(block)[1],
        b.block_params(block)[2],
    );
    let flags = MemFlagsData::trusted();
    let mut args = vec![c];
    for (i, &kind) in params.iter().enumerate() {
        args.push(b.ins().load(clif(kind), flags, argv, 8 * i as i32));
    }
    let mut kinds = params.to_vec();
    if unit {
        args.push(b.ins().iconst(types::I64, crate::mem::UNIT));
        kinds.push(Kind::I64);
    }
    let callee = b.import_signature(tail_signature(&kinds, rets));
    let call = b.ins().call_indirect(callee, entry, &args);
    let results = b.inst_results(call).to_vec();
    for (i, value) in results.into_iter().enumerate() {
        b.ins().store(flags, value, argv, 8 * i as i32);
    }
    b.ins().return_(&[]);
    b.seal_all_blocks();
    b.finalize(module.target_config());
}
