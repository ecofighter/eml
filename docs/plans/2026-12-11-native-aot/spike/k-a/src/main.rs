use cranelift_codegen::ir::{
    types, AbiParam, ExtFuncData, ExternalName, InstBuilder, MemFlagsData, Signature, UserExternalName,
    UserFuncName,
};
use cranelift_codegen::isa::CallConv;
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{default_libcall_names, DataDescription, FuncId, Linkage, Module};
use cranelift_object::{ObjectBuilder, ObjectModule};

fn sig(conv: CallConv, n: usize) -> Signature {
    let mut s = Signature::new(conv);
    for _ in 0..n {
        s.params.push(AbiParam::new(types::I64));
    }
    s.returns.push(AbiParam::new(types::I64));
    s
}

fn main() {
    let out = std::env::args().nth(1).unwrap();
    let long: usize = std::env::args().nth(2).unwrap().parse().unwrap();
    let mut f = settings::builder();
    f.set("is_pic", &std::env::args().nth(4).unwrap()).unwrap();
    f.set("use_colocated_libcalls", "true").unwrap();
    f.set("opt_level", "speed").unwrap();
    f.set("preserve_frame_pointers", "true").unwrap();
    f.set("enable_probestack", "true").unwrap();
    f.set("probestack_strategy", "inline").unwrap();
    let triple = std::env::args().nth(3).unwrap();
    let isa = if triple == "native" { cranelift_native::builder().unwrap() } else { cranelift_codegen::isa::lookup(triple.parse().unwrap()).unwrap() }.finish(settings::Flags::new(f)).unwrap();
    let cconv = isa.default_call_conv();
    let mut ob = ObjectBuilder::new(isa, "k1", default_libcall_names()).unwrap();
    ob.per_function_section(std::env::args().nth(5).unwrap() == "sections");
    let mut m = ObjectModule::new(ob);

    let tail1 = sig(CallConv::Tail, 1);
    let c1 = sig(cconv, 1);
    let c2 = sig(cconv, 2);
    let rt_add = m.declare_function("eml_x_add", Linkage::Import, &c1).unwrap();
    let c_two = m.declare_function("c_two", Linkage::Import, &c1).unwrap();
    let puts = m.declare_function("puts", Linkage::Import, &c1).unwrap();
    let f1 = m
        .declare_function("eml$f$3amap$40$5bInt$2c$20String$5d", Linkage::Hidden, &tail1)
        .unwrap();
    let f2 = m.declare_function("eml$f$3atwo", Linkage::Hidden, &tail1).unwrap();
    let long_name = format!("eml${}", "a".repeat(long));
    let g = m.declare_function(&long_name, Linkage::Hidden, &tail1).unwrap();
    let thunk = m.declare_function("eml$eml$24thunk$241$241", Linkage::Local, &c2).unwrap();
    let slot = m.declare_data("eml$v$3ax", Linkage::Local, true, false).unwrap();
    let dslot = m.declare_data("eml$d$3aputs", Linkage::Local, false, false).unwrap();
    let mark = m.declare_data("eml_abi_0123456789abcdef", Linkage::Import, false, false).unwrap();

    let mut fc = FunctionBuilderContext::new();
    let tc = m.target_config();
    let import = |m: &mut ObjectModule, func: &mut cranelift_codegen::ir::Function, id: FuncId, s: &Signature| {
        let _ = m;
        let signature = func.import_signature(s.clone());
        let name = func.declare_imported_user_function(UserExternalName { namespace: 0, index: id.as_u32() });
        func.import_function(ExtFuncData { name: ExternalName::user(name), signature, colocated: true, patchable: false })
    };

    // f1(x) = return_call f2(eml_x_add(x))
    let mut ctx = m.make_context();
    ctx.func.signature = tail1.clone();
    ctx.func.name = UserFuncName::user(0, f1.as_u32());
    {
        let mut b = FunctionBuilder::new(&mut ctx.func, &mut fc);
        let blk = b.create_block();
        b.append_block_params_for_function_params(blk);
        b.switch_to_block(blk);
        let x = b.block_params(blk)[0];
        let add = import(&mut m, b.func, rt_add, &c1);
        let call = b.ins().call(add, &[x]);
        let r = b.inst_results(call)[0];
        let two = m.declare_func_in_func(f2, b.func);
        b.ins().return_call(two, &[r]);
        b.seal_all_blocks();
        b.finalize(tc);
    }
    m.define_function(f1, &mut ctx).unwrap();
    m.clear_context(&mut ctx);

    // f2(x) = g(x + slot + c_two/1(x) + c_two/2(x, x)) and checks the dtor slot against nothing (just loads it)
    ctx.func.signature = tail1.clone();
    ctx.func.name = UserFuncName::user(0, f2.as_u32());
    {
        let mut b = FunctionBuilder::new(&mut ctx.func, &mut fc);
        let blk = b.create_block();
        b.append_block_params_for_function_params(blk);
        b.switch_to_block(blk);
        let x = b.block_params(blk)[0];
        let gv = m.declare_data_in_func(slot, b.func);
        let addr = b.ins().symbol_value(types::I64, gv);
        let v = b.ins().load(types::I64, MemFlagsData::trusted(), addr, 0);
        let a = import(&mut m, b.func, c_two, &c1);
        let call = b.ins().call(a, &[x]);
        let r1 = b.inst_results(call)[0];
        let a2 = import(&mut m, b.func, c_two, &c2);
        let call = b.ins().call(a2, &[x, x]);
        let r2 = b.inst_results(call)[0];
        let dgv = m.declare_data_in_func(dslot, b.func);
        let daddr = b.ins().symbol_value(types::I64, dgv);
        let dtor = b.ins().load(types::I64, MemFlagsData::trusted(), daddr, 0);
        let zero = b.ins().iconst(types::I64, 0);
        let nz = b.ins().icmp(cranelift_codegen::ir::condcodes::IntCC::NotEqual, dtor, zero);
        let nz = b.ins().uextend(types::I64, nz);
        let s = b.ins().iadd(x, v);
        let s = b.ins().iadd(s, r1);
        let s = b.ins().iadd(s, r2);
        let s = b.ins().iadd(s, nz);
        let gg = m.declare_func_in_func(g, b.func);
        b.ins().return_call(gg, &[s]);
        b.seal_all_blocks();
        b.finalize(tc);
    }
    m.define_function(f2, &mut ctx).unwrap();
    m.clear_context(&mut ctx);

    // g(x) = x * 2
    ctx.func.signature = tail1.clone();
    ctx.func.name = UserFuncName::user(0, g.as_u32());
    {
        let mut b = FunctionBuilder::new(&mut ctx.func, &mut fc);
        let blk = b.create_block();
        b.append_block_params_for_function_params(blk);
        b.switch_to_block(blk);
        let x = b.block_params(blk)[0];
        let r = b.ins().iadd(x, x);
        b.ins().return_(&[r]);
        b.seal_all_blocks();
        b.finalize(tc);
    }
    m.define_function(g, &mut ctx).unwrap();
    m.clear_context(&mut ctx);

    // thunk(code, argv) = call_indirect tail code(argv[0])
    ctx.func.signature = c2.clone();
    ctx.func.name = UserFuncName::user(0, thunk.as_u32());
    {
        let mut b = FunctionBuilder::new(&mut ctx.func, &mut fc);
        let blk = b.create_block();
        b.append_block_params_for_function_params(blk);
        b.switch_to_block(blk);
        let code = b.block_params(blk)[0];
        let argv = b.block_params(blk)[1];
        let x = b.ins().load(types::I64, MemFlagsData::trusted(), argv, 0);
        let s = b.import_signature(tail1.clone());
        let call = b.ins().call_indirect(s, code, &[x]);
        let r = b.inst_results(call)[0];
        b.ins().return_(&[r]);
        b.seal_all_blocks();
        b.finalize(tc);
    }
    m.define_function(thunk, &mut ctx).unwrap();

    // data
    let mut d = DataDescription::new();
    d.define_zeroinit(8);
    d.set_align(8);
    m.define_data(slot, &d).unwrap();

    let mut d = DataDescription::new();
    d.define(vec![0u8; 8].into_boxed_slice());
    d.set_align(8);
    let r = m.declare_func_in_data(puts, &mut d);
    d.write_function_addr(0, r);
    m.define_data(dslot, &d).unwrap();

    let blob = m.declare_anonymous_data(false, false).unwrap();
    let mut d = DataDescription::new();
    d.define(b"hi\0xyz\0".to_vec().into_boxed_slice());
    m.define_data(blob, &d).unwrap();

    let root = m.declare_data("eml_app", Linkage::Hidden, false, false).unwrap();
    let mut d = DataDescription::new();
    d.define(vec![0u8; 48].into_boxed_slice());
    d.set_align(8);
    let gv = m.declare_data_in_data(mark, &mut d);
    d.write_data_addr(0, gv, 0);
    let r = m.declare_func_in_data(thunk, &mut d);
    d.write_function_addr(8, r);
    let r = m.declare_func_in_data(f1, &mut d);
    d.write_function_addr(16, r);
    let gv = m.declare_data_in_data(blob, &mut d);
    d.write_data_addr(24, gv, 3);
    let r = m.declare_func_in_data(puts, &mut d);
    d.write_function_addr(32, r);
    let gv = m.declare_data_in_data(slot, &mut d);
    d.write_data_addr(40, gv, 0);
    m.define_data(root, &d).unwrap();

    let obj = m.finish().emit().unwrap();
    std::fs::write(out, obj).unwrap();
}
