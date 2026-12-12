//! コード生成器のABIのテスト (docs/implementation/testing.md の「`eml_native` の検証」)。JITしたコードにホストのABIの
//! エントリのstubを通して入るので、Miriでは流さない。
#![cfg(not(miri))]
use std::sync::Arc;

use cranelift_codegen::ir::{InstBuilder, MemFlagsData, types};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_jit::JITModule;
use cranelift_module::{DataDescription, FuncId, Linkage, Module, ModuleError};
use eml_heap::{Buffering, Control, Ctx, Fast, HostRef, Limits, Mode, StdHost};
use eml_native::abi::{Import, JIT_REGION_BYTES, declare_import, jit_builder, tail_signature};
use eml_native::thunk as thunks;
use eml_runtime::Kind::{self, F64, I64};
use eml_runtime::{Entry, Fatal, Thunk, detached, eml_enter};

/// `eml_enter`で`thunk`に入り、返った語を`Fatal::entered`で読む。
///
/// # Safety
/// `eml_enter`と同じ。
unsafe fn enter<M: Mode>(
    ctx: *mut Ctx<M>,
    thunk: Thunk,
    entry: *const u8,
    argv: *mut u64,
) -> Result<(), Fatal> {
    // SAFETY: 呼ぶ側の約束
    Fatal::entered(unsafe { eml_enter(ctx.cast(), thunk, entry, argv) })
}

eml_runtime::entries! {
    const ECHO;

    plain[Service] fn eml_t_echo_none_i(ctx) -> i64 {
        let _ = ctx;
        -10
    }

    plain[Service] fn eml_t_echo_iii(ctx, a: i64, b: i64, c: i64) {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        unsafe {
            *out = a as u64;
            *out.add(1) = b as u64;
            *out.add(2) = c as u64;
        }
    }

    plain[Service] fn eml_t_echo_ii(ctx, a: i64, b: i64) {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        unsafe {
            *out = a as u64;
            *out.add(1) = b as u64;
        }
    }

    plain[Service] fn eml_t_echo_ii_i(ctx, a: i64, b: i64) -> i64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        unsafe {
            *out = a as u64;
            *out.add(1) = b as u64;
        }
        -2
    }

    plain[Service] fn eml_t_echo_iii_i(ctx, a: i64, b: i64, c: i64) -> i64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        unsafe {
            *out = a as u64;
            *out.add(1) = b as u64;
            *out.add(2) = c as u64;
        }
        -3
    }

    plain[Service] fn eml_t_echo_i(ctx, a: i64) {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        unsafe { *out = a as u64 };
    }

    plain[Service] fn eml_t_echo_i_i(ctx, a: i64) -> i64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        unsafe { *out = a as u64 };
        -1
    }

    plain[Service] fn eml_t_echo_f_i(ctx, a: f64) -> i64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        unsafe { *out = a.to_bits() };
        -1
    }

    plain[Service] fn eml_t_echo_f_f(ctx, a: f64) -> f64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        unsafe { *out = a.to_bits() };
        -1.5
    }

    plain[Service] fn eml_t_echo_i_f(ctx, a: i64) -> f64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        unsafe { *out = a as u64 };
        -1.25
    }

    plain[Service] fn eml_t_echo_if_i(ctx, a: i64, b: f64) -> i64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        unsafe {
            *out = a as u64;
            *out.add(1) = b.to_bits();
        }
        -3
    }

    plain[Service] fn eml_t_echo_ii_f(ctx, a: i64, b: i64) -> f64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        unsafe {
            *out = a as u64;
            *out.add(1) = b as u64;
        }
        -2.25
    }

    plain[Service] fn eml_t_echo_iif_i(ctx, a: i64, b: i64, c: f64) -> i64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        unsafe {
            *out = a as u64;
            *out.add(1) = b as u64;
            *out.add(2) = c.to_bits();
        }
        -3
    }

    plain[Service] fn eml_t_echo_ff_i(ctx, a: f64, b: f64) -> i64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        unsafe {
            *out = a.to_bits();
            *out.add(1) = b.to_bits();
        }
        -2
    }

    plain[Service] fn eml_t_echo_ff_f(ctx, a: f64, b: f64) -> f64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        unsafe {
            *out = a.to_bits();
            *out.add(1) = b.to_bits();
        }
        -2.5
    }

    plain[Service] fn eml_t_echo_iiii(ctx, a: i64, b: i64, c: i64, d: i64) {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        for (i, v) in [a, b, c, d].into_iter().enumerate() {
            unsafe { *out.add(i) = v as u64 };
        }
    }

    plain[Service] fn eml_t_echo_iiii_i(ctx, a: i64, b: i64, c: i64, d: i64) -> i64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        for (i, v) in [a, b, c, d].into_iter().enumerate() {
            unsafe { *out.add(i) = v as u64 };
        }
        -4
    }

    plain[Service] fn eml_t_echo_iiiii_i(ctx, a: i64, b: i64, c: i64, d: i64, e: i64) -> i64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        for (i, v) in [a, b, c, d, e].into_iter().enumerate() {
            unsafe { *out.add(i) = v as u64 };
        }
        -5
    }

    plain[Service] fn eml_t_echo_obj_tobj(ctx, a: obj) -> tobj {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        unsafe { *out = a.bits() as u64 };
        eml_heap::Word::imm(-7)
    }

    plain[Service] fn eml_t_echo6(ctx, a: i64, b: f64, c: i64, d: f64, e: i64, f: f64) -> f64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        for (i, bits) in [a as u64, b.to_bits(), c as u64, d.to_bits(), e as u64, f.to_bits()]
            .into_iter()
            .enumerate()
        {
            unsafe { *out.add(i) = bits };
        }
        -6.5
    }

    plain[Service] fn eml_t_echo9(
        ctx, a: f64, b: i64, c: f64, d: i64, e: f64, f: i64, g: f64, h: i64, i: f64,
    ) -> i64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        for (k, bits) in [
            a.to_bits(), b as u64, c.to_bits(), d as u64, e.to_bits(), f as u64, g.to_bits(),
            h as u64, i.to_bits(),
        ]
        .into_iter()
        .enumerate()
        {
            unsafe { *out.add(k) = bits };
        }
        -9
    }

    plain[Service] fn eml_t_echo18(
        ctx, a: i64, b: f64, c: i64, d: f64, e: i64, f: f64, g: i64, h: f64, i: i64, j: f64, k: i64,
        l: f64, m: i64, n: f64, o: i64, p: f64, q: i64, r: f64,
    ) -> f64 {
        let out = unsafe { (*ctx).runtime() }.cast::<u64>();
        for (x, bits) in [
            a as u64, b.to_bits(), c as u64, d.to_bits(), e as u64, f.to_bits(), g as u64,
            h.to_bits(), i as u64, j.to_bits(), k as u64, l.to_bits(), m as u64, n.to_bits(),
            o as u64, p.to_bits(), q as u64, r.to_bits(),
        ]
        .into_iter()
        .enumerate()
        {
            unsafe { *out.add(x) = bits };
        }
        -18.5
    }
}

fn ctx() -> Box<Ctx<Fast>> {
    let host = StdHost::new(
        Box::new(std::io::sink()),
        Box::new(std::io::sink()),
        std::path::PathBuf::new(),
        Buffering::Block,
    );
    let control = Arc::new(Control::new(Limits::default()));
    Box::new(Ctx::new(control, HostRef::new(Arc::new(host))))
}

