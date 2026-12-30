//! LIR の不変条件の検査 (docs/spec/lir.md の「verifier」)。ブロックの列の形 (R1〜R4)、変数の定義と支配 (R5、R6)、
//! `unpack` の Repr、`jump` と `return` の Repr の互換、extern の引数と結果の Repr、`box` と `unbox` のオペランドと
//! 束縛の Repr (R7)、データの配置 (R8) と、引き継いだ検査 (直接呼び出しと extern の引数の数、case の種類)、基本操作と
//! 節の呼び出しの形を確かめる (`verify_scopes`)。R7 と R8 には境界の検査も入る。呼び出しの引数と結果、`closure` の
//! 引数、`tobj` のフィールドを比べる。`tail` の結果は印だけを比べる。box の挿入の前のエントリの段では、
//! 境界を確かめずに、`box`、`unbox`、`tail` と、Perceus が入れるものがまだないことを確かめる (`verify_lowered`)。
//! 借用のパスの後は貸された引数の静的な規則を (`verify_borrowed`)、Perceusの後は、RCの対象の所有の多重集合 (R6)
//! も確かめる (`verify`)。`switch`、`unpack`、`unbox`は値を読むだけである。`switch`と`unpack`のフィールドは値から借りて始まり、自分か持ち主が所有を持つ間だけ有効である。
//! 段の分け方は docs/spec/lir.md の「verifier」による。Core IR の verifier と共有する部品は `check` にある。
//!
//! R8 は、`con`、タグの `switch`、`unpack`、`release` を、その命令が指す配置と比べる。配置を持つ `switch` はタグの
//! case を持つものだけで、リテラルの `switch` では scrutinee の Repr を比べる。値がどの配置で作られたかは
//! 追わない。それを保証するのは translate の型なので、配置の違う値を読む IR もこの検査を通りうる
//! (docs/spec/lir.md の「データの配置」)。
//!
//! 辺の検査、支配木、本体の検査は、それぞれブロックを番号の順に1回たどるだけで、反復も生存解析も使わない。辺は
//! 前向きなので、ブロックに着いたときには入る辺がすべて出そろっている。支配木は辺1本につき深さの対数の手間で
//! 育つ。所有の多重集合と分かっている構築子は関数ごとのアリーナの持続する集合なので、`switch`の行き先へはIDで写し、
//! 合流では所有をIDで比べ、構築子の共通部分を2つの集合の違う部分だけたどって求める。どちらの手間も集合の大きさに
//! よらない(docs/spec/lir.mdの「verifier」)。
//!
//! 印は Repr を比べる所と同じ所で比べる (V2)。エントリの段では `jump` と `return` だけを、範囲の段と所有の段では境界の
//! すべてを比べる。`con` と `closure` が束縛する変数の印が引数の印の結び以上であることはどの段でも確かめ (作る所の
//! 検査)、`dup` と `decref` の対象が `unr` であることは所有の段で確かめる (V1)。段の分け方は
//! docs/spec/lir.md の「Kind の印の検査」による。
//!
//! verifierは`text::read`が返すどのプログラムにも`Ok`か`Err`を返し、panicしない(docs/spec/lir.mdの「verifier」)。
//! 変数、関数、ブロックの番号でスライスを引く所は、`read`が名前の参照をすべて解くことに頼る。数で書く配置、エフェクト、
//! 操作の番号は`read`が確かめないので、表を引く所はどれも`Result`を返す。このモジュールと部品の`check`の
//! `expect`と`unreachable!`は、どれも頼る前の検査をその場所に書く。

use std::cell::Cell;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::check::{
    self, BlockShape, Cases, Context, Dominators, FnSummary, Gives, Landed, Site, Tables,
    TermShape, boxed_scalars, clause_function, field_count, repr_names, shape,
};
use crate::limits::within_limits;
use crate::liveness;
use crate::liveset::{CtorNumbers, LiveSets, SetId};
use crate::origins;
use crate::reuse;
use crate::syntax::{effect_text, layout_text, operation_text, prim_text, repr_text, rets_text};
use crate::unwind::{self, UnwindPoint, Unwinds};
use crate::{
    Atom, Block, BlockId, Call, CasePattern, Ctor, EP_PROMPT, FnIdx, Lends, LirFn, Mark, OpRet,
    Prim, Program, Repr, Reuse, Rhs, Stmt, StmtKind, Term, TermKind, VarId, VerifyError,
    entry_function, operation,
};
use eml_extern::{CFunction, ExternRef, RuntimeEntry};

/// Perceus の後の LIR を確かめる。形と範囲に加えて、RC の対象の変数の所有が釣り合うことを確かめる。
pub fn verify(program: &Program) -> Result<(), VerifyError> {
    verify_at(program, Level::Ownership, false).map(drop)
}

/// 開くパス (flatten) より前の LIR を確かめる。形と範囲と境界を確かめ、RC の命令がまだないことを確かめる。構造体の
/// 変数を受け、複数の値の `let` と `return` と構造体の `unbox` を拒む。
pub fn verify_scopes(program: &Program) -> Result<(), VerifyError> {
    verify_at(program, Level::Scopes, false).map(drop)
}

/// 開くパスの後で Perceus より前の LIR (縮約の後も) を確かめる。範囲の段の検査に加えて、構造体がどこにも残らないことを確かめ、
/// 複数の値の `let` と `return` と構造体の `unbox` を受ける
/// (docs/spec/lir.md の「verifier」)。
pub fn verify_flattened(program: &Program) -> Result<(), VerifyError> {
    verify_at(program, Level::Flattened, false).map(drop)
}

/// 借用のパスの後でPerceusより前のLIRを確かめる。開いた後の段の検査に、貸された引数の規則を足す (docs/spec/lir.mdの「verifier」)。
pub fn verify_borrowed(program: &Program) -> Result<(), VerifyError> {
    verify_at(program, Level::Borrowed, false).map(drop)
}

/// box の挿入の前の LIR を確かめる。範囲の段と同じ形と範囲を確かめ、境界は比べない。box の挿入と縮約が作るもの
/// (`box`、`unbox`、`tail`) と、Perceus が入れるもの (`dup`、`decref`、`release`) がまだないことを確かめる。
/// box の挿入は、末尾呼び出しと変換のない入力を前提にするためである (docs/spec/lir.md の「パスの順番」)。
pub fn verify_lowered(program: &Program) -> Result<(), VerifyError> {
    verify_at(program, Level::Lowered, false).map(drop)
}

/// 検査の段。段はパスの順に直線に並ぶ。エントリの段の LIR には、box の挿入と縮約が作るものがまだない。開くパスより前の
/// LIR には構造体が残り、複数の値の命令がまだない。Perceus より前の LIR には、所有を確かめる材料 (`dup`、`decref`、`release`) がまだない。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    Lowered,
    Scopes,
    Flattened,
    Borrowed,
    Ownership,
}

/// Perceusの後の関数を所有の段で1つずつ確かめながら、巻き戻しの地点ごとの所有を書き留める
/// (`unwind::points`)。プログラム全体の規則は確かめない。拒まれた関数はその関数の欄に誤りを返すので、呼ぶ側はほかの
/// 関数の表を読める。検査の表は、プログラムに1回だけ求める。
pub(crate) fn unwind_points(program: &Program) -> Vec<Result<Unwinds, VerifyError>> {
    let callees = program.lends();
    with_tables(program, |tables| {
        program
            .functions
            .iter()
            .map(|function| {
                // `record`を立てて走らせたので、通った関数の欄はどれも表を持つ
                walk(program, tables, &callees, function, Level::Ownership, true)
                    .map(|table| table.expect("the walk was given a recorder"))
            })
            .collect()
    })
}

/// `verify`と同じ検査を走らせ、同じ走査で関数ごとの巻き戻しの表も求める (`unwind::verified`)。
pub(crate) fn verified(program: &Program) -> Result<Vec<Unwinds>, VerifyError> {
    verify_at(program, Level::Ownership, true).map(|unwinds| {
        // `record`を立てて走らせたので、どの欄も表を持つ
        unwinds
            .into_iter()
            .map(|table| table.expect("the walk was given a recorder"))
            .collect()
    })
}

/// `level`の検査。すべての関数にプログラム全体の規則を当て、関数を1つずつたどり、最後に値の参照の規則を当てる。
/// 結果は`program.functions`の関数ごとに1つの欄を持ち、`record`のときだけ欄が`Some`である。
fn verify_at(
    program: &Program,
    level: Level,
    record: bool,
) -> Result<Vec<Option<Unwinds>>, VerifyError> {
    distinct_effects(program)?;
    check::masks(&program.effects, &program.masks)?;
    // 上限は、並びの要素を1つずつ見るほかの検査と、分解の道をさかのぼる所有の検査より前に確かめる
    within_limits(program)?;
    root_abi(program)?;
    no_named_entry(program)?;
    if level >= Level::Flattened {
        no_struct_layouts(program)?;
    }
    check::no_context_reprs(
        &program.layouts,
        &program.structs,
        &program.effects,
        &program.c_functions,
        program
            .functions
            .iter()
            .enumerate()
            .map(|(index, function)| {
                let params = function.params().iter().map(|&param| function.repr(param));
                (
                    function.name.as_str(),
                    params.collect(),
                    function.rets.iter().map(|&(repr, _)| repr).collect(),
                    entered(program, FnIdx(index as u32)),
                )
            }),
    )?;
    // 出どころの番号は、エンジンが表を引く前にどの段でも確かめる (docs/spec/lir.mdの「出どころ」)
    origins::check(
        &program.files,
        &program.sources,
        program.functions.iter().map(|function| {
            (
                function.name.as_str(),
                function.scopes.as_slice(),
                function.ats(),
            )
        }),
    )
    .map_err(|(function, message)| VerifyError { function, message })?;
    let callees = program.lends();
    let names: FxHashSet<&str> = program
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .collect();
    with_tables(program, |tables| {
        // `clause` の印の関数の ABI と `split` は、参照ごとでなく関数ごとに1回だけ確かめる
        for function in &program.functions {
            let marks = if level < Level::Borrowed {
                no_borrowed(function)
            } else {
                borrowed_params(program, function)
            };
            marks.map_err(|message| VerifyError {
                function: function.name.clone(),
                message,
            })?;
            rets(program, function, level, function.clause.is_some()).map_err(|message| {
                VerifyError {
                    function: function.name.clone(),
                    message,
                }
            })?;
            clause_function(
                &program.effects,
                &function.name,
                function.clause,
                function
                    .params()
                    .iter()
                    .map(|&param| (param, &function.vars[param.0 as usize])),
                function.rets[0].0,
                function.rets[0].1,
                level >= Level::Scopes,
            )
            .and_then(|()| check::split(function.split, function.params().len()))
            .and_then(|()| {
                if level >= Level::Scopes {
                    variant_name(&names, function)
                } else {
                    Ok(())
                }
            })
            .map_err(|message| VerifyError {
                function: function.name.clone(),
                message,
            })?;
        }
        let mut unwinds = Vec::with_capacity(program.functions.len());
        for function in &program.functions {
            unwinds.push(walk(program, tables, &callees, function, level, record)?);
        }
        // 値の参照の規則は、参照の形 (`closure` の引数の数など) を本体の検査が確かめた後に見る
        if level >= Level::Scopes {
            for function in &program.functions {
                value_references(program, function).map_err(|message| VerifyError {
                    function: function.name.clone(),
                    message,
                })?;
            }
        }
        if level >= Level::Borrowed {
            for function in &program.functions {
                borrowed_values(program, function).map_err(|message| VerifyError {
                    function: function.name.clone(),
                    message,
                })?;
            }
        }
        Ok(unwinds)
    })
}

/// ランタイムがその関数に入るか。プログラムのエントリと始めの関数と`RuntimeEntry::ALL`の関数で、エンジンは名前でそれを探す。
fn entered(program: &Program, index: FnIdx) -> bool {
    let name = program.functions[index.0 as usize].name.as_str();
    index == program.entry
        || program.root == Some(index)
        || RuntimeEntry::ALL.iter().any(|entry| entry.name() == name)
}

/// 1つの関数の走査。ブロックの列の形を確かめ、本体を確かめる。`record`なら関数の巻き戻しの表も返す。
fn walk(
    program: &Program,
    tables: Tables<'_>,
    callees: &[Vec<bool>],
    function: &LirFn,
    level: Level,
    record: bool,
) -> Result<Option<Unwinds>, VerifyError> {
    shape(&block_shapes(function))
        .and_then(|dominators| {
            let mut checker = Checker::new(program, tables, callees, function, level, dominators);
            if record {
                checker.unwind = Some(Recorder {
                    entry: Vec::new(),
                    points: Vec::new(),
                    sets: Vec::new(),
                });
            }
            checker.run()
        })
        .map_err(|message| VerifyError {
            function: function.name.clone(),
            message,
        })
}

/// 捕獲を `captured` 個受けた後の引数と、結果がどれも一様か。
fn uniform_beyond(function: &LirFn, captured: usize) -> bool {
    function.rets.len() == 1
        && function.rets[0].0.is_uniform()
        && function
            .params()
            .iter()
            .skip(captured)
            .all(|&param| function.repr(param).is_uniform())
}

