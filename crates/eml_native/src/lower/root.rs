//! 読み込み1つの根。根の項、タスクの項、仕事の項が入る所 (`Doors`) と、新しく定義した値とCの関数の行を決め、
//! `image::emit`に渡す (docs/spec/native.mdの「`Image`」)。
use std::collections::HashMap;

use cranelift_codegen::ir::Signature;
use cranelift_module::{DataId, FuncId, FuncOrDataId, Module};
use eml_extern::{CRet, CSignature, Extern, ExternRef};
use eml_lir::{LirFn, Program, Rhs, StmtKind};
use eml_runtime::Kind;
use eml_runtime::image::{
    DATUM_BIG_INT, DATUM_C, DATUM_EFFECT, DATUM_EMPTY_MUT_ARRAY, DATUM_FLOAT, DATUM_FN, DATUM_MASK,
    DATUM_SIG, DATUM_STRING, c_param_class, c_ret_class,
};

use super::apply::ClosureEntry;
use super::check::{DOORS, door_function};
use super::consts::Datum;
use super::{Imports, State, apply, names, params, rets, signature_of, value_arity};
use crate::abi::Built;
use crate::image::{CLoad, DatumLoad};

/// 入る所1つ。thunkの名前と、thunkが`argv`から読む語と書く語の種類と、`()`を足すかと、thunkが呼ぶ関数の名前と
/// シグネチャと、`DoorRow.params`である。名前で持つので、後の読み込みも、moduleがすでに定義した関数を宣言し直して指せる。
#[derive(Debug, Clone)]
pub(super) struct Door {
    pub(super) thunk: String,
    pub(super) params: Vec<Kind>,
    pub(super) rets: Vec<Kind>,
    pub(super) unit: bool,
    pub(super) code: String,
    pub(super) signature: Signature,
    pub(super) words: u32,
}

impl Door {
    /// プログラムの関数`index`に入る所。
    fn function(program: &Program, index: usize) -> Door {
        let function = &program.functions[index];
        let (params, rets) = (params(function), rets(function));
        Door {
            thunk: names::thunk(&params, &rets),
            words: u32::try_from(params.len())
                .expect("a function takes fewer than 2^32 parameters"),
            params,
            rets,
            unit: false,
            code: names::function(&function.name),
            signature: signature_of(function),
        }
    }

    /// 仕事の項が入る所。thunk`eml$thunk$job`は`argv[0]`の閉包を`()`と一緒に`eml$apply$1`に渡す。
    fn job() -> Door {
        Door {
            thunk: names::JOB_THUNK.to_string(),
            params: vec![Kind::I64],
            rets: vec![Kind::I64],
            unit: true,
            code: names::apply(1),
            signature: apply::uniform(1),
            words: 1,
        }
    }
}

/// `Doors`の`main`、`root_result`、`start`、`resume`、`resume_io`、`job`の順の、入る所。始めの関数があれば`main`は
/// それで、`root_result`は入口である。なければ`main`は入口である。タスクの項の3つは、プログラムが`std.Async`の関数を
/// 持つときにある。その形は`check`が確かめた。`job`は、プログラムが`par`か`std.Async.fork_job`を持つときにある。
/// 仕事の項を作るのはこの2つだけである。タスクの項と仕事の項の入る所は、`state`のどれかの読み込みが要したなら、
/// このプログラムが要さなくても書く。セッションでは、前の入力のコードが根から届いたまま、入力ごとのプログラムは入口の
/// 届くものだけを持つためである。`state`はここで足した入る所を覚える (docs/spec/native.mdの「`Image`」)。
pub(super) fn doors(program: &Program, state: &mut State) -> [Option<Door>; 6] {
    let entry = program.entry.0 as usize;
    let main = program.root.map_or(entry, |root| root.0 as usize);
    let [start, resume, resume_io] = DOORS
        .map(|door| door_function(program, door).map(|(index, _)| Door::function(program, index)));
    let jobs = (program.forks() || submits_jobs(program)).then(Door::job);
    for (kept, door) in state.doors.iter_mut().zip([start, resume, resume_io, jobs]) {
        if kept.is_none() {
            *kept = door;
        }
    }
    let [start, resume, resume_io, job] = state.doors.clone();
    [
        Some(Door::function(program, main)),
        program.root.map(|_| Door::function(program, entry)),
        start,
        resume,
        resume_io,
        job,
    ]
}

/// 根の項で入る関数の`argv`の語の数。結果のない入口でも、runは1語を求める。
pub(super) fn words(function: &LirFn) -> u32 {
    let words = function.params().len().max(function.rets.len()).max(1);
    u32::try_from(words).expect("a root term takes fewer than 2^32 words")
}

