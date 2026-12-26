//! 関数の値の適用。適用する所、クロージャを作る所、クロージャのエントリ`c<k>:<f>`、`apply`の補助の関数
//! `eml$apply$<m>`である (docs/spec/native.md の「関数の値」)。
use std::collections::HashMap;

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{Block, InstBuilder, Signature, TrapCode, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{FuncId, Module};
use eml_lir::{
    Atom, BlockId, Call, FnIdx, LayoutCtor, LirFn, MAX_PARAMS, OpRet, Program, Repr, Rhs, StmtKind,
    TermKind, VarId,
};
use eml_runtime::Kind;
use eml_runtime::image::CODE_OF_TAG;
use eml_runtime::worker::COUNT_UNWOUND_FRAMES;

use super::audit::{Audit, Expect, Glue};
use super::consts::Datum;
use super::effects::step_entry;
use super::function::FnLower;
use super::names::Symbols;
use super::rc::{self, Step};
use super::unwind::{self, After, Point};
use super::{Callees, Imports, kind, names};
use crate::abi::{EntrySig, clause_signature, clif, closure_entry_signature, tail_signature};
use crate::mem;
use crate::origins::Role;

/// 引数`args`個の一様な関数の値のシグネチャ`tail (ctx, clo, args x I64) -> I64`。関数の値への呼び出しとエントリは、
/// どれもこのシグネチャを持つ。
pub(super) fn uniform(args: usize) -> Signature {
    tail_signature(&vec![Kind::I64; 1 + args], &[Kind::I64])
}

/// `meta`の語が`meta`のクロージャ`callee`のコードを、`(ctx, callee, args..)`とシグネチャ`sig`で間接に呼ぶ。末尾呼び出し
/// は何も返さず、ほかの呼び出しは結果を返す。関数の値のコードの呼び出しは、どれもここを通る。
pub(super) fn call_closure_code(
    b: &mut FunctionBuilder,
    ctx: Value,
    callee: Value,
    meta: Value,
    sig: Signature,
    args: &[Value],
    tail: bool,
) -> Vec<Value> {
    let code = mem::closure_code(b, callee, meta);
    let sig = b.import_signature(sig);
    let mut values = Vec::with_capacity(args.len() + 2);
    values.extend([ctx, callee]);
    values.extend_from_slice(args);
    if tail {
        b.ins().return_call_indirect(sig, code, &values);
        Vec::new()
    } else {
        let call = b.ins().call_indirect(sig, code, &values);
        b.inst_results(call).to_vec()
    }
}

/// 補助の関数`eml$apply$<m>`の引数の数の上限。これより多い引数の所は、補助の関数を区切りごとに呼ぶので、補助の
/// 関数のコードとその入れ子の深さは、プログラムの`apply`の幅によらない (docs/spec/native.mdの「関数の値」)。
pub(super) const MAX_APPLY: usize = 16;

/// 定義する補助の関数の引数の数の最大。プログラムの`apply`の引数の数の最大と1の大きい方を、`MAX_APPLY`で抑えたもの
/// である。`eml$apply$1`は、プログラムに`apply`がなくても定義する (docs/spec/native.mdの「関数の値」)。
pub(super) fn largest_apply(program: &Program) -> usize {
    let mut largest = 1;
    let mut note = |call: &Call| {
        if let Call::Apply { args, .. } = call {
            largest = largest.max(args.len());
        }
    };
    for function in &program.functions {
        for block in &function.blocks {
            for stmt in &block.stmts {
                match &stmt.kind {
                    StmtKind::Let {
                        rhs: Rhs::Call(call),
                        ..
                    }
                    | StmtKind::LetMany { call, .. } => note(call),
                    _ => {}
                }
            }
            if let TermKind::TailCall(call) = &block.term.kind {
                note(call);
            }
        }
    }
    largest.min(MAX_APPLY)
}

/// 一様な関数の値として適用できるReprか。
fn is_uniform(repr: Repr) -> bool {
    matches!(repr, Repr::Obj | Repr::TObj | Repr::Unit)
}

/// 捕まえた値を`captures`個持つ関数`function`の値が、まだ待つ引数の数で、関数の値のタグである。値として使う関数は、
/// 捕まえた値より後ろの引数と結果の葉がどれも一様である (docs/spec/lir.mdの「関数の ABI」)。そうでなければ、シグネチャの
/// 食い違いでなく、ここでpanicする。タグは16ビットなので、65535を超える数でもpanicする。節の関数の値のタグは0で、
/// `apply`で呼ばれることはなく、そのエントリは操作のシグネチャを持つ (docs/spec/native.mdの「関数の値」)。
pub(super) fn arity(function: &LirFn, captures: usize) -> u16 {
    if function.clause.is_some() {
        return 0;
    }
    let params = function.params();
    assert!(
        captures < params.len()
            && params[captures..]
                .iter()
                .all(|&var| is_uniform(function.repr(var)))
            && matches!(&function.rets[..], [(repr, _)] if is_uniform(*repr)),
        "`{}` is used as a value with {captures} captures but its ABI is not uniform",
        function.name
    );
    u16::try_from(params.len() - captures).unwrap_or_else(|_| {
        panic!(
            "`{}` waits for more than 65535 arguments as a value",
            function.name
        )
    })
}

/// 捕まえた値を`captures`個持つ関数`function`の値の欄。0番の`tobj`がコードの語で、その後に捕まえた値が関数の引数のReprで
/// 続く (docs/spec/native.md の「関数の値」)。
fn closure_fields(function: &LirFn, captures: usize) -> LayoutCtor {
    let fields = std::iter::once(Repr::TObj)
        .chain(
            function.params()[..captures]
                .iter()
                .map(|&var| function.repr(var)),
        )
        .collect();
    LayoutCtor {
        name: function.name.clone(),
        fields,
    }
}

/// 関数の値のエントリ`c<captures>:<function>`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClosureEntry {
    pub function: FnIdx,
    pub captures: u32,
}

