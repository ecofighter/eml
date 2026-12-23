//! 成功すべきか失敗すべきかは最上位のディレクトリ (`run/`、`run-fail/`、`check-fail/`) で決める。スナップショットの承認を
//! 誤っても、成功と失敗の入れ替わりを検出できるようにするため。テストはその下の分類のサブディレクトリに置き、1つの
//! ファイルか、`main.em` をエントリとする1つのディレクトリである (docs/implementation/testing.md の「UI テスト」)。

use eml_cli::CompileMode;
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use eml_cli::{
    Clock, Control, Finished, FsProvider, Limits, Request, RunConfig, RunFault, RunStats,
    RuntimeError, Sched, Session, Signal, Stop, VirtualSignal, default_limits, execute,
};
use eml_diagnostics::{has_errors, render};
use eml_extern::{Extern, ExternRef};
use eml_heap::Fault;
use eml_lir::{Rhs, StmtKind};
use eml_native::rows::{Lowering, lowering};
use eml_test_support::CaptureHost;

use crate::common::{
    Marks, assert_filter_matches, for_each_file, for_each_file_under, is_entry, leading_marks,
    marked_files, marks_of, run_all, run_marked, temp_project, windows_skip, workers_skip,
};

pub(super) fn ui_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/ui")
        .canonicalize()
        .unwrap()
}

/// スナップショットの中のパスを安定させるため、エントリを `tests/ui` からの相対パスで渡す。モジュールの根はエントリの
/// ディレクトリである。
fn load(path: &Path, suffix: &str) -> Session {
    let relative = path
        .strip_prefix(ui_root())
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    let root = path.parent().expect("a test file has a directory");
    let session = Session::load(
        &Request::file(&relative, &fs::read_to_string(path).unwrap()),
        &FsProvider::new(root),
    );
    // ディレクトリのテストの接尾辞は `.em` で終わらない (`classify`)
    if suffix.ends_with(".em") {
        assert_single_file(&session, suffix);
    }
    session
}

/// 単独のファイルのテストは、ユーザーのモジュールを import しない。分類のディレクトリにある別のテストのファイルを、
/// モジュールとして読んでしまうため (docs/implementation/testing.md の「UI テスト」)。標準ライブラリのモジュールは
/// いつも読み込むので数えない。
fn assert_single_file(session: &Session, suffix: &str) {
    let modules: Vec<&str> = session.user_module_names().collect();
    assert!(
        modules.len() <= 1,
        "{suffix} imports {}: a test that imports modules must be a directory with main.em",
        modules[1..].join(", ")
    );
}

/// 集めた `.em` の役割。
#[derive(Debug, PartialEq)]
pub(super) enum Entry {
    /// テストのエントリ。スナップショットの名前の接尾辞を持つ。
    Test(String),
    /// ディレクトリのテストの `main.em` から読むモジュール。単独のテストにしない。
    Module,
}

/// 置き場所の規則を確かめて、`.em` の役割を決める。成功や失敗の確かめより先に呼び、置き場所の誤りを先に伝える。
/// 接尾辞は最上位のディレクトリからの相対パス (`basics/hello.em`。ディレクトリのテストは`modules/cycle`) にする。
/// 名前がテストの置き場所だけで決まり、ほかのテストを足しても変わらないため。
pub(super) fn classify(path: &Path, top: &str) -> Entry {
    let top_dir = ui_root().join(top);
    let relative = path.strip_prefix(&top_dir).unwrap();
    let parts: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    match parts.as_slice() {
        [category, file] => {
            // `main.em` はディレクトリのテストのエントリの名前なので、分類の直下にあれば置き場所の誤りである
            assert!(
                file != "main.em",
                "tests/ui/{top}/{category}/main.em must be in a test directory: tests/ui/{top}/{category}/<name>/main.em"
            );
            Entry::Test(format!("{category}/{file}"))
        }
        [category, name, file] if file == "main.em" => Entry::Test(format!("{category}/{name}")),
        [category, name, _, ..] => {
            // `main.em` を書き忘れたディレクトリのモジュールが、単独のテストとして黙って通らないようにする
            assert!(
                top_dir.join(category).join(name).join("main.em").is_file(),
                "{} belongs to no test: add tests/ui/{top}/{category}/{name}/main.em",
                relative.display()
            );
            Entry::Module
        }
        _ => panic!(
            "{} must be in a category directory under tests/ui/{top}/",
            relative.display()
        ),
    }
}

fn snapshot_settings(path: &Path, suffix: &str) -> insta::Settings {
    let mut settings = insta::Settings::clone_current();
    settings.set_input_file(path);
    settings.set_snapshot_suffix(suffix);
    settings
}

/// 診断のエラーなしでコンパイルし、LIR と、入力のファイルを置くディレクトリと、診断の表示を返す。入力のファイルは
/// テストの隣に置く (docs/implementation/testing.md の「UI テスト」)。
pub(super) fn compile(path: &Path, suffix: &str) -> (eml_lir::Trusted, PathBuf, String) {
    let session = load(path, suffix);
    let compiled = session.compile();
    let stderr = render(&compiled.diagnostics, session.files());
    let program = compiled
        .program
        .unwrap_or_else(|| panic!("unexpected errors:\n{stderr}"))
        .unwrap_or_else(|error| panic!("{error}"));
    let root = path
        .parent()
        .expect("a test file has a directory")
        .to_path_buf();
    (program, root, stderr)
}

/// 実行の結果。`stderr` はプログラムと子のプロセスが標準エラーに書いたものである。`written` は `FileOut` (と、その上に
/// 書いた `Fs.write_text`) が書いたファイルを、スナップショットに足す形に並べたものである。UTF-8 でない中身は `escape_ascii` で書き、
/// 見出しに `(not UTF-8)` を付ける。`result` の `Ok` は `exit` の終了コードである。`finished` は成功した実行の
/// `Finished`で、workerとseedのrunと比べるために持つ。
pub(super) struct Ran {
    stdout: String,
    stderr: String,
    written: String,
    pub(super) result: Result<Option<i64>, RuntimeError>,
    /// 誤りの解いたバックトレース。releaseモードの実行は持たない (docs/spec/native.mdの「バックトレース」)。
    trace: Option<String>,
    finished: Option<Finished>,
}

/// テストの入力のファイル `<名前>.em` の隣にある付属のファイルから、テストの Host を作る。`.args` は1行に1つの引数、
/// `.stdin` はそのままのバイト列、`.env` は `KEY=VALUE` の行で、どれも省ける (docs/implementation/testing.md の
/// 「UI テスト」)。
fn host_for(path: &Path, root: &Path) -> CaptureHost {
    let read = |extension: &str| fs::read(path.with_extension(extension)).ok();
    let lines = |bytes: Vec<u8>| -> Vec<String> {
        String::from_utf8(bytes)
            .expect("a side file is UTF-8")
            .lines()
            .map(str::to_string)
            .collect()
    };
    // 子として `eml` 自身を `PATH` から起こせるようにする
    let bin = Path::new(env!("CARGO_BIN_EXE_eml")).parent().unwrap();
    let mut host = CaptureHost::new(root.to_path_buf()).with_path_prefix(bin.to_path_buf());
    if let Some(args) = read("args") {
        host = host.with_args(lines(args).into_iter().map(OsString::from).collect());
    }
    if let Some(stdin) = read("stdin") {
        host = host.with_stdin(stdin);
    }
    if let Some(env) = read("env") {
        let env = lines(env)
            .into_iter()
            .map(|line| {
                let (key, value) = line.split_once('=').expect("a `.env` line is KEY=VALUE");
                (key.to_string(), OsString::from(value))
            })
            .collect();
        host = host.with_env(env);
    }
    host
}

/// 印`-- gui: stub (<理由>)`のファイルの`Park`。筋書きは`<名前>.gui`で、なければ空 (窓を開いたら閉じる要求を1回送る)
/// である (docs/implementation/testing.mdの「UI テスト」)。
#[cfg(feature = "gui")]
fn stub_park(path: &Path) -> eml_cli::ParkFactory {
    let script = match fs::read_to_string(path.with_extension("gui")) {
        Ok(text) => eml_cli::Script::parse(&text)
            .unwrap_or_else(|message| panic!("{}: {message}", path.display())),
        Err(_) => eml_cli::Script::default(),
    };
    eml_cli::gui_park(eml_cli::Backend::Stub(script), Arc::new(|| {}))
}

#[cfg(not(feature = "gui"))]
fn stub_park(path: &Path) -> eml_sched::park::ParkFactory {
    panic!(
        "{}: the gui mark needs eml_cli's gui feature",
        path.display()
    )
}