fn module() -> JITModule {
    let mut builder = jit_builder().unwrap();
    for entry in
        eml_runtime::entries::<eml_runtime::mode::Fast>().chain(ECHO::<eml_runtime::mode::Fast>())
    {
        builder.symbol(entry.symbol, (entry.address)());
    }
    JITModule::new(builder)
}

/// `name(ctx, 葉...)`を宣言し、本体を`body`で作る。
fn define(
    m: &mut JITModule,
    name: &str,
    params: &[Kind],
    rets: &[Kind],
    body: impl FnOnce(&mut JITModule, &mut FunctionBuilder, FuncId),
) -> FuncId {
    let sig = tail_signature(params, rets);
    let id = m.declare_function(name, Linkage::Local, &sig).unwrap();
    let mut ctx = m.make_context();
    ctx.func.signature = sig;
    let mut fctx = FunctionBuilderContext::new();
    let mut b = FunctionBuilder::new(&mut ctx.func, &mut fctx);
    let block = b.create_block();
    b.append_block_params_for_function_params(block);
    b.switch_to_block(block);
    body(m, &mut b, id);
    b.seal_all_blocks();
    b.finalize(m.target_config());
    m.define_function(id, &mut ctx).unwrap();
    m.clear_context(&mut ctx);
    id
}

fn thunk(m: &JITModule, id: FuncId) -> Thunk {
    unsafe { std::mem::transmute::<*const u8, Thunk>(m.get_finalized_function(id)) }
}

/// thunk`name`を宣言して定義する。
fn define_thunk(
    m: &mut JITModule,
    name: &str,
    params: &[Kind],
    rets: &[Kind],
) -> Result<(FuncId, u32), Box<ModuleError>> {
    let id = m.declare_function(name, Linkage::Local, &thunks::signature(m))?;
    Ok((id, thunks::define_thunk(m, id, params, rets)?))
}

/// finalizeしたmoduleの領域は、moduleを落としても解放されない。Windowsは予約した領域の全体をコミットするので、
/// テストの終わりに明示して解放する。
fn release(m: JITModule) {
    unsafe { m.free_memory() };
}

fn params(b: &FunctionBuilder) -> Vec<cranelift_codegen::ir::Value> {
    let block = b.current_block().unwrap();
    b.block_params(block).to_vec()
}

/// `thunk`を通して`entry`に入り、`argv`を結果で書き換える。
fn run(ctx: &mut Ctx<Fast>, m: &JITModule, thunk_id: FuncId, entry: FuncId, argv: &mut [u64]) {
    let r = unsafe {
        enter(
            ctx,
            thunk(m, thunk_id),
            m.get_finalized_function(entry),
            argv.as_mut_ptr(),
        )
    };
    assert_eq!(r, Ok(()));
    assert!(detached(ctx));
}

/// 記述子から作った呼び出しが、macroで宣言したRustのエントリに引数を1つずつ渡し、結果を受け取る。
#[test]
fn mixed_int_and_float_arguments_reach_an_entry() {
    for entry in eml_runtime::entries::<eml_runtime::mode::Fast>() {
        assert!(
            ECHO::<eml_runtime::mode::Fast>()
                .iter()
                .any(|echo| echo.params == entry.params && echo.result == entry.result),
            "no echo entry has the kinds of {}",
            entry.symbol
        );
    }
    let mut m = module();
    let mut callers = Vec::new();
    for entry in ECHO::<eml_runtime::mode::Fast>() {
        let rets: Vec<Kind> = entry.result.into_iter().collect();
        let callee = declare_import(&mut m, Import::Entry(entry)).unwrap();
        let name = format!("call${}", entry.symbol);
        let id = define(&mut m, &name, entry.params, &rets, |m, b, _| {
            let args = params(b);
            let callee = m.declare_func_in_func(callee, b.func);
            let call = b.ins().call(callee, &args);
            let results = b.inst_results(call).to_vec();
            b.ins().return_(&results);
        });
        let th = define_thunk(
            &mut m,
            &format!("thunk${}", entry.symbol),
            entry.params,
            &rets,
        )
        .unwrap()
        .0;
        callers.push((entry, id, th));
    }
    m.finalize_definitions().unwrap();
    let mut ctx = ctx();
    for (entry, id, th) in callers {
        let n = entry.params.len();
        let mut argv: Vec<u64> = entry
            .params
            .iter()
            .enumerate()
            .map(|(i, kind)| match kind {
                I64 => 0x0101_0000_0000_0000u64.wrapping_mul(i as u64 + 1) + i as u64,
                F64 => (i as f64 + 0.25).to_bits(),
            })
            .collect();
        let sent = argv.clone();
        // 引数のない関数も、結果を`argv[0]`に書く
        argv.resize(n.max(1), 0);
        let mut seen = vec![0u64; n];
        ctx.set_runtime(seen.as_mut_ptr().cast());
        let r = unsafe {
            enter(
                &mut *ctx,
                thunk(&m, th),
                m.get_finalized_function(id),
                argv.as_mut_ptr(),
            )
        };
        ctx.set_runtime(std::ptr::null_mut());
        assert_eq!(r, Ok(()), "{}", entry.symbol);
        assert_eq!(seen, sent, "{}", entry.symbol);
        match entry.symbol {
            "eml_t_echo_ii_i" | "eml_t_echo_ff_i" => assert_eq!(argv[0] as i64, -2),
            "eml_t_echo_f_f" => assert_eq!(f64::from_bits(argv[0]), -1.5),
            "eml_t_echo_i_f" => assert_eq!(f64::from_bits(argv[0]), -1.25),
            "eml_t_echo_if_i" => assert_eq!(argv[0] as i64, -3),
            "eml_t_echo_ii_f" => assert_eq!(f64::from_bits(argv[0]), -2.25),
            "eml_t_echo_iif_i" => assert_eq!(argv[0] as i64, -3),
            "eml_t_echo_iii_i" => assert_eq!(argv[0] as i64, -3),
            "eml_t_echo_none_i" => assert_eq!(argv[0] as i64, -10),
            "eml_t_echo_obj_tobj" => assert_eq!(
                eml_heap::Word::from_bits(argv[0] as usize),
                eml_heap::Word::imm(-7)
            ),
            "eml_t_echo_i_i" | "eml_t_echo_f_i" => assert_eq!(argv[0] as i64, -1),
            "eml_t_echo_ff_f" => assert_eq!(f64::from_bits(argv[0]), -2.5),
            "eml_t_echo_iiii_i" => assert_eq!(argv[0] as i64, -4),
            "eml_t_echo_iiiii_i" => assert_eq!(argv[0] as i64, -5),
            "eml_t_echo6" => assert_eq!(f64::from_bits(argv[0]), -6.5),
            "eml_t_echo9" => assert_eq!(argv[0] as i64, -9),
            "eml_t_echo18" => assert_eq!(f64::from_bits(argv[0]), -18.5),
            _ => {}
        }
        assert!(detached(&ctx));
    }
    release(m);
}