/// moduleが宣言したクロージャのエントリ。データの物と同じく、初めて使うときに宣言する。どのエントリも、それを名指す
/// コードが決まってから定義すれば足りるので、本体をすべて下ろした後に定義する (docs/spec/native.md の「関数の形」)。
#[derive(Default)]
pub(super) struct ClosureEntries {
    ids: HashMap<ClosureEntry, FuncId>,
    /// 最初に使った順である。
    declared: Vec<(ClosureEntry, FuncId)>,
}

impl ClosureEntries {
    /// `closure`のエントリ。初めて使うときに宣言する。
    pub(super) fn id<M: Module>(
        &mut self,
        module: &mut M,
        symbols: &mut Symbols,
        program: &Program,
        closure: ClosureEntry,
    ) -> FuncId {
        if let Some(&id) = self.ids.get(&closure) {
            return id;
        }
        let function = program.function(closure.function);
        // 形の正しくない関数を値として使えば、関数の残りを下ろす前に、ここで宣言のときにpanicする
        arity(function, closure.captures as usize);
        // 宣言は領域を使わず、名前は関数の名前と捕まえた値の数で決まり、ほかの種類の名前の接頭辞とも重ならないので、
        // 宣言が失敗するのは下ろしの誤りか、ハッシュの形の記号の重なりだけである。重なりは下ろしの終わりに返る
        let id = symbols.declare_lazily(
            module,
            &names::closure_entry(closure.captures, &function.name),
            &closure_entry_signature(function, closure.captures as usize),
        );
        self.ids.insert(closure, id);
        self.declared.push((closure, id));
        id
    }

    /// 宣言したエントリ。最初に使った順である。
    pub(super) fn declared(self) -> Vec<(ClosureEntry, FuncId)> {
        self.declared
    }
}

/// クロージャのエントリ`c<k>:<f>`の本体。捕まえた値をReprごとにロードし、`f`を`(ctx, 捕まえた値.., 引数..)`で末尾で
/// 呼ぶ。捕まえた値の参照は、`release_box`を通して`f`へ移る。静的なクロージャ (`k = 0`) は不死で捕まえた値を持たない
/// ので、`f`へ飛ぶだけである
/// (docs/spec/native.md の「関数の値」)。
pub(super) fn define_closure_entry<M: Module>(
    mut b: FunctionBuilder,
    module: &mut M,
    imports: &Imports,
    callees: &Callees,
    closure: ClosureEntry,
) {
    let entry = b.create_block();
    b.append_block_params_for_function_params(entry);
    b.switch_to_block(entry);
    let params = b.block_params(entry).to_vec();
    let (ctx, clo) = (params[0], params[1]);
    let mut glue = Glue::new(imports, ctx);
    let function = callees.program.function(closure.function);
    let captures = closure.captures as usize;
    let mut args = vec![ctx];
    if captures > 0 {
        let fields = closure_fields(function, captures);
        let shape = fields.shape();
        let loaded: Vec<(Value, Repr)> = fields.fields[1..]
            .iter()
            .zip(&shape.positions[1..])
            .map(|(&repr, &position)| {
                let ty = clif(kind(repr));
                let load = Audit::Load {
                    scanned: shape.scanned,
                    position,
                };
                glue.emit(&mut b, module, clo, load);
                (
                    mem::load_field(&mut b, clo, shape.scanned, position, ty),
                    repr,
                )
            })
            .collect();
        release_box(&mut b, module, &mut glue, clo, &loaded);
        args.extend(loaded.iter().map(|&(value, _)| value));
    }
    args.extend_from_slice(&params[2..]);
    let callee = module.declare_func_in_func(callees.id(closure.function), b.func);
    b.ins().return_call(callee, &args);
    b.seal_all_blocks();
    b.finalize(module.target_config());
}

