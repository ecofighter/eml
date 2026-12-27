//! 入りのブロックで計算できる純粋な命令を、下ろした後に入りのブロックへ移す(docs/spec/native.mdの「入りのブロックへの移動」)。
//! CraneliftのGVNは、表にない純粋な節点を入れるたびに、その節点が使えるブロックを支配木の道のスタックから線形に探す。
//! 入りのブロックで使える節点を深いブロックから入れると、その探しが関数の長さとともに伸びる。移した命令はもう入りの
//! ブロックにあるので、探しは道の根で終わる。elaborationは命令を使う所に置き直すので、コードは変わらない。
use cranelift_codegen::ir::{Block, Function, Inst, Opcode, ValueDef};

/// 入りのブロックの外の命令のうち、移してよいものを、レイアウトの順に入りのブロックの終端の直前へ移す。
/// 終端の前に置くので、移した命令は入りのどの定義よりも後になる。レイアウトの順に移すので、先に移した命令を引数に
/// 持つ命令は、その命令の後に置かれる。
pub(super) fn hoist(func: &mut Function) {
    let Some(entry) = func.layout.entry_block() else {
        return;
    };
    let Some(terminator) = func.layout.last_inst(entry) else {
        return;
    };
    let blocks: Vec<_> = func
        .layout
        .blocks()
        .filter(|&block| block != entry)
        .collect();
    for block in blocks {
        let mut next = func.layout.first_inst(block);
        while let Some(inst) = next {
            next = func.layout.next_inst(inst);
            if movable(func, inst, entry) {
                func.layout.remove_inst(inst);
                func.layout.insert_inst(inst, terminator);
            }
        }
    }
}

/// 命令`inst`を入りのブロック`entry`へ移してよいか。
fn movable(func: &Function, inst: Inst, entry: Block) -> bool {
    if func.dfg.inst_results(inst).len() != 1 {
        return false;
    }
    let opcode = func.dfg.insts[inst].opcode();
    let effects = opcode.can_load()
        || opcode.can_store()
        || opcode.can_trap()
        || opcode.other_side_effects()
        || opcode.is_call()
        || opcode.is_branch()
        || opcode.is_terminator()
        || opcode.is_return();
    // これらはどこで読むかで値が変わる
    let placed = matches!(
        opcode,
        Opcode::GetStackPointer
            | Opcode::GetFramePointer
            | Opcode::GetReturnAddress
            | Opcode::GetPinnedReg
    );
    if effects || placed {
        return false;
    }
    func.dfg.inst_values(inst).all(|value| {
        match func.dfg.value_def(func.dfg.resolve_aliases(value)) {
            ValueDef::Result(def, _) => func.layout.inst_block(def) == Some(entry),
            ValueDef::Param(block, _) => block == entry,
            ValueDef::Union(..) => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use cranelift_codegen::ir::condcodes::IntCC;
    use cranelift_codegen::ir::{
        AbiParam, Function, InstBuilder, Opcode, Signature, StackSlotData, StackSlotKind,
        UserFuncName, types,
    };
    use cranelift_codegen::isa::{CallConv, TargetFrontendConfig};
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};

    use super::hoist;
    use crate::{abi, mem};

    #[test]
    fn hoist_moves_entry_pure_instructions() {
        let mut signature = Signature::new(CallConv::SystemV);
        signature.params.push(AbiParam::new(types::I64));
        signature.returns.push(AbiParam::new(types::I64));
        signature.returns.push(AbiParam::new(types::I8));
        let mut func = Function::with_name_signature(UserFuncName::testcase("hoisted"), signature);
        let mut fctx = FunctionBuilderContext::new();
        let mut b = FunctionBuilder::new(&mut func, &mut fctx);
        let entry = b.create_block();
        let later = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        let param = b.block_params(entry)[0];
        b.ins().jump(later, &[]);
        b.switch_to_block(later);
        // スタックの枠からの読み出しは、枠のアドレスの`stack_addr`と`load`に下りる
        let slot = b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 8, 3));
        let loaded = mem::load_out(&mut b, slot, 0);
        let seven = b.ins().iconst(types::I64, 7);
        let equal = b.ins().icmp(IntCC::Equal, param, seven);
        b.ins().return_(&[loaded, equal]);
        b.seal_all_blocks();
        b.finalize(TargetFrontendConfig {
            default_call_conv: CallConv::SystemV,
            pointer_width: target_lexicon::PointerWidth::U64,
            page_size_align_log2: 12,
        });

        hoist(&mut func);

        let def = |value| func.dfg.value_def(value).unwrap_inst();
        let entry_insts: Vec<_> = func.layout.block_insts(entry).collect();
        // `stack_addr`は引数を持たないので移る。`icmp`の引数の`iconst`は先に移るので、`icmp`も移る
        let [address, first, second, jump] = entry_insts[..] else {
            panic!("the entry block holds {entry_insts:?}");
        };
        assert_eq!(func.dfg.insts[address].opcode(), Opcode::StackAddr);
        assert_eq!((first, second), (def(seven), def(equal)));
        assert!(func.dfg.insts[jump].opcode().is_terminator());
        // `load`は読むので、その場に残る
        let later_insts: Vec<_> = func.layout.block_insts(later).collect();
        assert_eq!(later_insts.len(), 2);
        assert_eq!(later_insts[0], def(loaded));
        let cpu = cranelift_codegen::isa::lookup(target_lexicon::Triple::host())
            .expect("Cranelift supports this machine");
        let isa = abi::isa(cpu, abi::Imports::Absolute).expect("the flags make an ISA");
        cranelift_codegen::verify_function(&func, isa.flags())
            .expect("the hoisted function verifies");
    }
}