/// `<f>$uniform` という名前の関数は変種で、`<f>` があるときだけ存在し、すべて一様な ABI を持つ
/// (docs/spec/lir.md の「関数の ABI」)。
/// `names`はプログラムのすべての関数の名前である。
fn variant_name(names: &FxHashSet<&str>, function: &LirFn) -> Result<(), String> {
    let Some(base) = function.name.strip_suffix("$uniform") else {
        return Ok(());
    };
    if !names.contains(base) {
        return Err(format!("the variant has no function `{base}`"));
    }
    if function.split.is_some() || function.clause.is_some() || !uniform_beyond(function, 0) {
        return Err("the variant does not have the uniform ABI".to_string());
    }
    Ok(())
}

/// 値として参照する関数は、捕獲より後ろに引数を1つ以上持ち、その引数と結果が一様である。`clause`の印の関数は操作のABIで
/// 呼ばれるので除く (docs/spec/lir.mdの「関数の ABI」)。表にない番号と、`closure`の捕獲の数は、本体の検査が報告する。
fn value_references(program: &Program, function: &LirFn) -> Result<(), String> {
    let check = |target: FnIdx, captured: usize| -> Result<(), String> {
        match program.functions.get(target.0 as usize) {
            Some(callee) if callee.clause.is_none() && callee.params().is_empty() => Err(format!(
                "`{}` is used as a value, but it takes no parameters",
                callee.name
            )),
            Some(callee) if callee.clause.is_none() && !uniform_beyond(callee, captured) => {
                Err(format!(
                    "`{}` is used as a value with {captured} captures, but its later parameters and its result are not all uniform",
                    callee.name
                ))
            }
            _ => Ok(()),
        }
    };
    let mut result = Ok(());
    let mut reference = |target: FnIdx, captured: usize| {
        if result.is_ok() {
            result = check(target, captured);
        }
    };
    for block in &function.blocks {
        for stmt in &block.stmts {
            stmt.kind.for_each_fn(&mut reference);
        }
        block.term.kind.for_each_atom(|atom| {
            if let Atom::Fn(target) = atom {
                reference(target, 0);
            }
        });
    }
    result
}

/// エフェクトの表の名前はどれも違う。実行系はエフェクトに名前で番号を振り、組み込みのエフェクトの操作の形も名前で引いて
/// 確かめるので、同じ名前の2つ目のエフェクトは確かめを逃れる (docs/spec/lir.mdの「verifier」)。
fn distinct_effects(program: &Program) -> Result<(), VerifyError> {
    let mut seen = FxHashSet::default();
    for info in &program.effects {
        if !seen.insert(info.name.as_str()) {
            return Err(VerifyError {
                function: info.name.clone(),
                message: format!("the effect `{}` is declared twice", info.name),
            });
        }
    }
    Ok(())
}

/// `root`があれば、エンジンは始めの関数を引数なしで呼び、返った`obj`を1つエントリに渡す。エントリはその参照を持って
/// 手放すので、引数は貸されない。`root`がなければエントリの引数に規則はなく、エンジンが走らせる前に確かめる
/// (docs/spec/lir.mdの「verifier」「エンジンの約束」)。
fn root_abi(program: &Program) -> Result<(), VerifyError> {
    let Some(root) = program.root else {
        return Ok(());
    };
    let fail = |function: &LirFn, message: &str| VerifyError {
        function: function.name.clone(),
        message: message.to_string(),
    };
    let start = program.function(root);
    if !start.params().is_empty() {
        return Err(fail(start, "the start function takes parameters"));
    }
    if !matches!(start.rets[..], [(Repr::Obj, _)]) {
        return Err(fail(start, "the start function does not return one `obj`"));
    }
    let entry = program.function(program.entry);
    let params = entry.params();
    if params.len() != 1 || entry.repr(params[0]) != Repr::Obj {
        return Err(fail(
            entry,
            "the entry function does not take one `obj` from the start function",
        ));
    }
    if entry.block(BlockId::ENTRY).borrowed.contains(&params[0]) {
        return Err(fail(
            entry,
            "the entry function borrows the result of the start function",
        ));
    }
    Ok(())
}

/// 直接の呼び出しも末尾呼び出しも関数の値も、プログラムのエントリの関数 (`eml_lir::entry_function`) を名指さない。
/// 実行系はエントリの関数に根の項としてだけ入るので、ネイティブのコードはその入口で失敗を起こさない
/// (docs/spec/lir.mdの「verifier」、docs/spec/native.mdの「安全点」)。
fn no_named_entry(program: &Program) -> Result<(), VerifyError> {
    for function in &program.functions {
        let mut named = None;
        let mut name = |target: FnIdx| {
            let callee = program.functions.get(target.0 as usize);
            if named.is_none() && callee.is_some_and(|callee| entry_function(&callee.name)) {
                named = callee;
            }
        };
        for block in &function.blocks {
            for stmt in &block.stmts {
                if let StmtKind::Let {
                    rhs: Rhs::Call(Call::Direct(target, _)),
                    ..
                }
                | StmtKind::LetMany {
                    call: Call::Direct(target, _),
                    ..
                } = &stmt.kind
                {
                    name(*target);
                }
                stmt.kind.for_each_fn(|target, _| name(target));
            }
            if let TermKind::TailCall(Call::Direct(target, _)) = &block.term.kind {
                name(*target);
            }
            block.term.kind.for_each_atom(|atom| {
                if let Atom::Fn(target) = atom {
                    name(target);
                }
            });
        }
        if let Some(callee) = named {
            return Err(VerifyError {
                function: function.name.clone(),
                message: format!("`{}` is an entry function, but it is named", callee.name),
            });
        }
    }
    Ok(())
}

/// 開いた後の段では、配置のフィールドに構造体は来ない。構造体の型を宣言したフィールドは`tobj`である
/// (docs/spec/lir.mdの「verifier」)。
fn no_struct_layouts(program: &Program) -> Result<(), VerifyError> {
    for layout in &program.layouts {
        for constructor in &layout.constructors {
            if constructor
                .fields
                .iter()
                .any(|repr| matches!(repr, Repr::Struct(_)))
            {
                return Err(VerifyError {
                    function: layout.name.clone(),
                    message: format!(
                        "the constructor `{}` has a struct field, but no struct remains after flatten",
                        constructor.name
                    ),
                });
            }
        }
    }
    Ok(())
}

/// 貸された引数の印は借用のパスが付けるので、それより前の段は印を拒む (docs/spec/lir.mdの「ブロックの列」)。
fn no_borrowed(function: &LirFn) -> Result<(), String> {
    match function
        .blocks
        .iter()
        .find_map(|block| block.borrowed.first())
    {
        Some(&var) => Err(format!(
            "`{}.{}` is borrowed before the borrow pass",
            function.vars[var.0 as usize].name, var.0
        )),
        None => Ok(()),
    }
}

/// ブロックの貸された引数は、そのブロックの引数の部分列で、どれもRCの対象で`unr`である。
/// 固定の関数 (`LirFn::pinned`) は貸された引数を持たない (docs/spec/lir.mdの「verifier」)。
fn borrowed_params(program: &Program, function: &LirFn) -> Result<(), String> {
    let name = |var: VarId| format!("{}.{}", function.vars[var.0 as usize].name, var.0);
    for (index, block) in function.blocks.iter().enumerate() {
        let mut params = block.params.iter();
        if !block
            .borrowed
            .iter()
            .all(|borrowed| params.any(|param| param == borrowed))
        {
            return Err(format!(
                "the borrowed parameters of b{index} are not a subsequence of its parameters"
            ));
        }
        for &var in &block.borrowed {
            let info = &function.vars[var.0 as usize];
            if !info.repr.is_rc() {
                return Err(format!(
                    "`{}` ({}) is a borrowed parameter, but only {} can be",
                    name(var),
                    repr_text(&program.layouts, &program.structs, info.repr),
                    repr_names(|repr| repr.is_rc(), "and")
                ));
            }
            if info.mark != Mark::Unr {
                return Err(format!(
                    "`{}` ({}) is a borrowed parameter, but only unr can be",
                    name(var),
                    info.mark.name()
                ));
            }
        }
    }
    match function.blocks[BlockId::ENTRY.0 as usize].borrowed.first() {
        Some(&var) if function.pinned() => Err(format!(
            "`{}` of `{}` is borrowed, but the function is not called directly",
            name(var),
            function.name
        )),
        _ => Ok(()),
    }
}

/// 値の参照 (`&f`、`closure f(..)`) は、貸された引数を持つ関数を指さない。
/// `apply`と節の呼び出しは所有した語を渡すためである。表にない番号は、先に走る本体の検査が報告する。
fn borrowed_values(program: &Program, function: &LirFn) -> Result<(), String> {
    let check = |target: FnIdx| -> Result<(), String> {
        let Some(callee) = program.functions.get(target.0 as usize) else {
            return Ok(());
        };
        match callee.blocks[BlockId::ENTRY.0 as usize].borrowed.first() {
            Some(&param) => Err(format!(
                "`{}` is used as a value, but its parameter `{}.{}` is borrowed",
                callee.name, callee.vars[param.0 as usize].name, param.0
            )),
            None => Ok(()),
        }
    };
    let mut result = Ok(());
    let mut atom = |atom: Atom| {
        if let Atom::Fn(target) = atom
            && result.is_ok()
        {
            result = check(target);
        }
    };
    for block in &function.blocks {
        for stmt in &block.stmts {
            if let StmtKind::Let {
                var: _,
                rhs: Rhs::MakeClosure(target, _),
            } = &stmt.kind
            {
                check(*target)?;
            }
            stmt.kind.for_each_atom(&mut atom);
        }
        block.term.kind.for_each_atom(&mut atom);
    }
    result
}

/// 開いた後の段では、変数の表のどこにも構造体は残らない。開くパスは開いた構造体の変数を表から外す。
fn no_struct_vars(program: &Program, function: &LirFn) -> Result<(), String> {
    match function
        .vars
        .iter()
        .enumerate()
        .find(|(_, info)| matches!(info.repr, Repr::Struct(_)))
    {
        Some((index, info)) => Err(format!(
            "`{}.{index}` is {}, but no struct remains after flatten",
            info.name,
            repr_text(&program.layouts, &program.structs, info.repr)
        )),
        None => Ok(()),
    }
}

/// 関数の結果の並びは空でない。2つ以上の値を返す関数は開いた後の段だけにあり、開いた後の結果に構造体は残らない。
/// `clause` の印の関数は操作の ABI で値を1つ返す。
fn rets(program: &Program, function: &LirFn, level: Level, clause: bool) -> Result<(), String> {
    let text = || rets_text(&program.layouts, &program.structs, &function.rets);
    match function.rets.len() {
        0 => return Err("the function returns no values".to_string()),
        1 => {}
        _ if level < Level::Flattened => {
            return Err(format!("the function returns {} before flatten", text()));
        }
        _ if clause => {
            return Err(format!(
                "the function is a clause, but it returns {}",
                text()
            ));
        }
        _ => {}
    }
    if level >= Level::Flattened
        && function
            .rets
            .iter()
            .any(|(repr, _)| matches!(repr, Repr::Struct(_)))
    {
        return Err(format!(
            "the function returns {}, but no struct remains after flatten",
            text()
        ));
    }
    if level >= Level::Flattened {
        no_struct_vars(program, function)?;
    }
    Ok(())
}