/// 欄を`loaded`にロードした箱`clo`の参照を手放し、欄の参照を呼ぶ先へ渡せるようにする。箱が最後の参照なら、欄の参照を
/// 受け継いだまま箱だけを空け、共有なら数える欄を`dup`してから箱の参照を手放す。手放す前に`dup`するので、ほかの持ち主が
/// 同時に最後の参照を手放しても、欄の値は生きている。
fn release_box<M: Module>(
    b: &mut FunctionBuilder,
    module: &mut M,
    glue: &mut Glue,
    clo: Value,
    loaded: &[(Value, Repr)],
) {
    let ctx = glue.ctx;
    let is_last = glue.entry(b, module, "eml_rt_is_last");
    let free_block = glue.entry(b, module, "eml_rt_free_block");
    let dup = glue.entry(b, module, Step::Dup.slow());
    let decref = glue.entry(b, module, Step::Decref.slow());
    let audits = glue.rc_refs(b, module);
    let last = b.create_block();
    let ask = b.create_block();
    b.set_cold_block(ask);
    let shared = b.create_block();
    let go = b.create_block();
    glue.emit(b, module, clo, Audit::Unique);
    let rc = mem::load_rc(b, clo);
    let unique = mem::is_one_ref(b, rc);
    b.ins().brif(unique, last, &[], ask, &[]);
    b.switch_to_block(ask);
    let call = b.ins().call(is_last, &[ctx, clo]);
    let answer = b.inst_results(call)[0];
    b.ins().brif(answer, last, &[], shared, &[]);
    b.switch_to_block(last);
    b.ins().call(free_block, &[ctx, clo]);
    b.ins().jump(go, &[]);
    b.switch_to_block(shared);
    for &(value, repr) in loaded {
        if repr.is_rc() {
            let audit = audits.map(|a| a.0);
            rc::counted(b, ctx, dup, audit, value, repr, Step::Dup, None);
        }
    }
    rc::counted(
        b,
        ctx,
        decref,
        audits.map(|a| a.1),
        clo,
        Repr::Obj,
        Step::Decref,
        None,
    );
    b.ins().jump(go, &[]);
    b.switch_to_block(go);
}

/// PAPの走査する語の数。アダプタのコード、呼ぶ値、引数1つである。
const PAP_SCANNED: u32 = 3;

/// 関数の値が待つ引数の数の最大が`largest`のプログラムで、`eml_rt_pap`が求めうるPAPのアダプタの、待つ引数の数。
/// PAPの呼ぶ値は、クロージャのエントリを持つ値か別のPAPで、PAPはその呼ぶ値より1つ少なく待つので、`largest - 1`を
/// 超えない (docs/spec/native.md の「関数の値」)。
pub(super) fn pap_rests(largest: u16) -> std::ops::Range<u32> {
    1..u32::from(largest)
}

/// PAPのアダプタ`eml$pap$<rest>`の本体。自分の欄から呼ぶ値`callee`と引数`a`をロードし、箱の参照を手放して、`callee`を
/// `(ctx, callee, a, b_1..b_rest)`で末尾で間接に呼ぶ。`callee`の形は分からないので、そのコードは`meta`の語から読む
/// (docs/spec/native.md の「関数の値」)。
pub(super) fn define_pap_adapter<M: Module>(
    mut b: FunctionBuilder,
    module: &mut M,
    imports: &Imports,
    rest: u32,
) {
    let entry = b.create_block();
    b.append_block_params_for_function_params(entry);
    b.switch_to_block(entry);
    let params = b.block_params(entry).to_vec();
    let (ctx, pap) = (params[0], params[1]);
    let mut glue = Glue::new(imports, ctx);
    // `eml_rt_pap`は即値の`callee`を断るので、`callee`はいつも物体である。引数は一様な語で、即値でありうる
    let loaded = [(1, Repr::Obj), (2, Repr::TObj)].map(|(position, repr)| {
        let load = Audit::Load {
            scanned: PAP_SCANNED,
            position,
        };
        glue.emit(&mut b, module, pap, load);
        (
            mem::load_field(&mut b, pap, PAP_SCANNED, position, types::I64),
            repr,
        )
    });
    release_box(&mut b, module, &mut glue, pap, &loaded);
    let callee = loaded[0].0;
    let expect = Audit::Code {
        expect: Expect::Word(i64::from(rest) + 1),
    };
    glue.emit(&mut b, module, callee, expect);
    let meta = mem::load_meta(&mut b, callee);
    let mut args = vec![loaded[1].0];
    args.extend_from_slice(&params[2..]);
    let sig = uniform(rest as usize + 1);
    call_closure_code(&mut b, ctx, callee, meta, sig, &args, true);
    b.seal_all_blocks();
    b.finalize(module.target_config());
}