/// `eml run`と同じ既定の上限で流す。ただし確保量の上限は、印がなければ`HARNESS_MAX_BYTES`である。止める理由のビットは
/// `Control::clear`でしか下りないので、実行ごとに新しい`Control`を持つ設定を作る。使い回すと、前の実行で立ったビットで
/// 次の実行がすぐ止まる。`marks`はファイルの先頭の印で、シグナルの予定と確保量の上限とworkerのスタックをどのrunにも
/// 同じように当てる (docs/implementation/testing.mdの「UI テスト」)。
/// ハーネスのrunはどれも`eml_test_support::on_run_thread`のスレッドで流す。成功した速いモードの実行はcensusで、成功した
/// 検査モードの実行は検査モードの終わりの検査で終わる。
pub(super) fn execute_in(
    program: &eml_lir::Trusted,
    path: &Path,
    root: &Path,
    marks: &Marks,
    mode: CompileMode,
    sched: Sched,
    workers: usize,
) -> Ran {
    let host = host_for(path, root);
    let (out, err, files) = (host.output(), host.errors(), host.written());
    let config = RunConfig::new(Clock::virtual_time())
        .with_mode(mode)
        .with_control(Arc::new(Control::new(Limits {
            workers,
            max_bytes: marks.max_bytes.unwrap_or(HARNESS_MAX_BYTES),
            ..default_limits()
        })))
        .with_sched(sched)
        .with_signals(marks.signals.clone());
    let config = if marks.real_clock {
        config.with_clock(Clock::real())
    } else {
        config
    };
    let config = if marks.gui_stub {
        config.with_main_park(stub_park(path))
    } else {
        config
    };
    let linked = eml_test_support::link(program);
    let options = eml_jit::Options {
        stack: marks.stack.unwrap_or(eml_test_support::options().stack),
        ..eml_test_support::options()
    };
    let host = host.into_ref();
    // `EML_TEST_PROF`があるときは、samplerの下で流す。`eml_test_support::execute`を通らないので、ここで通す
    let config = eml_test_support::sampled(&config);
    // メインのworkerはrunを呼ぶスレッドで動くので、GUIのstubの`Park`もそのスレッドで回る
    // (docs/implementation/testing.mdの「モード」)
    let outcome =
        eml_test_support::on_run_thread(|| execute(program, &linked, &config, host, options));
    let finished = outcome.as_ref().ok().copied();
    let trace = outcome
        .as_ref()
        .err()
        .and_then(RuntimeError::backtrace)
        .map(ToString::to_string);
    assert!(
        mode == CompileMode::Debug || trace.is_none(),
        "{}: a release run has a backtrace",
        path.display()
    );
    let result = outcome.map(|finished| finished.exit);
    let written = files
        .files()
        .into_iter()
        .map(|(path, bytes)| written_section(&path, bytes))
        .collect();
    Ran {
        stdout: out.contents(),
        stderr: err.contents(),
        written,
        result,
        trace,
        finished,
    }
}

/// 書いたファイル1つの、スナップショットに足す形。
pub(super) fn written_section(path: &str, bytes: Vec<u8>) -> String {
    match String::from_utf8(bytes) {
        Ok(text) => format!("--- written: {path} ---\n{text}"),
        Err(e) => format!(
            "--- written: {path} (not UTF-8) ---\n{}\n",
            e.as_bytes().escape_ascii()
        ),
    }
}

/// 1つのworkerの逐次の検査モードの結果`checked`をスナップショットと比べた後で、同じプログラムを別の設定で流した結果
/// `other`が、同じ出力、同じ標準エラー、同じファイル、同じ終わり方になることを確かめる。`label`は別の設定の名前で、
/// 食い違ったときの文言に入る。`compare_stats`が`Nothing`でなければ、それが残す`RunStats`の欄も比べる。速いモードは
/// 仕事の回数を数えないので比べない。
fn assert_agrees(suffix: &str, label: &str, other: &Ran, checked: &Ran, compare_stats: Compare) {
    assert_eq!(
        other.stdout, checked.stdout,
        "{suffix}: {label} printed something else"
    );
    assert_eq!(
        other.stderr, checked.stderr,
        "{suffix}: {label} wrote another standard error"
    );
    assert_eq!(
        other.written, checked.written,
        "{suffix}: {label} wrote other files"
    );
    assert_eq!(
        other.result.as_ref().copied().map_err(ToString::to_string),
        checked
            .result
            .as_ref()
            .copied()
            .map_err(ToString::to_string),
        "{suffix}: {label} ended otherwise"
    );
    if compare_stats != Compare::Nothing {
        let stats = |ran: &Ran| {
            ran.finished
                .map(|finished| compare_stats.kept(finished.stats))
        };
        assert_eq!(
            stats(other),
            stats(checked),
            "{suffix}: {label} did other work"
        );
    }
}

/// 速いモードは前提を確かめないので、ランタイムか下ろし方の誤りが未定義の動作になって、同じプロセスのほかのファイルの
/// テストを壊しうる。そのため検査モードの後に流し、検査モードがそうした誤りを見つけたときは流さない
/// (`fast_mode_reports`。docs/implementation/testing.mdの「モード」)。
fn assert_fast_mode_agrees(
    suffix: &str,
    program: &eml_lir::Trusted,
    path: &Path,
    root: &Path,
    marks: &Marks,
    checked: &Ran,
) {
    let fast = execute_in(
        program,
        path,
        root,
        marks,
        CompileMode::Release,
        Sched::InOrder,
        1,
    );
    assert_agrees(suffix, "the release mode", &fast, checked, Compare::Nothing);
}

/// `-- max-bytes:`の印のないrunにハーネスが当てる確保量の上限。ファイルは並列に流すので、際限なく確保するプログラムに
/// `eml run`の既定 (物理メモリの80%) を許すと、機械のメモリを使い切る (docs/implementation/testing.mdの「UI テスト」)。
pub(crate) const HARNESS_MAX_BYTES: usize = 1 << 30;

/// seedの方針で流すテストのseed (docs/implementation/testing.mdの「workerとseed」)。
const SEEDS: [u64; 2] = [1, 2026];

/// `par/` と `async/` を流す worker の数と方針。スナップショットと比べるのは N = 1 の run で、これらの run はその
/// 結果と比べる (docs/implementation/testing.mdの「workerとseed」)。
const WORKER_RUNS: [(&str, &[(usize, Sched)]); 2] = [
    ("par/", &[(2, Sched::InOrder), (8, Sched::InOrder)]),
    ("async/", &[(2, Sched::InOrder), (8, Sched::InOrder)]),
];

/// 分類 `suffix` の worker の run。
fn worker_runs(suffix: &str) -> &'static [(usize, Sched)] {
    WORKER_RUNS
        .iter()
        .find(|(category, _)| suffix.starts_with(category))
        .map_or(&[], |(_, runs)| runs)
}

/// 複数の worker で流すのは、`par/` と `async/` のうち印 `-- workers: skip (<理由>)` のないファイルである。印は
/// この2つの分類でしか意味がないので、ほかの分類の印は誤りにする (docs/implementation/testing.mdの「workerとseed」)。
fn workers_run(suffix: &str, skip: bool) -> bool {
    let category = suffix.starts_with("par/") || suffix.starts_with("async/");
    assert!(
        category || !skip,
        "{suffix}: the workers mark is only for par/ and async/"
    );
    category && !skip
}

/// workerかseedのrunの名前。`what`は設定で、`checked`はモードである。シグナルの印はCLIで書けないので、印のある
/// ファイルではそのことを添える。
fn extra_label(what: &str, mode: CompileMode, signals: &[VirtualSignal]) -> String {
    let mode = match mode {
        CompileMode::Debug => "debug",
        CompileMode::Release => "release",
    };
    let marks = if signals.is_empty() {
        ""
    } else {
        " with the signal marks of the file"
    };
    format!("{what} in {mode} mode on the virtual driver{marks}")
}

fn seeded_label(seed: u64, signals: &[VirtualSignal]) -> String {
    extra_label(&format!("seed {seed}"), CompileMode::Debug, signals)
}

/// 検査モードと速いモードのほかに流す run (docs/implementation/testing.mdの「workerとseed」)。
#[derive(Debug, PartialEq)]
struct ExtraRuns {
    seeds: bool,
    workers: bool,
}

/// 本物の時計の印のあるファイルは、子のプロセスが終わる順がseedやworkerの数で決まらないので、seedのrunも
/// workerのrunも流さない。本物の時計ではシグナルの予定が壁時計で満ち、そのときにタスクが待っているかは機械の
/// 速さによるので、一緒に書くと誤りにする。
fn extra_runs(suffix: &str, marks: &Marks) -> ExtraRuns {
    if marks.real_clock {
        assert!(
            suffix.starts_with("async/"),
            "{suffix}: the clock mark is only for async/"
        );
        assert!(
            marks.signals.is_empty(),
            "{suffix}: signal marks need the virtual clock"
        );
        return ExtraRuns {
            seeds: false,
            workers: false,
        };
    }
    ExtraRuns {
        seeds: seeded(suffix),
        workers: workers_run(suffix, marks.workers_skip),
    }
}

/// seedの方針でも流すのは`async/`の分類だけである。seedが変えるのは準備のできた列の順と項の予算だけで、`par/`の
/// プログラムは準備のできた列にタスクを置かず、予算を使う行も呼ばない (docs/implementation/testing.mdの「workerとseed」)。
fn seeded(suffix: &str) -> bool {
    suffix.starts_with("async/")
}

/// 印`marks`のファイル`suffix`を流すworkerの数と方針。表は`WORKER_RUNS`で、印は`extra_runs`が読む。
fn workers_runs_of(suffix: &str, marks: &Marks) -> Vec<(usize, Sched)> {
    if extra_runs(suffix, marks).workers {
        worker_runs(suffix).to_vec()
    } else {
        Vec::new()
    }
}

/// 印`marks`のファイル`suffix`を流すseedの方針。どれも1つのworkerで流す。
fn seed_runs(suffix: &str, marks: &Marks) -> Vec<(usize, Sched)> {
    if extra_runs(suffix, marks).seeds {
        SEEDS.iter().map(|&seed| (1, Sched::Seeded(seed))).collect()
    } else {
        Vec::new()
    }
}

