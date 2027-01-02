//! テストは、CIと同じくバイナリを動かす。ワーカーのプロセスと監視する側も、確かめるものに入る。

use std::process::{Command, Output};

fn fuzz(args: &[&str]) -> (bool, String) {
    let Output { status, stdout, .. } = Command::new(env!("CARGO_BIN_EXE_eml_fuzz"))
        .args(args)
        .current_dir(env!("CARGO_TARGET_TMPDIR"))
        .output()
        .unwrap();
    (status.success(), String::from_utf8(stdout).unwrap())
}

fn file(name: &str, text: &str) -> String {
    let path = format!("{}/{name}", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, text).unwrap();
    path
}

/// プログラムは、種と番号だけで決まる。
#[test]
fn a_seed_makes_the_same_program() {
    let text = |index| fuzz(&["show", "7", index]);
    assert_eq!(text("3"), text("3"));
    assert_ne!(text("3"), text("4"));
}

/// 生成したプログラムは、今の言語のプログラムのままで、そのrunは一致する。
/// 種は、領域のプログラムを含み、短く終わるものを選ぶ (docs/implementation/testing.mdの「性能のテスト」)。
#[test]
fn generated_programs_agree() {
    let (good, said) = fuzz(&[
        "run", "--seed", "57", "--count", "2", "--shrink", "0", "--out", "agree",
    ]);
    assert!(good, "{said}");
}

/// 生成したプログラムが終わってよい形と違う終わり方をするプログラムは、報告になり、縮む。
#[test]
fn a_finding_fails_and_shrinks() {
    let text = "main : Unit -> <IO, Panic> Unit\nmain () =\n  println \"a\"\n  println \"b\"\n  panic \"other\"\n";
    let (good, said) = fuzz(&["check", &file("other.em", text), "60"]);
    assert!(!good);
    let (_, shrunk) = said.split_once("--- the program ---\n").unwrap();
    assert_eq!(
        shrunk.trim_end(),
        "main : Unit -> <IO, Panic> Unit\nmain () =\n  panic \"other\""
    );
}