/// 自分への`return_call`はスタックを伸ばさず、スタック渡しの引数が多い関数への`return_call`と、複数の値の戻りが通る。
#[test]
fn tail_calls_and_multiple_results_run() {
    let mut m = module();
    let wide = define(&mut m, "wide", &[I64; 11], &[I64, F64, I64], |_, b, _| {
        let p = params(b);
        let mut sum = p[1];
        for x in &p[2..] {
            sum = b.ins().iadd(sum, *x);
        }
        let half = b.ins().f64const(0.5);
        let one = b.ins().iconst(types::I64, 1);
        b.ins().return_(&[sum, half, one]);
    });
    let count = define(
        &mut m,
        "count",
        &[I64, I64],
        &[I64, F64, I64],
        |m, b, me| {
            let p = params(b);
            let (c, n, acc) = (p[0], p[1], p[2]);
            let done = b.create_block();
            let more = b.create_block();
            b.ins().brif(n, more, &[], done, &[]);
            b.switch_to_block(more);
            let n1 = b.ins().iadd_imm_s(n, -1);
            let a1 = b.ins().iadd(acc, n);
            let me = m.declare_func_in_func(me, b.func);
            b.ins().return_call(me, &[c, n1, a1]);
            b.switch_to_block(done);
            let wide = m.declare_func_in_func(wide, b.func);
            let mut args = vec![c, acc];
            for i in 0..10 {
                args.push(b.ins().iconst(types::I64, i));
            }
            b.ins().return_call(wide, &args);
        },
    );
    let th = define_thunk(&mut m, "thunk$count", &[I64, I64], &[I64, F64, I64])
        .unwrap()
        .0;
    m.finalize_definitions().unwrap();
    let mut ctx = ctx();
    let n = 10_000_000u64;
    let mut argv = [n, 0, 0];
    run(&mut ctx, &m, th, count, &mut argv);
    assert_eq!(argv[0], n * (n + 1) / 2 + 45);
    assert_eq!(f64::from_bits(argv[1]), 0.5);
    assert_eq!(argv[2], 1);
    release(m);
}

/// ネイティブのコード生成器が頼るCraneliftの機能が、どの対象でも動く。localなデータの物の読み、関数のアドレスを通した
/// `return_call_indirect`、あふれの印を返す演算、スタックポインタの読み、1ページより大きいフレームのinlineのstack probeである。
#[test]
fn the_code_generator_features_run() {
    const WORD: u64 = 0x0123_4567_89ab_cdef;
    const BIG_FRAME: u32 = 64 << 10;
    let mut m = module();

    let data = m
        .declare_data("word", Linkage::Local, false, false)
        .unwrap();
    let mut description = DataDescription::new();
    description.define(WORD.to_ne_bytes().into());
    description.set_align(8);
    m.define_data(data, &description).unwrap();
    let read = define(&mut m, "read", &[], &[I64], |m, b, _| {
        let gv = m.declare_data_in_func(data, b.func);
        let address = b.ins().symbol_value(types::I64, gv);
        let word = b
            .ins()
            .load(types::I64, MemFlagsData::trusted(), address, 0);
        b.ins().return_(&[word]);
    });

    let triple = define(&mut m, "triple", &[I64, I64], &[I64, I64], |_, b, _| {
        let p = params(b);
        let r = b.ins().imul_imm_s(p[1], 3);
        b.ins().return_(&[r, p[2]]);
    });
    // `bounce(ctx, n, x, sp0)`は、nが0でなければ自分のアドレスを通して`bounce(ctx, n - 1, x + 1, sp0)`へ、0なら
    // `triple(ctx, x, sp0 - sp)`へ末尾で跳ぶ。sp0は最初の`bounce`のスタックポインタで、末尾呼び出しがスタックを伸ばさなければ
    // いちばん深い`bounce`のものと等しい
    let bounce = define(
        &mut m,
        "bounce",
        &[I64, I64, I64],
        &[I64, I64],
        |m, b, me| {
            let p = params(b);
            let (c, n, x, given) = (p[0], p[1], p[2], p[3]);
            let sp = b.ins().get_stack_pointer(types::I64);
            let sp0 = b.ins().select(given, given, sp);
            let done = b.create_block();
            let more = b.create_block();
            b.ins().brif(n, more, &[], done, &[]);
            b.switch_to_block(more);
            let me = m.declare_func_in_func(me, b.func);
            let me = b.ins().func_addr(types::I64, me);
            let n1 = b.ins().iadd_imm_s(n, -1);
            let x1 = b.ins().iadd_imm_s(x, 1);
            let sig = b.import_signature(tail_signature(&[I64, I64, I64], &[I64, I64]));
            b.ins().return_call_indirect(sig, me, &[c, n1, x1, sp0]);
            b.switch_to_block(done);
            let grown = b.ins().isub(sp0, sp);
            let triple = m.declare_func_in_func(triple, b.func);
            let triple = b.ins().func_addr(types::I64, triple);
            let sig = b.import_signature(tail_signature(&[I64, I64], &[I64, I64]));
            b.ins().return_call_indirect(sig, triple, &[c, x, grown]);
        },
    );

    let overflow = define(&mut m, "overflow", &[I64, I64], &[I64; 6], |_, b, _| {
        let p = params(b);
        let (x, y) = (p[1], p[2]);
        let mut results = Vec::new();
        for (value, flag) in [
            b.ins().sadd_overflow(x, y),
            b.ins().ssub_overflow(x, y),
            b.ins().smul_overflow(x, y),
        ] {
            results.push(value);
            results.push(b.ins().uextend(types::I64, flag));
        }
        b.ins().return_(&results);
    });

    // 返すのは、スタックポインタと、スタックの枠に置いた局所の変数のアドレスである
    let sp = define(&mut m, "sp", &[], &[I64, I64], |_, b, _| {
        let slot = b.create_sized_stack_slot(cranelift_codegen::ir::StackSlotData::new(
            cranelift_codegen::ir::StackSlotKind::ExplicitSlot,
            8,
            3,
        ));
        let local = b.ins().stack_addr(types::I64, slot, 0);
        let sp = b.ins().get_stack_pointer(types::I64);
        b.ins().return_(&[sp, local]);
    });

    // 64 KiBの枠の両端に触れ、低い端から先に書く。枠が1ページより大きいので、Craneliftはinlineのstack probeを出す
    let big = define(&mut m, "big", &[], &[I64], |_, b, _| {
        let slot = b.create_sized_stack_slot(cranelift_codegen::ir::StackSlotData::new(
            cranelift_codegen::ir::StackSlotKind::ExplicitSlot,
            BIG_FRAME,
            3,
        ));
        let base = b.ins().stack_addr(types::I64, slot, 0);
        let flags = MemFlagsData::trusted();
        let one = b.ins().iconst(types::I64, 1);
        let two = b.ins().iconst(types::I64, 2);
        b.ins().store(flags, one, base, 0);
        b.ins().store(flags, two, base, BIG_FRAME as i32 - 8);
        let low = b.ins().load(types::I64, flags, base, 0);
        let high = b.ins().load(types::I64, flags, base, BIG_FRAME as i32 - 8);
        let sum = b.ins().iadd(low, high);
        b.ins().return_(&[sum]);
    });

    let thunk_read = define_thunk(&mut m, "thunk$read", &[], &[I64]).unwrap().0;
    let thunk_bounce = define_thunk(&mut m, "thunk$bounce", &[I64, I64, I64], &[I64, I64])
        .unwrap()
        .0;
    let thunk_big = define_thunk(&mut m, "thunk$big", &[], &[I64]).unwrap().0;
    let thunk_overflow = define_thunk(&mut m, "thunk$overflow", &[I64, I64], &[I64; 6])
        .unwrap()
        .0;
    let thunk_sp = define_thunk(&mut m, "thunk$sp", &[], &[I64, I64])
        .unwrap()
        .0;
    m.finalize_definitions().unwrap();

    // `big`は、まだ何も深く触れていない小さいスタックの新しいスレッドで最初に流す。Windowsはスタックをガードページ1枚ずつ
    // コミットするので、probeがなければ枠の低い端への書き込みがガードページを飛び越えて落ちる
    let (thunk_big, big) = (thunk(&m, thunk_big), m.get_finalized_function(big) as usize);
    let sum = std::thread::Builder::new()
        .stack_size(4 * BIG_FRAME as usize)
        .spawn(move || {
            let mut ctx = ctx();
            let mut argv = [0u64];
            let r = unsafe { enter(&mut *ctx, thunk_big, big as *const u8, argv.as_mut_ptr()) };
            assert_eq!(r, Ok(()));
            argv[0]
        })
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(sum, 3);

    let mut ctx = ctx();
    let mut argv = [0u64];
    run(&mut ctx, &m, thunk_read, read, &mut argv);
    assert_eq!(argv[0], WORD);
    let code = m.get_finalized_function(read) as usize;
    let word = m.get_finalized_data(data).0 as usize;
    assert!(code.abs_diff(word) < JIT_REGION_BYTES);

    let mut argv = [100_000u64, 5, 0];
    run(&mut ctx, &m, thunk_bounce, bounce, &mut argv);
    assert_eq!(argv[0], 3 * 100_005);
    assert_eq!(argv[1], 0, "return_call_indirect grew the stack");

    let edges = [i64::MAX, i64::MIN, 0, 1, -1];
    for x in edges {
        for y in edges {
            let mut argv = [x as u64, y as u64, 0, 0, 0, 0];
            run(&mut ctx, &m, thunk_overflow, overflow, &mut argv);
            let seen: Vec<(i64, bool)> = argv
                .chunks(2)
                .map(|pair| (pair[0] as i64, pair[1] != 0))
                .collect();
            let expected = vec![
                x.overflowing_add(y),
                x.overflowing_sub(y),
                x.overflowing_mul(y),
            ];
            assert_eq!(seen, expected, "{x} {y}");
        }
    }

    // RustのフレームのアドレスとSPは比べない。AddressSanitizerはRustの局所変数を
    // 偽のスタックに移すので、その差は本当のスタックの深さを表さない
    let mut argv = [0u64, 0];
    run(&mut ctx, &m, thunk_sp, sp, &mut argv);
    let (sp, local) = (argv[0], argv[1]);
    assert!(
        sp <= local && local - sp < 4096,
        "sp {sp:#x}, local {local:#x}"
    );
    release(m);
}