/// 食い違ったときの文言に、`path`のrunを流し直すコマンドを書く。テストの名前は、runの種類`family` (`run`、
/// `run_workers`、`run_seeds`) と、`path`の上の階層 (`run-fail/`か、`run/`の分類) で決まる。
fn rerun_hint(path: &Path, family: &str) -> String {
    let test = if path.starts_with(ui_root().join("run-fail")) {
        family.replacen("run", "run_fail", 1)
    } else {
        let category = RUN_CATEGORIES
            .iter()
            .find(|test| path.starts_with(category_dir(test)))
            .expect("a file under run/ is in a listed category");
        format!("{family}::{category}")
    };
    format!(
        "rerun with `EML_UI_FILTER=<file> cargo nextest run -p eml_cli --test integration -E 'test(=ui::{test})'`"
    )
}

/// 逐次の1つのworkerの検査モードの結果`checked`を、`WORKER_RUNS`のrunと比べる。どのrunも検査モードと速いモードで
/// 流す。検査モードのrunは`par/`ではスケジュールによらない`RunStats`も比べ、`async/`ではタスクを置くworkerが
/// スケジュールで決まるので比べない。通ったrunはN - 1個のworkerのスレッドを始めていなければならない。`async/`の通った
/// runは、少なくとも1つのタスクを始めたworkerと違うworkerに置いていなければならない。置かなければworker 0の上だけで
/// 流したことになる (docs/implementation/testing.mdの「workerとseed」)。
fn assert_workers_agree(
    suffix: &str,
    program: &eml_lir::Trusted,
    path: &Path,
    root: &Path,
    marks: &Marks,
    checked: &Ran,
) {
    for &(workers, sched) in worker_runs(suffix) {
        for mode in [CompileMode::Debug, CompileMode::Release] {
            let ran = execute_in(program, path, root, marks, mode, sched, workers);
            let compare = if mode == CompileMode::Release || suffix.starts_with("async/") {
                Compare::Nothing
            } else {
                compares_stats(checked, &ran)
            };
            let label = format!(
                "{}; {}",
                extra_label(
                    &format!("{workers} workers under `Sched::{sched:?}`"),
                    mode,
                    &marks.signals
                ),
                rerun_hint(path, "run_workers")
            );
            assert_agrees(suffix, &label, &ran, checked, compare);
            // `run-fail/` の run は誤りで終わるので `finished` を持たない
            if let Some(finished) = ran.finished {
                assert_eq!(
                    finished.workers,
                    workers - 1,
                    "{suffix}: {label} started another number of workers"
                );
                assert!(
                    !suffix.starts_with("async/") || finished.placed_tasks > 0,
                    "{suffix}: placed no task on another worker with {workers} workers; start a task (docs/implementation/testing.mdの「workerとseed」)"
                );
            }
        }
    }
}

/// 逐次の1つのworkerの検査モードの結果`checked`を、seedごとの検査モードと速いモードのrunと比べる。検査モードの通った
/// runは、`parks`のほかのスケジュールによらない`RunStats`も比べる。ただし`checked`が`exit`で終わったときは比べない。タスクの`exit`は
/// ほかのタスクをスケジュールで決まる位置で捨てるので、終わりの数がその位置で変わる。`reordered`の各seedの欄は、
/// 準備のできた2つのタスクの順を入れ替えたrun (`Finished.reorders > 0`) があれば立てる
/// (docs/implementation/testing.mdの「workerとseed」)。
fn assert_seeds_agree(
    suffix: &str,
    program: &eml_lir::Trusted,
    path: &Path,
    root: &Path,
    marks: &Marks,
    checked: &Ran,
    reordered: &[AtomicBool; SEEDS.len()],
) {
    let compare_stats = !matches!(checked.result, Ok(Some(_)));
    for (seed, reordered) in SEEDS.into_iter().zip(reordered) {
        for mode in [CompileMode::Debug, CompileMode::Release] {
            let ran = execute_in(program, path, root, marks, mode, Sched::Seeded(seed), 1);
            let compare = if mode == CompileMode::Debug && compare_stats {
                compares_stats(checked, &ran)
            } else {
                Compare::Nothing
            };
            let label = format!(
                "{}; {}",
                extra_label(&format!("seed {seed}"), mode, &marks.signals),
                rerun_hint(path, "run_seeds")
            );
            assert_agrees(suffix, &label, &ran, checked, Compare::Nothing);
            if compare != Compare::Nothing {
                // seedの下では、項の予算が切れて譲ったタスクの再開がタスクの予算を戻すので、`parks`は逐次のrunと
                // 違いうる。そこで`parks`を除いて比べる (docs/spec/scheduler.mdの「操作の予算」)
                let stats = |ran: &Ran| {
                    ran.finished.map(|finished| RunStats {
                        parks: 0,
                        ..compare.kept(finished.stats)
                    })
                };
                assert_eq!(
                    stats(&ran),
                    stats(checked),
                    "{suffix}: {label} did other work"
                );
            }
            if ran.finished.is_some_and(|finished| finished.reorders > 0) {
                reordered.store(true, Ordering::Relaxed);
            }
        }
    }
}

/// 比べる `RunStats` の欄を選ぶ。取り消しの届いた run は比べない。届いた時点で、それぞれのタスクがした仕事が
/// 変わる。channel を使った run は、スケジュールによらない少しの欄だけを比べる。driver の操作を使った run は、
/// 仕事の回数を比べない (docs/implementation/testing.mdの「workerとseed」)。
fn compares_stats(checked: &Ran, other: &Ran) -> Compare {
    let stats = |ran: &Ran| ran.finished.map(|f| f.stats).unwrap_or_default();
    let (a, b) = (stats(checked), stats(other));
    if a.cancels != 0 || b.cancels != 0 {
        return Compare::Nothing;
    }
    let channels = |s: &RunStats| s.channel_ops != 0 || s.channel_waits != 0;
    if channels(&a) || channels(&b) {
        Compare::ChannelIndependent
    } else if a.completions != 0 || b.completions != 0 {
        Compare::DriverIndependent
    } else {
        Compare::ScheduleIndependent
    }
}

/// 別の設定のrunと比べる`RunStats`の欄。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Compare {
    Nothing,
    ScheduleIndependent,
    ChannelIndependent,
    DriverIndependent,
}

impl Compare {
    fn kept(self, stats: RunStats) -> RunStats {
        match self {
            Compare::Nothing => RunStats::default(),
            Compare::ScheduleIndependent => eml_test_support::schedule_independent(stats),
            Compare::ChannelIndependent => eml_test_support::channel_independent(stats),
            Compare::DriverIndependent => eml_test_support::driver_independent(stats),
        }
    }
}

#[test]
fn stats_are_compared_by_cancellations_and_channels() {
    let ran = |counts: Option<(u64, u64, u64)>| {
        let finished = counts.map(|(cancels, channel_ops, channel_waits)| {
            let stats = eml_cli::RunStats {
                cancels,
                channel_ops,
                channel_waits,
                ..eml_cli::RunStats::default()
            };
            Finished {
                stats,
                exit: None,
                workers: 0,
                placed_tasks: 0,
                pinned_tasks: 0,
                holds_raised: 0,
                holds_lowered: 0,
                claims: 0,
                join_waits: 0,
                reorders: 0,
            }
        });
        Ran {
            stdout: String::new(),
            stderr: String::new(),
            written: String::new(),
            result: Ok(None),
            trace: None,
            finished,
        }
    };
    let (all, few, none) = (
        Compare::ScheduleIndependent,
        Compare::ChannelIndependent,
        Compare::Nothing,
    );
    let quiet = Some((0, 0, 0));
    assert_eq!(compares_stats(&ran(quiet), &ran(quiet)), all);
    assert_eq!(compares_stats(&ran(None), &ran(None)), all);
    assert_eq!(compares_stats(&ran(Some((1, 0, 0))), &ran(quiet)), none);
    assert_eq!(compares_stats(&ran(quiet), &ran(Some((1, 3, 0)))), none);
    assert_eq!(compares_stats(&ran(Some((0, 2, 0))), &ran(quiet)), few);
    assert_eq!(compares_stats(&ran(quiet), &ran(Some((0, 0, 1)))), few);
}

/// driver の完了がある run は仕事の回数を比べない。取り消しと channel の規則が先に効く。
#[test]
fn stats_of_driver_runs_are_compared_without_the_work_counts() {
    let ran = |cancels: u64, channel_ops: u64, completions: u64| {
        let stats = eml_cli::RunStats {
            cancels,
            channel_ops,
            completions,
            ..eml_cli::RunStats::default()
        };
        Ran {
            stdout: String::new(),
            stderr: String::new(),
            written: String::new(),
            result: Ok(None),
            trace: None,
            finished: Some(Finished {
                stats,
                exit: None,
                workers: 0,
                placed_tasks: 0,
                pinned_tasks: 0,
                holds_raised: 0,
                holds_lowered: 0,
                claims: 0,
                join_waits: 0,
                reorders: 0,
            }),
        }
    };
    let quiet = ran(0, 0, 0);
    assert_eq!(
        compares_stats(&ran(0, 0, 3), &quiet),
        Compare::DriverIndependent
    );
    assert_eq!(
        compares_stats(&quiet, &ran(0, 0, 3)),
        Compare::DriverIndependent
    );
    assert_eq!(
        compares_stats(&ran(0, 2, 3), &quiet),
        Compare::ChannelIndependent
    );
    assert_eq!(compares_stats(&ran(1, 0, 3), &quiet), Compare::Nothing);
    let stats = eml_cli::RunStats {
        parks: 5,
        completions: 6,
        yields: 2,
        allocations: 70,
        ..eml_cli::RunStats::default()
    };
    let kept = Compare::DriverIndependent.kept(stats);
    assert_eq!(
        (kept.parks, kept.completions, kept.yields, kept.allocations),
        (5, 6, 0, 0)
    );
}

