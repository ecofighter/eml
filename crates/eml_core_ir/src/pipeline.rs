//! Core IR のパスの順番と、LIR へのつなぎ (docs/spec/core-ir.md の「パス」)。2つの層をつなぐ順番を知っているのは
//! このファイルだけにする。

use eml_diagnostics::SourceFiles;
use eml_hir::{FunctionId, Program as HirProgram};
use eml_types::TypedProgram;

use crate::optimize::verify_masks;
use crate::reads::{Written, verify_reads};
use crate::{
    Program, evidence, optimize, to_lir, translate, verify_evidence, verify_placed,
    verify_translated,
};
use eml_lir::VerifyError;

/// Core IR を作るエントリの入力。どのエントリも同じ4つを受け取るので、1つにまとめて渡す。
///
/// 診断のエラーがないプログラムだけを受け取る。エラーがあれば `eml_cli` は Core IR を作らない
/// (docs/implementation/architecture.md)。`files` は、extern の呼び出しの位置 (`Loc`) を行と列にするのに使う。
///
/// `entry` は本体を持つ関数 (extern ではない) で、型が `Unit -> ...` か、引数がなく `Unit -> ...` の関数を返すものでなければならない。
/// `main` は型検査器が E2004 で保証するが、ほかの呼び出し元 (REPL の入力の関数など) は自分で保証する。
#[derive(Clone, Copy)]
pub struct Input<'a> {
    pub hir: &'a HirProgram,
    pub typed: &'a TypedProgram,
    pub entry: FunctionId,
    pub files: &'a SourceFiles,
}

/// `core_until` で止める位置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    Translate,
    Optimize,
    Evidence,
}

impl Pass {
    fn name(self) -> &'static str {
        match self {
            Pass::Translate => "translate",
            Pass::Optimize => "optimize",
            Pass::Evidence => "evidence",
        }
    }
}

/// `last` の直後の Core IR で止める。止めたパスまでの検査は、debug ビルドでかける。
pub fn core_until(input: Input, last: Pass) -> Program {
    if cfg!(debug_assertions) {
        input.typed.types.check_regions(input.hir);
    }
    let mut program = translate::translate(input.hir, input.typed, input.entry, input.files);
    check(&program, Pass::Translate);
    if last == Pass::Translate {
        return program;
    }
    // 読むevidenceの検査はtranslateの出力とも比べるので、`check`に入らない (docs/spec/core-ir.mdの「読むevidenceの検査」)
    let written = cfg!(debug_assertions).then(|| Written::of(&program));
    optimize(&mut program);
    check(&program, Pass::Optimize);
    if let Some(written) = written
        && let Err(error) = verify_reads(&program, &written)
    {
        fail(Pass::Optimize, error);
    }
    if last == Pass::Optimize {
        return program;
    }
    evidence(&mut program);
    check(&program, Pass::Evidence);
    program
}

/// reuseまでのすべてのパスをかけ、最後に正規形にしたLIR。エンジンに渡すプログラムはどれもここを通るので、
/// 正規形にし忘れることがない(docs/spec/lir.mdの「パスの順番」、docs/spec/lir.mdの「正規形」)。
pub fn lower(input: Input) -> eml_lir::Program {
    lower_from(core_until(input, Pass::Optimize))
}

/// `lower`の、`optimize`より後の部分。`optimize`を飛ばした`Pass::Translate`の出力も受け取る。
pub fn lower_from(core: Program) -> eml_lir::Program {
    let mut program = passes_from(core, eml_lir::Pass::Reuse);
    eml_lir::canonical(&mut program);
    // 正規形にする段もパスと同じく、debugビルドでは後に所有の段のverifierをかける
    if cfg!(debug_assertions)
        && eml_lir::limits(&program).is_ok()
        && let Err(error) = eml_lir::verify(&program)
    {
        panic!("internal error: invalid LIR after canonical: {error}");
    }
    program
}

/// EPの後のCore IRをLIRに写し、`last`までのLIRのパスをかける。正規形にはせず、パスの生の出力を返す。
pub fn lower_until(input: Input, last: eml_lir::Pass) -> eml_lir::Program {
    passes_from(core_until(input, Pass::Optimize), last)
}

fn passes_from(mut core: Program, last: eml_lir::Pass) -> eml_lir::Program {
    evidence(&mut core);
    check(&core, Pass::Evidence);
    let mut program = to_lir(core);
    eml_lir::passes_until(&mut program, last);
    program
}

/// 誤りを、それを作ったパスの名前で報告する。実行した経路だけでなく、変換のたびに見つけるためである。
fn check(program: &Program, pass: Pass) {
    if !cfg!(debug_assertions) {
        return;
    }
    // 位置がそろっていることは、translateの直後にだけ確かめる (docs/spec/core-ir.mdの「位置」)
    let result = match pass {
        Pass::Translate => verify_translated(program).and_then(|()| verify_placed(program)),
        Pass::Optimize => verify_translated(program).and_then(|()| verify_masks(program)),
        Pass::Evidence => verify_evidence(program),
    };
    if let Err(error) = result {
        fail(pass, error);
    }
    // EPの入力には、使われない純粋な`let`がない (docs/spec/core-ir.mdの「変換の規則」)
    if pass != Pass::Evidence {
        for function in &program.functions {
            assert!(
                !crate::tail::drop_dead_pure_lets(&mut function.clone(), &program.c_functions),
                "internal error: invalid Core IR after {}: `{}` holds an unused pure `let`",
                pass.name(),
                function.name
            );
        }
    }
}

fn fail(pass: Pass, error: VerifyError) -> ! {
    panic!(
        "internal error: invalid Core IR after {}: {error}",
        pass.name()
    );
}