/// 入口の結果が、runの手放す数える語か。
pub(super) fn counted(function: &LirFn) -> bool {
    matches!(&function.rets[..], [(repr, _)] if repr.is_rc())
}

/// プログラムが`compute`の仕事を出す`std.Async.fork_job`の文を持つか。externの呼び出しは`let`の文にだけある
/// (docs/spec/lir.mdの「LIR の命令」)。
fn submits_jobs(program: &Program) -> bool {
    program.functions.iter().any(|function| {
        function.blocks.iter().any(|block| {
            block.stmts.iter().any(|stmt| {
                matches!(
                    &stmt.kind,
                    StmtKind::Let {
                        rhs: Rhs::Extern {
                            ext: ExternRef::Std(Extern::AsyncForkJob),
                            ..
                        },
                        ..
                    }
                )
            })
        })
    })
}

/// 新しく定義した読み込み時の値の行と、`blocking`のCの関数の`Image.c`の行。`data`は新しく定義したデータの物で、`keep`の
/// バイトとdtorの語は行を持たない。Cの行は、その`c:`のslotの値の順に並び、`DATUM_C`の行の`bits`はその添字である。
/// 2つを並べるのはこの関数だけである (docs/spec/native.mdの「`Image`」)。`bridges`は署名ごとの橋渡しの関数で、
/// `entries`は、この下ろしが宣言したクロージャのエントリである。
pub(super) fn datum_rows<'p, M: Module>(
    module: &mut M,
    program: &'p Program,
    data: &'p [(Datum, DataId)],
    state: &mut State,
    imports: &Imports,
    bridges: &HashMap<CSignature, FuncId>,
    entries: &HashMap<ClosureEntry, FuncId>,
) -> Built<(Vec<DatumLoad<'p>>, Vec<CLoad<'p>>)> {
    let number = |state: &State, effect: u32| {
        state
            .effect(&program.effects[effect as usize].name)
            .expect("the lowering numbers every effect of the program")
    };
    let mut rows = Vec::new();
    let mut c = Vec::new();
    for (datum, slot) in data.iter().filter(|(datum, _)| datum.loaded()) {
        let mut row = DatumLoad {
            kind: DATUM_EMPTY_MUT_ARRAY,
            bits: 0,
            text: "",
            code: None,
            slot: *slot,
            items: Vec::new(),
        };
        match datum {
            Datum::String(text) => (row.kind, row.text) = (DATUM_STRING, text),
            Datum::BigInt(n) => (row.kind, row.bits) = (DATUM_BIG_INT, *n as u64),
            Datum::Float(bits) => (row.kind, row.bits) = (DATUM_FLOAT, *bits),
            Datum::EmptyMutArray => {}
            Datum::Fn(function) => {
                // 静的なクロージャのエントリ`c0:<f>`は、値の物と一緒に宣言した
                let entry = ClosureEntry {
                    function: *function,
                    captures: 0,
                };
                row.kind = DATUM_FN;
                row.bits = u64::from(value_arity(program.function(*function)));
                row.code = Some(entries[&entry]);
            }
            Datum::Effect(effect) => {
                (row.kind, row.bits) = (DATUM_EFFECT, u64::from(number(state, *effect)));
            }
            Datum::Mask(mask) => {
                row.kind = DATUM_MASK;
                // 行はマシンのエフェクトの番号の昇順で、項目を1つの単位として動かす。並べ替えは安定である
                row.items = program.masks[*mask]
                    .iter()
                    .map(|item| (number(state, item.effect), item.keep, item.skip))
                    .collect();
                row.items.sort_by_key(|&(effect, ..)| effect);
            }
            Datum::Sig(entry) => (row.kind, row.bits) = (DATUM_SIG, state.words().word(entry)),
            Datum::C(id) => {
                let index = id.0 as usize;
                let function = &program.c_functions[index];
                (row.kind, row.bits) = (DATUM_C, c.len() as u64);
                // dtorの記号は、下ろしがプログラムのどの関数よりも前にimportとして宣言した
                let dtor = match function.ret {
                    CRet::Handle(handle) => program.c_handles[handle.0 as usize].dtor.as_ref().map(
                        |symbol| match module.get_name(symbol) {
                            Some(FuncOrDataId::Func(dtor)) => dtor,
                            _ => unreachable!("the dtor `{symbol}` is declared"),
                        },
                    ),
                    _ => None,
                };
                c.push(CLoad {
                    name: &function.name,
                    params: function.params.iter().map(|&p| c_param_class(p)).collect(),
                    ret: c_ret_class(function.ret),
                    bridge: bridges[&function.c_signature()],
                    callee: imports.c_functions[index],
                    dtor,
                });
            }
            Datum::Keep(_) | Datum::Dtor(_) => unreachable!("only loaded data have rows"),
        }
        rows.push(row);
    }
    Ok((rows, c))
}
