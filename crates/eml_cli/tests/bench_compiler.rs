//! 小さなコンパイラ`bench/compiler`のテストのファイルを流す (docs/implementation/benchmarks.md の「小さなコンパイラ」、
//! docs/implementation/testing.md の「性能のテスト」)。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::common::{collect_within, run_all};

/// 通ったテストのファイルが標準出力に書く最後の行`^test result: ok\. [0-9]+ passed; 0 failed$`の、数の前と後。
/// 約束を定めるのは docs/spec/stdlib.md の「`Std.Test`」だけで、約束を変えるときはこの走らせ手も同じコミットで直す。
const PASSED: (&str, &str) = ("test result: ok. ", " passed; 0 failed");

fn passed(line: &str) -> bool {
    line.strip_prefix(PASSED.0)
        .and_then(|rest| rest.strip_suffix(PASSED.1))
        .is_some_and(|count| !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit()))
}

/// 1つのファイルを待つ上限。止まったことを見つけるためだけのもので、測った時間 (1つ0.1秒ほど) の10倍より十分長い。
const LIMIT: Duration = Duration::from_secs(30);

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../bench/compiler")
        .canonicalize()
        .unwrap()
}

/// 置いてよい`.em`は、テストのファイル、エントリのファイル、大文字で始まる本番のモジュールだけである。
fn allowed(name: &str) -> bool {
    name.starts_with("test_")
        || matches!(name, "compiler.em" | "compiler_eff.em" | "compiler_par.em")
        || name.starts_with(|c: char| c.is_ascii_uppercase())
}

/// テストのファイルを検査モードで流し、どれも docs/spec/stdlib.md の「`Std.Test`」の通る条件を満たすことを確かめる。
/// 検査モードにするのは、通ったファイルのrunが普通に終わり、不変条件と漏れの検査がかかるためである。workerを2つに
/// するのは、`par`の子をほかのworkerが実際に取れるようにするためである。出力はスケジュールによらない。
#[test]
fn test_files() {
    let dir = dir();
    let mut tests = Vec::new();
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        if path.extension().is_none_or(|ext| ext != "em") {
            continue;
        }
        assert!(
            allowed(&name),
            "bench/compiler/{name} is neither a test file, an entry file nor a module"
        );
        if name.starts_with("test_") {
            tests.push(path);
        }
    }
    tests.sort();
    assert!(!tests.is_empty(), "bench/compiler has no test files");
    run_all(&tests, |path| {
        let output = collect_within(
            Command::new(env!("CARGO_BIN_EXE_eml"))
                .current_dir(&dir)
                .args(["run", "--debug-heap", "--workers", "2"])
                .arg(path.file_name().unwrap()),
            LIMIT,
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        let last = stdout.lines().last().unwrap_or("");
        assert!(
            output.status.code() == Some(0) && passed(last),
            "{:?}\nstdout:\n{stdout}\nstderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    });
}

const ENTRIES: &[&str] = &["compiler.em", "compiler_eff.em", "compiler_par.em"];

/// エントリのファイルはどのテストのファイルからも読まれないので、ここで`eml check`にかけ、何も書かずに通ることを確かめる。
#[test]
fn entries_check() {
    let dir = dir();
    for entry in ENTRIES {
        let output = collect_within(
            Command::new(env!("CARGO_BIN_EXE_eml"))
                .current_dir(&dir)
                .args(["check", entry]),
            LIMIT,
        );
        assert!(
            output.status.code() == Some(0) && output.stdout.is_empty() && output.stderr.is_empty(),
            "{entry}: {:?}\nstdout:\n{}\nstderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