/// `eml$apply$<args>`の本体。呼ぶ値`clo`が待つ引数の数`n`で分ける。`n == args`なら値のエントリへ末尾で飛ぶ。
/// `n > args`ならPAPを作って返す。`n < args`なら最後の引数を除いた`args - 1`個を`eml$apply$(args-1)`で適用し、中断を
/// 確かめて、結果を最後の引数に適用する。入れ子にする前に、入口の安全点と同じくスタックの上限を確かめる。どの腕も`clo`と
/// 引数の参照を、呼ぶ先かPAPへ渡すか、中断のときに手放す。
/// `(args, n)`ごとの腕を持たないので、補助の関数のコードは`args`に比例する。
pub(super) fn define_apply<M: Module>(
    mut b: FunctionBuilder,
    module: &mut M,
    imports: &Imports,
    args: usize,
) {
    let own = imports.apply(args);
    let entry = b.create_block();
    b.append_block_params_for_function_params(entry);
    b.switch_to_block(entry);
    let params = b.block_params(entry).to_vec();
    let (ctx, clo, values) = (params[0], params[1], &params[2..]);
    let mut glue = Glue::new(imports, ctx);
    let of_tag = Audit::Code {
        expect: Expect::Word(CODE_OF_TAG),
    };
    glue.emit(&mut b, module, clo, of_tag);
    let meta = mem::load_meta(&mut b, clo);
    let n = mem::meta_tag(&mut b, meta);
    let exact = b.create_block();
    let inexact = b.create_block();
    let is_exact = b.ins().icmp_imm_u(IntCC::Equal, n, args as i64);
    b.ins().brif(is_exact, exact, &[], inexact, &[]);

    b.switch_to_block(exact);
    call_closure_code(&mut b, ctx, clo, meta, uniform(args), values, true);

    b.switch_to_block(inexact);
    let pap = b.create_block();
    let fewer = b.create_block();
    let waits = b
        .ins()
        .icmp_imm_u(IntCC::UnsignedGreaterThan, n, args as i64);
    b.ins().brif(waits, pap, &[], fewer, &[]);

    // `eml_rt_pap`は`clo`と引数を受け取るので、ここでは何も手放さない
    b.switch_to_block(pap);
    let argv = mem::spill(&mut b, values);
    let count = b.ins().iconst(types::I64, args as i64);
    let service = imports.entry(module, "eml_rt_pap");
    let service = module.declare_func_in_func(service, b.func);
    let call = b.ins().call(service, &[ctx, clo, argv, count]);
    let made = b.inst_results(call)[0];
    b.ins().return_(&[made]);

    b.switch_to_block(fewer);
    if args == 1 {
        // 関数の値のタグは1以上なので、検証したプログラムはここへ来ない
        b.ins().trap(TrapCode::unwrap_user(1));
    } else {
        // 入れ子の補助の関数のフレームは、emlの関数の入口が確かめるより前に`args`の2乗で積み重なるので、入れ子にする前に
        // 入口の安全点と同じ上限を確かめる。確かめる所で腕は`callee`と引数を持つが、それを手放す道を持たない。その
        // ためEPの補助の関数の入口と同じく、失敗を起こさない`eml_rt_safepoint`を呼ぶ。サービスは続けるか、深さの
        // 上限でrunを終えて戻らないかのどちらかで、結果を持たない。この関数は`Image`の関数の行にないので、誤りは
        // `<native code>`を名指す (docs/spec/native.mdの「関数の値」)
        let deep = mem::below_stack_limit(&mut b, ctx);
        let check = b.create_block();
        b.set_cold_block(check);
        let nest = b.create_block();
        b.ins().brif(deep, check, &[], nest, &[]);
        b.switch_to_block(check);
        let me = module.declare_func_in_func(own, b.func);
        let me = b.ins().func_addr(types::I64, me);
        let safepoint = imports.entry(module, "eml_rt_safepoint");
        let safepoint = module.declare_func_in_func(safepoint, b.func);
        b.ins().call(safepoint, &[ctx, me]);
        b.ins().jump(nest, &[]);
        b.switch_to_block(nest);
        // `n <= args - 1`なので、内の呼び出しはPAPを作らない
        let (head, last) = values.split_at(args - 1);
        let last = last[0];
        let inner = module.declare_func_in_func(imports.apply(args - 1), b.func);
        let mut call_args = vec![ctx, clo];
        call_args.extend_from_slice(head);
        let call = b.ins().call(inner, &call_args);
        let result = b.inst_results(call)[0];
        // 内の適用の中で中断が始まったら、最後の引数を1回手放し、仮の値を返す。中断しうるのは1つの`apply`の最後の
        // 矢印だけだが、その矢印がどの部分に来るかは実行時に決まる。残りの引数は、内の段がそれぞれ1回ずつ手放す
        // (docs/spec/native.md の「関数の値」)
        let (cleanup, hot) = unwind::if_aborting(&mut b, ctx, &[]);
        b.switch_to_block(cleanup);
        glue.count(&mut b, module, COUNT_UNWOUND_FRAMES);
        let decref = imports.entry(module, "eml_rt_decref");
        let decref = module.declare_func_in_func(decref, b.func);
        b.ins().call(decref, &[ctx, last]);
        let placeholder = b.ins().iconst(types::I64, mem::UNIT);
        b.ins().return_(&[placeholder]);
        b.switch_to_block(hot);
        // 1つの`apply`のうちyieldしうるのは最後の矢印だけなので、最後でない部分からyieldが戻ることはない。ここで
        // `target`がUnitでなければそういうyieldなので、そのダミーを関数の値として渡す代わりにtrapする
        // (docs/spec/native.mdの「関数の値」)
        let target = mem::yield_target(&mut b, ctx);
        let yielding = b.ins().icmp_imm_u(IntCC::NotEqual, target, mem::UNIT);
        let misplaced = b.create_block();
        b.set_cold_block(misplaced);
        let apply = b.create_block();
        b.ins().brif(yielding, misplaced, &[], apply, &[]);
        b.switch_to_block(misplaced);
        b.ins().trap(TrapCode::unwrap_user(1));
        b.switch_to_block(apply);
        let next = module.declare_func_in_func(imports.apply(1), b.func);
        b.ins().return_call(next, &[ctx, result, last]);
    }
    b.seal_all_blocks();
    b.finalize(module.target_config());
}