/// 速いモードも同じ誤りを報告するか。漏れ、内部の誤り、ヒープの誤りは検査モードだけが見つける。これらはランタイムか
/// 下ろし方の誤りを意味するので、速いモードで流すとメモリを壊すことがある。
pub(super) fn fast_mode_reports(error: &RuntimeError) -> bool {
    !matches!(
        error,
        RuntimeError::Leak(_)
            | RuntimeError::Fault {
                fault: RunFault::Internal(_) | RunFault::Extern(Fault::Heap(_)),
                ..
            }
    )
}

/// `run/`の分類の名前を並べ、分類ごとのテスト`ui::run::<分類>`を作る。どのテストも時間の条件を守るようにするためで
/// ある (docs/implementation/testing.mdの「性能のテスト」)。分類が`async`のようにRustのキーワードなら、`r#`を付けて
/// 書く。
macro_rules! run_categories {
    ($($category:ident)*) => {
        pub(crate) const RUN_CATEGORIES: &[&str] = &[$(stringify!($category)),*];

        mod run {
            $(#[test]
            fn $category() {
                super::run_category(stringify!($category));
            })*
        }
    };
}

run_categories! {
    arrays r#async basics bits borrow byte bytes chars classes data effects ffi files float functions gui heap http io
    kinds linearity lists modules panic par patterns records reuse runtime scripts std strings tls unboxed unwind var
}

/// テストの名前 (`RUN_CATEGORIES`の要素) が指す`run/`の下のディレクトリ。
fn category_dir(test: &str) -> PathBuf {
    ui_root()
        .join("run")
        .join(test.strip_prefix("r#").unwrap_or(test))
}

/// `run/`の直下はどれも分類のディレクトリで、どの分類にもテストがある。分類を足して`run_categories!`に書き忘れると、
/// その分類のファイルを流すテストがなくなるためである。
#[test]
fn every_run_category_has_its_tests() {
    let mut on_disk = Vec::new();
    for entry in fs::read_dir(ui_root().join("run")).unwrap() {
        let path = entry.unwrap().path();
        assert!(
            path.is_dir(),
            "{} must be in a category directory under tests/ui/run/",
            path.display()
        );
        on_disk.push(path);
    }
    on_disk.sort();
    let listed: Vec<PathBuf> = RUN_CATEGORIES
        .iter()
        .map(|test| category_dir(test))
        .collect();
    assert_eq!(
        listed, on_disk,
        "run_categories! must list the directories of tests/ui/run/ in order"
    );
}

fn run_category(test: &str) {
    for_each_file_under(
        &ui_root().join("run"),
        &category_dir(test),
        "em",
        true,
        run_file,
    );
}

/// `run/`の1つのファイルを、検査モードで流してスナップショットと比べ、速いモードでも流して比べる。workerとseedの
/// 印は、プログラムを流す前に確かめる。
fn run_file(path: &Path, marks: &Marks) {
    let Entry::Test(suffix) = classify(path, "run") else {
        return;
    };
    extra_runs(&suffix, marks);
    let (program, root, diagnostics) = compile(path, &suffix);
    let ran = execute_in(
        &program,
        path,
        &root,
        marks,
        CompileMode::Debug,
        Sched::InOrder,
        1,
    );
    assert!(ran.result.is_ok(), "{:?}\n{diagnostics}", ran.result);
    let (stdout, stderr, written) = (&ran.stdout, &ran.stderr, &ran.written);
    let exit = match ran.result {
        Ok(Some(code)) => format!("--- exit: {code} ---\n"),
        _ => String::new(),
    };
    // instaは名前のないスナップショットを囲む関数の名前で呼ぶので、スナップショットの名前`run`を書く
    snapshot_settings(path, &suffix).bind(|| {
        insta::assert_snapshot!(
            "run",
            format!("--- stdout ---\n{stdout}--- stderr ---\n{diagnostics}{stderr}{written}{exit}")
        );
    });
    assert_fast_mode_agrees(&suffix, &program, path, &root, marks, &ran);
}

/// `run-fail/`の各ファイルを流し、速いモードで流さなかったファイルの名前をスナップショットと比べる。一部のファイル
/// だけを流したときの名前はスナップショットと合わないので、`EML_UI_FILTER`を置いたときは比べない
/// (docs/implementation/testing.mdの「数」)。
#[test]
fn run_fail() {
    let checked_only = Mutex::new(Vec::new());
    for_each_file(&ui_root().join("run-fail"), "em", true, |path, marks| {
        if let Some(suffix) = run_fail_file(path, marks) {
            checked_only.lock().unwrap().push(suffix);
        }
    });
    if std::env::var_os("EML_UI_FILTER").is_none() {
        let mut names = checked_only.into_inner().unwrap();
        names.sort();
        let text: String = names.iter().map(|name| format!("{name}\n")).collect();
        insta::assert_snapshot!(
            "run_fail_checked_only",
            format!("checked only {}\n{text}", names.len())
        );
    }
}

/// `run-fail/` の1つのファイルを流す。worker の印の分類は、プログラムを流す前に確かめる。検査モードだけが見つける
/// 誤りで終わるファイルは速いモードで流さないので、そこで確かめると、ほかの分類の印が黙って通ってしまう。速いモードで
/// 流さなかったファイルは、その接尾辞を返す。そうしたファイルは`windows: skip`の印を持てない。Windowsで流さない
/// ファイルが混ざると、名前のスナップショットがOSで変わるためである。
fn run_fail_file(path: &Path, marks: &Marks) -> Option<String> {
    let Entry::Test(suffix) = classify(path, "run-fail") else {
        return None;
    };
    extra_runs(&suffix, marks);
    let (program, root, diagnostics) = compile(path, &suffix);
    let ran = execute_in(
        &program,
        path,
        &root,
        marks,
        CompileMode::Debug,
        Sched::InOrder,
        1,
    );
    let Err(error) = &ran.result else {
        panic!("expected a runtime error");
    };
    let (stdout, stderr, written) = (&ran.stdout, &ran.stderr, &ran.written);
    let trace = ran.trace.as_ref().map_or(String::new(), |trace| {
        format!("--- backtrace ---\n{trace}\n")
    });
    // insta は名前のないスナップショットを囲む関数の名前で呼ぶので、テストの名前 `run_fail` を書く
    snapshot_settings(path, &suffix).bind(|| {
        insta::assert_snapshot!(
            "run_fail",
            format!(
                "--- stdout ---\n{stdout}--- stderr ---\n{diagnostics}{stderr}--- runtime error ---\n{error}\n{trace}{written}"
            )
        );
    });
    if fast_mode_reports(error) {
        assert_fast_mode_agrees(&suffix, &program, path, &root, marks, &ran);
        None
    } else {
        assert!(
            !marks.windows_skip,
            "{suffix}: a file that is not run fast has a windows mark, so the names would differ by OS"
        );
        Some(suffix)
    }
}

/// `top`の下の`dir`の各エントリを、`runs`が返すworkerの数と方針で流し、`assert`で1つのworkerの逐次の検査モードの
/// runと比べる。`run-fail/`のファイルは、検査モードのrunが`fast_mode_reports`を満たさない誤りで終われば流さない。
/// 誤りの文言がworker IDを含みうるためである (docs/implementation/testing.mdの「workerとseed」)。
fn extra_entries(
    top: &str,
    dir: &Path,
    runs: fn(&str, &Marks) -> Vec<(usize, Sched)>,
    assert: impl Fn(&str, &eml_lir::Trusted, &Path, &Path, &Marks, &Ran) + Sync,
) {
    for_each_file_under(&ui_root().join(top), dir, "em", true, |path, marks| {
        let Entry::Test(suffix) = classify(path, top) else {
            return;
        };
        if runs(&suffix, marks).is_empty() {
            return;
        }
        let (program, root, _) = compile(path, &suffix);
        let checked = execute_in(
            &program,
            path,
            &root,
            marks,
            CompileMode::Debug,
            Sched::InOrder,
            1,
        );
        match &checked.result {
            Ok(_) => assert!(top == "run", "expected a runtime error"),
            Err(error) => {
                assert!(top == "run-fail", "{error}");
                if !fast_mode_reports(error) {
                    return;
                }
            }
        }
        assert(&suffix, &program, path, &root, marks, &checked);
    });
}

/// `top`の下の`dir`のファイルをworkerの表で流す。
fn workers_entries(top: &str, dir: &Path) {
    extra_entries(top, dir, workers_runs_of, assert_workers_agree);
}

/// `top`の下の`async/`のファイルをseedで流し、seedごとに入れ替えたrunがあったかを返す。
fn seeds_entries(top: &str) -> [bool; SEEDS.len()] {
    let reordered = [const { AtomicBool::new(false) }; SEEDS.len()];
    extra_entries(
        top,
        &ui_root().join(top).join("async"),
        seed_runs,
        |suffix, program, path, root, marks, checked| {
            assert_seeds_agree(suffix, program, path, root, marks, checked, &reordered);
        },
    );
    reordered.map(AtomicBool::into_inner)
}