fn with_tables<R>(program: &Program, f: impl FnOnce(Tables<'_>) -> R) -> R {
    let summaries = program.functions.iter().map(|function| FnSummary {
        name: &function.name,
        clause: function.clause,
        params: function.params().len(),
        landed: Some(landed(function, &program.c_functions)),
    });
    check::with_tables(
        &program.layouts,
        &program.structs,
        &program.effects,
        &program.masks,
        &program.strings,
        &program.c_functions,
        summaries,
        f,
    )
}

/// 飛んでいるyieldが通ってはならない文。巻き戻しの地点か、`prim yield_to`か、番地を読む行である。番地を読む行を入れるのは、
/// その行がダミーの語を番地として読まないためである (docs/spec/lir.mdの「yieldの確認までの間」「着地の印」)。
fn crosses(stmt: &Stmt, c_functions: &[CFunction]) -> bool {
    unwind::point(stmt, c_functions).is_some()
        || matches!(
            &stmt.kind,
            StmtKind::Let {
                var: _,
                rhs: Rhs::Prim(Prim::YieldTo, _)
            }
        )
        || matches!(
            &stmt.kind,
            StmtKind::Let {
                var: _,
                rhs: Rhs::Extern {
                    ext: ExternRef::Std(row),
                    ..
                },
            } if row.reads_address()
        )
}

/// 着地が入ったときの`function`の形 (docs/spec/lir.mdの「着地の印」)。エントリのブロックが最初の引数の
/// `prim yield_status`を最後の文に持ち、その値の`switch`で終わるなら、ブロックは地点を通らず、`0`のほかの
/// 行き先はどれも終えるブロックである。そうでなければ、エントリのブロックが終えるブロックである。関数の名前は
/// 見ない。着地の検査が、呼ぶ相手の本体を読まずにこれを引く。
fn landed(function: &LirFn, c_functions: &[CFunction]) -> Landed {
    // 終えるブロックは、どの地点より前に`yield_finish`を走らせるか、地点を持たずに`return`で終わる
    let finishing = |block: &Block| {
        for stmt in &block.stmts {
            if matches!(
                &stmt.kind,
                StmtKind::Let {
                    var: _,
                    rhs: Rhs::Prim(Prim::YieldFinish, _)
                }
            ) {
                return Landed::Finishes;
            }
            if crosses(stmt, c_functions) {
                return Landed::Crosses;
            }
        }
        if matches!(
            block.term.kind,
            TermKind::Return(_) | TermKind::ReturnMany(_)
        ) {
            Landed::Returns
        } else {
            Landed::Open
        }
    };
    let entry = &function.blocks[BlockId::ENTRY.0 as usize];
    if let Some(StmtKind::Let {
        var: status,
        rhs: Rhs::Prim(Prim::YieldStatus, args),
    }) = entry.stmts.last().map(|stmt| &stmt.kind)
        && let TermKind::Switch {
            scrutinee,
            layout: None,
            cases,
            default,
        } = &entry.term.kind
        && *scrutinee == Atom::Var(*status)
        && entry
            .params
            .first()
            .is_some_and(|&first| args.first() == Some(&Atom::Var(first)))
    {
        if entry.stmts.iter().any(|stmt| crosses(stmt, c_functions)) {
            return Landed::Crosses;
        }
        // 行き先が範囲の外なら、関数の走査が拒む。ここでは終えない道として数える
        let paths = cases
            .iter()
            .filter(|case| case.patterns != [CasePattern::Int(0)])
            .map(|case| case.target)
            .chain(*default)
            .map(|target| {
                function
                    .blocks
                    .get(target.0 as usize)
                    .map_or(Landed::Open, finishing)
            });
        let mut landed = Landed::Finishes;
        for path in paths {
            match path {
                Landed::Crosses | Landed::Open => return path,
                Landed::Returns => landed = Landed::Returns,
                Landed::Finishes => {}
            }
        }
        return landed;
    }
    finishing(entry)
}

/// 辺の規則の検査 (`shape`) に渡す、ブロックの形。
pub(crate) fn block_shapes(function: &LirFn) -> Vec<BlockShape> {
    function
        .blocks
        .iter()
        .map(|block| BlockShape {
            params: block.params.len(),
            term: match &block.term.kind {
                TermKind::Return(_) | TermKind::ReturnMany(_) | TermKind::TailCall(_) => {
                    TermShape::Exit
                }
                TermKind::Jump { target, args } => TermShape::Jump {
                    target: *target,
                    args: args.len(),
                },
                TermKind::Switch { .. } => TermShape::Switch {
                    targets: block.term.kind.successors().collect(),
                },
            },
        })
        .collect()
}

/// 呼び出しの結果を受ける所。`let` の束縛か、複数の値の `let` の束縛の並びか、`tail` の呼び出し元の結果である。
#[derive(Clone, Copy)]
enum Receiver<'v> {
    Bound(VarId),
    Many(&'v [VarId]),
    Tail,
}

/// フィールドの出どころ。分解した値、コンストラクタ、位置である。`release` が名前を書いた変数を確かめるのに使う。
/// フィールドの数は、分解と `release` のどちらも配置で確かめるので持たない (R8)。
#[derive(Clone, Copy, PartialEq, Eq)]
struct Origin {
    value: VarId,
    ctor: Ctor,
    slot: usize,
}

/// 経路の状態。どれも関数のアリーナ(`Owned::sets`)の持続する集合なので、行き先へはIDで写し、合流ではIDで比べるか
/// 共通部分をとる(docs/spec/lir.mdの「verifier」)。
#[derive(Clone, Copy)]
struct Held {
    /// RCの対象の変数ごとの、所有している参照の数。0になった変数は除く。所有の段では、経路でまだ使っていないtokenも
    /// 1として持つ。tokenも経路ごとにちょうど1回使うので、所有と同じ写し方で`switch`の行き先へ渡せる
    /// (docs/spec/object-model.mdの「reuse」)。
    counts: SetId,
    /// `counts`にあるtoken。tokenが残っていないかを、所有の全体を回らずに確かめるために持つ。
    tokens: SetId,
    /// 構築子が分かっている変数と、その構築子の番号(`CtorNumbers`)。タグのcaseの行き先はその
    /// scrutineeの、`unpack`はその値の構築子を知る。変数は1回だけ定義され、データは変わらないので、事実は道の上で
    /// 消えない。合流するブロックでは、入るすべての道で分かっているものだけが残る。reuseのパスと同じ求め方である
    /// (crates/eml_lir/src/reuse.rs)。フィールドのない構築子は箱でなく即値で、手放すことがないので数えない。
    known: SetId,
}

impl Held {
    const EMPTY: Held = Held {
        counts: SetId::EMPTY,
        tokens: SetId::EMPTY,
        known: SetId::EMPTY,
    };

    /// 合流で等しくなければならない部分。tokenは`jump`で残らないので、実際には所有の多重集合を比べる。
    fn owned(self) -> (SetId, SetId) {
        (self.counts, self.tokens)
    }
}

/// 前の写しの後に変えた変数の数。1つのブロックの中の変更は、ブロックが写しを要るまでここにためる。1つの変数を変える
/// たびに持続する集合を作り直すと、木の深さだけの節点をそのたびにhash-consするので、1つのブロックで多くの値を作って
/// 消費する本体(幅の広いタプルなど)では、その費用が検査の大半になる。写すときには、残った変更だけを集合に当てる。
/// 変数ごとの表は関数の変数の数だけの長さで、変えた変数の並びを持つので、写しと捨てる手間は変えた変数の数に比例する。
struct Draft {
    /// 変えた変数の今の数。0は集合から除いた変数である。`changed`にある変数だけが意味を持つ。
    values: Vec<u32>,
    changed: Vec<bool>,
    order: Vec<VarId>,
}

impl Draft {
    fn new(vars: usize) -> Draft {
        Draft {
            values: vec![0; vars],
            changed: vec![false; vars],
            order: Vec::new(),
        }
    }

    fn get(&self, var: VarId) -> Option<u32> {
        let index = var.0 as usize;
        self.changed[index].then(|| self.values[index])
    }

    fn set(&mut self, var: VarId, value: u32) {
        let index = var.0 as usize;
        if !self.changed[index] {
            self.changed[index] = true;
            self.order.push(var);
        }
        self.values[index] = value;
    }

    /// 変更を`set`に当て、変更を空にする。木の形は集合だけで決まるので、当てる順は結果を変えない。
    fn commit(&mut self, sets: &mut LiveSets, mut set: SetId) -> SetId {
        for var in self.order.drain(..) {
            let index = var.0 as usize;
            self.changed[index] = false;
            set = match self.values[index] {
                0 => sets.remove(set, var),
                value => sets.put(set, var, value),
            };
        }
        set
    }

    fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
}

/// 今の経路の状態と、関数のすべての経路の状態を持つアリーナ。今の経路の所有の数と分かっている構築子は、写した状態
/// `held`と、その後の変更`counts`と`known`からなる。tokenはまれなので、集合を直接変える。
struct Owned {
    sets: LiveSets,
    held: Held,
    counts: Draft,
    known: Draft,
    /// `Held::known`の数が指す構築子。
    ctors: CtorNumbers,
}

impl Owned {
    fn new(vars: usize) -> Owned {
        Owned {
            sets: LiveSets::default(),
            held: Held::EMPTY,
            counts: Draft::new(vars),
            known: Draft::new(vars),
            ctors: CtorNumbers::default(),
        }
    }

    /// 今の経路の状態を集合にして返す。`switch`の行き先、合流、巻き戻しの地点、関数の終わり、ブロック0の入口の記録
    /// と誤りの文が使う。
    fn snapshot(&mut self) -> Held {
        self.held.counts = self.counts.commit(&mut self.sets, self.held.counts);
        self.held.known = self.known.commit(&mut self.sets, self.held.known);
        self.held
    }

    /// 今の経路を`held`にする。前の経路は`switch`の行き先か終端で写してあるので、ためた変更はない。
    /// releaseでも確かめる。残った変更は持つ参照を隠すか作るかして、誤ったRCを受け入れさせるためである
    fn restore(&mut self, held: Held) {
        assert!(
            self.counts.is_empty() && self.known.is_empty(),
            "a path leaves changes that were not written to its state"
        );
        self.held = held;
    }

    fn contains(&self, var: VarId) -> bool {
        self.count(var) != 0
    }

    fn count(&self, var: VarId) -> u32 {
        self.counts
            .get(var)
            .unwrap_or_else(|| self.sets.count(self.held.counts, var))
    }

    /// `var`の数を`count`にする。0なら除く。
    fn set(&mut self, var: VarId, count: u32) {
        self.counts.set(var, count);
    }

    /// 参照を1つ足す。数が`u32::MAX`を超えるなら何も変えずに`false`を返す。折り返せば数0の変数として除かれ、
    /// 手放していない参照を見落とすためである。
    fn add(&mut self, var: VarId) -> bool {
        match self.count(var).checked_add(1) {
            Some(count) => {
                self.set(var, count);
                true
            }
            None => false,
        }
    }

    fn insert_token(&mut self, token: VarId) {
        self.set(token, 1);
        self.held.tokens = self.sets.insert(self.held.tokens, token);
    }

    /// tokenを除く。持っていたかを返す。
    fn remove_token(&mut self, token: VarId) -> bool {
        let held = self.contains(token);
        self.set(token, 0);
        self.held.tokens = self.sets.remove(self.held.tokens, token);
        held
    }

    /// 写した状態の変数とその数を、変数の昇る順に回る。
    fn entries(&self, held: Held) -> impl Iterator<Item = (VarId, u32)> + '_ {
        self.sets.entries(held.counts)
    }

    /// この経路で`var`の構築子が`ctor`だと分かる。
    fn know(&mut self, var: VarId, ctor: Ctor) {
        let number = self.ctors.number(ctor);
        self.known.set(var, number);
    }

    /// この経路で分かっている`var`の構築子。
    fn known(&self, var: VarId) -> Option<Ctor> {
        let number = self
            .known
            .get(var)
            .unwrap_or_else(|| self.sets.count(self.held.known, var));
        self.ctors.ctor(number)
    }
}

struct Checker<'a> {
    program: &'a Program,
    function: &'a LirFn,
    level: Level,
    /// 呼び出しと`jump`のどの引数を貸すか。
    lends: Lends<'a>,
    /// 根が貸されたブロックの引数である変数。その引数自身か、それから分解したフィールドである。定義のときに決まるので、
    /// 関数に1つの表にする (R5)。
    entry_borrowed: Vec<bool>,
    /// 呼んだ側が支える変数。貸されたブロックの引数か、所有の数0のそういう変数から束縛したフィールドである。
    /// いつも読めて、`dup`なしには消費できない。
    entry_backed: Vec<bool>,
    /// 所有にも命令の型にも関わらない検査の状態。
    cx: Context<'a>,
    /// 着地の印の検査が使うエントリの生存集合と、その集合のアリーナ。印がなければ求めない。
    live_in: std::cell::RefCell<Option<(LiveSets, Vec<SetId>)>>,
    /// まだ着いていないブロックのエントリの所有。`switch` の行き先は1本の辺から、合流するブロックは最初の `jump` から
    /// 作る。
    pending: FxHashMap<u32, Held>,
    /// フィールドの持ち主と出どころ。変数は1回だけ定義されるので(R5)、出どころは関数に1つの表にする。持ち主は、最後に
    /// 分かった、フィールドを有効にする値である。経路によって変わるので、所有の数を見てから使う(`holder`、
    /// docs/spec/lir.mdの「verifier」)。
    owners: Vec<Cell<Option<VarId>>>,
    origins: Vec<Option<Origin>>,
    /// token ごとの、元の値とそのコンストラクタ。`owners` と同じく、変数は1回だけ定義されるので関数に1つの表にする。
    token_sources: Vec<Option<(VarId, Ctor)>>,
    /// 構造体の`unbox`が読む箱。その`release`だけが`unboxed`の印を持ち、いつも持つ。コード生成は印の付いた`release`
    /// を、ダミーを受けても何もしない形にするためである
    /// (docs/spec/lir.mdの「ダミーの値」)。変数は1回だけ
    /// 定義されるので (R5)、関数に1つの表にする。
    unboxed: Vec<bool>,
    /// 巻き戻しの地点ごとの所有を書き留める先。表を求める走査だけが与える。
    unwind: Option<Recorder>,
}

/// 書き留めたエントリの行と地点。地点の鎖は、走査の後に`sets`から作る。
struct Recorder {
    entry: Vec<(VarId, u32)>,
    points: Vec<UnwindPoint>,
    /// 地点ごとの、命令の直後に所有しているものの集合。tokenも数1で入る。
    sets: Vec<SetId>,
}

impl Recorder {
    /// 地点の鎖を作り、表を返す(docs/spec/lir.mdの「巻き戻しの地点」)。
    fn finish(mut self, function: &LirFn, sets: &mut LiveSets) -> Unwinds {
        let is_token = |var| function.repr(var) == Repr::Token;
        let (nodes, heads) = unwind::chains(sets, &self.sets, is_token);
        for (point, head) in self.points.iter_mut().zip(heads) {
            point.node = head;
        }
        let unwinds = Unwinds {
            entry: self.entry,
            nodes,
            points: self.points,
        };
        // debugのビルドでは、地点の少ない関数で、どの地点の鎖も書き留めた集合にちょうどなることを確かめる。比べるのは
        // 地点の数と集合の大きさの積の手間なので、地点の多い関数では確かめない
        if cfg!(debug_assertions) && unwinds.points.len() <= 64 {
            for (point, &set) in unwinds.points.iter().zip(&self.sets) {
                let (tokens, owned): (Vec<_>, Vec<_>) =
                    sets.entries(set).partition(|&(var, _)| is_token(var));
                let tokens: Vec<VarId> = tokens.into_iter().map(|(token, _)| token).collect();
                assert_eq!(
                    unwinds.released(point),
                    (owned, tokens),
                    "the unwind chain of `{}` at {:?} {} releases other values than the point owns",
                    function.name,
                    point.block,
                    point.stmt
                );
            }
        }
        unwinds
    }
}