/// 適用する所の分かれ目。`exact`は呼ぶ値が引数の数だけを待つときの道で、`slow`はほかの道である。`values`は
/// `ctx`、呼ぶ値、引数の順である。
struct Dispatch {
    exact: Block,
    slow: Block,
    meta: Value,
    /// 呼ぶ値のタグ、つまりまだ待つ引数の数である。
    tag: Value,
    values: Vec<Value>,
}

impl<M: Module> FnLower<'_, '_, M> {
    /// `let var = closure function(args)`。
    pub(super) fn make_closure(&mut self, var: VarId, function: FnIdx, args: &[Atom]) {
        let w = self.closure_value(function, args);
        self.bind(var, w);
    }

    /// `closure function(args)`の値。`eml_rt_alloc_data`で物体を作り、コードの語と捕まえた値を欄に書く。タグは
    /// まだ待つ引数の数で、`args`の所有は物体へ移る (docs/spec/native.mdの「関数の値」)。束縛する変数の印が`lin`でも
    /// `lin`ビットは立てない。部分適用の結果は共有してよい値になりうるためである (docs/spec/object-model.mdの
    /// 「`lin`ビット」)。
    pub(super) fn closure_value(&mut self, function: FnIdx, args: &[Atom]) -> Value {
        let program = self.callees.program;
        let target = program.function(function);
        let fields = closure_fields(target, args.len());
        let shape = fields.shape();
        let closure = ClosureEntry {
            function,
            captures: u32::try_from(args.len()).expect("a closure has fewer than 2^32 captures"),
        };
        let id = self
            .closures
            .id(self.module, self.symbols, program, closure);
        let entry = self.func_ref(id);
        let address = self.b.ins().func_addr(types::I64, entry);
        let code = mem::make_imm(&mut self.b, address);
        let mut values = vec![code];
        values.extend(
            args.iter()
                .zip(&fields.fields[1..])
                .map(|(&arg, &repr)| self.atom(arg, repr)),
        );
        let head = [
            i64::from(arity(target, args.len())),
            i64::from(shape.scanned),
            i64::from(shape.raw),
            0,
        ]
        .map(|n| self.b.ins().iconst(types::I64, n));
        self.alloc_con(&head, &shape, &values)
    }

    /// 末尾でない`var = apply callee(args)`。呼ぶ値が引数の数だけを待てば、そのエントリを直接呼び、そうでなければ
    /// `eml$apply$<m>`を呼ぶ。引数が`MAX_APPLY`より多ければ、補助の関数の代わりに`wide`の道を通り、`MAX_PARAMS`より
    /// 多ければ、タグを比べずに区切りに分ける。その後に中断を確かめる。着地の印を持つ地点では、その確かめが、印を
    /// 宛先とする中断をここに着地させる。
    pub(super) fn apply(
        &mut self,
        block: BlockId,
        position: usize,
        var: VarId,
        callee: Atom,
        args: &[Atom],
    ) {
        // どの関数の値も高々`MAX_PARAMS`個の引数を待つので、それより多い引数の所では、数がちょうどの道もPAPの道も
        // 通らない。ちょうどの道の署名はx64の`tail`の引数の上限を超えうるので、作らない (docs/spec/native.mdの「関数の値」)
        let (join, result) = if args.len() > MAX_PARAMS {
            let values = self.operands(callee, args);
            let join = self.b.create_block();
            let result = self.b.append_block_param(join, types::I64);
            self.chunks(&values, Some(join));
            (join, result)
        } else {
            self.dispatched_apply(callee, args)
        };

        self.b.switch_to_block(join);
        let point = self.point(block, position);
        // 着地する地点では、続きが結果を熱いブロックの引数に束縛する
        let after = match point.landing {
            Some(_) => After::Land {
                result: var,
                value: result,
            },
            None => {
                self.bind(var, result);
                After::Call
            }
        };
        self.after_unwind_point(&Point::from(point), after);
    }