/// `run/par/`と`run/async/`のworkerのrun。分類ごとに分けて、どれも時間の条件を守るようにする
/// (docs/implementation/testing.mdの「性能のテスト」)。
mod run_workers {
    #[test]
    fn par() {
        super::workers_entries("run", &super::category_dir("par"));
    }

    #[test]
    fn r#async() {
        super::workers_entries("run", &super::category_dir("async"));
    }
}

/// `run/async/`のseedのrun。seedごとに、少なくとも1つのファイルのrunが準備のできた2つのタスクの順を入れ替えたことを
/// 確かめる。入れ替えがなければ、逐次と同じ順で流しただけになる。一部のファイルだけを流したときは確かめない
/// (docs/implementation/testing.mdの「workerとseed」)。
mod run_seeds {
    #[test]
    fn r#async() {
        let reordered = super::seeds_entries("run");
        if std::env::var_os("EML_UI_FILTER").is_none() {
            for (seed, reordered) in super::SEEDS.into_iter().zip(reordered) {
                assert!(
                    reordered,
                    "no file of run/async reordered two ready tasks under seed {seed}"
                );
            }
        }
    }
}

#[test]
fn run_fail_workers() {
    for category in ["par", "async"] {
        workers_entries("run-fail", &ui_root().join("run-fail").join(category));
    }
}

#[test]
fn run_fail_seeds() {
    seeds_entries("run-fail");
}

/// `program`の`let`が呼ぶstdの行。
fn std_rows(program: &eml_lir::Program) -> impl Iterator<Item = Extern> + '_ {
    program
        .functions
        .iter()
        .flat_map(|function| &function.blocks)
        .flat_map(|block| &block.stmts)
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::Let {
                rhs:
                    Rhs::Extern {
                        ext: ExternRef::Std(row),
                        ..
                    },
                ..
            } => Some(*row),
            _ => None,
        })
}

/// 最上位のディレクトリごとのエントリの数と、ネイティブのコードが下ろす行のうち`run/`のどのファイルも持たない行
/// (`unlowered`) を、ファイルのスナップショットと比べる。ファイルは流さず、`run/`のファイルをコンパイルして行を
/// 集める。数えるのはOSによらないので、`windows: skip`の印のファイルも数える。一部のファイルだけを数えたときは
/// 比べない (docs/implementation/testing.mdの「数」)。
#[test]
fn run_counts() {
    let mut text = String::new();
    let rows = Mutex::new(HashSet::new());
    for top in ["run", "run-fail", "check-fail"] {
        let root = ui_root().join(top);
        let marked = marked_files(&root, &root, "em", top != "check-fail");
        let entries = Mutex::new(0);
        run_marked(&marked, |path, _| {
            let Entry::Test(suffix) = classify(path, top) else {
                return;
            };
            *entries.lock().unwrap() += 1;
            if top == "run" {
                let (program, _, _) = compile(path, &suffix);
                rows.lock().unwrap().extend(std_rows(&program));
            }
        });
        text += &format!("{top} {}\n", entries.into_inner().unwrap());
    }
    let rows = rows.into_inner().unwrap();
    let unlowered: Vec<Extern> = Extern::ALL
        .iter()
        .copied()
        .filter(|&row| lowering(row) != Lowering::Par && !rows.contains(&row))
        .collect();
    text += &format!("unlowered {}\n", unlowered.len());
    for row in unlowered {
        text += &format!("  {row:?}\n");
    }
    if std::env::var_os("EML_UI_FILTER").is_none() {
        insta::assert_snapshot!(text);
    }
}

/// seedの方針は、準備のできた2つのタスクの順を入れ替えうる。入れ替えたrunは`Finished.reorders`に数える。逐次の
/// runは入れ替えず、数えない (docs/spec/scheduler.mdの「workerのループ」)。
#[test]
fn a_seed_reorders_two_ready_tasks() {
    let source = "import std.Async (Async)\n\nmain : Unit -> <IO, Panic, Async> Unit\nmain () =\n  let a = Async.start (fn () -> println \"a\")\n  let b = Async.start (fn () -> println \"b\")\n  Async.await a\n  Async.await b\n";
    let session = Session::load(
        &Request::file("run/async/two_ready.em", source),
        &eml_cli::MemorySource(&[]),
    );
    let program = session
        .compile()
        .program
        .expect("the program compiles")
        .unwrap();
    let root = ui_root().join("run/async");
    let path = root.join("two_ready.em");
    let run = |sched| {
        let ran = execute_in(
            &program,
            &path,
            &root,
            &Marks::default(),
            CompileMode::Debug,
            sched,
            1,
        );
        let finished = ran.finished.expect("the run finishes");
        (ran.stdout, finished.reorders)
    };
    assert_eq!(run(Sched::InOrder), ("a\nb\n".to_string(), 0));
    let mut swapped = 0;
    for seed in 0..8 {
        let (stdout, reorders) = run(Sched::Seeded(seed));
        if stdout == "b\na\n" {
            assert!(reorders > 0, "seed {seed}");
            swapped += 1;
        } else {
            assert_eq!(stdout, "a\nb\n", "seed {seed}");
        }
    }
    // 調べたseedには、入れ替えるものがある
    assert!(swapped > 0);
}

#[test]
fn check_fail() {
    for_each_file(&ui_root().join("check-fail"), "em", false, |path, _| {
        let Entry::Test(suffix) = classify(path, "check-fail") else {
            return;
        };
        let session = load(path, &suffix);
        let diagnostics = session.check().diagnostics;
        let rendered = render(&diagnostics, session.files());
        assert!(
            has_errors(&diagnostics),
            "expected at least one error, got:\n{rendered}"
        );
        snapshot_settings(path, &suffix).bind(|| {
            insta::assert_snapshot!(rendered);
        });
    });
}

#[test]
fn the_layout_decides_what_each_file_is() {
    let root = ui_root();
    assert_eq!(
        classify(&root.join("run/basics/hello.em"), "run"),
        Entry::Test("basics/hello.em".to_string())
    );
    assert_eq!(
        classify(&root.join("run/modules/qualified/main.em"), "run"),
        Entry::Test("modules/qualified".to_string())
    );
    assert_eq!(
        classify(&root.join("run/modules/qualified/Report/Csv.em"), "run"),
        Entry::Module
    );
}

#[test]
fn seeded_runs_cover_only_async() {
    assert!(!seeded("par/x.em"));
    assert!(!seeded("par/dir"));
    assert!(seeded("async/x.em"));
    assert!(seeded("async/dir"));
    assert!(!seeded("panic/x.em"));
    assert!(!seeded("parse/x.em"));
    assert!(!seeded("io/x.em"));
}

#[test]
fn workers_runs_cover_par_and_async() {
    assert!(workers_run("par/x.em", false));
    assert!(workers_run("par/dir", false));
    assert!(workers_run("async/x.em", false));
    assert!(workers_run("async/dir", false));
    assert!(workers_run("async/net_x.em", false));
    assert!(workers_run("async/chan_x.em", false));
    assert!(workers_run("async/counter.em", false));
    assert!(workers_run("async/signal_x.em", false));
    assert!(!workers_run("par/x.em", true));
    assert!(!workers_run("async/x.em", true));
    assert!(!workers_run("panic/x.em", false));
    assert!(!workers_run("parse/x.em", false));
    assert!(!workers_run("tls/x.em", false));
    assert_eq!(
        worker_runs("par/x.em"),
        [(2, Sched::InOrder), (8, Sched::InOrder)]
    );
    assert_eq!(
        worker_runs("async/x.em"),
        [(2, Sched::InOrder), (8, Sched::InOrder)]
    );
    assert!(worker_runs("io/x.em").is_empty());
}

/// workerのrunは`par/`と`async/`の表`WORKER_RUNS`で、seedのrunは`async/`だけである。どちらも印で外れる。
#[test]
fn extra_runs_cover_par_and_async() {
    let none = Marks::default();
    let skip = Marks {
        workers_skip: true,
        ..Marks::default()
    };
    let real = Marks {
        real_clock: true,
        ..Marks::default()
    };
    let workers = [(2, Sched::InOrder), (8, Sched::InOrder)];
    let seeds = [(1, Sched::Seeded(1)), (1, Sched::Seeded(2026))];
    assert_eq!(workers_runs_of("par/x.em", &none), workers);
    assert_eq!(workers_runs_of("async/x.em", &none), workers);
    assert!(workers_runs_of("async/x.em", &skip).is_empty());
    assert!(workers_runs_of("async/x.em", &real).is_empty());
    assert!(workers_runs_of("io/x.em", &none).is_empty());
    assert_eq!(seed_runs("async/x.em", &none), seeds);
    assert_eq!(seed_runs("async/x.em", &skip), seeds);
    assert!(seed_runs("async/x.em", &real).is_empty());
    assert!(seed_runs("par/x.em", &none).is_empty());
    assert!(seed_runs("io/x.em", &none).is_empty());
}

#[test]
#[should_panic(expected = "the workers mark is only for par/ and async/")]
fn a_workers_mark_outside_par_and_async_fails() {
    workers_run("io/x.em", true);
}

#[test]
fn the_clock_mark_needs_a_reason() {
    assert!(leading_marks("-- clock: real ()\n", "--").is_err());
    assert!(leading_marks("-- clock: real\n", "--").is_err());
    assert!(leading_marks("-- clock: virtual (x)\n", "--").is_err());
    let marks = leading_marks("-- clock: real (spawns eml)\n", "--").unwrap();
    assert!(marks.real_clock);
}