/// 定義してfinalizeする2つ目の回のコードが、1つ目の回のデータを読み、1つ目の回の関数を呼べる。REPLが同じmoduleに足していく形である。
#[test]
fn a_second_round_reaches_the_first() {
    let mut m = module();
    let data = m
        .declare_data("forty", Linkage::Local, false, false)
        .unwrap();
    let mut description = DataDescription::new();
    description.define(40u64.to_ne_bytes().into());
    description.set_align(8);
    m.define_data(data, &description).unwrap();
    let two = define(&mut m, "two", &[], &[I64], |_, b, _| {
        let r = b.ins().iconst(types::I64, 2);
        b.ins().return_(&[r]);
    });
    m.finalize_definitions().unwrap();

    let sum = define(&mut m, "sum", &[], &[I64], |m, b, _| {
        let c = params(b)[0];
        let gv = m.declare_data_in_func(data, b.func);
        let address = b.ins().symbol_value(types::I64, gv);
        let word = b
            .ins()
            .load(types::I64, MemFlagsData::trusted(), address, 0);
        let two = m.declare_func_in_func(two, b.func);
        let call = b.ins().call(two, &[c]);
        let r = b.inst_results(call)[0];
        let r = b.ins().iadd(word, r);
        b.ins().return_(&[r]);
    });
    let th = define_thunk(&mut m, "thunk$sum", &[], &[I64]).unwrap().0;
    m.finalize_definitions().unwrap();
    let mut ctx = ctx();
    let mut argv = [0u64];
    run(&mut ctx, &m, th, sum, &mut argv);
    assert_eq!(argv[0], 42);
    release(m);
}

/// `jit_builder`のmoduleは`JIT_REGION_BYTES`の領域に収まらない定義を`ModuleError::Allocation`で断り、panicしない。
/// 既定のmemory providerなら定義できてしまうので、`jit_builder`が領域を置かなくなるとこのテストが落ちる。
#[test]
fn a_full_region_is_an_error() {
    let mut m = module();
    let data = m
        .declare_data("too_big", Linkage::Local, false, false)
        .unwrap();
    let mut description = DataDescription::new();
    description.define_zeroinit(JIT_REGION_BYTES + 1);
    let r = m.define_data(data, &description);
    assert!(matches!(r, Err(ModuleError::Allocation { .. })), "{r:?}");
}

mod fatal {
    use super::*;

    /// `tail`のフレームをn枚積んでから`eml_fatal`を呼ぶと、`eml_enter`から誤りが返る。
    #[test]
    fn a_fatal_cuts_through_tail_frames() {
        let mut m = module();
        let fatal_entry: &Entry = eml_runtime::entries::<eml_runtime::mode::Fast>()
            .find(|e| e.symbol == "eml_fatal")
            .unwrap();
        let fatal = declare_import(&mut m, Import::Entry(fatal_entry)).unwrap();
        let deep = define(&mut m, "deep", &[I64], &[I64], |m, b, me| {
            let p = params(b);
            let (c, n) = (p[0], p[1]);
            let zero = b.create_block();
            let more = b.create_block();
            b.ins().brif(n, more, &[], zero, &[]);
            b.switch_to_block(zero);
            let fatal = m.declare_func_in_func(fatal, b.func);
            let code = b.ins().iconst(types::I64, 7);
            let site = b.ins().iconst(types::I64, 9);
            b.ins().call(fatal, &[c, code, site]);
            b.ins()
                .trap(cranelift_codegen::ir::TrapCode::unwrap_user(1));
            b.switch_to_block(more);
            let n1 = b.ins().iadd_imm_s(n, -1);
            let me = m.declare_func_in_func(me, b.func);
            let call = b.ins().call(me, &[c, n1]);
            let r = b.inst_results(call)[0];
            let r1 = b.ins().iadd_imm_s(r, 1);
            b.ins().return_(&[r1]);
        });
        let th = define_thunk(&mut m, "thunk$deep", &[I64], &[I64])
            .unwrap()
            .0;
        m.finalize_definitions().unwrap();
        let mut ctx = ctx();
        for depth in [0u64, 1, 100] {
            let mut argv = [depth];
            let r = unsafe {
                enter(
                    &mut *ctx,
                    thunk(&m, th),
                    m.get_finalized_function(deep),
                    argv.as_mut_ptr(),
                )
            };
            assert_eq!(r, Err(Fatal { code: 7, site: 9 }));
            assert!(detached(&ctx));
        }
        release(m);
    }
}