    /// 引数が`MAX_PARAMS`個までの末尾でない`apply`の、タグで分ける2つの道。どちらも、返す合流のブロックへ結果を
    /// 持って進む。
    fn dispatched_apply(&mut self, callee: Atom, args: &[Atom]) -> (Block, Value) {
        let dispatch = self.dispatch(callee, args);
        let join = self.b.create_block();
        let result = self.b.append_block_param(join, types::I64);

        self.b.switch_to_block(dispatch.exact);
        let r = call_closure_code(
            &mut self.b,
            self.ctx,
            dispatch.values[1],
            dispatch.meta,
            uniform(args.len()),
            &dispatch.values[2..],
            false,
        )[0];
        self.b.ins().jump(join, &[r.into()]);

        self.b.switch_to_block(dispatch.slow);
        if args.len() > MAX_APPLY {
            self.wide(&dispatch, Some(join));
        } else {
            let helper = self.func_ref(self.imports.apply(args.len()));
            let call = self.b.ins().call(helper, &dispatch.values);
            let r = self.b.inst_results(call)[0];
            self.b.ins().jump(join, &[r.into()]);
        }
        (join, result)
    }

    /// 末尾の`apply callee(args)`。`apply`と同じに分け、どちらの道も末尾で呼ぶ。
    pub(super) fn tail_apply(&mut self, callee: Atom, args: &[Atom]) {
        // `apply`と同じく、`MAX_PARAMS`より多い引数の所は区切りに分けるだけである
        if args.len() > MAX_PARAMS {
            let values = self.operands(callee, args);
            self.chunks(&values, None);
            return;
        }
        let dispatch = self.dispatch(callee, args);

        self.b.switch_to_block(dispatch.exact);
        call_closure_code(
            &mut self.b,
            self.ctx,
            dispatch.values[1],
            dispatch.meta,
            uniform(args.len()),
            &dispatch.values[2..],
            true,
        );

        self.b.switch_to_block(dispatch.slow);
        if args.len() > MAX_APPLY {
            self.wide(&dispatch, None);
        } else {
            let helper = self.func_ref(self.imports.apply(args.len()));
            self.b.ins().return_call(helper, &dispatch.values);
        }
    }

    /// 節の呼び出し`call`。`bound`は、`block`の`position`番目の文で束縛する変数で、`None`なら末尾の位置である。
    /// `ev_lookup`と`ev_clause`のエントリでevidenceと節のクロージャを読み、クロージャのコードを操作のシグネチャで呼ぶ。
    /// 戻る操作の呼び出しの後には`Call`の確かめが続き、末尾の位置では末尾呼び出しで、その結果は呼ぶ側の結果と等しく
    /// なければならない。`never`の操作の節は束縛のReprの値を返さないので、どちらの位置でも末尾でなく呼び、その後に
    /// `abort`のバイトを確かめる。冷たい側は地点の後始末で、熱い側はtrapする。節が中断を始めずに戻ったからである。
    /// ブロックの残りは前のブロックのないブロックで続け、変数を仮の値に束縛する (docs/spec/native.mdの「関数の値」)。
    pub(super) fn clause(&mut self, call: &Call, bound: Option<(BlockId, usize, &[VarId])>) {
        let Call::Clause { effect, op, args } = call else {
            unreachable!("`{call:?}` is not a clause call")
        };
        let program = self.callees.program;
        let operation = &program.effects[*effect as usize].operations[*op as usize];
        let sig = clause_signature(program, *effect, *op);
        // `ev_lookup`は`dup`したevidenceを返し、その参照は節の先頭の引数になる。`ev_clause`はevidenceを借り、エントリを
        // `dup`して返す。evidenceと節のエントリを読む部分は`Ev`である
        let (ev, clo) = self.in_role(Role::Ev, |fx| {
            let number = fx.datum_word(Datum::Effect(*effect), types::I64);
            let ev = fx
                .step(eml_lir::Step::EvLookup, &[number])
                .expect("`ev_lookup` returns the evidence");
            let index = fx.b.ins().iconst(types::I64, i64::from(*op));
            let clo = fx
                .step(eml_lir::Step::EvClause, &[ev, index])
                .expect("`ev_clause` returns the entry");
            (ev, clo)
        });
        let mut values = vec![ev];
        values.extend(self.atoms(args, operation.params.iter().copied()));
        if self.imports.checked {
            // 操作の署名の語。`sig_word`の語は定数で、それが書けない署名では、ホストが読み込みのときに埋めるその署名の
            // データの物`w:`の語である。コードは署名だけで決まる
            let sig = EntrySig::clause(program, *effect, *op);
            let expect = match sig.written() {
                Some(word) => Expect::Word(word as i64),
                None => Expect::Loaded(self.datum_word(Datum::Sig(sig), types::I64)),
            };
            self.audit(clo, Audit::Code { expect });
        }
        let meta = mem::load_meta(&mut self.b, clo);
        if operation.ret == OpRet::Never {
            call_closure_code(&mut self.b, self.ctx, clo, meta, sig, &values, false);
            // 中断の確かめは`Yield`の部分である
            self.role(Role::Yield);
            let (cleanup, hot) = unwind::if_aborting(&mut self.b, self.ctx, &[]);
            match bound {
                Some((block, position, _)) => {
                    let point = self.point(block, position);
                    self.fill_cleanup(cleanup, &Point::from(point));
                }
                // 末尾の位置ではフレームは何も持たない
                None => self.fill_tail_cleanup(cleanup),
            }
            self.b.switch_to_block(hot);
            self.b.ins().trap(TrapCode::unwrap_user(1));
            if let Some((_, _, vars)) = bound {
                let dead = self.b.create_block();
                self.b.switch_to_block(dead);
                for &var in vars {
                    let value = unwind::placeholder(&mut self.b, self.function.repr(var));
                    self.bind(var, value);
                }
            }
            return;
        }
        match bound {
            Some((block, position, vars)) => {
                let results =
                    call_closure_code(&mut self.b, self.ctx, clo, meta, sig, &values, false);
                assert_eq!(
                    results.len(),
                    vars.len(),
                    "`{}` binds as many values as the clause returns",
                    self.function.name
                );
                for (&var, value) in vars.iter().zip(results) {
                    self.bind(var, value);
                }
                let point = self.point(block, position);
                self.after_unwind_point(&Point::from(point), After::Call);
            }
            None => {
                // Craneliftのverifierも結果の違う末尾呼び出しを断るが、そのフラグには頼らず、どのビルドでも確かめる
                assert_eq!(
                    sig.returns, self.b.func.signature.returns,
                    "a tail clause call of `{}.{}` returns other values than `{}`",
                    program.effects[*effect as usize].name, operation.name, self.function.name
                );
                call_closure_code(&mut self.b, self.ctx, clo, meta, sig, &values, true);
            }
        }
    }