#[test]
#[should_panic(expected = "the clock mark is only for async/")]
fn a_clock_mark_outside_async_fails() {
    let marked = Marks {
        real_clock: true,
        ..Default::default()
    };
    extra_runs("io/x.em", &marked);
}

#[test]
#[should_panic(expected = "signal marks need the virtual clock")]
fn a_clock_mark_with_signals_fails() {
    let marked = Marks {
        real_clock: true,
        signals: vec![VirtualSignal {
            at_ms: 5,
            signal: Signal::Interrupt,
        }],
        ..Default::default()
    };
    extra_runs("async/x.em", &marked);
}

#[test]
fn a_real_clock_file_has_no_seed_or_workers_runs() {
    let marked = Marks {
        real_clock: true,
        ..Default::default()
    };
    assert_eq!(
        extra_runs("async/x.em", &marked),
        ExtraRuns {
            seeds: false,
            workers: false
        }
    );
    assert_eq!(
        extra_runs("async/x.em", &Marks::default()),
        ExtraRuns {
            seeds: true,
            workers: true
        }
    );
}

/// 本物の時計の上では、時間に頼る API を使うと結果が機械の速さで変わる (docs/implementation/testing.md の「UI テスト」)。
#[test]
fn a_real_clock_file_does_not_wait_on_time() {
    const TIME_BOUND: [&str; 4] = ["sleep_ms", "timeout", "_within", "drain_within"];
    for top in ["run", "run-fail"] {
        for_each_file(&ui_root().join(top), "em", true, |path, marks| {
            if !marks.real_clock {
                return;
            }
            let text = fs::read_to_string(path).unwrap();
            for word in TIME_BOUND {
                assert!(
                    !text.contains(word),
                    "{}: a clock: real file must not use `{word}`",
                    path.display()
                );
            }
        });
    }
}

fn em_files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            em_files_under(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "em") {
            out.push(path);
        }
    }
}

/// `extern "C"` の宣言の行から、eml の側の名前と C の記号の名前を取る。`symbol` を書かなければ名前が記号になる。
fn declared_c_function(line: &str) -> Option<(&str, &str)> {
    if !line.starts_with("extern \"C\"") {
        return None;
    }
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.get(2) == Some(&"data") {
        return None;
    }
    let colon = tokens.iter().position(|&token| token == ":")?;
    let name = tokens[colon.checked_sub(1)?];
    let symbol = tokens
        .iter()
        .position(|&token| token == "symbol")
        .and_then(|at| tokens.get(at + 1))
        .map_or(name, |quoted| quoted.trim_matches('"'));
    Some((name, symbol))
}

/// 番号の引数が数字だけの literal のものを、番号として返す。`(1100 + k)` のような計算は literal でないので数えない。
fn literal_id(token: Option<&&str>) -> Option<i64> {
    let digits = token?.trim_end_matches(')');
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// ファイルが literal で書く、ハンドルの tag と鍵の番号。番号の位置は fixture の関数ごとに決まる。
fn literal_fixture_ids(text: &str) -> Vec<i64> {
    const FIRST_ARGUMENT: [&str; 4] = [
        "fixture_handle_new",
        "fixture_frees",
        "fixture_gate_open",
        "fixture_gate_wait",
    ];
    const SECOND_ARGUMENT: [&str; 1] = ["fixture_handle_wait"];
    let code: Vec<&str> = text
        .lines()
        .map(|line| line.split("--").next().unwrap_or(line))
        .collect();
    let declared: Vec<(&str, &str)> = code
        .iter()
        .filter_map(|line| declared_c_function(line))
        .collect();
    let symbol_of = |name: &str| {
        declared
            .iter()
            .find(|(declared_name, _)| *declared_name == name)
            .map(|(_, symbol)| *symbol)
    };
    let mut ids = Vec::new();
    for line in code.iter().filter(|line| !line.starts_with("extern")) {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        for (at, token) in tokens.iter().enumerate() {
            let Some(symbol) = symbol_of(token.trim_start_matches('(')) else {
                continue;
            };
            let position = if FIRST_ARGUMENT.contains(&symbol) {
                1
            } else if SECOND_ARGUMENT.contains(&symbol) {
                2
            } else {
                continue;
            };
            ids.extend(literal_id(tokens.get(at + position)));
        }
    }
    ids
}

/// fixture のファイルは `-- fixture ids: A..B` を1つ持つ。範囲は半開きで空でなく、ファイルどうしで重ならず、ファイルが
/// literal で書くハンドルの tag と鍵の番号を含む。`repl/ffi/fixtures.repl` の tag 3 は範囲に入れない
/// (docs/implementation/testing.md の「UI テスト」)。
#[test]
fn fixture_ids_are_disjoint_across_files() {
    const TRANSCRIPT_TAG: i64 = 3;
    let mut files = Vec::new();
    em_files_under(&ui_root(), &mut files);
    files.sort();
    let mut ranges: Vec<(i64, i64, String)> = Vec::new();
    let mut literals = 0;
    for path in files {
        let text = fs::read_to_string(&path).unwrap();
        if !text.lines().any(|line| line.starts_with("-- fixtures:")) {
            continue;
        }
        let name = path
            .strip_prefix(ui_root())
            .unwrap()
            .display()
            .to_string()
            .replace('\\', "/");
        let marks: Vec<&str> = text
            .lines()
            .filter_map(|line| line.strip_prefix("-- fixture ids: "))
            .collect();
        assert_eq!(
            marks.len(),
            1,
            "{name}: a fixture file has exactly one `-- fixture ids: A..B` line"
        );
        let (low, high) = marks[0]
            .split_once("..")
            .and_then(|(low, high)| Some((low.parse::<i64>().ok()?, high.parse::<i64>().ok()?)))
            .unwrap_or_else(|| panic!("{name}: `{}` is not `A..B`", marks[0]));
        assert!(low < high, "{name}: the range {low}..{high} is empty");
        assert!(
            !(low..high).contains(&TRANSCRIPT_TAG),
            "{name}: the range {low}..{high} contains tag {TRANSCRIPT_TAG}, which the transcript fixtures.repl uses"
        );
        for id in literal_fixture_ids(&text) {
            literals += 1;
            assert!(
                (low..high).contains(&id),
                "{name}: the id {id} is outside its range {low}..{high}"
            );
        }
        ranges.push((low, high, name));
    }
    assert!(!ranges.is_empty(), "no fixture file under tests/ui");
    assert!(literals > 0, "no literal fixture id found");
    ranges.sort();
    for pair in ranges.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        assert!(
            a.1 <= b.0,
            "{} ({}..{}) overlaps {} ({}..{})",
            a.2,
            a.0,
            a.1,
            b.2,
            b.0,
            b.1
        );
    }
}

#[test]
#[should_panic(expected = "ignore marks are not supported here")]
fn ui_files_refuse_the_ignore_mark() {
    marks_of("x.em", "-- ignore: slow\nmain () = ()\n", "--", true);
}

#[test]
#[should_panic(expected = "clock marks are not supported here")]
fn a_clock_mark_in_a_transcript_fails() {
    marks_of("x.repl", "# clock: real (x)\n> 1\n", "#", false);
}

/// `run-fail/` のほかの分類の印は、プログラムを流す前に落ちる。そのため、速いモードが報告しない誤り (漏れや内部の
/// 誤り) で終わるファイルでも通らない。ファイルを読む前に落ちるので、無いファイルの名前で確かめる。
#[test]
#[should_panic(expected = "io/no_such_file.em: the workers mark is only for par/ and async/")]
fn a_workers_mark_in_another_run_fail_category_fails_before_running() {
    let marks = Marks {
        workers_skip: true,
        ..Marks::default()
    };
    run_fail_file(&ui_root().join("run-fail/io/no_such_file.em"), &marks);
}

#[test]
#[should_panic(expected = "workers marks are not supported here")]
fn a_workers_mark_in_a_transcript_fails() {
    marks_of("x.repl", "# workers: skip (x)\n> 1\n", "#", false);
}

#[test]
fn the_workers_mark_needs_a_reason() {
    assert_eq!(
        workers_skip("-- workers: skip (同じ期限のタイマーの順に頼る)", "--"),
        Ok(true)
    );
    assert_eq!(workers_skip("-- workers: skip (x)", "--"), Ok(true));
    assert_eq!(workers_skip("-- 説明", "--"), Ok(false));
    assert_eq!(workers_skip("-- windows: skip (x)", "--"), Ok(false));
    for wrong in [
        "-- workers: skip",
        "-- workers: skip ()",
        "-- workers: skip ( )",
        "-- workers:skip (x)",
    ] {
        assert_eq!(
            workers_skip(wrong, "--"),
            Err(format!(
                "the workers mark is `-- workers: skip (<reason>)`, not `{wrong}`"
            )),
            "{wrong}"
        );
        assert!(leading_marks(wrong, "--").is_err(), "{wrong}");
    }
    let marks = leading_marks(
        "#!/usr/bin/env eml\n-- workers: skip (x)\n-- signal: interrupt at 5\n-- windows: skip (y)\nmain () = ()\n",
        "--",
    );
    assert_eq!(
        marks,
        Ok(Marks {
            windows_skip: true,
            workers_skip: true,
            real_clock: false,
            signals: vec![VirtualSignal {
                at_ms: 5,
                signal: Signal::Interrupt
            }],
            stack: None,
            max_bytes: None,
            gui_stub: false,
            ignore: None,
        })
    );
}

