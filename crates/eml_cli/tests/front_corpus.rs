//! 継ぎ目の大きなコーパス。どれも`#[ignore]`を持ち、releaseの`--run-ignored only`で、テストごとにプロセスを立てる
//! nextestから流す (docs/implementation/testing.mdの「継ぎ目のテスト」)。

use std::collections::BTreeMap;
use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use crate::common::{collect_within, for_each_file_under, run_all, workspace};
use crate::front::process::agree;
use crate::seam::{PROGRAMS, compiled_text, lower, mutations};
use crate::ui::{Entry, classify, ui_root};

/// 1つのプロセスを待つ上限。止まったことを見つけるためだけのものである。
const LIMIT: Duration = Duration::from_secs(120);

/// `eml`を`dir`で、`--front`なしと(`front`が真なら)ありで走らせる。`--front`はコマンドの直後に置く。標準入力は空である。
fn eml(dir: &Path, command: &str, front: bool, args: &[&str]) -> Output {
    let mut process = Command::new(env!("CARGO_BIN_EXE_eml"));
    process.current_dir(dir).arg(command);
    if front {
        process.args(["--front", env!("CARGO_BIN_EXE_eml")]);
    }
    process.args(args).stdin(Stdio::null());
    collect_within(&mut process, LIMIT)
}

/// `command`を両方の道で走らせ、標準出力、標準エラー、終了コードが等しいことを確かめて、直接の出力を返す。
fn both(dir: &Path, command: &str, args: &[&str]) -> Output {
    let what = format!("{command} {}", args.join(" "));
    agree(
        &what,
        (
            eml(dir, command, false, args),
            eml(dir, command, true, args),
        ),
    )
}

/// `check_ui`が流した入りの数。
static COUNT: AtomicUsize = AtomicUsize::new(0);

/// `tests/ui`のどのテストの入りも、`--front`ありとなしの`eml check`で同じ出力と終了コードを返す。今のディレクトリは
/// `tests/ui`で、パスの表示も等しい。
#[test]
#[ignore = "release corpus: --release --run-ignored only -E 'test(/^front_corpus::/)'"]
fn check_ui() {
    let root = ui_root();
    for top in ["run", "run-fail", "check-fail"] {
        for_each_file_under(&root.join(top), &root.join(top), "em", true, |path, _| {
            if let Entry::Test(_) = classify(path, top) {
                COUNT.fetch_add(1, Ordering::Relaxed);
                let relative = path.strip_prefix(&root).unwrap().to_str().unwrap();
                both(&root, "check", &[relative]);
            }
        });
    }
    let count = COUNT.load(Ordering::Relaxed);
    assert!(count > 1000, "only {count} entries ran");
    eprintln!("check_ui: {count} entries");
}

/// どの`bench/*.em`も、`--front`ありとなしの`eml run`で同じ標準出力、標準エラー、終了コードを返す。
#[test]
#[ignore = "release corpus: --release --run-ignored only -E 'test(/^front_corpus::/)'"]
fn run_bench() {
    let dir = workspace().join("bench");
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "em"))
        .collect();
    files.sort();
    assert!(!files.is_empty());
    run_all(&files, |path| {
        let output = both(&dir, "run", &[path.file_name().unwrap().to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(0), "{}", path.display());
    });
}

/// `bench/compiler`のテストと3つの入りのファイルを、パッケージのテストの走らせ手と同じ旗で、`--front`ありとなしの
/// `eml run`にかける(`runner::bench_compiler`)。
#[test]
#[ignore = "release corpus: --release --run-ignored only -E 'test(/^front_corpus::/)'"]
fn bench_compiler() {
    let dir = workspace().join("bench/compiler");
    let mut files: Vec<PathBuf> = fs::read_dir(dir.join("tests"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .chain(
            fs::read_dir(&dir)
                .unwrap()
                .map(|entry| entry.unwrap().path()),
        )
        .filter(|path| path.extension().is_some_and(|ext| ext == "em"))
        .collect();
    files.sort();
    assert_eq!(files.len(), 9, "{files:?}");
    run_all(&files, |path| {
        let relative = path.strip_prefix(&dir).unwrap().to_str().unwrap();
        let output = both(&dir, "run", &["--debug", "--workers", "2", relative]);
        // 入りのファイルは引数の無い呼び出しで使い方の誤りになる。どちらの道でも同じ誤りであることを`both`が確かめる
        if relative.starts_with("tests/") {
            assert_eq!(output.status.code(), Some(0), "{relative}");
        }
    });
}

/// 偽の実行系と、objectを`-o`へ写すリンカで組むと、`--front`ありとなしでobjectのバイトと出力が等しい。
#[cfg(unix)]
#[test]
#[ignore = "release corpus: --release --run-ignored only -E 'test(/^front_corpus::/)'"]
fn build_objects() {
    use crate::cli::build::{fake_linker, fake_runtime};
    use crate::front::process::COPIES_THE_OBJECT;

    let ui = ui_root();
    let programs = [
        ("hello", "run/basics/hello.em"),
        ("ffi", "run/ffi/libm_sqrt.em"),
        ("par", "run/par/handlers_inside_children.em"),
    ];
    let dir = std::env::temp_dir().join(format!("eml-cli-front-objects-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let runtime = fake_runtime(&dir, |text| text);
    let linker = fake_linker(&dir, "linker", COPIES_THE_OBJECT);
    for (name, program) in programs {
        let object = |front: bool| {
            let out = dir.join(format!("{name}-{front}"));
            let mut command = Command::new(env!("CARGO_BIN_EXE_eml"));
            command
                .current_dir(&ui)
                .env("EML_RUNTIME_DIR", &runtime)
                .arg("build");
            if front {
                command.args(["--front", env!("CARGO_BIN_EXE_eml")]);
            }
            command
                .arg("--linker")
                .arg(&linker)
                .arg("-o")
                .arg(&out)
                .arg(program)
                .stdin(Stdio::null());
            (collect_within(&mut command, LIMIT), out)
        };
        let (direct, direct_object) = object(false);
        let (fronted, fronted_object) = object(true);
        let direct = agree(name, (direct, fronted));
        assert_eq!(direct.status.code(), Some(0), "{name}");
        let bytes = fs::read(&direct_object).unwrap();
        assert!(!bytes.is_empty(), "{name}");
        assert!(
            bytes == fs::read(&fronted_object).unwrap(),
            "{name}: the objects differ"
        );
    }
    let _ = fs::remove_dir_all(dir);
}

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