    /// 命令が走らせる`Ctx`の操作`step`のエントリの呼び出し。語を返すのは、`Step::returns`が真のstepだけである。
    pub(super) fn step(&mut self, step: eml_lir::Step, operands: &[Value]) -> Option<Value> {
        debug_assert_eq!(operands.len(), step.operands());
        let result = self.call_entry(&step_entry(step), operands);
        debug_assert_eq!(result.is_some(), step.returns());
        result
    }

    /// `apply`の`ctx`、呼ぶ値、引数の語。検査モードでは、呼ぶ値のコードの語がタグで呼ぶコードであることを確かめる。
    fn operands(&mut self, callee: Atom, args: &[Atom]) -> Vec<Value> {
        // オペランドを`tobj`の語として読めるのは、verifierがどのオペランドも`tobj`の位置と比べるからである。`never`の
        // 束縛だけは別のReprでも通るが、そこへは実行が着かない (docs/spec/lir.mdの「verifier」)。下ろしはその規則に頼り、
        // 別に確かめない
        let clo = self.atom(callee, Repr::TObj);
        let mut values = vec![self.ctx, clo];
        values.extend(args.iter().map(|&atom| self.atom(atom, Repr::TObj)));
        self.audit(
            clo,
            Audit::Code {
                expect: Expect::Word(CODE_OF_TAG),
            },
        );
        values
    }

    /// 呼ぶ値のタグを読み、引数の数と比べて分ける。
    fn dispatch(&mut self, callee: Atom, args: &[Atom]) -> Dispatch {
        let values = self.operands(callee, args);
        let clo = values[1];
        let meta = mem::load_meta(&mut self.b, clo);
        let n = mem::meta_tag(&mut self.b, meta);
        let exact = self.b.create_block();
        let slow = self.b.create_block();
        let is_exact = self.b.ins().icmp_imm_u(IntCC::Equal, n, args.len() as i64);
        self.b.ins().brif(is_exact, exact, &[], slow, &[]);
        Dispatch {
            exact,
            slow,
            meta,
            tag: n,
            values,
        }
    }