/// `Async.scope`だけのプログラムはタスクを置かず、ハーネスが落とす。
#[test]
#[should_panic(expected = "placed no task on another worker")]
fn an_async_file_that_places_no_task_fails() {
    let source = "import std.Async\n\nmain : Unit -> <IO, Panic, Async.Async> Unit\nmain () = println (show (Async.scope (fn _ -> 1)))\n";
    let session = Session::load(
        &Request::file("run/async/short.em", source),
        &eml_cli::MemorySource(&[]),
    );
    let program = session
        .compile()
        .program
        .expect("the program compiles")
        .unwrap();
    let root = ui_root().join("run/async");
    let path = root.join("short.em");
    let checked = execute_in(
        &program,
        &path,
        &root,
        &Marks::default(),
        CompileMode::Debug,
        Sched::InOrder,
        1,
    );
    assert_workers_agree(
        "async/short.em",
        &program,
        &path,
        &root,
        &Marks::default(),
        &checked,
    );
}

#[test]
#[should_panic(expected = "seed 7 in debug mode on the virtual driver")]
fn a_seeded_mismatch_names_the_seed() {
    let ran = |stdout: &str| Ran {
        stdout: stdout.to_string(),
        stderr: String::new(),
        written: String::new(),
        result: Ok(None),
        trace: None,
        finished: None,
    };
    assert_agrees(
        "par/x.em",
        &seeded_label(7, &[]),
        &ran("1\n"),
        &ran("2\n"),
        Compare::ScheduleIndependent,
    );
}

#[test]
#[should_panic(expected = "must be in a category directory")]
fn a_file_right_under_the_top_directory_fails() {
    classify(&ui_root().join("run/hello.em"), "run");
}

#[test]
#[should_panic(expected = "must be in a test directory")]
fn main_right_under_a_category_fails() {
    classify(&ui_root().join("run/modules/main.em"), "run");
}

#[test]
#[should_panic(expected = "belongs to no test")]
fn a_module_without_main_fails() {
    classify(&ui_root().join("run/modules/no_such_test/Lib.em"), "run");
}

#[test]
fn a_single_file_test_may_use_the_standard_library() {
    let session = Session::load(
        &Request::file("run/basics/hello.em", ""),
        &eml_cli::MemorySource(&[]),
    );
    assert!(session.module_names().count() > session.user_module_names().count());
    assert_single_file(&session, "basics/hello.em");
}

#[test]
#[should_panic(expected = "basics/imports.em imports Util")]
fn a_single_file_test_that_imports_a_module_fails() {
    let source = eml_cli::MemorySource(&[("Util.em", "")]);
    let session = Session::load(
        &Request::file("run/basics/imports.em", "import Util\n"),
        &source,
    );
    assert_single_file(&session, "basics/imports.em");
}

#[test]
fn every_failing_file_is_reported() {
    let dir = temp_project(
        "for-each-file",
        &[("pass.em", ""), ("fail_a.em", ""), ("fail_b.em", "")],
    );
    let files = [
        dir.join("fail_a.em"),
        dir.join("fail_b.em"),
        dir.join("pass.em"),
    ];
    let result = std::panic::catch_unwind(|| {
        run_all(&files, |path| {
            assert!(!path.ends_with("fail_a.em") && !path.ends_with("fail_b.em"));
        });
    });
    fs::remove_dir_all(&dir).unwrap();
    let payload = result.expect_err("two files failed");
    let message = payload.downcast_ref::<String>().unwrap();
    assert!(message.contains("2 of 3 files failed"), "{message}");
    assert!(message.contains("fail_a.em: "), "{message}");
    assert!(message.contains("fail_b.em: "), "{message}");
    assert!(!message.contains("pass.em"), "{message}");
}

#[test]
#[should_panic(expected = "matches no UI test or transcript")]
fn a_filter_that_matches_nothing_fails() {
    assert_filter_matches("no-such-file");
}

#[test]
fn the_windows_mark_is_the_first_line() {
    assert_eq!(
        windows_skip("-- windows: skip (sh を起動する)", "--"),
        Ok(true)
    );
    assert_eq!(windows_skip("# windows: skip (x)", "#"), Ok(true));
    assert_eq!(windows_skip("-- 説明", "--"), Ok(false));
    assert_eq!(windows_skip("# windows: skip (x)", "--"), Ok(false));
    assert!(windows_skip("-- windows: skip", "--").is_err());
    assert!(windows_skip("-- windows: skip ()", "--").is_err());
    assert!(windows_skip("-- windows:skip (x)", "--").is_err());
}

#[test]
fn signal_marks_are_parsed_in_order() {
    let marks = leading_marks(
        "-- signal: terminate at 100\n-- signal: interrupt at 5\nmain () = ()\n-- signal: interrupt at 7\n",
        "--",
    );
    let at = |at_ms, signal| VirtualSignal { at_ms, signal };
    assert_eq!(
        marks,
        Ok(Marks {
            windows_skip: false,
            workers_skip: false,
            real_clock: false,
            signals: vec![at(100, Signal::Terminate), at(5, Signal::Interrupt)],
            stack: None,
            max_bytes: None,
            gui_stub: false,
            ignore: None,
        })
    );
}

#[test]
#[should_panic(
    expected = "the signal mark is `-- signal: <interrupt|terminate> at <ms>`, not `-- signal: terminate at +5`"
)]
fn a_malformed_signal_mark_panics() {
    marks_of("run/async/x.em", "-- signal: terminate at +5\n", "--", true);
}

#[test]
fn a_windows_mark_and_signal_marks_can_share_the_leading_lines() {
    let marks = leading_marks(
        "#!/usr/bin/env eml\n-- signal: interrupt at 5\n-- windows: skip (x)\n-- signal: terminate at 9\n",
        "--",
    )
    .unwrap();
    assert!(marks.windows_skip);
    assert_eq!(
        marks.signals,
        [
            VirtualSignal {
                at_ms: 5,
                signal: Signal::Interrupt
            },
            VirtualSignal {
                at_ms: 9,
                signal: Signal::Terminate
            },
        ]
    );
    for wrong in [
        "-- signal: Interrupt at 5",
        "-- signal: interrupt  at 5",
        "-- signal: interrupt at",
        "-- signal:interrupt at 5",
    ] {
        assert!(leading_marks(wrong, "--").is_err(), "{wrong}");
    }
}

#[test]
#[should_panic(expected = "x.repl: signal marks are not supported here")]
fn a_signal_mark_in_a_transcript_panics() {
    marks_of("x.repl", "# signal: interrupt at 5\n> 1\n", "#", false);
}

/// ディレクトリのテストのモジュールのファイルはエントリでないので、シグナルの印を書くと panic する。
#[test]
#[should_panic(expected = "run/async/dir/helper.em: signal marks are not supported here")]
fn a_signal_mark_in_a_module_file_panics() {
    let root = ui_root().join("run");
    assert!(is_entry(&root, &root.join("async/x.em"), "em"));
    assert!(is_entry(&root, &root.join("async/dir/main.em"), "em"));
    let module = root.join("async/dir/helper.em");
    marks_of(
        "run/async/dir/helper.em",
        "-- signal: interrupt at 5\n",
        "--",
        is_entry(&root, &module, "em"),
    );
}

#[test]
fn the_stack_mark_sets_the_stack() {
    let marks = leading_marks("-- stack: 8388608\nmain () = ()\n", "--").unwrap();
    assert_eq!(marks.stack, Some(8388608));
    assert_eq!(leading_marks("main () = ()\n", "--").unwrap().stack, None);
    let mixed = leading_marks(
        "#!/usr/bin/env eml\n-- signal: interrupt at 5\n-- stack: 1048576\n-- windows: skip (x)\n",
        "--",
    )
    .unwrap();
    assert_eq!((mixed.stack, mixed.windows_skip), (Some(1048576), true));

    let program = {
        let source = "main : Unit -> <IO, Panic> Unit\nmain () = println (show (deep 100000))\n\ndeep : Int -> <Panic> Int\ndeep n = if n == 0 then 0 else 1 + deep (n - 1)\n";
        let session = Session::load(
            &Request::file("run/basics/deep.em", source),
            &eml_cli::MemorySource(&[]),
        );
        session
            .compile()
            .program
            .expect("the program compiles")
            .unwrap()
    };
    let root = ui_root().join("run/basics");
    let path = root.join("deep.em");
    let limited = Marks {
        stack: Some(256 << 10),
        ..Marks::default()
    };
    let ran = execute_in(
        &program,
        &path,
        &root,
        &limited,
        CompileMode::Debug,
        Sched::InOrder,
        1,
    );
    assert!(ran.result.is_err(), "the mark did not lower the stack");
    let free = execute_in(
        &program,
        &path,
        &root,
        &Marks::default(),
        CompileMode::Debug,
        Sched::InOrder,
        1,
    );
    assert!(free.result.is_ok(), "{:?}", free.result);
}

#[test]
fn a_malformed_stack_mark_panics() {
    for wrong in [
        "-- stack: 0",
        "-- stack: +5",
        "-- stack: -5",
        "-- stack: 5 ",
        "-- stack:5",
        "-- stack: ",
        "-- stack: 4k",
    ] {
        let message = leading_marks(wrong, "--").expect_err(wrong);
        assert_eq!(
            message,
            format!("the stack mark is `-- stack: <bytes>`, not `{wrong}`")
        );
    }
}

#[test]
#[should_panic(expected = "x.repl: stack marks are not supported here")]
fn a_stack_mark_in_a_transcript_panics() {
    marks_of("x.repl", "# stack: 4096\n> 1\n", "#", false);
}