impl<'a> Checker<'a> {
    fn new(
        program: &'a Program,
        tables: Tables<'a>,
        callees: &'a [Vec<bool>],
        function: &'a LirFn,
        level: Level,
        dominators: Dominators,
    ) -> Self {
        Checker {
            program,
            function,
            level,
            lends: Lends::new(&program.c_functions, callees, function),
            entry_borrowed: vec![false; function.vars.len()],
            entry_backed: vec![false; function.vars.len()],
            // 境界の検査は、box の挿入の後の段 (範囲の段と所有の段) だけで行う
            cx: Context::new(tables, &function.vars, level >= Level::Scopes, dominators),
            live_in: std::cell::RefCell::new(None),
            pending: FxHashMap::default(),
            owners: vec![Cell::new(None); function.vars.len()],
            origins: vec![None; function.vars.len()],
            token_sources: vec![None; function.vars.len()],
            unboxed: function.struct_boxes(),
            unwind: None,
        }
    }

    fn run(mut self) -> Result<Option<Unwinds>, String> {
        let function = self.function;
        let mut owned = Owned::new(function.vars.len());
        for (index, block) in function.blocks.iter().enumerate() {
            let index = index as u32;
            owned.restore(if index == 0 {
                Held::EMPTY
            } else {
                // `walk`はこの走査の前に`shape`でR3とR4を確かめる。前のブロックはどれも、誤りで止まらなければ
                // 辺の行き先に状態を置いてある
                self.pending
                    .remove(&index)
                    .expect("R3 and R4 give every block an edge from an earlier block")
            });
            self.cx.at = Site::entry(index);
            for &param in &block.params {
                self.define(&mut owned, param, self.cx.at)?;
                // 貸された引数は所有の数0で始まる。物体は呼んだ側が生かしておく
                if block.borrowed.contains(&param) {
                    owned.set(param, 0);
                    self.entry_borrowed[param.0 as usize] = true;
                    self.entry_backed[param.0 as usize] = true;
                }
            }
            self.check_block(index, block, &mut owned)?;
        }
        Ok(self
            .unwind
            .map(|recorder| recorder.finish(function, &mut owned.sets)))
    }

    fn check_block(&mut self, index: u32, block: &Block, owned: &mut Owned) -> Result<(), String> {
        let function = self.function;
        if index == 0
            && let Some(recorder) = &mut self.unwind
        {
            let held = owned.snapshot();
            recorder.entry = owned
                .entries(held)
                .filter(|&(var, _)| function.repr(var).is_rc())
                .map(|(var, _)| (var, 1))
                .collect();
        }
        for (at, stmt) in block.stmts.iter().enumerate() {
            self.cx.at = Site {
                block: index,
                index: at as i64,
            };
            self.check_stmt(owned, stmt)?;
            let marked = match &stmt.kind {
                StmtKind::Let {
                    var: _,
                    rhs: Rhs::Call(call),
                }
                | StmtKind::LetMany { vars: _, call } => call.prompt(),
                _ => None,
            };
            if let Some(marker) = marked {
                self.check_landing(block, at, marker)?;
            }
            if let StmtKind::Let {
                var: _,
                rhs: Rhs::Call(call),
            }
            | StmtKind::LetMany { vars: _, call } = &stmt.kind
                && call.prompt().is_none()
                && reuse::may_yield(self.program, function, call)
            {
                self.check_yield_window(block, at, call)?;
            }
            if let Some(recorder) = &mut self.unwind
                && let Some((vars, landing)) = unwind::point(stmt, &self.program.c_functions)
            {
                // 束縛した変数は命令が戻ってから現れるので、巻き戻しで手放すものに入れない
                let mut set = owned.snapshot().counts;
                for &var in vars {
                    set = owned.sets.remove(set, var);
                }
                recorder.sets.push(set);
                recorder.points.push(UnwindPoint {
                    block: BlockId(index),
                    stmt: at,
                    node: None,
                    landing,
                });
            }
        }
        self.cx.at = Site {
            block: index,
            index: block.stmts.len() as i64,
        };
        self.check_term(owned, block)
    }

    fn check_stmt(&mut self, owned: &mut Owned, stmt: &Stmt) -> Result<(), String> {
        let mut atoms = Vec::new();
        stmt.kind.for_each_atom(|atom| atoms.push(atom));
        self.no_token_values(&atoms)?;
        match &stmt.kind {
            StmtKind::Let { var, rhs } => {
                self.check_rhs(owned, *var, rhs)?;
                match rhs {
                    Rhs::Call(call) => {
                        let never = self.never_returns(call);
                        self.cx.note_never(*var, never);
                        // 継続を2回再開すると、yield の後の `con` が同じ箱を2回使うので、token は yield しうる呼び出しを
                        // またがない (docs/spec/object-model.md の「reuse」)
                        if reuse::may_yield(self.program, self.function, call) {
                            self.no_token_live(owned, || {
                                format!(
                                    "live after {}, which may yield",
                                    self.call_text(call, false)
                                )
                            })?;
                        }
                    }
                    Rhs::MakeClosure(target, args) => {
                        self.cx.note_closure(*var, *target, args.len());
                    }
                    Rhs::Extern { ext, args: _ } => {
                        self.cx
                            .note_never(*var, self.program.row(*ext).ret == OpRet::Never);
                    }
                    Rhs::Prim(_, _)
                    | Rhs::Evidence { .. }
                    | Rhs::ConstString(_)
                    | Rhs::Con { .. }
                    | Rhs::Drop(_)
                    | Rhs::Box(_)
                    | Rhs::Unbox(_) => {}
                }
                self.define(owned, *var, self.cx.at)
            }
            StmtKind::LetMany { vars, call } => {
                if self.level < Level::Flattened {
                    return Err(format!(
                        "a let of {} values is formed before flatten",
                        vars.len()
                    ));
                }
                for &var in vars {
                    self.cx.binding(var, Gives::Own)?;
                }
                self.check_call(owned, call, Receiver::Many(vars))?;
                if reuse::may_yield(self.program, self.function, call) {
                    self.no_token_live(owned, || {
                        format!(
                            "live after {}, which may yield",
                            self.call_text(call, false)
                        )
                    })?;
                }
                for &var in vars {
                    self.define(owned, var, self.cx.at)?;
                }
                Ok(())
            }
            StmtKind::Unpack {
                value,
                ctor,
                fields,
            } => {
                self.cx.check_unpack(*value, *ctor, fields)?;
                self.read(owned, *value, "unpacked")?;
                owned.know(*value, *ctor);
                self.bind_fields(owned, *value, *ctor, fields.bound(), self.cx.at)
            }
            StmtKind::UnboxStruct {
                value,
                ctor,
                fields,
            } => {
                if self.level < Level::Flattened {
                    return Err(format!(
                        "an unbox of `{}` as `{}` is formed before flatten",
                        self.cx.name(*value),
                        layout_text(&self.program.layouts, ctor.layout)
                    ));
                }
                self.check_unbox_struct(*value, *ctor, fields)?;
                self.read(owned, *value, "unboxed")?;
                owned.know(*value, *ctor);
                let fields = fields
                    .iter()
                    .enumerate()
                    .filter_map(|(slot, field)| field.map(|field| (slot, field)));
                self.bind_fields(owned, *value, *ctor, fields, self.cx.at)
            }
            StmtKind::Dup(var) => {
                self.rc_allowed(*var, "duplicated")?;
                self.shareable(*var, "duplicated")?;
                self.read(owned, *var, "duplicated")?;
                if !self.function.repr(*var).is_rc() {
                    return Err(format!(
                        "`{}` is duplicated but is not reference counted",
                        self.cx.name(*var)
                    ));
                }
                self.add_reference(owned, *var, "duplicated")
            }
            StmtKind::Decref(var) => {
                self.rc_allowed(*var, "released")?;
                self.shareable(*var, "released")?;
                self.give_up(owned, *var, "released")
            }
            StmtKind::Release {
                value,
                ctor,
                fields,
                token,
                unboxed,
            } => {
                self.rc_allowed(*value, "released with its fields")?;
                match (*unboxed, self.unboxed[value.0 as usize]) {
                    (false, true) => {
                        return Err(format!(
                            "`{}` is unboxed as a struct, but its release is not marked unboxed",
                            self.cx.name(*value)
                        ));
                    }
                    (true, false) => {
                        return Err(format!(
                            "`{}` is released as unboxed, but it is not unboxed as a struct",
                            self.cx.name(*value)
                        ));
                    }
                    _ => {}
                }
                self.release(owned, *value, *ctor, fields, token.is_some())?;
                match *token {
                    Some(token) => self.define_token(owned, token, *value, *ctor),
                    None => Ok(()),
                }
            }
            StmtKind::DropToken(token) => {
                self.rc_allowed(*token, "dropped")?;
                self.use_token(owned, *token)
            }
        }
    }

    fn is_token(&self, var: VarId) -> bool {
        self.function.repr(var) == Repr::Token
    }

    /// token は、token を受ける `con` と `drop_token` でだけ使う。値の位置 (呼び出し、`apply`、`clause`、extern と
    /// `prim` の引数、閉包の捕獲、`con` のフィールド、`jump` の実引数、`return` の値、`switch` の scrutinee) には
    /// 現れない (docs/spec/object-model.md の「reuse」)。
    fn no_token_values(&self, atoms: &[Atom]) -> Result<(), String> {
        match atoms.iter().find_map(|&atom| match atom {
            Atom::Var(var) if self.is_token(var) => Some(var),
            _ => None,
        }) {
            Some(token) => Err(format!(
                "the token `{}` is used as a value",
                self.cx.name(token)
            )),
            None => Ok(()),
        }
    }

    /// 経路でまだ使っていない token がないこと。`state` は誤りの文で token の状態を言う句である。
    fn no_token_live(&self, owned: &Owned, state: impl FnOnce() -> String) -> Result<(), String> {
        match owned.sets.iter(owned.held.tokens).next() {
            Some(token) => Err(format!(
                "the token `{}` is {}",
                self.cx.name(token),
                state()
            )),
            None => Ok(()),
        }
    }

    /// token を定義する `release` の token。元の値とコンストラクタを、token を受ける `con` の検査のために覚える。
    fn define_token(
        &mut self,
        owned: &mut Owned,
        token: VarId,
        value: VarId,
        ctor: Ctor,
    ) -> Result<(), String> {
        if !self.is_token(token) {
            return Err(format!(
                "`{}` ({}) is bound to a release, which gives a token",
                self.cx.name(token),
                self.function.repr(token).name()
            ));
        }
        self.cx.define(token, self.cx.at)?;
        owned.insert_token(token);
        self.token_sources[token.0 as usize] = Some((value, ctor));
        Ok(())
    }

    /// token を使う。経路でまだ使っていない token に限る。
    fn use_token(&self, owned: &mut Owned, token: VarId) -> Result<(), String> {
        self.cx.visible(token)?;
        if !self.is_token(token) {
            return Err(format!(
                "`{}` ({}) is used as a token",
                self.cx.name(token),
                self.function.repr(token).name()
            ));
        }
        if !owned.remove_token(token) {
            return Err(format!("the token `{}` is used twice", self.cx.name(token)));
        }
        Ok(())
    }

