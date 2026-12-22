//! どのdumpも、プロセス、環境、今のディレクトリ、workerの数をまたいで同じバイトを出すこと
//! (docs/implementation/testing.mdの「dumpの形」)。ハッシュの順は種を持たないのでこれでは変わらない。捕まえたいのは、
//! 絶対パス、環境、番地がdumpに漏れることである。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::common::workspace;

/// 写すプログラム。`from`はワークスペースの中のファイルかディレクトリで、`file`は写しの中の入りのファイルである。
struct Program {
    from: &'static str,
    file: &'static str,
}

/// エフェクトのhandlerを子の中に持つ`par`のプログラム。
const PAR: Program = Program {
    from: "tests/ui/run/par/handlers_inside_children.em",
    file: "handlers_inside_children.em",
};

/// エフェクトの操作をimportする、複数のモジュールのプログラム。
const MODULES: Program = Program {
    from: "tests/ui/run/modules/effect_operations",
    file: "main.em",
};

/// manifestを持つパッケージ。
const COMPILER: Program = Program {
    from: "bench/compiler",
    file: "compiler.em",
};

fn copy(from: &Path, to: &Path) {
    if from.is_dir() {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            copy(&entry.path(), &to.join(entry.file_name()));
        }
    } else {
        fs::copy(from, to).unwrap();
    }
}

/// プログラムを`dir`に写し、写しのディレクトリを返す。
fn place(program: &Program, dir: &Path) -> PathBuf {
    let from = workspace().join(program.from);
    if from.is_dir() {
        copy(&from, dir);
    } else {
        fs::create_dir_all(dir).unwrap();
        copy(&from, &dir.join(program.file));
    }
    dir.to_path_buf()
}

fn eml(dir: &Path, args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_eml"));
    command
        .args(args)
        .current_dir(dir)
        .env_remove("EML_WORKERS")
        .env_remove("LANG")
        .env_remove("LC_ALL")
        .env_remove("TZ");
    for (key, value) in envs {
        command.env(key, value);
    }
    command.output().unwrap()
}

/// 1つのdumpを2つのプロセスで流し、標準出力、標準エラー、終了コードが等しいことを確かめる。2つ目の写しは1段深い所に
/// 置くので、絶対パスの長さが違う。FILEはどちらも写しからの相対で書く。
fn same_bytes(name: &str, dump: &[&str], program: &Program) {
    let root = std::env::temp_dir().join(format!("eml-determinism-{name}-{}", std::process::id()));
    // 前の実行が途中で止まって残したファイルを読まないため
    let _ = fs::remove_dir_all(&root);
    let a = place(program, &root.join("a"));
    let b = place(program, &root.join("b").join("deeper"));
    let mut args = vec!["debug"];
    args.extend_from_slice(dump);
    args.push(program.file);
    let first = eml(&a, &args, &[("EML_WORKERS", "1"), ("LANG", "C")]);
    let second = eml(
        &b,
        &args,
        &[
            ("EML_WORKERS", "8"),
            ("LANG", "ja_JP.UTF-8"),
            ("TZ", "Asia/Tokyo"),
        ],
    );
    let _ = fs::remove_dir_all(&root);
    assert_eq!(
        first.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert!(!first.stdout.is_empty());
    assert_eq!(first.status.code(), second.status.code());
    assert!(first.stdout == second.stdout, "the standard outputs differ");
    assert_eq!(
        String::from_utf8_lossy(&first.stderr),
        String::from_utf8_lossy(&second.stderr)
    );
}

#[test]
fn cst_par() {
    same_bytes("cst-par", &["cst"], &PAR);
}

#[test]
fn cst_modules() {
    same_bytes("cst-modules", &["cst"], &MODULES);
}

#[test]
fn cst_compiler() {
    same_bytes("cst-compiler", &["cst"], &COMPILER);
}

#[test]
fn types_par() {
    same_bytes("types-par", &["types"], &PAR);
}

#[test]
fn types_modules() {
    same_bytes("types-modules", &["types"], &MODULES);
}

#[test]
fn types_compiler() {
    same_bytes("types-compiler", &["types"], &COMPILER);
}

#[test]
fn core_par() {
    same_bytes("core-par", &["core", "--after", "ep"], &PAR);
}

#[test]
fn core_modules() {
    same_bytes("core-modules", &["core", "--after", "ep"], &MODULES);
}

#[test]
fn core_compiler() {
    same_bytes("core-compiler", &["core", "--after", "ep"], &COMPILER);
}

#[test]
fn lir_par() {
    same_bytes("lir-par", &["lir", "--after", "reuse"], &PAR);
}

#[test]
fn lir_modules() {
    same_bytes("lir-modules", &["lir", "--after", "reuse"], &MODULES);
}

#[test]
fn lir_compiler() {
    same_bytes("lir-compiler", &["lir", "--after", "reuse"], &COMPILER);
}

/// 最後の回の`lir`の要求を同じプロセスで組み、環境と今のディレクトリの違う2つの`eml lir`のプロセスに渡す。標準出力、
/// 標準エラー、終了コードが等しく、どちらも成功して読めるLIRを書く(docs/spec/seam.mdの「応答」)。
fn same_reply(name: &str, program: &Program) {
    let file = if workspace().join(program.from).is_dir() {
        format!("{}/{}", program.from, program.file)
    } else {
        program.from.to_string()
    };
    let request = crate::seam::final_lir_request(&file);
    let root = std::env::temp_dir().join(format!("eml-determinism-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let a = root.join("a");
    let b = root.join("b").join("deeper");
    fs::create_dir_all(&a).unwrap();
    fs::create_dir_all(&b).unwrap();
    let first = eml_lir(&a, &request, &[("EML_WORKERS", "1"), ("LANG", "C")]);
    let second = eml_lir(
        &b,
        &request,
        &[
            ("EML_WORKERS", "8"),
            ("LANG", "ja_JP.UTF-8"),
            ("TZ", "Asia/Tokyo"),
        ],
    );
    let _ = fs::remove_dir_all(&root);
    assert_eq!(
        first.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let header = eml_cli::seam::header();
    // 本文は足りない鍵の応答でなく、読めるLIRである
    let body = first
        .stdout
        .strip_prefix(header.as_bytes())
        .expect("the reply starts with the header");
    let body = std::str::from_utf8(body).unwrap();
    assert!(
        eml_lir::text::read(body).is_ok(),
        "the reply is not LIR:\n{body}"
    );
    assert_eq!(first.status.code(), second.status.code());
    assert!(first.stdout == second.stdout, "the standard outputs differ");
    assert_eq!(
        String::from_utf8_lossy(&first.stderr),
        String::from_utf8_lossy(&second.stderr)
    );
}

fn eml_lir(dir: &Path, request: &[u8], envs: &[(&str, &str)]) -> Output {
    use std::io::Write as _;
    use std::process::Stdio;
    let mut command = Command::new(env!("CARGO_BIN_EXE_eml"));
    command
        .arg("lir")
        .current_dir(dir)
        .env_remove("EML_WORKERS")
        .env_remove("LANG")
        .env_remove("LC_ALL")
        .env_remove("TZ")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in envs {
        command.env(key, value);
    }
    let mut child = command.spawn().unwrap();
    // `eml lir`は標準入力を読み終えてから書くので、先に書き切っても行き詰まらない
    child.stdin.take().unwrap().write_all(request).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn lir_request_par() {
    same_reply("lir-request-par", &PAR);
}

#[test]
fn lir_request_modules() {
    same_reply("lir-request-modules", &MODULES);
}

#[test]
fn lir_request_compiler() {
    same_reply("lir-request-compiler", &COMPILER);
}