    /// 引数が`MAX_APPLY`より多い所の遅い道。`join`は末尾でない所の合流のブロックで、末尾の所では`None`である。
    /// 呼ぶ値がもっと多くの引数を待てば、`eml$apply$<m>`の`n > m`の腕と同じくPAPを1つ作る。少なく待てば区切りに
    /// 分けて当てる。`callee`と引数の参照は、どちらの道でもそれを受け取る呼び出しへ移る
    /// (docs/spec/native.mdの「関数の値」)。
    fn wide(&mut self, dispatch: &Dispatch, join: Option<Block>) {
        let values = &dispatch.values;
        let args = values.len() - 2;
        let pap = self.b.create_block();
        let fewer = self.b.create_block();
        let waits = self
            .b
            .ins()
            .icmp_imm_u(IntCC::UnsignedGreaterThan, dispatch.tag, args as i64);
        self.b.ins().brif(waits, pap, &[], fewer, &[]);

        // `eml_rt_pap`は`callee`と引数を受け取るので、ここでは何も手放さない
        self.b.switch_to_block(pap);
        let argv = mem::spill(&mut self.b, &values[2..]);
        let count = self.b.ins().iconst(types::I64, args as i64);
        let made = self
            .call_entry("eml_rt_pap", &[values[1], argv, count])
            .expect("`eml_rt_pap` returns the PAP");
        match join {
            Some(join) => {
                self.b.ins().jump(join, &[made.into()]);
            }
            None => {
                self.b.ins().return_(&[made]);
            }
        }

        self.b.switch_to_block(fewer);
        self.chunks(values, join);
    }

    /// `values` (`ctx`、呼ぶ値、引数) の引数を`MAX_APPLY`個ずつの区切りに分け、区切りごとに補助の関数を呼んで、
    /// その結果を次の区切りの呼ぶ値にする。最後の区切りは、末尾の所では末尾呼び出しである。最後でない区切りの後は、
    /// 中断を確かめ、置き違えたyieldを見張る。中断が始まっていれば、手放しの鎖がまだ渡していない区切りの引数を
    /// 1回ずつ手放す (docs/spec/native.mdの「関数の値」)。
    fn chunks(&mut self, values: &[Value], join: Option<Block>) {
        let ctx = values[0];
        let parts: Vec<&[Value]> = values[2..].chunks(MAX_APPLY).collect();
        let (last, init) = parts.split_last().expect("a wide apply has arguments");
        // 鎖は後の区切りごとに冷たいブロックを1つ持つ。`i`番目の区切りの後の中断は`releases[i]`へ進み、そこから
        // 後のどの区切りの引数も手放す
        let releases: Vec<Block> = (0..init.len()).map(|_| self.cold_block()).collect();
        let mut callee = values[1];
        for (part, &release) in init.iter().zip(&releases) {
            let helper = self.func_ref(self.imports.apply(part.len()));
            let mut args = vec![ctx, callee];
            args.extend_from_slice(part);
            let call = self.b.ins().call(helper, &args);
            callee = self.b.inst_results(call)[0];
            self.in_role(Role::Yield, |fx| {
                let (cold, hot) = unwind::if_aborting(&mut fx.b, fx.ctx, &[]);
                fx.b.switch_to_block(cold);
                fx.b.ins().jump(release, &[]);
                fx.b.switch_to_block(hot);
                // 1つの`apply`のうちyieldしうるのは最後の矢印だけなので、最後でない区切りからyieldが戻ることはない。
                // `target`がUnitでなければそういうyieldなので、そのダミーを関数の値として渡す代わりにtrapする
                // (docs/spec/native.mdの「関数の値」)
                let target = mem::yield_target(&mut fx.b, fx.ctx);
                let yielding = fx.b.ins().icmp_imm_u(IntCC::NotEqual, target, mem::UNIT);
                let misplaced = fx.cold_block();
                let next = fx.b.create_block();
                fx.b.ins().brif(yielding, misplaced, &[], next, &[]);
                fx.b.switch_to_block(misplaced);
                fx.b.ins().trap(TrapCode::unwrap_user(1));
                fx.b.switch_to_block(next);
            });
        }
        let helper = self.func_ref(self.imports.apply(last.len()));
        let mut args = vec![ctx, callee];
        args.extend_from_slice(last);
        match join {
            Some(join) => {
                let call = self.b.ins().call(helper, &args);
                let result = self.b.inst_results(call)[0];
                self.b.ins().jump(join, &[result.into()]);
            }
            None => {
                self.b.ins().return_call(helper, &args);
            }
        }
        self.in_role(Role::Yield, |fx| {
            for (i, &release) in releases.iter().enumerate() {
                fx.b.switch_to_block(release);
                for &arg in parts[i + 1] {
                    fx.call_entry("eml_rt_decref", &[arg]);
                }
                if let Some(&next) = releases.get(i + 1) {
                    fx.b.ins().jump(next, &[]);
                    continue;
                }
                match join {
                    // 所の結果の仮の値を持って合流へ進み、そこの地点の確かめが中断を見て後始末へ進む
                    Some(join) => {
                        let placeholder = unwind::placeholder(&mut fx.b, Repr::TObj);
                        fx.b.ins().jump(join, &[placeholder.into()]);
                    }
                    // 最後でない区切りの間は所のフレームがスタックにあり、中断はそれを外すので、1回数える。フレームは
                    // 引数のほかに何も持たない
                    None => fx.tail_cleanup(),
                }
            }
        });
    }
}