    /// token を受ける `con` の検査。箱の物理的な語の数は、token の元のコンストラクタと同じである。ヘッダを書かない
    /// `con` は、元と同じ配置の同じタグで、`lin` ビットの条件 (元の変数が `unr` か、`con` の束縛が `lin`) を満たす。
    /// 書かない引数は、元の値を分解して束縛した変数で、元と `con` で物理的な位置と語の種類が同じである。箱は中身を
    /// 消さないので、その位置には同じ語が残っている (docs/spec/object-model.md の「reuse」と「`lin` ビット」)。
    fn check_reuse(
        &self,
        owned: &mut Owned,
        var: VarId,
        ctor: Ctor,
        args: &[Atom],
        reuse: &Reuse,
    ) -> Result<(), String> {
        let token = reuse.token;
        self.rc_allowed(token, "reused")?;
        self.use_token(owned, token)?;
        // `use_token`は`owned`にあるtokenだけを通し、tokenを`owned`に入れるのは`define_token`だけである。
        // 引数やほかの右辺で束縛したtokenは`define`が断る
        let (source, from) = self.token_sources[token.0 as usize]
            .expect("only a release defines a token, and it records the source");
        // どちらのコンストラクタも、`check_con` と `release` が配置で確かめてある
        let (layout, _, constructor) = self.cx.ctor(ctor, "a con")?;
        let (from_layout, _, from_constructor) = self.cx.ctor(from, "a release")?;
        let (shape, from_shape) = (constructor.shape(), from_constructor.shape());
        let what = format!("a con of `{}` #{}", layout.name, ctor.tag);
        let token_name = self.cx.name(token);
        let words = |words: Option<u32>| {
            words.map_or(
                format!(
                    "{} or more scanned words",
                    crate::Shape::REUSE_SCANNED_LIMIT
                ),
                |words| format!("{words} words"),
            )
        };
        match (shape.reuse_words(), from_shape.reuse_words()) {
            (Some(needed), Some(held)) if needed == held => {}
            (needed, held) => {
                return Err(format!(
                    "{what} has {}, but the token `{token_name}` holds {}",
                    words(needed),
                    words(held)
                ));
            }
        }
        if reuse.in_place {
            if ctor != from {
                return Err(format!(
                    "{what} rebuilds the token `{token_name}` in place, but the token comes from `{}` #{}",
                    from_layout.name, from.tag
                ));
            }
            let (source_mark, mark) = (self.function.mark(source), self.function.mark(var));
            if source_mark != Mark::Unr && mark != Mark::Lin {
                return Err(format!(
                    "{what} rebuilds the token `{token_name}` in place, but `{}` is {} and `{}` is {}",
                    self.cx.name(source),
                    source_mark.name(),
                    self.cx.name(var),
                    mark.name()
                ));
            }
        }
        if reuse.skip.len() != args.len() {
            return Err(format!(
                "{what} has {} arguments, but {} skip marks",
                args.len(),
                reuse.skip.len()
            ));
        }
        for (index, (&arg, _)) in args
            .iter()
            .zip(&reuse.skip)
            .enumerate()
            .filter(|(_, (_, skip))| **skip)
        {
            // 変数、元のフィールド、新しいフィールドの語の種類が同じでなければならない。`unit`の変数は定数`()`で、
            // `tobj`のフィールドの語ではない (docs/spec/lir.mdの「値の表現」)
            let kept = match arg {
                Atom::Var(field) => self.origins[field.0 as usize].is_some_and(|origin| {
                    origin.value == source
                        && origin.ctor == from
                        && self.function.repr(field).is_rc() == constructor.fields[index].is_rc()
                        && from_constructor.fields[origin.slot].is_rc()
                            == constructor.fields[index].is_rc()
                        && from_shape.positions[origin.slot] == shape.positions[index]
                }),
                Atom::Int(_)
                | Atom::Float(_)
                | Atom::Unit
                | Atom::Tag(_)
                | Atom::Fn(_)
                | Atom::Mask(_) => false,
            };
            if !kept {
                return Err(format!(
                    "argument {index} of {what} is skipped, but {} is not at the same position in the box of the token `{token_name}`",
                    self.cx.atom_text(arg)
                ));
            }
        }
        Ok(())
    }

    fn check_term(&mut self, owned: &mut Owned, block: &Block) -> Result<(), String> {
        let term = &block.term;
        let mut atoms = Vec::new();
        term.kind.for_each_atom(|atom| atoms.push(atom));
        self.no_token_values(&atoms)?;
        // token は合流するブロックへ流れず、関数からも出ない (docs/spec/object-model.md の「reuse」)
        match &term.kind {
            TermKind::Return(_) | TermKind::ReturnMany(_) => {
                self.no_token_live(owned, || "still live at a return".to_string())?
            }
            TermKind::TailCall(_) => {
                self.no_token_live(owned, || "still live at a tail call".to_string())?;
            }
            TermKind::Jump { target, args: _ } => {
                self.no_token_live(owned, || format!("still live at a jump to b{}", target.0))?
            }
            TermKind::Switch { .. } => {}
        }
        match &term.kind {
            TermKind::Return(atom) => {
                self.consume(owned, *atom)?;
                self.check_returned(std::slice::from_ref(atom))?;
                self.nothing_owned(owned)
            }
            TermKind::ReturnMany(atoms) => {
                if self.level < Level::Flattened {
                    return Err(format!(
                        "a return of {} values is formed before flatten",
                        atoms.len()
                    ));
                }
                for &atom in atoms {
                    self.consume(owned, atom)?;
                }
                self.check_returned(atoms)?;
                self.nothing_owned(owned)
            }
            TermKind::TailCall(call) => {
                if self.level < Level::Scopes {
                    return Err(format!("{} is formed before contract", tail_text(call)));
                }
                self.check_call(owned, call, Receiver::Tail)?;
                self.nothing_owned(owned)
            }
            TermKind::Jump { target, args } => {
                let block = self.function.block(*target);
                for (&arg, &param) in args.iter().zip(&block.params) {
                    self.cx.check_passed(*target, arg, param)?;
                }
                // 合流するブロックは入った辺を区別できないので、どの辺も数える変数を渡せない (`VarInfo::counted`)
                for (&arg, &param) in args.iter().zip(&block.params) {
                    if let Atom::Var(var) = arg
                        && block.borrowed.contains(&param)
                        && self.is_counted(var)
                    {
                        return Err(format!(
                            "`{}` is passed to the borrowed parameter `{}` of b{}, but it is not borrowed from the caller",
                            self.cx.name(var),
                            self.cx.name(param),
                            target.0
                        ));
                    }
                }
                let (consumed, lent) = self.uses(
                    |f| term.kind.for_each_consumed(&self.lends, f),
                    |f| term.kind.for_each_lent(&self.lends, f),
                );
                self.consume_and_lend(owned, &consumed, &lent, || {
                    format!("passed to b{}", target.0)
                })?;
                self.merge(*target, owned)
            }
            TermKind::Switch {
                scrutinee,
                layout,
                cases,
                default,
            } => {
                self.cx
                    .check_switch(*scrutinee, *layout, cases, *default, Cases::Lir)?;
                // `switch` は scrutinee を読むだけなので、どの行き先も scrutinee の所有を引き継ぐ
                match *scrutinee {
                    Atom::Var(var) => self.read(owned, var, "switched on")?,
                    atom => self.consume(owned, atom)?,
                }
                let held = owned.snapshot();
                // 行き先は辺を1本しか持たないので (R3)、ここでエントリの状態を決める。フィールドは行き先の先頭で定義する
                for case in cases {
                    owned.restore(held);
                    let site = Site::entry(case.target.0);
                    // 配置とタグは `switch_layout` が確かめた
                    if let (Atom::Var(value), Some(layout), &[CasePattern::Tag(tag)]) =
                        (*scrutinee, *layout, &case.patterns[..])
                    {
                        let ctor = Ctor { layout, tag };
                        if !case.fields.is_empty() {
                            owned.know(value, ctor);
                        }
                        self.bind_fields(
                            owned,
                            value,
                            ctor,
                            case.fields.iter().copied().enumerate(),
                            site,
                        )?;
                    }
                    let entry = owned.snapshot();
                    self.pending.insert(case.target.0, entry);
                }
                if let Some(default) = default {
                    self.pending.insert(default.0, held);
                }
                Ok(())
            }
        }
    }

    /// 構造体の `unbox` の値は箱 (`obj` か `tobj`) で、配置はコンストラクタを1つ持つ。名前を書いたフィールドの変数は、
    /// 配置の宣言した Repr と互換である。構造体の型を宣言したフィールドは `tobj` で、続く `unbox` が受け直す
    /// (docs/spec/lir.md の「ブロックの列」)。
    fn check_unbox_struct(
        &self,
        value: VarId,
        ctor: Ctor,
        fields: &[Option<VarId>],
    ) -> Result<(), String> {
        let repr = self.function.repr(value);
        if !matches!(repr, Repr::Obj | Repr::TObj) {
            return Err(format!(
                "`{}` ({}) is unboxed as a struct, but only obj and tobj can be",
                self.cx.name(value),
                self.cx.repr_text(repr)
            ));
        }
        let (layout, _, constructor) = self.cx.ctor(ctor, "an unbox")?;
        if layout.constructors.len() != 1 {
            return Err(format!(
                "an unbox of `{}` names `{}`, which has {} constructors",
                self.cx.name(value),
                layout.name,
                layout.constructors.len()
            ));
        }
        field_count(
            format!("an unbox of `{}` as `{}`", self.cx.name(value), layout.name),
            fields.len(),
            constructor,
        )?;
        for (slot, (field, &declared)) in fields.iter().zip(&constructor.fields).enumerate() {
            let Some(field) = *field else { continue };
            let field_repr = self.function.repr(field);
            if !self.cx.compatible(field_repr, declared) {
                return Err(format!(
                    "field {slot} of an unbox of `{}` is `{}` ({}), but the layout has {}",
                    self.cx.name(value),
                    self.cx.name(field),
                    self.cx.repr_text(field_repr),
                    declared.name()
                ));
            }
        }
        Ok(())
    }

    /// `return` の値の並びは、関数の結果の並びと長さが同じで、値ごとに Repr が互換で印も互換である
    /// (docs/spec/lir.md の「末尾の位置の呼び出し」)。
    fn check_returned(&self, atoms: &[Atom]) -> Result<(), String> {
        let rets = &self.function.rets;
        if atoms.len() != rets.len() {
            return Err(format!(
                "a return gives {} values, but the function returns {}",
                atoms.len(),
                rets_text(&self.program.layouts, &self.program.structs, rets)
            ));
        }
        for (&atom, &(repr, mark)) in atoms.iter().zip(rets) {
            self.cx.check_returned(atom, repr, mark)?;
        }
        Ok(())
    }

    /// 合流するブロックに入る `jump` は、渡す値を除いて、どれも同じ多重集合を所有する。その集合がエントリの所有になる (R6)。
    fn merge(&mut self, target: BlockId, owned: &mut Owned) -> Result<(), String> {
        let held = owned.snapshot();
        let Some(&first) = self.pending.get(&target.0) else {
            self.pending.insert(target.0, held);
            return Ok(());
        };
        // 等しい多重集合は等しいIDを持つので、IDを比べるだけで決まる
        if first.owned() != held.owned() {
            return Err(format!(
                "a jump to b{} owns {} but an earlier jump to it owns {}",
                target.0,
                self.owned_names(owned, held),
                self.owned_names(owned, first)
            ));
        }
        // エントリで分かっている構築子は、入るすべての`jump`の道で分かっているものの共通部分である
        let known = owned.sets.meet(first.known, held.known);
        self.pending.insert(target.0, Held { known, ..first });
        Ok(())
    }

    /// 変数を多くとも1回定義し (R5)、RC の対象なら所有を1つ持つ。token は token を定義する `release` でだけ定義する
    /// (`define_token`)。
    fn define(&mut self, owned: &mut Owned, var: VarId, site: Site) -> Result<(), String> {
        if self.is_token(var) {
            return Err(format!(
                "`{}` is a token, but only a release defines one",
                self.cx.name(var)
            ));
        }
        self.cx.define(var, site)?;
        if self.level == Level::Ownership && self.function.repr(var).is_rc() {
            owned.set(var, 1);
        }
        Ok(())
    }

    /// RC の対象の変数の、所有している参照の数。0 なら、`what` (使う、捨てる) ことはできない。持ち主が所有を持つ
    /// フィールドは、借りているだけなので所有を渡せない。
    fn count(&self, owned: &Owned, var: VarId, what: &str) -> Result<u32, String> {
        self.cx.visible(var)?;
        if !self.function.repr(var).is_rc() {
            return Err(format!(
                "`{}` is {what} but is not reference counted",
                self.cx.name(var)
            ));
        }
        let count = owned.count(var);
        if count == 0 {
            if self.entry_backed[var.0 as usize] {
                return Err(format!(
                    "`{}` is {what} but is only borrowed from the caller",
                    self.cx.name(var)
                ));
            }
            return Err(match self.holder(owned, var) {
                Some(owner) => format!(
                    "`{}` is {what} but is only borrowed from `{}`",
                    self.cx.name(var),
                    self.cx.name(owner)
                ),
                None => format!("`{}` is {what} after it was moved", self.cx.name(var)),
            });
        }
        Ok(count)
    }

    /// 値を読む (`switch` の scrutinee、`unpack` と `unbox` の値、`dup`)。所有の検査の段では、RC の対象の変数は
    /// 有効でなければならない。つまり、自分か、分解の道の上の値が所有を持つ。所有を持つ経路は実際の参照を持つので物体は
    /// 生きていて、分解して読む位置は箱を使い回すまで変わらないので、道の上の物体もすべて生きている
    /// (docs/spec/lir.mdの「verifier」)。
    fn read(&self, owned: &Owned, var: VarId, what: &str) -> Result<(), String> {
        self.cx.visible(var)?;
        if self.valid(owned, var) {
            return Ok(());
        }
        match self.owners[var.0 as usize].get() {
            Some(owner) => Err(format!(
                "`{}` is {what} after its owner `{}` was given up",
                self.cx.name(var),
                self.cx.name(owner)
            )),
            None => Err(format!(
                "`{}` is {what} after it was moved",
                self.cx.name(var)
            )),
        }
    }

    /// `var`を読んでよいか。所有の段の外か、RCの対象でない変数か、自分か上の値が所有の数を持つ変数か、
    /// 呼んだ側が支える変数である (docs/spec/lir.mdの「verifier」)。
    fn valid(&self, owned: &Owned, var: VarId) -> bool {
        self.level != Level::Ownership
            || !self.function.repr(var).is_rc()
            || self.entry_backed[var.0 as usize]
            || self.holder(owned, var).is_some()
    }

