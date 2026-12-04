//! VMのテストの補助の名前を持ち、ネイティブのコードで流す補助。`eml_vm`のテストを書き直したテストは、元のテストと同じ
//! 名前でこれらを呼ぶので、元と同じに読める。どのrunも`execute_native`を通る (docs/implementation/testing.mdの
//! 「`eml_native` の検証」)。
use eml_nrt::{RunConfig, RunStats, RuntimeError};
use eml_test_support::{Engine, Sources, capture, execute_on, lir};

// 手書きのLIRの補助は、`common::native`のものがVMの`common`の同じ名前のものと同じ流し方をする
pub use super::native::{program as trusted, run_lir, run_unverified};

/// ソースをコンパイルし、ネイティブのコードの検査モードで流す。VMの`run`がVMで流すのと同じである。
pub fn run<'a>(sources: impl Into<Sources<'a>>) -> (String, Result<(), RuntimeError>) {
    let (out, result) = run_stats(sources);
    (out, result.map(|_| ()))
}

/// `run`と同じく流し、検査モードの`RunStats`を返す。
pub fn run_stats<'a>(sources: impl Into<Sources<'a>>) -> (String, Result<RunStats, RuntimeError>) {
    execute(&lir(sources), &RunConfig::default().with_debug_heap(true))
}

/// LIRを`config`のネイティブのコードで、`capture()`のHostに流す。速いモードは数えないので、その`RunStats`は既定の
/// 値になる。
pub fn execute(
    program: &eml_lir::Trusted,
    config: &RunConfig,
) -> (String, Result<RunStats, RuntimeError>) {
    execute_on(program, config, capture(), Engine::Native)
}
