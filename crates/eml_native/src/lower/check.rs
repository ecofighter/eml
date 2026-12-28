//! 下ろす前のプログラムの確かめ。どれもプログラムと`State`だけで決まり、何かを宣言する前に走るので、断ってもmoduleと
//! `State`は元のままである。JITのホストでも、組んだアプリのobjectを書くときも、同じ確かめが走る
//! (docs/spec/lir.mdの「追記」、docs/spec/native.mdの「Cの関数の呼び出し」)。
use std::collections::HashSet;

use eml_extern::{CFunction, CHandleId, CParam, CRet, ExternEffect, RuntimeEntry};
use eml_lir::{LirFn, OpRet, Program, Repr};
use eml_runtime::Kind;

use super::{Failure, MAX_EFFECTS, State, rets};

/// タスクの項が入る`std.Async`の関数。`Entrances`の`start`、`resume`、`resume_io`の順である
/// (docs/spec/native.mdの「`Image`」)。
pub(crate) const DOORS: [RuntimeEntry; 3] = [
    RuntimeEntry::StartTask,
    RuntimeEntry::ResumeTask,
    RuntimeEntry::ResumeIo,
];

/// タスクの項が入る関数`entry`の`Program.functions`での添字と、その引数と結果のReprが決まった形かどうか。プログラムが
/// `std.Async`を読み込まなければ関数はなく、`None`である。thunkは`argv`の語をそのまま仮引数に渡すので、起こしは
/// `enum`の仮引数に、操作の番号は`int`の仮引数に、生の語のまま届く。形が違えば、語は別のReprの仮引数に届き、生の
/// タグを物体として読みうるので、どのビルドでも`program`が断る (docs/spec/native.mdの「`Image`」)。
pub(crate) fn door_function(program: &Program, entry: RuntimeEntry) -> Option<(usize, bool)> {
    let index = program
        .functions
        .iter()
        .position(|function| function.name == entry.name())?;
    let function: &LirFn = &program.functions[index];
    let params: Vec<Repr> = function
        .params()
        .iter()
        .map(|&var| function.repr(var))
        .collect();
    let fits = params == entry.params()
        && matches!(&function.rets[..], [(repr, _)] if *repr == entry.ret());
    Some((index, fits))
}

/// Cの関数の宣言を、ハンドルの型を番号でなく名前で書いた形。ハンドルの型の番号はプログラムの表の位置で、プログラムごとに
/// 違うので、追記はこの形で比べる (docs/spec/native.mdの「Cの関数の呼び出し」)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CDecl {
    /// ハンドルの型の番号をどれも0にした宣言。
    function: CFunction,
    /// 宣言が名指すハンドルの型の名前。引数の順で、最後が結果である。
    handles: Vec<String>,
}

impl CDecl {
    pub(super) fn new(program: &Program, function: &CFunction) -> CDecl {
        let mut handles = Vec::new();
        let mut name = |id: CHandleId| {
            handles.push(program.c_handles[id.0 as usize].name.clone());
            CHandleId(0)
        };
        let params = function
            .params
            .iter()
            .map(|&param| match param {
                CParam::Handle(id) => CParam::Handle(name(id)),
                param => param,
            })
            .collect();
        let ret = match function.ret {
            CRet::Handle(id) => CRet::Handle(name(id)),
            ret => ret,
        };
        CDecl {
            function: CFunction::new(
                function.name.clone(),
                function.symbol.clone(),
                function.links.clone(),
                function.pure,
                function.blocking,
                params,
                ret,
            ),
            handles,
        }
    }
}

/// `program`を下ろせるか。関数の名前の重なり、形の確かめ、Cの記号の規則、知っている名前のCの宣言との比べの順に確かめ、最初の誤りを
/// 返す。
pub(super) fn program(program: &Program, state: &State) -> Result<(), Failure> {
    unique_names(program)?;
    effect_count(program, state)?;
    prelude_shape(program)?;
    one_word(program)?;
    doors(program)?;
    c_symbols(program)?;
    c_declarations(program, state)
}

/// プログラムの関数の名前がどれも1つずつか。テキストのLIRは同じ名前を断るが、lib APIで作った`Trusted`と、
/// 名前のハッシュが衝突したプログラムは通りうる。
/// 同じ名前の2つの関数は1つの記号を持つので、どちらかの呼び出しがもう一方の本体に結び付く。
fn unique_names(program: &Program) -> Result<(), Failure> {
    let mut seen = HashSet::new();
    match program
        .functions
        .iter()
        .find(|function| !seen.insert(function.name.as_str()))
    {
        Some(function) => Err(Failure::Duplicate(function.name.clone())),
        None => Ok(()),
    }
}

