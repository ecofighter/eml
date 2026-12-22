//! 継ぎ目の大きなコーパス。どれも`#[ignore]`を持ち、releaseの`--run-ignored only`で、テストごとにプロセスを立てる
//! nextestから流す (docs/implementation/testing.mdの「継ぎ目のテスト」)。

use std::collections::BTreeMap;
use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Mutex;

use crate::common::workspace;
use crate::seam::{PROGRAMS, compiled_text, lower, mutations};

/// 今流している変異。panicの扱いが、panicの位置と一緒に記録する。
static CURRENT: Mutex<String> = Mutex::new(String::new());
/// panicの位置と、それを起こした変異。
static PANICS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// `seam::no_text_panics`と同じ演算子を、`bench/*.em`と`bench/compiler/compiler.em`を加えた組にk = 20で当てる。panicを
/// 捕まえて続け、違う位置ごとに1つの変異を挙げる。大域のpanicの扱いを替えるので、1テスト1プロセスのnextestでだけ流す。
#[test]
#[ignore = "release corpus: --release --run-ignored only -E 'test(/^front_corpus::/)'"]
fn no_text_panics() {
    let mut programs: Vec<String> = PROGRAMS.iter().map(|p| p.to_string()).collect();
    let mut bench: Vec<String> = fs::read_dir(workspace().join("bench"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".em"))
        .map(|name| format!("bench/{name}"))
        .collect();
    bench.sort();
    programs.extend(bench);
    programs.push("bench/compiler/compiler.em".to_string());

    let previous = panic::take_hook();
    panic::set_hook(Box::new(|info| {
        let at = info.location().map_or_else(
            || "<unknown>".to_string(),
            |l| format!("{}:{}", l.file(), l.line()),
        );
        let what = CURRENT.lock().map(|c| c.clone()).unwrap_or_default();
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let message: String = message.chars().take(300).collect();
        if let Ok(mut panics) = PANICS.lock() {
            panics.push((at, format!("{what}: {message}")));
        }
    }));
    for program in &programs {
        let text = compiled_text(program);
        for mutation in mutations(&text, 20) {
            *CURRENT.lock().unwrap() = format!("{program}: {}", mutation.what);
            let _ = panic::catch_unwind(AssertUnwindSafe(|| lower(&mutation.text)));
        }
    }
    panic::set_hook(previous);

    let mut distinct: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for (at, what) in PANICS.lock().unwrap().drain(..) {
        distinct.entry(at).or_insert((0, what)).0 += 1;
    }
    let report: Vec<String> = distinct
        .iter()
        .map(|(at, (count, what))| format!("{at} ({count}x): {what}"))
        .collect();
    assert!(
        report.is_empty(),
        "{} distinct panic locations:\n{}",
        report.len(),
        report.join("\n")
    );
}