    /// `var`の物体を生かしている変数。`var`か、分解の道をさかのぼった先祖のうち、所有の数を持つものである。覚えた持ち主を
    /// 先に見るのは、道をたどる手間を、その所有が終わった後の使いだけに払うためである。1回の手間は`MAX_ORIGIN_DEPTH`で
    /// 抑えられる(docs/spec/lir.mdの「verifier」)。
    fn holder(&self, owned: &Owned, var: VarId) -> Option<VarId> {
        if owned.contains(var) {
            return Some(var);
        }
        if let Some(owner) = self.owners[var.0 as usize].get()
            && owned.contains(owner)
        {
            return Some(owner);
        }
        let mut at = var;
        let holder = loop {
            at = self.origins[at.0 as usize]?.value;
            if owned.contains(at) {
                break at;
            }
        };
        // 道の途中の変数も同じ持ち主を持つので、覚えて、次の問いで道をたどらない
        let mut at = var;
        while at != holder {
            self.owners[at.0 as usize].set(Some(holder));
            at = self.origins[at.0 as usize]?.value;
        }
        Some(holder)
    }

    fn is_counted(&self, var: VarId) -> bool {
        let index = var.0 as usize;
        self.function.vars[index].counted(self.entry_borrowed[index])
    }

    /// `case` か `unpack` のフィールドを定義する。RC の対象のフィールドは所有を持たずに始まる (借りる)。持ち主と
    /// 出どころは定義のときに1回だけ決める。
    /// `fields` はフィールドの位置と変数の組で、構造体の `unbox` は読まない位置を飛ばす。
    fn bind_fields(
        &mut self,
        owned: &mut Owned,
        value: VarId,
        ctor: Ctor,
        fields: impl Iterator<Item = (usize, VarId)>,
        site: Site,
    ) -> Result<(), String> {
        // 覚えた持ち主は手がかりで、読む所(`holder`)が所有の数を見てから使う。古くてもよいので、道をたどらずに写す
        let owner = if owned.contains(value) {
            Some(value)
        } else {
            self.owners[value.0 as usize].get()
        };
        let entry_borrowed = self.entry_borrowed[value.0 as usize];
        let entry_backed = self.entry_backed[value.0 as usize] && !owned.contains(value);
        for (slot, field) in fields {
            self.cx.binding(field, Gives::Own)?;
            self.define(owned, field, site)?;
            owned.set(field, 0);
            self.entry_borrowed[field.0 as usize] = entry_borrowed;
            self.entry_backed[field.0 as usize] = entry_backed;
            self.owners[field.0 as usize].set(owner);
            self.origins[field.0 as usize] = Some(Origin { value, ctor, slot });
        }
        Ok(())
    }

    /// 参照を1つ手放す。所有しなくなった変数は多重集合から除く。等しい所有が合流で等しいIDになり、`nothing_owned`が
    /// 最初の変数を読めるのは、数0の変数を残さないためである。
    fn give_up(&self, owned: &mut Owned, var: VarId, what: &str) -> Result<(), String> {
        let count = self.count(owned, var, what)?;
        owned.set(var, count - 1);
        Ok(())
    }

    /// `release x L #t(p1, .., pn)`。x の参照を1つ手放し、名前を書いた変数が参照を1つずつ受け取る。名前を書いた変数は、
    /// x を同じ配置とタグで分解したときの、同じ位置のフィールドである (docs/spec/lir.md)。残す位置のない `release` は
    /// `decref` と同じなので、token を定義する形でだけ認める。
    ///
    /// 箱の子は `L #t` の形で手放され、token の語の数も `L #t` で決まるので、違う構築子なら fast mode で記憶がおかしくなる
    /// (docs/spec/lir.md の「verifier」)。残すフィールドがあれば、その出どころが、x を `L #t` として分解したことを示す。
    /// 残すフィールドのない `release` (token だけを作る形) には示すものがないので、その道で x の構築子が `L #t` だと
    /// 分かっていることを求める。出どころで示せる `release` には求めない。両立しない2つの `switch` を通る死んだ道では、
    /// 分かっている構築子が出どころの構築子と食い違うことがあり、Perceus はそこにも `release` を出すためである。
    fn release(
        &self,
        owned: &mut Owned,
        value: VarId,
        ctor: Ctor,
        fields: &[Option<VarId>],
        defines_token: bool,
    ) -> Result<(), String> {
        if !defines_token && fields.iter().all(Option::is_none) {
            return Err(format!(
                "a release of `{}` keeps no field",
                self.cx.name(value)
            ));
        }
        // 数を先に配置で確かめるので、出どころは数を比べない
        let (layout, _, constructor) = self.cx.ctor(ctor, "a release")?;
        field_count(
            format!(
                "a release of `{}` as `{}` #{}",
                self.cx.name(value),
                layout.name,
                ctor.tag
            ),
            fields.len(),
            constructor,
        )?;
        if fields.iter().all(Option::is_none) && owned.known(value) != Some(ctor) {
            return Err(format!(
                "`{}` is released as `{}` #{}, but its constructor is not known on this path",
                self.cx.name(value),
                layout.name,
                ctor.tag
            ));
        }
        for (slot, field) in fields.iter().enumerate() {
            let Some(field) = *field else { continue };
            self.cx.visible(field)?;
            if !self.function.repr(field).is_rc() {
                return Err(format!(
                    "`{}` is kept but is not reference counted",
                    self.cx.name(field)
                ));
            }
            if self.origins[field.0 as usize] != Some(Origin { value, ctor, slot }) {
                return Err(format!(
                    "`{}` is not field {slot} of `{}` as `{}` #{}",
                    self.cx.name(field),
                    self.cx.name(value),
                    layout.name,
                    ctor.tag
                ));
            }
        }
        self.give_up(owned, value, "released")?;
        for &field in fields.iter().flatten() {
            self.add_reference(owned, field, "kept")?;
        }
        Ok(())
    }

    /// `var`の参照を1つ足す。数は`u32`に収まらなければならない。
    fn add_reference(&self, owned: &mut Owned, var: VarId, what: &str) -> Result<(), String> {
        if owned.add(var) {
            return Ok(());
        }
        Err(format!(
            "`{}` is {what}, but it already holds {} references",
            self.cx.name(var),
            u32::MAX
        ))
    }

    /// `dup` と `decref` の対象は `unr` である (V1)。`lin` と `poly` の値は共有してはならず、ちょうど1回消費する
    /// (docs/spec/lir.md の「Kind の印の検査」)。
    fn shareable(&self, var: VarId, what: &str) -> Result<(), String> {
        let mark = self.function.mark(var);
        if mark == Mark::Unr {
            return Ok(());
        }
        Err(format!(
            "`{}` ({}) is {what}, but only unr can be",
            self.cx.name(var),
            mark.name()
        ))
    }

    /// RC の命令は Perceus だけが、token の命令は Perceus の後の reuse のパスだけが入れる。
    fn rc_allowed(&self, var: VarId, what: &str) -> Result<(), String> {
        if self.level != Level::Ownership {
            return Err(format!("`{}` is {what} before Perceus", self.cx.name(var)));
        }
        Ok(())
    }

    /// 命令の使いを、消費する値と貸す値に分ける。どちらも引数の順である。
    fn uses(
        &self,
        consumed: impl FnOnce(&mut dyn FnMut(Atom)),
        lent: impl FnOnce(&mut dyn FnMut(Atom)),
    ) -> (Vec<Atom>, Vec<Atom>) {
        let (mut taken, mut read) = (Vec::new(), Vec::new());
        consumed(&mut |atom| taken.push(atom));
        lent(&mut |atom| read.push(atom));
        (taken, read)
    }

    /// 1つの命令の消費を左から当て、その後で貸す変数がどれも有効であることを求める。貸す引数は命令の間じゅう読まれ、
    /// 呼ばれる側は貸された値を読む前に消費した値を解放しうるためである。変数でない貸す値は、
    /// 消費と同じ検査 (関数の番号) だけを通す。`lent_text`は誤りの文の句である (docs/spec/lir.mdの「extern の借用」)。
    fn consume_and_lend(
        &self,
        owned: &mut Owned,
        consumed: &[Atom],
        lent: &[Atom],
        lent_text: impl Fn() -> String,
    ) -> Result<(), String> {
        for &atom in consumed {
            self.consume(owned, atom)?;
        }
        for &atom in lent {
            let Atom::Var(var) = atom else {
                self.consume(owned, atom)?;
                continue;
            };
            if consumed.contains(&atom) && !self.valid(owned, var) {
                return Err(format!(
                    "`{}` is {} and consumed by the same instruction",
                    self.cx.name(var),
                    lent_text()
                ));
            }
            self.cx.visible(var)?;
            if !self.valid(owned, var) {
                return self.read(owned, var, &lent_text());
            }
        }
        Ok(())
    }

    /// 値を使う。所有の検査の段では、RC の対象なら所有を1つ渡す。
    fn consume(&self, owned: &mut Owned, atom: Atom) -> Result<(), String> {
        let var = match atom {
            Atom::Var(var) => var,
            Atom::Fn(target) => return self.cx.function_value(target),
            Atom::Mask(mask) => return self.cx.known_mask(mask),
            Atom::Int(_) | Atom::Float(_) | Atom::Unit | Atom::Tag(_) => {
                return Ok(());
            }
        };
        if self.level != Level::Ownership || !self.function.repr(var).is_rc() {
            return self.cx.visible(var);
        }
        self.give_up(owned, var, "used")
    }

    /// 境界の段の`evidence`の検査。束縛は`ev`、状態は`tobj`、外側のリストは`evv`の位置で、捕獲はエントリの関数の引数の
    /// Reprに収まる。表は`ev`の持ち主のほかに退いたevidenceと複製した継続からも届くので、捕獲はどれも`unr`の位置に渡せる
    /// (docs/spec/lir.mdの「verifier」)。
    fn evidence_boundaries(
        &self,
        var: VarId,
        effect: u32,
        state: Atom,
        outer: Atom,
        entries: &[(FnIdx, Vec<Atom>)],
    ) -> Result<(), String> {
        let subject = format!(
            "an evidence of `{}`",
            effect_text(&self.program.effects, effect)
        );
        let repr = self.function.repr(var);
        if repr != Repr::Ev {
            return Err(format!(
                "`{}` ({}) is bound to {subject}, which is ev",
                self.cx.name(var),
                self.cx.repr_text(repr)
            ));
        }
        if !self.cx.passes(state, Repr::TObj) {
            return Err(format!(
                "the state of {subject} is {}, but the evidence takes tobj",
                self.cx.typed_atom_text(state)
            ));
        }
        if !self.cx.passes(outer, Repr::Evv) {
            return Err(format!(
                "the outer list of {subject} is {}, but the evidence takes evv",
                self.cx.typed_atom_text(outer)
            ));
        }
        if !self.cx.mark_passes(outer, Mark::Unr) {
            return Err(format!(
                "the outer list of {subject} is {}, but the evidence takes unr",
                self.cx.marked_atom_text(outer)
            ));
        }
        for (op, (target, captures)) in entries.iter().enumerate() {
            let target = self.function_at(*target)?;
            for (index, (&capture, &param)) in captures.iter().zip(target.params()).enumerate() {
                let expected = target.repr(param);
                if !self.cx.passes(capture, expected) {
                    return Err(format!(
                        "capture {index} of entry {op} of {subject} is {}, but the function takes {}",
                        self.cx.typed_atom_text(capture),
                        self.cx.repr_text(expected)
                    ));
                }
                if !self.cx.mark_passes(capture, Mark::Unr) {
                    return Err(format!(
                        "capture {index} of entry {op} of {subject} is {}, but the evidence takes unr",
                        self.cx.marked_atom_text(capture)
                    ));
                }
            }
        }
        self.cx.bound_mark(var, Mark::Lin, || subject.clone())
    }

