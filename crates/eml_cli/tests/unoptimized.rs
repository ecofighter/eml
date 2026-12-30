//! `optimize`を飛ばしても、プログラムの出力は変わらない。`optimize`が消す形を後のパスに通すために、`tests/ui/run`の
//! プログラムを選んで流す (docs/spec/core-ir.mdの「evidence passing」)。

use std::fs;

use eml_core_ir::{Pass, optimize};
use eml_test_support::core_until;

use crate::common::{core_output, workspace};

/// `tests/ui/run`のファイル。
const PROGRAMS: &[&str] = &[
    "effects/shadowed_handler_in_a_dropped_function.em",
    "linearity/con_captured_by_a_continuation.em",
];

#[test]
fn a_program_prints_the_same_without_optimize() {
    for name in PROGRAMS {
        let text = fs::read_to_string(workspace().join("tests/ui/run").join(name)).unwrap();
        let translated = core_until(&text, Pass::Translate);
        let mut optimized = translated.clone();
        optimize(&mut optimized);
        assert_eq!(core_output(translated), core_output(optimized), "{name}");
    }
}