extern "C" fn import_dtor(_: *mut std::ffi::c_void) {}

extern "C" fn import_wide() -> i64 {
    0x1_FFFF_FFFB
}

extern "C" fn import_add(a: i32, b: f64, c: i32) -> i32 {
    a + (b * 4.0) as i32 + c
}

#[allow(clippy::too_many_arguments)]
extern "C" fn import_sum12(
    a: i32,
    b: i64,
    c: i32,
    d: usize,
    e0: i32,
    e1: i32,
    e2: i32,
    e3: i32,
    e4: i32,
    e5: i32,
    f: f64,
    g: f64,
) -> i64 {
    i64::from(a)
        + 2 * b
        + 3 * i64::from(c)
        + 4 * d as i64
        + 5 * i64::from(e0)
        + 6 * i64::from(e1)
        + 7 * i64::from(e2)
        + 8 * i64::from(e3)
        + 9 * i64::from(e4)
        + 10 * i64::from(e5)
        + 11 * f as i64
        + 12 * g as i64
}

/// Cの記号は`declare_import`がそのものの名前のimportとして宣言し、`I32`に`ArgumentExtension`を付けない直接の`call`は
/// CのABIに従う。dtorのアドレスは、importを指す読み取り専用のデータの物の語から読む。Cの関数を呼ぶ下ろしがこの2つに
/// 頼るので、どの対象でも成り立つことを確かめる (docs/spec/native.mdの「Cの関数の呼び出し」)。
#[test]
fn an_import_is_called_directly_and_a_dtor_address_is_read_from_data() {
    use cranelift_codegen::ir::{AbiParam, Signature};

    let mut builder = jit_builder().unwrap();
    let dtor_fn: extern "C" fn(*mut std::ffi::c_void) = import_dtor;
    builder.symbol("test_dtor", dtor_fn as *const u8);
    builder.symbol(
        "test_add",
        import_add as extern "C" fn(i32, f64, i32) -> i32 as *const u8,
    );
    builder.symbol(
        "test_wide",
        import_wide as extern "C" fn() -> i64 as *const u8,
    );
    builder.symbol(
        "test_sum12",
        import_sum12
            as extern "C" fn(i32, i64, i32, usize, i32, i32, i32, i32, i32, i32, f64, f64) -> i64
            as *const u8,
    );
    let mut m = JITModule::new(builder);

    let c_sig = |m: &JITModule, params: &[cranelift_codegen::ir::Type], ret| {
        let mut sig: Signature = m.make_signature();
        sig.params.extend(params.iter().map(|&t| AbiParam::new(t)));
        sig.returns.push(AbiParam::new(ret));
        sig
    };
    // 呼び出し側の関数。引数と結果の`i32`は`i64`で受け渡し、importとの境目の拡張は`ArgumentExtension`に頼らず生成するコードが自分で行う
    let wrapper = |m: &mut JITModule,
                   name: &str,
                   params: &[cranelift_codegen::ir::Type],
                   ret: cranelift_codegen::ir::Type,
                   body: &dyn Fn(&mut JITModule, &mut FunctionBuilder)| {
        let mut sig = m.make_signature();
        sig.params.extend(
            params
                .iter()
                .map(|&t| AbiParam::new(if t == types::I32 { types::I64 } else { t })),
        );
        sig.returns.push(AbiParam::new(if ret == types::I32 {
            types::I64
        } else {
            ret
        }));
        let id = m.declare_function(name, Linkage::Local, &sig).unwrap();
        let mut ctx = m.make_context();
        ctx.func.signature = sig;
        let mut fctx = FunctionBuilderContext::new();
        let mut b = FunctionBuilder::new(&mut ctx.func, &mut fctx);
        let block = b.create_block();
        b.append_block_params_for_function_params(block);
        b.switch_to_block(block);
        body(m, &mut b);
        b.seal_all_blocks();
        b.finalize(m.target_config());
        m.define_function(id, &mut ctx).unwrap();
        m.clear_context(&mut ctx);
        id
    };

    let void_ptr_sig = {
        let mut sig = m.make_signature();
        sig.params.push(AbiParam::new(types::I64));
        sig
    };
    let dtor_id = declare_import(&mut m, Import::C("test_dtor", void_ptr_sig.clone())).unwrap();
    // 同じ記号の2度目の宣言は、シグネチャによらず前の宣言を返す
    let other = c_sig(&m, &[], types::I32);
    assert_eq!(
        declare_import(&mut m, Import::C("test_dtor", other)).unwrap(),
        dtor_id
    );
    // dtorの語は、importのアドレスを書いた読み取り専用の記号のない物である
    let slot = m.declare_anonymous_data(false, false).unwrap();
    let mut description = DataDescription::new();
    description.define_zeroinit(8);
    let dtor_ref = m.declare_func_in_data(dtor_id, &mut description);
    description.write_function_addr(0, dtor_ref);
    m.define_data(slot, &description).unwrap();
    let add_params = [types::I32, types::F64, types::I32];
    let sig = c_sig(&m, &add_params, types::I32);
    let add_id = declare_import(&mut m, Import::C("test_add", sig)).unwrap();
    let sum_params = [
        types::I32,
        types::I64,
        types::I32,
        types::I64,
        types::I32,
        types::I32,
        types::I32,
        types::I32,
        types::I32,
        types::I32,
        types::F64,
        types::F64,
    ];
    let sig = c_sig(&m, &sum_params, types::I64);
    let sum_id = declare_import(&mut m, Import::C("test_sum12", sig)).unwrap();

    // プローブは下位32bitが-5で、上位32bitが符号ビットの並びではないi64を返す。`I32`の結果としてimportすると下位32bitだけが意味を持つ。
    // `ArgumentExtension::Sext`はどの対象でも同じように扱われるわけではないので、呼び出し側が`sextend`で結果を明示的に拡張する
    let sig = c_sig(&m, &[], types::I32);
    let wide_id = declare_import(&mut m, Import::C("test_wide", sig)).unwrap();

    let address = wrapper(&mut m, "address", &[], types::I64, &|m, b| {
        let slot = m.declare_data_in_func(slot, b.func);
        let at = b.ins().symbol_value(types::I64, slot);
        let a = b.ins().load(types::I64, MemFlagsData::trusted(), at, 0);
        b.ins().return_(&[a]);
    });
    // `i32`の引数は`ireduce`で32bitにしてから渡し、結果は`sextend`で戻す。CのABIは`i32`の引数の上位bitを定めないので、そこは確かめない
    let narrow_and_call = |m: &mut JITModule,
                           b: &mut FunctionBuilder,
                           id: FuncId,
                           kinds: &[cranelift_codegen::ir::Type],
                           ret: cranelift_codegen::ir::Type| {
        let args: Vec<_> = kinds
            .iter()
            .zip(params(b))
            .map(|(&t, v)| {
                if t == types::I32 {
                    b.ins().ireduce(types::I32, v)
                } else {
                    v
                }
            })
            .collect();
        let f = m.declare_func_in_func(id, b.func);
        let call = b.ins().call(f, &args);
        let r = b.inst_results(call)[0];
        let r = if ret == types::I32 {
            b.ins().sextend(types::I64, r)
        } else {
            r
        };
        b.ins().return_(&[r]);
    };
    let add = wrapper(&mut m, "add", &add_params, types::I32, &|m, b| {
        narrow_and_call(m, b, add_id, &add_params, types::I32)
    });
    let sum = wrapper(&mut m, "sum12", &sum_params, types::I64, &|m, b| {
        narrow_and_call(m, b, sum_id, &sum_params, types::I64)
    });
    let wide = wrapper(&mut m, "wide", &[], types::I32, &|m, b| {
        narrow_and_call(m, b, wide_id, &[], types::I32)
    });
    m.finalize_definitions().unwrap();

    let address: extern "C" fn() -> usize =
        unsafe { std::mem::transmute(m.get_finalized_function(address)) };
    assert_eq!(address(), dtor_fn as usize);

    let add: extern "C" fn(i64, f64, i64) -> i64 =
        unsafe { std::mem::transmute(m.get_finalized_function(add)) };
    assert_eq!(add(-5, 0.5, -7), i64::from(import_add(-5, 0.5, -7)));
    assert_eq!(add(-5, 0.5, -7), -10);

    let sum: extern "C" fn(i64, i64, i64, usize, i64, i64, i64, i64, i64, i64, f64, f64) -> i64 =
        unsafe { std::mem::transmute(m.get_finalized_function(sum)) };
    let got = sum(-1, -2, -3, 4, -5, -6, -7, -8, -9, -10, 11.0, 12.0);
    let want = -1 - 4 - 9 + 16 - 25 - 36 - 49 - 64 - 81 - 100 + 121 + 144;
    assert_eq!(got, want);

    let wide: extern "C" fn() -> i64 =
        unsafe { std::mem::transmute(m.get_finalized_function(wide)) };
    assert_eq!(wide(), -5);
    release(m);
}

