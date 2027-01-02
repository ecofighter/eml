//! 純粋な命令を、下ろした後に根のブロックへ移す(docs/spec/native.mdの「入りのブロックへの移動」)。
//! CraneliftのGVNは、表にない純粋な節点を入れるたびに、その節点が使えるブロックを支配木の道のスタックから線形に探す。
//! 浅いブロックで使える節点を深いブロックから入れると、その探しが関数の長さとともに伸びる。移した命令はもう根に
//! あるので、探しは深くまで進まない。elaborationは命令を使う所に置き直すので、コードは変わらない。
use cranelift_codegen::ir::{Block, Function, Inst, Opcode, ValueDef};

/// 移してよい命令を、レイアウトの順に`roots`のどれかの終端の直前へ移す。`roots`は浅い順に並び、どの根も次の根を
/// 支配する。空なら何も移さない。終端の前に置くので、移した命令は根のどの定義よりも後になる。レイアウトの順に移すので、
/// 先に移した命令を引数に持つ命令は、その命令の後に置かれる。
pub(super) fn hoist(func: &mut Function, roots: &[Block]) {
    if roots.is_empty() {
        return;
    }
    let blocks: Vec<_> = func.layout.blocks().collect();
    for block in blocks {
        let mut next = func.layout.first_inst(block);
        while let Some(inst) = next {
            next = func.layout.next_inst(inst);
            let Some(root) = root_of(func, inst, roots) else {
                continue;
            };
            // `block`が行き先か、それより浅い根なら、命令はもう十分に浅い
            if roots[..=root].contains(&block) {
                continue;
            }
            let Some(terminator) = func.layout.last_inst(roots[root]) else {
                continue;
            };
            func.layout.remove_inst(inst);
            func.layout.insert_inst(inst, terminator);
        }
    }
}

/// 純粋な命令`inst`のどの引数も使える、最も浅い根の添字。移してはいけない命令と、根の外で定義した引数を持つ命令では
/// `None`である。
fn root_of(func: &Function, inst: Inst, roots: &[Block]) -> Option<usize> {
    if func.dfg.inst_results(inst).len() != 1 {
        return None;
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
        return None;
    }
    let mut deepest = 0;
    for value in func.dfg.inst_values(inst) {
        let block = match func.dfg.value_def(func.dfg.resolve_aliases(value)) {
            ValueDef::Result(def, _) => func.layout.inst_block(def)?,
            ValueDef::Param(block, _) => block,
            ValueDef::Union(..) => return None,
        };
        deepest = deepest.max(roots.iter().position(|&root| root == block)?);
    }
    Some(deepest)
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

        hoist(&mut func, &[entry]);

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
        verify(&func);
    }

    fn verify(func: &Function) {
        let cpu = cranelift_codegen::isa::lookup(target_lexicon::Triple::host())
            .expect("Cranelift supports this machine");
        let isa = abi::isa(cpu, abi::Imports::Absolute).expect("the flags make an ISA");
        cranelift_codegen::verify_function(func, isa.flags())
            .expect("the hoisted function verifies");
    }

    /// ループの頭も根になる。頭の引数に依る命令は頭の終端の前へ、引数を持たない命令は、頭にあっても入りのブロックの
    /// 終端の前へ移る。入りのブロックの命令と、頭の引数に依る頭の命令は動かない。頭の引数から読むロードと、その結果に依る命令は、
    /// 本体に残る。
    #[test]
    fn a_value_of_the_head_moves_to_the_head() {
        let mut signature = Signature::new(CallConv::SystemV);
        signature.params.push(AbiParam::new(types::I64));
        signature.returns.push(AbiParam::new(types::I64));
        let mut func = Function::with_name_signature(UserFuncName::testcase("looped"), signature);
        let mut fctx = FunctionBuilderContext::new();
        let mut b = FunctionBuilder::new(&mut func, &mut fctx);
        let entry = b.create_block();
        let head = b.create_block();
        let body = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        let param = b.block_params(entry)[0];
        let of_entry = b.ins().iadd(param, param);
        b.ins().jump(head, &[of_entry.into()]);
        b.switch_to_block(head);
        let round = b.append_block_param(head, types::I64);
        let of_head = b.ins().iadd(round, round);
        let three = b.ins().iconst(types::I64, 3);
        b.ins().jump(body, &[]);
        b.switch_to_block(body);
        let seven = b.ins().iconst(types::I64, 7);
        let of_body = b.ins().iadd(round, seven);
        let of_param = b.ins().iadd(param, seven);
        let sum = b.ins().iadd(of_body, of_param);
        let sum = b.ins().iadd(sum, three);
        let sum = b.ins().iadd(sum, of_head);
        let loaded = mem::fault(&mut b, round);
        let of_load = b.ins().iadd(loaded, round);
        let next = b.ins().iadd(sum, of_load);
        b.ins().jump(head, &[next.into()]);
        b.seal_all_blocks();
        b.finalize(TargetFrontendConfig {
            default_call_conv: CallConv::SystemV,
            pointer_width: target_lexicon::PointerWidth::U64,
            page_size_align_log2: 12,
        });

        hoist(&mut func, &[entry, head]);

        let def = |value| func.dfg.value_def(value).unwrap_inst();
        let insts = |block| func.layout.block_insts(block).collect::<Vec<_>>();
        let of_entry_block = insts(entry);
        assert_eq!(
            of_entry_block[..of_entry_block.len() - 1],
            [def(of_entry), def(three), def(seven), def(of_param)]
        );
        let of_head_block = insts(head);
        assert_eq!(of_head_block[..2], [def(of_head), def(of_body)]);
        assert_eq!(of_head_block.len(), 6);
        let of_body_block = insts(body);
        assert_eq!(
            of_body_block[..of_body_block.len() - 1],
            [def(loaded), def(of_load), def(next)]
        );
        verify(&func);
    }
}