    fn check_rhs(&self, owned: &mut Owned, var: VarId, rhs: &Rhs) -> Result<(), String> {
        self.cx.binding(
            var,
            match rhs {
                Rhs::ConstString(_) => Gives::Const,
                Rhs::MakeClosure(target, _) => Gives::Closure(*target),
                Rhs::Drop(_) => Gives::Drop,
                Rhs::Prim(prim, _) => Gives::Context(prim.row().ret),
                Rhs::Evidence { .. } => Gives::Context(Repr::Ev),
                Rhs::Call(_)
                | Rhs::Extern { .. }
                | Rhs::Con { .. }
                | Rhs::Box(_)
                | Rhs::Unbox(_) => Gives::Own,
            },
        )?;
        match rhs {
            Rhs::Call(call) => {
                return self.check_call(owned, call, Receiver::Bound(var));
            }
            Rhs::Evidence {
                effect,
                state,
                outer,
                entries,
            } => {
                self.cx.check_evidence(*effect, entries)?;
                if self.cx.boundaries {
                    self.evidence_boundaries(var, *effect, *state, *outer, entries)?;
                }
            }
            Rhs::MakeClosure(index, args) => {
                self.cx.closure_arity(*index, args.len())?;
                self.cx.context_captures(*index, args)?;
                let target = self.function_at(*index)?;
                if self.cx.boundaries {
                    for (index, (&arg, &param)) in args.iter().zip(target.params()).enumerate() {
                        let expected = target.repr(param);
                        if !self.cx.passes(arg, expected) {
                            return Err(format!(
                                "argument {index} of a closure of `{}` is {}, but the function takes {}",
                                target.name,
                                self.cx.typed_atom_text(arg),
                                self.cx.repr_text(expected)
                            ));
                        }
                        let mark = target.mark(param);
                        if !self.cx.mark_passes(arg, mark) {
                            return Err(format!(
                                "argument {index} of a closure of `{}` is {}, but the function takes {}",
                                target.name,
                                self.cx.marked_atom_text(arg),
                                mark.name()
                            ));
                        }
                    }
                }
                self.cx.check_built(
                    var,
                    args,
                    || format!("a closure of `{}`", target.name),
                    "captures",
                )?;
            }
            Rhs::Extern { ext, args } => {
                self.cx.check_extern(var, *ext, args)?;
            }
            // 借用の引数は`unbox`のオペランドと同じく読む使いで、所有の数を変えない
            // (docs/spec/lir.mdの「基本操作」)
            Rhs::Prim(prim, args) => {
                self.cx.check_prim(var, prim, args)?;
            }
            Rhs::ConstString(index) => self.cx.const_string(*index)?,
            Rhs::Con { ctor, args, reuse } => {
                self.cx.check_con(var, *ctor, args)?;
                if let Some(reuse) = reuse {
                    self.check_reuse(owned, var, *ctor, args, reuse)?;
                }
            }
            Rhs::Drop(_) => {}
            // `unit` の値、`()`、`#N`、`&f`、参照は命令なしで `tobj` に収まるので、`box` しない。1つの値の書き方を1つに保つ
            // (docs/spec/lir.md の「値の表現」)
            Rhs::Box(atom) => {
                if self.level < Level::Scopes {
                    return Err(format!(
                        "{} is boxed before the boxing pass",
                        self.cx.atom_text(*atom)
                    ));
                }
                let boxable = match *atom {
                    Atom::Var(operand) => self.function.repr(operand).needs_box(),
                    Atom::Int(_) | Atom::Float(_) => true,
                    Atom::Unit | Atom::Tag(_) | Atom::Fn(_) | Atom::Mask(_) => false,
                };
                if !boxable {
                    return Err(format!(
                        "{} is boxed, but only {} values and Int and Float constants can be",
                        self.cx.typed_atom_text(*atom),
                        boxed_scalars("and")
                    ));
                }
                // 構造体の箱は配置の`con`と同じ形のヒープの物体なので`obj`である。束縛の位置の`tobj`の変数も
                // じかに箱を受ける。その束縛は開くパスが`obj`の変数に替える(docs/spec/lir.mdの「値の表現」)
                let repr = self.function.repr(var);
                let (boxed, of, fits) = match *atom {
                    Atom::Var(operand)
                        if matches!(self.function.repr(operand), Repr::Struct(_)) =>
                    {
                        let fits = matches!(repr, Repr::Obj | Repr::TObj);
                        (Repr::Obj, "a box of a struct", fits)
                    }
                    _ => (Repr::TObj, "a box", repr == Repr::TObj),
                };
                if !fits {
                    return Err(format!(
                        "`{}` ({}) is bound to {of}, which is {}",
                        self.cx.name(var),
                        self.cx.repr_text(repr),
                        boxed.name()
                    ));
                }
            }
            // `obj` はつねにヒープの物体を指すので、スカラーを入れた値にならない。構造体の箱は `obj` なので、構造体は
            // `obj` からも取り出す
            Rhs::Unbox(atom) => {
                if self.level < Level::Scopes {
                    return Err(format!(
                        "{} is unboxed before the boxing pass",
                        self.cx.atom_text(*atom)
                    ));
                }
                let gives_struct = matches!(self.function.repr(var), Repr::Struct(_));
                let operand = match *atom {
                    Atom::Var(operand)
                        if self.function.repr(operand) == Repr::TObj
                            || (gives_struct && self.function.repr(operand) == Repr::Obj) =>
                    {
                        operand
                    }
                    _ => {
                        return Err(format!(
                            "{} is unboxed, but only tobj can be",
                            self.cx.typed_atom_text(*atom)
                        ));
                    }
                };
                let repr = self.function.repr(var);
                if !repr.needs_box() {
                    return Err(format!(
                        "`{}` ({}) is bound to an unbox, which gives {}",
                        self.cx.name(var),
                        repr.name(),
                        boxed_scalars("or")
                    ));
                }
                return self.read(owned, operand, "unboxed");
            }
        }
        // 借用の引数は基本操作と同じく読む使いである (docs/spec/lir.mdの「extern の借用」)
        let (consumed, lent) = self.uses(
            |f| rhs.for_each_consumed(&self.lends, f),
            |f| rhs.for_each_lent(&self.lends, f),
        );
        self.consume_and_lend(owned, &consumed, &lent, || match rhs {
            Rhs::Extern { ext, .. } => format!("lent to `{}`", self.program.row(*ext).name),
            Rhs::Prim(prim, _) => format!("lent to `prim {}`", prim_text(prim)),
            // 呼び出しは`check_rhs`の頭で`check_call`へ分かれ、ほかの右辺の`for_each_lent`は何も貸さないので、
            // 文を作るのは貸す引数のあるexternとprimだけである
            _ => unreachable!("outside calls only externs and prims lend"),
        })
    }

    /// 呼び出しは、形を確かめた後に、オペランドの Repr を左から比べ、結果を `receiver` と比べてから、範囲と所有を
    /// 確かめる (docs/spec/lir.md の「verifier」)。
    fn check_call(&self, owned: &mut Owned, call: &Call, receiver: Receiver) -> Result<(), String> {
        if matches!(receiver, Receiver::Tail) && call.prompt().is_some() {
            return Err(format!(
                "{} has a prompt marker, but a tail call leaves no frame to land on",
                self.call_text(call, true)
            ));
        }
        let result = match call {
            Call::Direct(target, args) => {
                self.cx.direct_call(*target, args.len())?;
                Some(self.function_at(*target)?.rets.clone())
            }
            Call::Clause { effect, op, args } => {
                let info = self.cx.effect(*effect)?;
                let Some(operation) = info.operations.get(*op as usize) else {
                    return Err(format!(
                        "a clause names operation {op} of `{}`, which has {} operations",
                        info.name,
                        info.operations.len()
                    ));
                };
                if args.len() != operation.params.len() {
                    return Err(format!(
                        "{} is given {} arguments, but the operation takes {}",
                        self.call_text(call, false),
                        args.len(),
                        operation.params.len()
                    ));
                }
                // `never` の操作の節は値を返さないので、結果は位置でない
                match operation.ret {
                    OpRet::Repr(repr) => Some(vec![(repr, operation.ret_mark)]),
                    OpRet::Never => None,
                }
            }
            // `apply` の結果は一様な `tobj` である。関数の値は型変数の位置なので、結果の印はいつも `poly` で、どの受け手
            // とも合う (docs/spec/lir.md の「関数の ABI」)
            Call::Apply { args, .. } => {
                self.cx.apply_arguments(args, || {
                    self.call_text(call, matches!(receiver, Receiver::Tail))
                })?;
                Some(vec![(Repr::TObj, Mark::Poly)])
            }
            // 組は実行系が子の一様な結果を2つの`tobj`のフィールドに入れて作るので、結果は`obj`である。子の値の型は
            // 型変数の位置なので、印は`apply`と同じく`poly`である (docs/spec/lir.mdの「LIRの命令」)
            Call::Par { pair, .. } => {
                match receiver {
                    Receiver::Tail => {
                        return Err(
                            "a par is a tail call, but the join needs the parent's frame"
                                .to_string(),
                        );
                    }
                    // 値は組の1つで、エンジンは`let`の`par`だけを下ろす (docs/spec/lir.mdの「verifier」)
                    Receiver::Many(_) => {
                        return Err(
                            "a par is bound by a let of many values, but it has one value"
                                .to_string(),
                        );
                    }
                    Receiver::Bound(_) => {}
                }
                self.cx.check_par_pair(*pair)?;
                Some(vec![(Repr::Obj, Mark::Poly)])
            }
        };
        if self.cx.boundaries {
            self.check_operands(call)?;
            if let Some(result) = result {
                self.check_result(call, &result, receiver)?;
            }
        }
        let (consumed, lent) = self.uses(
            |f| call.for_each_consumed(&self.lends, f),
            |f| call.for_each_lent(&self.lends, f),
        );
        // 末尾呼び出しは貸す値を生かしておくフレームを残さないので、数える変数を貸せない (`VarInfo::counted`)
        if matches!(receiver, Receiver::Tail)
            && let Some(var) = lent.iter().find_map(|&atom| match atom {
                Atom::Var(var) if self.is_counted(var) => Some(var),
                _ => None,
            })
        {
            return Err(format!(
                "`{}` is lent to {} by a tail call, but it is not borrowed from the caller",
                self.cx.name(var),
                self.call_text(call, false)
            ));
        }
        self.consume_and_lend(owned, &consumed, &lent, || {
            format!("lent to {}", self.call_text(call, false))
        })?;
        match call.prompt() {
            Some(marker) => self.check_prompt(owned, call, marker),
            None => Ok(()),
        }
    }

    /// 着地の印`v`を持つ`apply`の後、ブロックの次の呼び出しは、最初の引数が`v`である`prompt$`の直接の呼び出しで、
    /// その間にexternの行もほかの巻き戻しの地点も`yield_to`もない。ネイティブのコードの呼び出しの後の確かめは、その呼び出しが
    /// 始めたyieldや中断かを見分けないので、着地から`yield_finish`までの間に呼び出しの巻き戻しの地点を通ってはならない。
    /// 呼ぶ相手の側の半分は、相手の要約の`landed`と`yields`の印で確かめる (docs/spec/lir.mdの「着地の印」)。
    fn check_landing(&self, block: &Block, at: usize, marker: VarId) -> Result<(), String> {
        let refused = || {
            format!(
                "the apply with the prompt marker `{}` is not followed by `{EP_PROMPT}`",
                self.cx.name(marker)
            )
        };
        let mut calls = block.stmts[at + 1..]
            .iter()
            .filter_map(|stmt| match &stmt.kind {
                StmtKind::Let {
                    var: _,
                    rhs: Rhs::Call(call),
                }
                | StmtKind::LetMany { vars: _, call } => Some(Some(call)),
                StmtKind::Let {
                    var: _,
                    rhs: Rhs::Extern { .. },
                } => Some(None),
                // 窓は呼ぶ相手の側と同じ`crosses`で閉じる。`prim yield_abort`も巻き戻しの地点である
                _ if crosses(stmt, &self.program.c_functions) => Some(None),
                _ => None,
            })
            .chain(match &block.term.kind {
                TermKind::TailCall(call) => Some(Some(call)),
                _ => None,
            });
        let callee = match calls.next() {
            Some(Some(Call::Direct(target, args))) if args.first() == Some(&Atom::Var(marker)) => {
                self.cx
                    .function(*target)
                    .ok()
                    .filter(|callee| crate::ep_prompt(callee.name))
                    .map(|callee| (callee, self.program.function(*target).yields))
            }
            _ => None,
        };
        let Some((callee, yields)) = callee else {
            return Err(refused());
        };
        // 呼ぶ相手はyieldか中断を飛ばしたまま入るので、その形を確かめる。形は要約が持ち、相手の本体は読まない
        let entered = || {
            format!(
                "`{EP_PROMPT}` is entered at the apply with the prompt marker `{}`, but",
                self.cx.name(marker)
            )
        };
        // LIRの`with_tables`は、どの関数の要約にも`landed`を求めて入れる。`None`はCore IRの要約だけである
        match callee
            .landed
            .expect("the LIR verifier finds the landed form of every function")
        {
            Landed::Finishes => Ok(()),
            // 呼ぶ側の窓の規則は`yields`の呼び出しにだけ働くので、yieldを飛ばしたまま戻る相手には印が要る
            Landed::Returns if yields => Ok(()),
            Landed::Returns => Err(format!(
                "{} a path of it returns without `prim yield_finish`, and it is not marked `yields`",
                entered()
            )),
            Landed::Crosses => Err(format!(
                "{} it runs an unwind point or `prim yield_to`, or a row that reads an address before `prim yield_finish`",
                entered()
            )),
            Landed::Open => Err(format!(
                "{} a path of it neither runs `prim yield_finish` nor returns",
                entered()
            )),
        }
    }

    /// yieldしうる呼び出しは、yieldを飛ばしたまま戻る。そのフレームは`let y = prim yielding()`の確認か`return`まで、
    /// 飛んでいるyieldが通ってはならない文 (`crosses`) を通ってはならない。`yield_abort`が、飛んでいるyieldを前提に
    /// しないからであり、窓の中の語はダミーでありうるからである。確認は、ブロックの最後の文で、
    /// `switch y { 0 -> .., _ -> .. }`の遅い経路はそれらの文を通らずに`return`する
    /// (docs/spec/lir.mdの「yieldの確認までの間」)。
    fn check_yield_window(&self, block: &Block, at: usize, call: &Call) -> Result<(), String> {
        let crosses = |stmt: &Stmt| crosses(stmt, &self.program.c_functions);
        let returns =
            |term: &Term| matches!(&term.kind, TermKind::Return(_) | TermKind::ReturnMany(_));
        let what = self.call_text(call, false);
        let rest = &block.stmts[at + 1..];
        let test = rest.iter().position(|stmt| {
            matches!(
                &stmt.kind,
                StmtKind::Let {
                    var: _,
                    rhs: Rhs::Prim(Prim::Yielding, _)
                }
            )
        });
        let before = &rest[..test.unwrap_or(rest.len())];
        if before.iter().any(crosses) {
            return Err(format!(
                "{what} may yield, but an unwind point or `prim yield_to`, or a row that reads an address follows it before `prim yielding()`"
            ));
        }
        let Some(test) = test else {
            return if returns(&block.term) {
                Ok(())
            } else {
                Err(format!(
                    "{what} may yield, but its block ends with neither `prim yielding()` nor `return`"
                ))
            };
        };
        // `test`は`let … = prim yielding()`の文を探した位置である
        let StmtKind::Let { var: tested, .. } = &rest[test].kind else {
            unreachable!("the position is a `let`")
        };
        let not_switched = || {
            format!(
                "the `prim yielding()` after {what} is not the last statement of a block that ends with a `switch` on it with the case `0` and a default"
            )
        };
        let TermKind::Switch {
            scrutinee,
            layout: None,
            cases,
            default: Some(slow),
        } = &block.term.kind
        else {
            return Err(not_switched());
        };
        if test + 1 != rest.len()
            || *scrutinee != Atom::Var(*tested)
            || !matches!(&cases[..], [case] if case.patterns == [CasePattern::Int(0)])
        {
            return Err(not_switched());
        }
        match self.function.blocks.get(slow.0 as usize) {
            Some(slow) if !slow.stmts.iter().any(crosses) && returns(&slow.term) => Ok(()),
            _ => Err(format!(
                "the slow path after {what} runs an unwind point or `prim yield_to`, or a row that reads an address, or does not return"
            )),
        }
    }