/// プログラムがまだない名前のエフェクトを足しても、セッションのエフェクトが65535個以下に収まるか。番号はセッションで
/// 振るので、1つのプログラムの規則では抑えられない。evidenceのtagが番号に1を足した16ビットの値で、0を除くためである
/// (docs/spec/object-model.mdの「evidenceの3つの物体」)。
fn effect_count(program: &Program, state: &State) -> Result<(), Failure> {
    let fresh: HashSet<&str> = program
        .effects
        .iter()
        .map(|info| info.name.as_str())
        .filter(|name| state.effect(name).is_none())
        .collect();
    let total = state.effects.len() + fresh.len();
    if total > MAX_EFFECTS {
        return Err(Failure::Effects { total });
    }
    Ok(())
}

/// プログラムの`core.Prelude.Panic`と`std.Prelude.IO`が、`eml$raise`の呼ぶ決まった形の操作をちょうど1つ持つか。`panicked`は
/// `obj`を、`io_failed`は`enum`と`obj`を取り、どちらも戻らない。`eml$raise`はその節を決まったシグネチャで呼ぶので、
/// 形の違う節を呼べば未定義の動作になる (docs/spec/native.mdの「externの失敗」)。
fn prelude_shape(program: &Program) -> Result<(), Failure> {
    let shapes = [
        (ExternEffect::Panic, &[Repr::Obj][..]),
        (ExternEffect::Io, &[Repr::Enum, Repr::Obj][..]),
    ];
    for (effect, params) in shapes {
        let name = effect.row().name;
        let Some(info) = program.effects.iter().find(|info| info.name == name) else {
            continue;
        };
        let fits = matches!(
            &info.operations[..],
            [operation] if operation.params == params && operation.ret == OpRet::Never
        );
        if !fits {
            return Err(Failure::Prelude {
                effect: name.to_string(),
            });
        }
    }
    Ok(())
}

/// 入口と始めの関数が、`float`でない結果の葉をちょうど1つ返すか。始めの関数もrunが`argv[0]`の語を受け取る関数である
/// (`eml_runtime::run::run`の約束)。
fn one_word(program: &Program) -> Result<(), Failure> {
    let entry = program.function(program.entry);
    if rets(entry) != [Kind::I64] {
        return Err(Failure::Entry {
            function: entry.name.clone(),
        });
    }
    if let Some(root) = program.root {
        let start = program.function(root);
        if rets(start) != [Kind::I64] {
            return Err(Failure::Start {
                function: start.name.clone(),
            });
        }
    }
    Ok(())
}

/// タスクの項が入る関数が決まった形を持つか (`door_function`)。
fn doors(program: &Program) -> Result<(), Failure> {
    match DOORS
        .iter()
        .filter_map(|&entry| door_function(program, entry))
        .find(|&(_, fits)| !fits)
    {
        Some((index, _)) => Err(Failure::Door {
            function: program.functions[index].name.clone(),
        }),
        None => Ok(()),
    }
}

/// プログラムのCの関数の記号とハンドルの型のdtorの記号が、どれも`eml_extern::c_symbol`の規則を守るか。`eml_hir`は
/// ソースの宣言を同じ規則で確かめるが、lib APIで作った`Trusted`も下ろすので、どのプログラムにもここで確かめる。
/// moduleが定義する関数 (`eml$`) とエントリ (`eml_`) の記号とCの記号が重ならないのは、この規則によるためである
/// (docs/spec/native.mdの「Cの関数の呼び出し」)。
fn c_symbols(program: &Program) -> Result<(), Failure> {
    let functions = program
        .c_functions
        .iter()
        .map(|function| (&function.name, &function.symbol));
    let dtors = program
        .c_handles
        .iter()
        .filter_map(|handle| Some((&handle.name, handle.dtor.as_ref()?)));
    for (name, symbol) in functions.chain(dtors) {
        eml_extern::c_symbol(symbol).map_err(|error| Failure::CSymbol {
            name: name.clone(),
            symbol: symbol.clone(),
            error,
        })?;
    }
    Ok(())
}

/// 知っている名前のCの関数とハンドルの型が、前と同じ宣言か。生成したコードはCの関数を記号だけで名指し、記号は最初の
/// 宣言のまま残るので、違えば後の読み込みのコードが別の宣言で呼ぶことになる。ハンドルの型を先に比べる。ハンドルを
/// 返す関数はその型も名指すので、型が変われば関数も違って見えるが、誤りは変わった型を名指す
/// (docs/spec/native.mdの「Cの関数の呼び出し」)。
fn c_declarations(program: &Program, state: &State) -> Result<(), Failure> {
    for handle in &program.c_handles {
        if state
            .c_handles
            .get(&handle.name)
            .is_some_and(|known| known != handle)
        {
            return Err(Failure::CMismatch(handle.name.clone()));
        }
    }
    for function in &program.c_functions {
        if state
            .c_functions
            .get(&function.name)
            .is_some_and(|known| *known != CDecl::new(program, function))
        {
            return Err(Failure::CMismatch(function.name.clone()));
        }
    }
    Ok(())
}