/// Craneliftのverifierは、Core IRとLIRのverifierと同じく、debug assertionsを持つビルドでだけ走る。
#[test]
fn the_verifier_runs_only_with_debug_assertions() {
    let isa = eml_native::abi::isa(false).expect("the machine has an ISA");
    assert_eq!(isa.flags().enable_verifier(), cfg!(debug_assertions));
}

/// `crates/`の下のファイルの中身。
fn crate_file(path: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// `crates/<dir>`の下のRustのファイルすべての、名前と中身。
fn crate_sources(dir: &str) -> Vec<(String, String)> {
    fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .expect("the source directory reads")
            .map(|entry| entry.expect("a directory entry reads").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let text = std::fs::read_to_string(&path).expect("a source file reads");
                out.push((path.display().to_string(), text));
            }
        }
    }
    let mut out = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(dir),
        &mut out,
    );
    out
}

/// 行ごとに`//`から後を落とす。
fn without_comments(text: &str) -> String {
    text.lines()
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 最上位の`,`で分ける。
fn split_top(list: &str) -> Vec<&str> {
    let (mut depth, mut from, mut out) = (0, 0, Vec::new());
    for (i, c) in list.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&list[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(&list[from..]);
    out.into_iter()
        .filter(|item| !item.trim().is_empty())
        .collect()
}

/// `use`の木の、葉のパス。前の`::`は落とす。`as`の別名はそのまま残すので、呼ぶ側が見分けられる。
fn use_leaves(tree: &str, out: &mut Vec<String>) {
    let tree = tree.trim().trim_start_matches("::");
    match tree.find('{') {
        Some(open) => {
            let prefix = &tree[..open];
            let inner = &tree[open + 1..tree.rfind('}').expect("a use tree closes its brace")];
            for item in split_top(inner) {
                use_leaves(&format!("{}{}", prefix.trim(), item.trim()), out);
            }
        }
        None => out.push(tree.split_whitespace().collect::<Vec<_>>().join(" ")),
    }
}

/// 項目の頭に書いた`<keyword>`か。前が行の始め、`pub`、`pub(..)`の`)`、`;`、`{`、`}`なら頭とみる。
fn at_item_head(text: &str, at: usize) -> bool {
    let before = text[..at].trim_end_matches([' ', '\t']);
    before.is_empty()
        || before.ends_with(['\n', ';', '{', '}', ')'])
        || (before.ends_with("pub") && !before[..before.len() - 3].ends_with(is_ident))
}

/// `use`の文と`extern crate`の文。範囲と木 (`extern crate`は`crate`の後ろ) と、`extern crate`かどうか。`pub use`も含む。
fn use_items(text: &str) -> Vec<(usize, usize, String, bool)> {
    let mut out = Vec::new();
    for (keyword, external) in [("use ", false), ("extern crate ", true)] {
        for (start, _) in text.match_indices(keyword) {
            if text[..start].ends_with(is_ident) || !at_item_head(text, start) {
                continue;
            }
            let end = start + text[start..].find(';').expect("a use item ends");
            let tree = text[start + keyword.len()..end].trim().to_string();
            out.push((start, end, tree, external));
        }
    }
    out.sort_by_key(|item| item.0);
    out
}

/// `text`が識別子`name`を含むか。
fn mentions(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        !text[..at].ends_with(is_ident) && !text[at + name.len()..].starts_with(is_ident)
    })
}

/// `text`の`use <root>::…;`の葉のパス。`pub use`、`::<root>::`、`{…}`で始まる木も含む。
fn imports(text: &str, root: &str) -> Vec<String> {
    let text = without_comments(text);
    let needle = format!("{root}::");
    let mut out = Vec::new();
    for (_, _, tree, external) in use_items(&text) {
        if external {
            continue;
        }
        let mut leaves = Vec::new();
        use_leaves(&tree, &mut leaves);
        out.extend(leaves.into_iter().filter(|leaf| leaf.starts_with(&needle)));
    }
    out
}