    /// 着地の印`prompt v`の検査。`v`は呼び出しの後も生きている`ev`の変数、つまりフレーム自身のevidenceである。
    /// 所有の段では、呼び出しの直後にも所有していなければならない (docs/spec/lir.mdの「着地の印」)。
    fn check_prompt(&self, owned: &Owned, call: &Call, marker: VarId) -> Result<(), String> {
        let what = self.call_text(call, false);
        self.cx.visible(marker)?;
        if self.function.repr(marker) != Repr::Ev {
            return Err(format!(
                "`{}` is the prompt marker of {what}, but it is {}, not ev",
                self.cx.name(marker),
                self.function.repr(marker).name()
            ));
        }
        if !self.used_after(marker) {
            return Err(format!(
                "`{}` is the prompt marker of {what}, but it is not used after the call",
                self.cx.name(marker)
            ));
        }
        if self.level == Level::Ownership && !owned.contains(marker) {
            return Err(format!(
                "`{}` is the prompt marker of {what}, but it is not owned after the call",
                self.cx.name(marker)
            ));
        }
        Ok(())
    }

    /// 呼び出しの直後で `var` が生きているか。生存解析のエントリの集合から、終端と後ろの文を逆にたどって求める。
    fn used_after(&self, var: VarId) -> bool {
        let function = self.function;
        let mut cached = self.live_in.borrow_mut();
        let (sets, live_in) = cached.get_or_insert_with(|| {
            let mut sets = LiveSets::default();
            let live_in = liveness::live_in(function, liveness::Vars::All, &mut sets);
            (sets, live_in)
        });
        let block = &function.blocks[self.cx.at.block as usize];
        let mut live = liveness::live_after_term(function, &block.term, live_in, sets);
        block
            .term
            .kind
            .for_each_atom(|atom| liveness::insert_var(&mut live, atom, liveness::Vars::All, sets));
        let first = (self.cx.at.index + 1) as usize;
        for stmt in block.stmts[first..].iter().rev() {
            liveness::step_back(stmt, &mut live, liveness::Vars::All, sets);
        }
        sets.contains(live, var)
    }

    /// 呼び出しのオペランドを左から比べる (R7)。直接の呼び出しは、呼ばれる関数の引数と比べる。関数値の適用は、呼ぶ
    /// 値と引数を `tobj` と比べる。呼び出しの形は確かめてある。印も同じ所で比べる (V2)。関数値の
    /// 適用の位置の印はいつも `poly` なので、印を比べない。
    fn check_operands(&self, call: &Call) -> Result<(), String> {
        // 誤りの文で呼び出しを指す句 (`an apply`) は呼び出しの形で決まるので、比べる処理を形ごとに作る
        let operands = |taker: &'static str| {
            move |role: &dyn Fn() -> String, atom: Atom| -> Result<(), String> {
                if self.cx.passes(atom, Repr::TObj) {
                    return Ok(());
                }
                Err(format!(
                    "{} of {} is {}, but {taker} takes tobj",
                    role(),
                    self.call_text(call, false),
                    self.cx.typed_atom_text(atom)
                ))
            }
        };
        match call {
            Call::Direct(target, args) => {
                let target = &self.program.functions[target.0 as usize];
                for (index, (&arg, &param)) in args.iter().zip(target.params()).enumerate() {
                    let expected = target.repr(param);
                    if !self.cx.passes(arg, expected) {
                        return Err(format!(
                            "argument {index} of `{}` is {}, but the function takes {}",
                            target.name,
                            self.cx.typed_atom_text(arg),
                            self.cx.repr_text(expected)
                        ));
                    }
                    let mark = target.mark(param);
                    if !self.cx.mark_passes(arg, mark) {
                        return Err(format!(
                            "argument {index} of `{}` is {}, but the function takes {}",
                            target.name,
                            self.cx.marked_atom_text(arg),
                            mark.name()
                        ));
                    }
                }
            }
            // 呼ぶ値と引数はどれも `tobj` と比べる (docs/spec/lir.md の「関数の ABI」)
            Call::Apply {
                callee,
                args,
                yields: _,
                prompt: _,
            } => {
                let uniform = operands("an apply");
                uniform(&|| "the callee".to_string(), *callee)?;
                for (index, &arg) in args.iter().enumerate() {
                    uniform(&|| format!("argument {index}"), arg)?;
                }
            }
            // 子は `()` を適用する関数の値なので、`apply` の呼ぶ値と同じく `tobj` と比べ、印は比べない
            // (docs/spec/lir.md の「Kind の印の検査」)
            Call::Par {
                left,
                right,
                pair: _,
            } => {
                let uniform = operands("a par");
                uniform(&|| "argument 0".to_string(), *left)?;
                uniform(&|| "argument 1".to_string(), *right)?;
            }
            // 節の呼び出しは操作のABIで呼ぶので、引数を操作の表のReprと印と比べる
            Call::Clause { effect, op, args } => {
                let operation = operation(&self.program.effects, *effect, *op);
                let what = self.call_text(call, false);
                let expected = operation.params.iter().zip(&operation.param_marks);
                for (index, (&arg, (&repr, &mark))) in args.iter().zip(expected).enumerate() {
                    if !self.cx.passes(arg, repr) {
                        return Err(format!(
                            "argument {index} of {what} is {}, but the operation takes {}",
                            self.cx.typed_atom_text(arg),
                            repr.name()
                        ));
                    }
                    if !self.cx.mark_passes(arg, mark) {
                        return Err(format!(
                            "argument {index} of {what} is {}, but the operation takes {}",
                            self.cx.marked_atom_text(arg),
                            mark.name()
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// 結果を受けない呼び出し。`never` の操作の `clause` は戻らない。
    fn never_returns(&self, call: &Call) -> bool {
        match call {
            Call::Clause { effect, op, .. } => {
                operation(&self.program.effects, *effect, *op).ret == OpRet::Never
            }
            Call::Direct(_, _) | Call::Apply { .. } | Call::Par { .. } => false,
        }
    }

    /// 呼び出しの結果 (直接の呼び出しなら呼ばれる関数の `ret`、節の呼び出しなら操作の `ret`、`apply` なら `tobj`)
    /// は、束縛する変数と互換である (R7)。`tail` の結果は呼び出し元の `rets` と互換である
    /// (docs/spec/lir.md の「末尾の位置の呼び出し」)。
    /// 結果の印は、束縛する変数か呼び出し元の戻り値の印と互換である (V2)。
    fn check_result(
        &self,
        call: &Call,
        results: &[(Repr, Mark)],
        receiver: Receiver,
    ) -> Result<(), String> {
        let rets = |results: &[(Repr, Mark)]| {
            rets_text(&self.program.layouts, &self.program.structs, results)
        };
        match receiver {
            Receiver::Bound(var) => {
                let repr = self.function.repr(var);
                let [(result, result_mark)] = *results else {
                    return Err(format!(
                        "`{}` ({}) is bound to {}, which returns {}",
                        self.cx.name(var),
                        self.cx.repr_text(repr),
                        self.call_text(call, false),
                        rets(results)
                    ));
                };
                self.check_bound(call, var, result, result_mark)
            }
            Receiver::Many(vars) => {
                if vars.len() != results.len() {
                    return Err(format!(
                        "{} values are bound to {}, which returns {}",
                        vars.len(),
                        self.call_text(call, false),
                        rets(results)
                    ));
                }
                for (&var, &(result, result_mark)) in vars.iter().zip(results) {
                    self.check_bound(call, var, result, result_mark)?;
                }
                Ok(())
            }
            Receiver::Tail => {
                // 末尾呼び出しの結果はそのまま呼び出し元の結果になるので、並びも Repr も `rets` と合う
                // (docs/spec/lir.md の「末尾の位置の呼び出し」)
                let rets = &self.function.rets;
                let fits = results.len() == rets.len()
                    && results
                        .iter()
                        .zip(rets)
                        .all(|(&(result, _), &(ret, _))| self.cx.compatible(result, ret));
                if !fits {
                    return Err(format!(
                        "{} returns {}, but this function returns {}",
                        self.call_text(call, true),
                        rets_text(&self.program.layouts, &self.program.structs, results),
                        rets_text(&self.program.layouts, &self.program.structs, rets)
                    ));
                }
                for (&(_, result_mark), &(_, ret_mark)) in results.iter().zip(rets) {
                    // 呼び出し元を "this function" と書き、呼ばれる側を指す "the function" と分ける
                    if !Mark::passes_to(result_mark, ret_mark) {
                        return Err(format!(
                            "{} returns {}, but this function returns {}",
                            self.call_text(call, true),
                            result_mark.name(),
                            ret_mark.name()
                        ));
                    }
                }
                Ok(())
            }
        }
    }

    /// 呼び出しの結果の1つの値を束縛する変数は、Repr が互換で、印も互換である。
    fn check_bound(
        &self,
        call: &Call,
        var: VarId,
        result: Repr,
        result_mark: Mark,
    ) -> Result<(), String> {
        let repr = self.function.repr(var);
        if !self.cx.compatible(repr, result) {
            return Err(format!(
                "`{}` ({}) is bound to {}, which returns {}",
                self.cx.name(var),
                self.cx.repr_text(repr),
                self.call_text(call, false),
                self.cx.repr_text(result)
            ));
        }
        self.cx
            .bound_mark(var, result_mark, || self.call_text(call, false))
    }

    /// 境界の検査の文言で呼び出しを指す言い方。`let` では `` `g` ``、``a clause of `Ask.ask` `` の形、`tail` では
    /// ``a tail call to `g` ``、``a tail clause of `Ask.ask` `` の形にする。呼び出しの形は確かめてある。
    fn call_text(&self, call: &Call, tail: bool) -> String {
        let (article, noun) = match call {
            Call::Direct(target, _) => {
                let name = &self.program.functions[target.0 as usize].name;
                return if tail {
                    format!("a tail call to `{name}`")
                } else {
                    format!("`{name}`")
                };
            }
            Call::Apply { .. } => ("an", "apply".to_string()),
            Call::Par { .. } => ("a", "par".to_string()),
            Call::Clause {
                effect,
                op,
                args: _,
            } => (
                "a",
                format!(
                    "clause of `{}`",
                    operation_text(&self.program.effects, *effect, *op)
                ),
            ),
        };
        if tail {
            format!("a tail {noun}")
        } else {
            format!("{article} {noun}")
        }
    }

    fn function_at(&self, target: FnIdx) -> Result<&'a LirFn, String> {
        self.program
            .functions
            .get(target.0 as usize)
            .ok_or_else(|| format!("a call refers to the unknown function #{}", target.0))
    }

    fn nothing_owned(&self, owned: &mut Owned) -> Result<(), String> {
        let held = owned.snapshot();
        match owned.entries(held).next() {
            Some((var, _)) => Err(format!(
                "`{}` is still owned at the end of the function",
                self.cx.name(var)
            )),
            None => Ok(()),
        }
    }

    fn owned_names(&self, owned: &Owned, held: Held) -> String {
        self.cx.names(&flatten(owned, held))
    }
}

/// エントリの段が拒む `tail` の言い方。
fn tail_text(call: &Call) -> &'static str {
    match call {
        Call::Direct(_, _) => "a tail call",
        Call::Apply { .. } => "a tail apply",
        Call::Clause { .. } => "a tail clause",
        Call::Par { .. } => "a tail par",
    }
}

/// 所有の多重集合を、参照の数だけ変数を並べた昇順の列にする。
fn flatten(owned: &Owned, held: Held) -> Vec<VarId> {
    owned
        .entries(held)
        .flat_map(|(var, count)| std::iter::repeat_n(var, count as usize))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned() -> Owned {
        Owned::new(16)
    }

    #[test]
    fn a_count_at_the_limit_is_not_wrapped() {
        let mut owned = owned();
        let var = VarId(7);
        owned.set(var, u32::MAX);
        let before = owned.snapshot().counts;
        assert!(!owned.add(var));
        assert_eq!(owned.snapshot().counts, before);
        assert_eq!(owned.count(var), u32::MAX);
        owned.set(var, u32::MAX - 1);
        assert!(owned.add(var));
        assert_eq!(owned.count(var), u32::MAX);
    }
}