#[test]
fn a_repeated_stack_or_max_bytes_mark_panics() {
    assert_eq!(
        leading_marks("-- stack: 4096\n-- stack: 8192\n", "--").unwrap_err(),
        "the stack mark is written twice, at `-- stack: 8192`"
    );
    let twice = "-- max-bytes: 8\n-- signal: interrupt at 5\n-- max-bytes: 16\n";
    assert_eq!(
        leading_marks(twice, "--").unwrap_err(),
        "the max-bytes mark is written twice, at `-- max-bytes: 16`"
    );
}

#[test]
fn the_max_bytes_mark_sets_the_limit() {
    let marks = leading_marks("-- max-bytes: 268435456\nmain () = ()\n", "--").unwrap();
    assert_eq!(marks.max_bytes, Some(268435456));
    assert_eq!(
        leading_marks("main () = ()\n", "--").unwrap().max_bytes,
        None
    );
    let mixed = leading_marks(
        "#!/usr/bin/env eml\n-- stack: 4096\n-- max-bytes: 100\n-- windows: skip (x)\n",
        "--",
    )
    .unwrap();
    assert_eq!(
        (mixed.stack, mixed.max_bytes, mixed.windows_skip),
        (Some(4096), Some(100), true)
    );

    // 8 MiB の上限の下で、標準の上限なら通るプログラムを流す
    let program = {
        let source = "main : Unit -> <IO, Panic> Unit\nmain () = println (show (length (build 3000000 [])))\n\nbuild : Int -> List Int -> <Panic> List Int\nbuild n acc = if n == 0 then acc else build (n - 1) (n :: acc)\n\nlength : List Int -> <Panic> Int\nlength xs = count xs 0\n\ncount : List Int -> Int -> <Panic> Int\ncount xs n = match xs with\n  | [] -> n\n  | _ :: rest -> count rest (n + 1)\n";
        let session = Session::load(
            &Request::file("run/basics/big.em", source),
            &eml_cli::MemorySource(&[]),
        );
        session
            .compile()
            .program
            .expect("the program compiles")
            .unwrap()
    };
    let root = ui_root().join("run/basics");
    let path = root.join("big.em");
    let limited = Marks {
        max_bytes: Some(8 << 20),
        ..Marks::default()
    };
    let ran = execute_in(
        &program,
        &path,
        &root,
        &limited,
        CompileMode::Release,
        Sched::InOrder,
        1,
    );
    assert!(ran.result.is_err(), "the mark did not lower the hard limit");
    let free = execute_in(
        &program,
        &path,
        &root,
        &Marks::default(),
        CompileMode::Release,
        Sched::InOrder,
        1,
    );
    assert!(free.result.is_ok(), "{:?}", free.result);
}

#[test]
fn a_malformed_max_bytes_mark_panics() {
    for wrong in [
        "-- max-bytes:",
        "-- max-bytes: ",
        "-- max-bytes: 0",
        "-- max-bytes: 1k",
        "-- max-bytes: +5",
        "-- max-bytes:  100",
        "-- max-bytes: 100 ",
        "-- max-bytes:100",
        "-- max-bytes: 100 soft 50",
    ] {
        let message = leading_marks(wrong, "--").expect_err(wrong);
        assert_eq!(
            message,
            format!("the max-bytes mark is `-- max-bytes: <bytes>`, not `{wrong}`")
        );
    }
}

#[test]
#[should_panic(expected = "x.repl: max-bytes marks are not supported here")]
fn a_max_bytes_mark_in_a_transcript_panics() {
    marks_of("x.repl", "# max-bytes: 100\n> 1\n", "#", false);
}

/// `-- gui: stub (<理由>)`は、GUIのstubの`Park`を置いて流す印である (docs/implementation/testing.mdの「UI テスト」)。
#[test]
fn a_gui_mark_is_parsed() {
    let marks = leading_marks(
        "-- gui: stub (scripted events in x.gui)\nmain () = ()\n",
        "--",
    )
    .unwrap();
    assert!(marks.gui_stub);
    assert!(!leading_marks("main () = ()\n", "--").unwrap().gui_stub);
    let mixed = leading_marks(
        "-- windows: skip (x)\n-- gui: stub (y)\n-- workers: skip (z)\n",
        "--",
    )
    .unwrap();
    assert!(mixed.gui_stub && mixed.windows_skip && mixed.workers_skip);
}

#[test]
fn a_malformed_gui_mark_is_an_error() {
    for wrong in [
        "-- gui: stub",
        "-- gui: stub ()",
        "-- gui: native (x)",
        "-- gui:stub (x)",
    ] {
        assert_eq!(
            leading_marks(wrong, "--"),
            Err(format!(
                "the gui mark is `-- gui: stub (<reason>)`, not `{wrong}`"
            )),
            "{wrong}"
        );
    }
}

#[test]
#[should_panic(expected = "x.repl: gui marks are not supported here")]
fn a_gui_mark_in_a_transcript_panics() {
    marks_of("x.repl", "# gui: stub (x)\n> 1\n", "#", false);
}

/// 止まりの`fault`で、関数`function`を名指して終わったrun。
fn stopped_in(fault: RunFault, function: &str) -> Ran {
    Ran {
        stdout: String::new(),
        stderr: String::new(),
        written: String::new(),
        result: Err(RuntimeError::Fault {
            fault,
            function: function.into(),
            at: None,
            trace: None,
        }),
        trace: None,
        finished: None,
    }
}

/// 関数を名指す止まりは、名指す関数まで比べる。
#[test]
#[should_panic(expected = "x.em: native code ended otherwise")]
fn a_native_stop_naming_a_function_is_compared_exactly() {
    let interrupted = || RunFault::Stopped(Stop::Interrupted);
    assert_agrees(
        "x.em",
        "native code",
        &stopped_in(interrupted(), "g"),
        &stopped_in(interrupted(), "f"),
        Compare::Nothing,
    );
}

/// `<native code>`を名指す誤りも、名指す関数まで比べる。
#[test]
#[should_panic(expected = "x.em: native code ended otherwise")]
fn a_native_fault_in_native_code_is_compared_exactly() {
    let internal = || RunFault::Internal("x");
    assert_agrees(
        "x.em",
        "native code",
        &stopped_in(internal(), "<native code>"),
        &stopped_in(internal(), "f"),
        Compare::Nothing,
    );
}

/// `<native code>`を名指す止まりも、名指す関数まで比べる。止まりの種類によって比べ方を緩めることはない。
#[test]
#[should_panic(expected = "x.em: native code ended otherwise")]
fn a_native_memory_limit_in_native_code_is_compared_exactly() {
    let limit = || RunFault::Stopped(Stop::MemoryLimit);
    assert_agrees(
        "x.em",
        "native code",
        &stopped_in(limit(), "<native code>"),
        &stopped_in(limit(), "f"),
        Compare::Nothing,
    );
}

/// 流すworkerの数とseedのrunは`par/`と`async/`だけなので、`gui/`は検査モードと速いモードだけで流す。
#[test]
fn gui_files_have_no_seed_or_workers_runs() {
    let marks = Marks {
        gui_stub: true,
        ..Marks::default()
    };
    assert_eq!(
        extra_runs("gui/counter.em", &marks),
        ExtraRuns {
            seeds: false,
            workers: false
        }
    );
}

/// 長いrunの繰り返しで、ふつうのrunには入れない。CIは「CI」の行でだけ流す (docs/implementation/testing.mdの「CI」)。
mod stress {
    use super::*;

    /// 1回のテストで繰り返す回数。
    const ROUNDS: usize = 20;

    /// `run/par/`の各ファイルを、2つと8つのworkerで、検査モードと速いモードで繰り返し流す。検査モードのrunは終わりの
    /// 検査で、速いモードのrunはcensusで終わる。どのrunも1つのworkerの逐次の検査モードのrunと、出力、標準エラー、
    /// 書いたファイル、終わり方で比べ、検査モードのrunは`ui::run_workers`と同じ`RunStats`の欄も比べる。
    /// `-- workers: skip`の印のファイルは流さない (docs/implementation/testing.mdの「workerとseed」)。
    #[test]
    #[ignore = "a stress run of par/ at many workers; CI runs it in release (docs/implementation/testing.md の「CI」)"]
    fn par_at_eight_workers_checked() {
        let root = ui_root().join("run");
        // ファイルが1つも流れなければ何も確かめていないので、流したファイルを数えて0でないことを確かめる
        let ran = std::sync::atomic::AtomicUsize::new(0);
        for_each_file_under(&root, &category_dir("par"), "em", true, |path, marks| {
            let Entry::Test(suffix) = classify(path, "run") else {
                return;
            };
            if !workers_run(&suffix, marks.workers_skip) {
                return;
            }
            ran.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let (program, root, _) = compile(path, &suffix);
            let run = |mode, workers| {
                execute_in(&program, path, &root, marks, mode, Sched::InOrder, workers)
            };
            let checked = run(CompileMode::Debug, 1);
            for round in 0..ROUNDS {
                for workers in [2, 8] {
                    for mode in [CompileMode::Debug, CompileMode::Release] {
                        let other = run(mode, workers);
                        let label = format!("{workers} workers, {mode:?}, round {round}");
                        let compare = if mode == CompileMode::Debug {
                            compares_stats(&checked, &other)
                        } else {
                            Compare::Nothing
                        };
                        assert_agrees(&suffix, &label, &other, &checked, compare);
                    }
                }
            }
        });
        assert!(ran.into_inner() > 0, "no file of run/par ran");
    }
}