/// `use`の文と`extern crate`の文を空白にした`text`。
fn without_uses(text: &str) -> String {
    let mut out = text.to_string().into_bytes();
    for (start, end, _, _) in use_items(text) {
        for byte in &mut out[start..end] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn is_screaming(name: &str) -> bool {
    name.chars().any(|c| c.is_ascii_uppercase())
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

fn is_type(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase()) && !is_screaming(name)
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `text`の中の`<prefix><識別子>`の識別子。
fn names_after(text: &str, prefix: &str) -> Vec<String> {
    paths_after(text, prefix)
        .into_iter()
        .filter_map(|path| path.split("::").next().map(str::to_string))
        .filter(|name| !name.is_empty())
        .collect()
}

/// `text`の中の`<prefix>`に続くパス`a::b::c`。`::<`や`::{`の前で止まる。`prefix`の前が識別子の文字なら数えない。
/// 前が`::`なら数えるので、`::eml_runtime::`や`std::mem::size_of::<`も読む。
fn paths_after(text: &str, prefix: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (at, _) in text.match_indices(prefix) {
        if text[..at].ends_with(is_ident) {
            continue;
        }
        let rest = &text[at + prefix.len()..];
        let mut path = String::new();
        let mut chars = rest.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            if is_ident(c) {
                path.push(c);
            } else if rest[i..].starts_with("::")
                && rest[i + 2..].starts_with(|c: char| is_ident(c) && !c.is_ascii_digit())
            {
                path.push_str("::");
                chars.next();
            } else {
                break;
            }
        }
        if !path.is_empty() {
            out.push(path);
        }
    }
    out
}

/// 型の書き方`text`が名指す型の名前。パスは最後の名前を取り、総称の引数、組、配列、ポインタの中も見る。小文字で
/// 始まる名前 (`u8`、`const`) は数えない。
fn type_names(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if is_ident(c) {
            word.push(c);
            continue;
        }
        let qualifies = c == ':' && chars.peek() == Some(&':');
        if qualifies {
            chars.next();
        } else if word.starts_with(|c: char| c.is_ascii_uppercase()) {
            out.push(word.clone());
        }
        word.clear();
    }
    if word.starts_with(|c: char| c.is_ascii_uppercase()) {
        out.push(word);
    }
    out
}

/// `text`の`at`から、深さ0の`close`か`,`の手前まで。`(`と`<`と`[`で深くなる。
fn argument(text: &str, close: char) -> &str {
    let mut depth = 0i32;
    for (i, c) in text.char_indices() {
        match c {
            '(' | '<' | '[' => depth += 1,
            ')' | '>' | ']' if depth > 0 => depth -= 1,
            c if depth == 0 && (c == close || c == ',') => return &text[..i],
            _ => {}
        }
    }
    text
}

/// コンパイラの側が値を作り、ライブラリの側が読む関数。完全なパスと、`text()`に要る行の頭。
const ENCODERS: &[(&str, &str)] = &[
    ("eml_runtime::image::at_word", "encode at_word("),
    ("eml_runtime::image::sig_word", "encode sig_word("),
    ("eml_runtime::image::mask_bytes", "encode mask_bytes("),
    ("eml_runtime::image::c_param_class", "encode c_param_class("),
    ("eml_runtime::image::c_ret_class", "encode c_ret_class("),
    ("eml_extern::CInt::code", "encode CInt::code("),
];

/// `eml_native`が名指してよい、値を作らない`eml_runtime`の関数と、その理由。完全なパスで書く。
const HOST_FUNCTIONS: &[(&str, &str)] = &[
    (
        "eml_runtime::entries",
        "the JIT host walks the entry table in its own process; generated code names entries by symbol, and each symbol has an `entry` line",
    ),
    (
        "eml_runtime::run::run",
        "the run driver, called by the JIT host in its own process; the object never names it",
    ),
];

/// `eml_extern`と`eml_cabi`の公開の関数のうち、整数を返すが符号ではないものと、その理由。完全なパスで書く。
const NOT_ENCODERS: &[(&str, &str)] = &[(
    "eml_extern::RuntimeEntry::arity",
    "the length of `params`, which each `extern entry` line carries",
)];

/// `eml_native`が名指してよい、`text()`の行を持たない大文字の名前と、その理由。
const EXCLUDED_CONSTANTS: &[(&str, &str)] = &[(
    "SUPPORTED",
    "a host fact (does this target run native code); it is true on every target a library is built for",
)];

/// 配置の行を求めない型と、その理由。中の総称の引数は求める。
const STD_TYPES: &[(&str, &str)] = &[
    (
        "Option",
        "a std type; its layout is the compiler's, and its arguments are still read",
    ),
    (
        "Vec",
        "a std type; its layout is the compiler's, and its arguments are still read",
    ),
    (
        "Box",
        "a std type; its layout is the compiler's, and its arguments are still read",
    ),
];

/// `eml_extern`と`eml_cabi`の公開の関数のうち、整数か整数の`Option`を返すものの完全なパス。コンパイラの側が
/// コードかデータに書く値を作る関数は整数を返すので、ここから符号を漏れなく選べる。型の中の関数は`<crate>::<型>::<名前>`、
/// 外の関数は`<crate>::<名前>`とする。字下げのない`impl`の行が型を決める。
fn integer_functions() -> Vec<String> {
    const INTEGERS: &[&str] = &[
        "u8", "u16", "u32", "u64", "usize", "i8", "i16", "i32", "i64", "isize",
    ];
    let mut out = Vec::new();
    for krate in ["eml_extern", "eml_cabi"] {
        for (file, source) in crate_sources(&format!("{krate}/src")) {
            if file.contains("/tests") {
                continue;
            }
            let mut owner: Option<String> = None;
            for line in without_comments(&source).lines() {
                if let Some(rest) = line.strip_prefix("impl") {
                    let head = rest.split('{').next().unwrap_or("");
                    let ty = head.rsplit(" for ").next().unwrap_or(head);
                    owner = type_names(ty).into_iter().next();
                    continue;
                }
                if line.starts_with(|c: char| !c.is_whitespace()) && !line.starts_with('}') {
                    owner = None;
                }
                let trimmed = line.trim_start();
                let Some(rest) = trimmed
                    .strip_prefix("pub fn ")
                    .or_else(|| trimmed.strip_prefix("pub const fn "))
                else {
                    continue;
                };
                let name: String = rest.chars().take_while(|&c| is_ident(c)).collect();
                let ret = rest
                    .split("->")
                    .nth(1)
                    .map(|ret| {
                        ret.split('{')
                            .next()
                            .unwrap_or("")
                            .split(" where")
                            .next()
                            .unwrap_or("")
                            .trim()
                    })
                    .unwrap_or("");
                let ret = ret
                    .strip_prefix("Option<")
                    .and_then(|ret| ret.strip_suffix('>'))
                    .unwrap_or(ret);
                if INTEGERS.contains(&ret) {
                    let indented = line.starts_with(char::is_whitespace);
                    out.push(match (&owner, indented) {
                        (Some(owner), true) => format!("{krate}::{owner}::{name}"),
                        _ => format!("{krate}::{name}"),
                    });
                }
            }
        }
    }
    out
}

/// ABIの識別子の文が、生成したコードの頼る事実をすべて名指すか (docs/spec/native.mdの「ABIの識別子」)。名指すものは
/// 次から機械的に集める。
/// (a) `mem.rs`が`eml_heap`から取り込む名前と、取り込んだ型やmoduleの項目。
/// (b) `eml_native`が`eml_runtime`のどのmoduleからでも取り込むか名指す、大文字の定数、型に付いた定数 (`DoorRow::ABSENT`、
/// `Kind::I64`)、関数。関数は完全なパスで`ENCODERS`か`HOST_FUNCTIONS`に載っていなければならない。`eml_runtime::`で
/// 始まらない木の`use`と`extern crate`(crateの別名を含む)、glob、moduleの取り込み、`as`の別名は断る。どれも名前を隠し、
/// 走査が見落とすためである。`abi`のmoduleの名前は識別子そのものなので除く。
/// (c) `eml_runtime/src/image.rs`の公開の定数すべてと、`eml_extern`と`eml_cabi`の整数を返す公開の関数すべて。関数は
/// `ENCODERS`か`NOT_ENCODERS`に載っていなければならない。
/// (d) `eml_native`が`offset_of!`、`size_of::<`、`align_of::<`、`Layout::new::<`に渡す型 (パスで書いた呼び出しも、
/// 総称の引数の中も見る) と、`image.rs`の`#[repr(C)]`と`#[repr(C, ..)]`の型。`size_of_val`は型を書かないので断る。
#[test]
fn the_text_names_every_shared_item() {
    let text = eml_runtime::abi::text();
    let has = |line: &str| text.lines().any(|l| l.starts_with(line));
    let mut missing = Vec::new();
    let mut refused = Vec::new();

    // (a)
    let mem = without_comments(&crate_file("eml_native/src/mem.rs"));
    let heap = imports(&mem, "eml_heap");
    assert!(heap.len() > 4, "{heap:?}");
    for path in &heap {
        let name = path.rsplit("::").next().expect("a path has a last name");
        if is_screaming(name) {
            if !has(&format!("heap {name}=")) && !has(&format!("ctx {name}=")) {
                missing.push(format!("heap {name}"));
            }
        } else {
            for member in names_after(&mem, &format!("{name}::")) {
                let line = format!("heap {name}::{member}");
                let named = text.lines().any(|l| {
                    l.strip_prefix(&line)
                        .is_some_and(|rest| rest.starts_with(['=', '(', '.']))
                });
                if !named {
                    missing.push(line);
                }
            }
        }
    }

    // (b)
    let sources = crate_sources("eml_native/src");
    let mut constants = Vec::new();
    let mut members = Vec::new();
    let mut functions = Vec::new();
    for (file, source) in &sources {
        let code = without_comments(source);
        let body = without_uses(&code);
        let mut paths: Vec<(String, bool)> = Vec::new();
        for (_, _, tree, external) in use_items(&code) {
            if !mentions(&tree, "eml_runtime") {
                continue;
            }
            if external {
                refused.push(format!("{file}: `extern crate {tree}`"));
                continue;
            }
            let mut leaves = Vec::new();
            use_leaves(&tree, &mut leaves);
            for leaf in leaves {
                if leaf.starts_with("eml_runtime::") {
                    paths.push((leaf, true));
                } else if mentions(&leaf, "eml_runtime") {
                    refused.push(format!("{file}: `use {leaf}`"));
                }
            }
        }
        paths.extend(
            paths_after(&body, "eml_runtime::")
                .into_iter()
                .map(|path| (format!("eml_runtime::{path}"), false)),
        );
        let mut types = Vec::new();
        for (path, imported) in paths {
            if path.contains(" as ") {
                refused.push(format!("{file}: alias `{path}`"));
                continue;
            }
            let mut segments: Vec<&str> = path.split("::").skip(1).collect();
            if segments.last() == Some(&"self") {
                segments.pop();
            }
            let Some(&last) = segments.last() else {
                refused.push(format!("{file}: `{path}`"));
                continue;
            };
            let owner = &segments[..segments.len() - 1];
            if last == "*" {
                refused.push(format!("{file}: glob `{path}`"));
            } else if segments.first() == Some(&"abi") {
                // 識別子そのもの
            } else if let Some(ty) = owner.iter().rev().find(|s| is_type(s)) {
                // 型の項目。大文字なら型に付いた定数か変種で、行を求める。小文字の関数は型の配置が(d)の対象である
                if is_screaming(last) {
                    members.push(format!("{ty}::{last}"));
                }
            } else if is_screaming(last) {
                if !EXCLUDED_CONSTANTS.iter().any(|(name, _)| *name == last) {
                    constants.push(last.to_string());
                }
            } else if is_type(last) {
                types.push(last.to_string());
            } else if imported && !paths_after(&body, &format!("{last}::")).is_empty() {
                refused.push(format!("{file}: module import `{path}`"));
            } else {
                functions.push((
                    file.clone(),
                    format!("eml_runtime::{}", segments.join("::")),
                ));
            }
        }
        for ty in types {
            for name in names_after(&body, &format!("{ty}::")) {
                if is_screaming(&name) {
                    members.push(format!("{ty}::{name}"));
                }
            }
        }
    }
    assert!(constants.len() > 4, "{constants:?}");
    for name in &members {
        if !has(&format!("const {name}=")) {
            missing.push(format!("const {name}"));
        }
    }
    for (file, path) in &functions {
        let encoder = ENCODERS.iter().any(|(encoder, _)| encoder == path);
        if !encoder && !HOST_FUNCTIONS.iter().any(|(host, _)| host == path) {
            refused.push(format!(
                "{file}: function `{path}` is neither in ENCODERS nor in HOST_FUNCTIONS"
            ));
        }
    }

    // (c)
    let image = crate_file("eml_runtime/src/image.rs");
    for line in image.lines() {
        if let Some(rest) = line.strip_prefix("pub const ") {
            let name: String = rest.chars().take_while(|&c| is_ident(c)).collect();
            if is_screaming(&name) {
                constants.push(name);
            }
        }
    }
    for name in &constants {
        if !has(&format!("const {name}=")) {
            missing.push(format!("const {name}"));
        }
    }
    let integers = integer_functions();
    assert!(
        integers.iter().any(|path| path == "eml_extern::CInt::code"),
        "{integers:?}"
    );
    for path in &integers {
        let encoder = ENCODERS.iter().any(|(encoder, _)| encoder == path);
        if !encoder && !NOT_ENCODERS.iter().any(|(other, _)| other == path) {
            refused.push(format!(
                "`{path}` returns an integer and is neither in ENCODERS nor in NOT_ENCODERS"
            ));
        }
    }
    for (path, _) in NOT_ENCODERS {
        assert!(integers.iter().any(|p| p == path), "{path} is stale");
    }
    for (path, line) in ENCODERS {
        if !has(line) {
            missing.push(format!("{line} ({path})"));
        }
    }

    // (d)
    let mut types = Vec::new();
    for (file, source) in &sources {
        let code = without_comments(source);
        for (prefix, close) in [
            ("offset_of!(", ')'),
            ("size_of::<", '>'),
            ("align_of::<", '>'),
            ("Layout::new::<", '>'),
        ] {
            for (at, _) in code.match_indices(prefix) {
                if code[..at].ends_with(is_ident) {
                    continue;
                }
                let arg = argument(&code[at + prefix.len()..], close);
                if !arg.contains(is_ident) {
                    refused.push(format!(
                        "{file}: a type the scan cannot read: `{prefix}{arg}`"
                    ));
                }
                types.extend(type_names(arg));
            }
        }
        if mentions(&code, "size_of_val") {
            refused.push(format!("{file}: `size_of_val` writes no type"));
        }
    }
    types.retain(|name| !STD_TYPES.iter().any(|(std, _)| std == name));
    let lines: Vec<&str> = image.lines().map(str::trim).collect();
    for (i, line) in lines.iter().enumerate() {
        let Some(rest) = line.strip_prefix("#[repr(C)]").or_else(|| {
            line.strip_prefix("#[repr(C,")
                .map(|r| r.split_once(")]").map_or(r, |(_, after)| after))
        }) else {
            continue;
        };
        let item = if rest.contains("struct ") {
            rest.trim()
        } else {
            lines[i + 1..]
                .iter()
                .find(|line| !line.starts_with("#["))
                .expect("an item follows its attribute")
        };
        let name = item
            .strip_prefix("pub struct ")
            .expect("a repr(C) item of image.rs is a public struct");
        types.push(name.chars().take_while(|&c| is_ident(c)).collect());
    }
    assert!(types.len() > 10, "{types:?}");
    for name in &types {
        if !has(&format!("layout {name}=")) {
            missing.push(format!("layout {name}"));
        }
    }

    refused.sort();
    refused.dedup();
    missing.sort();
    missing.dedup();
    assert!(
        refused.is_empty() && missing.is_empty(),
        "the scan cannot read {refused:?}; the ABI text of crates/eml_runtime/src/abi.rs has no line for {missing:?}"
    );
}
