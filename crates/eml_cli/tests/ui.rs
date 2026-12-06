//! 成功すべきか失敗すべきかは最上位のディレクトリ (`run/`、`run-fail/`、`check-fail/`) で決める。スナップショットの承認を
//! 誤っても、成功と失敗の入れ替わりを検出できるようにするため。テストはその下の分類のサブディレクトリに置き、1つの
//! ファイルか、`main.em` をエントリとする1つのディレクトリである (docs/implementation/testing.md の「UI テスト」)。

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use eml_cli::{
    CaptureHost, Clock, Control, Engine, Finished, FsProvider, Limits, RunConfig, RunFault,
    RunStats, RuntimeError, Sched, Session, Signal, Stop, VirtualSignal, default_limits, execute,
};
use eml_diagnostics::{has_errors, render};
use eml_extern::{Extern, ExternRef};
use eml_lir::{Rhs, Stmt};
use eml_native::rows::lowering;
use eml_rt::Fault;

use crate::common::{
    Marks, assert_filter_matches, for_each_file, for_each_file_under, is_entry, leading_marks,
    marked_files, marks_of, run_all, run_marked, temp_project, windows_skip, workers_skip,
};

fn ui_root() -> PathBuf {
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
        &relative,
        &fs::read_to_string(path).unwrap(),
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
enum Entry {
    /// テストのエントリ。スナップショットの名前の接尾辞を持つ。
    Test(String),
    /// ディレクトリのテストの `main.em` から読むモジュール。単独のテストにしない。
    Module,
}

/// 置き場所の規則を確かめて、`.em` の役割を決める。成功や失敗の確かめより先に呼び、置き場所の誤りを先に伝える。
/// 接尾辞は最上位のディレクトリからの相対パス (`basics/hello.em`。ディレクトリのテストは `names/import_cycle`) にする。
/// 名前がテストの置き場所だけで決まり、ほかのテストを足しても変わらないため。
fn classify(path: &Path, top: &str) -> Entry {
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
fn compile(path: &Path, suffix: &str) -> (eml_lir::Trusted, PathBuf, String) {
    let session = load(path, suffix);
    let compiled = session.compile();
    let stderr = render(&compiled.diagnostics, session.files());
    let program = compiled
        .program
        .unwrap_or_else(|| panic!("unexpected errors:\n{stderr}"));
    let root = path
        .parent()
        .expect("a test file has a directory")
        .to_path_buf();
    (program, root, stderr)
}

/// 実行の結果。`stderr` はプログラムと子のプロセスが標準エラーに書いたものである。`written` は `FileOut` (と、その上に
/// 書いた `Fs.write_text`) が書いたファイルを、スナップショットに足す形に並べたものである。UTF-8 でない中身は `escape_ascii` で書き、
/// 見出しに `(not UTF-8)` を付ける。`result` の `Ok` は `exit` の終了コードである。`finished` は成功した実行の
/// `RunStats` と横取りの数で、seed の run と比べるために持つ。
struct Ran {
    stdout: String,
    stderr: String,
    written: String,
    result: Result<Option<i64>, RuntimeError>,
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
/// 次の実行がすぐ止まる。`marks`はファイルの先頭の印で、シグナルの予定と深さと確保量の上限をどのrunにも同じように当てる
/// (docs/implementation/testing.mdの「UI テスト」)。
/// `engine`はVMかネイティブかを選ぶ。ネイティブの実行はどれも`eml_test_support::execute_native`を通る。成功した速いモードの
/// 実行はcensusで、成功した検査モードの実行は検査モードの終わりの検査で終わる。
#[expect(
    clippy::too_many_arguments,
    reason = "each run of a file sets the engine, the mode, the policy and the workers"
)]
fn execute_in(
    program: &eml_lir::Trusted,
    path: &Path,
    root: &Path,
    marks: &Marks,
    debug_heap: bool,
    sched: Sched,
    workers: usize,
    engine: Engine,
) -> Ran {
    let host = host_for(path, root);
    let (out, err, files) = (host.output(), host.errors(), host.written());
    let defaults = default_limits();
    let config = RunConfig::default()
        .with_debug_heap(debug_heap)
        .with_control(Arc::new(Control::new(Limits {
            workers,
            max_depth: marks.max_depth.unwrap_or(defaults.max_depth),
            max_bytes: marks.max_bytes.unwrap_or(HARNESS_MAX_BYTES),
            ..defaults
        })))
        .with_sched(sched)
        .with_signals(marks.signals.clone());
    let config = if marks.real_clock {
        config.with_clock(Clock::Real)
    } else {
        config
    };
    let config = if marks.gui_stub {
        config.with_main_park(stub_park(path))
    } else {
        config
    };
    let linked = eml_test_support::link(program);
    let outcome = match engine {
        Engine::Vm => execute(program, &linked, &config, host.into_ref()),
        // ネイティブのコードは`max_depth`を読まず、深さの上限はworkerのスタックである。そこで`-- max-depth:`の印の
        // ファイルは、workerのスタックを`DEPTH_STACK`にして流す (docs/spec/native.mdの「VMとの違い」の1)
        Engine::Native if marks.max_depth.is_some() => {
            let options = eml_native::Options {
                stack: DEPTH_STACK,
                ..eml_test_support::native_options()
            };
            let host = host.into_ref();
            eml_test_support::on_native_caller(|| {
                eml_native::execute(program, &linked, &config, host, options)
            })
        }
        // ネイティブのコードは設定のシグナルの予定、時計、メインのworkerの`Park`をVMと同じに読む。メインのworkerは
        // runを呼ぶスレッドで動くので、GUIのstubの`Park`もそのスレッドで回る (docs/implementation/testing.mdの
        // 「ネイティブで流す」)
        Engine::Native => {
            eml_test_support::execute_native(program, &linked, &config, host.into_ref())
        }
    };
    let finished = outcome.as_ref().ok().copied();
    let result = outcome.map(|finished| finished.exit);
    let written = files
        .files()
        .into_iter()
        .map(|(path, bytes)| match String::from_utf8(bytes) {
            Ok(text) => format!("--- written: {path} ---\n{text}"),
            Err(e) => format!(
                "--- written: {path} (not UTF-8) ---\n{}\n",
                e.as_bytes().escape_ascii()
            ),
        })
        .collect();
    Ran {
        stdout: out.contents(),
        stderr: err.contents(),
        written,
        result,
        finished,
    }
}

/// 検査モードの結果をスナップショットと比べた後で、同じプログラムを別の設定で流した結果`other`が、同じ出力、
/// 同じ標準エラー、同じファイル、同じ終わり方になることを確かめる。`label`は別の設定の名前で、食い違ったときの文言に
/// 入る。`compare_stats`が`Nothing`でなければ、それが残す`RunStats`の欄も比べる。速いモードは仕事の回数を数えないので
/// 比べない。
fn assert_agrees(suffix: &str, label: &str, other: &Ran, checked: &Ran, compare_stats: Compare) {
    assert_agrees_ending(suffix, label, other, checked, compare_stats, false);
}

/// `assert_agrees`と同じだが、`native`はネイティブのコードのrunで、`vm`はVMのrunである。ネイティブのrunが
/// `<native code>`を名指す割り込みか終了の求めで止まったら、終わり方は誤りだけで比べ、関数と位置は比べない。どの
/// workerもコードの中で止まりに当たらず、VMは最後に走った関数を名指すためである (docs/spec/native.mdの「VMとの違い」
/// の4、docs/implementation/testing.mdの「ネイティブで流す」)。
fn assert_native_agrees(suffix: &str, label: &str, native: &Ran, vm: &Ran, compare_stats: Compare) {
    assert_agrees_ending(suffix, label, native, vm, compare_stats, true);
}

/// `native`のrunの結果が、どのworkerもコードの中で当たらなかった止めるビットの止まり (割り込みか終了の求め) なら、
/// その誤り。
fn idle_native_stop(result: &Result<Option<i64>, RuntimeError>) -> Option<&RunFault> {
    match result {
        Err(RuntimeError::Fault {
            fault: fault @ RunFault::Stopped(Stop::Interrupted | Stop::Terminated),
            function,
            at: None,
        }) if function == "<native code>" => Some(fault),
        _ => None,
    }
}

fn assert_agrees_ending(
    suffix: &str,
    label: &str,
    other: &Ran,
    checked: &Ran,
    compare_stats: Compare,
    native: bool,
) {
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
    match idle_native_stop(&other.result).filter(|_| native) {
        Some(fault) => {
            let vm_fault = match &checked.result {
                Err(RuntimeError::Fault { fault, .. }) => Some(fault),
                _ => None,
            };
            assert_eq!(Some(fault), vm_fault, "{suffix}: {label} ended otherwise");
        }
        None => assert_eq!(
            other.result.as_ref().copied().map_err(ToString::to_string),
            checked
                .result
                .as_ref()
                .copied()
                .map_err(ToString::to_string),
            "{suffix}: {label} ended otherwise"
        ),
    }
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

/// 速いモードは前提を確かめないので、VM の誤りが未定義の動作になって同じプロセスのほかのファイルのテストを
/// 壊しうる。そのため検査モードの後に流し、検査モードが VM の誤りを見つけたときは流さない (`fast_mode_reports`。
/// docs/implementation/testing.md の「2つのモードで流す」)。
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
        false,
        Sched::Normal,
        1,
        Engine::Vm,
    );
    assert_agrees(suffix, "the fast mode", &fast, checked, Compare::Nothing);
}

/// `-- max-bytes:`の印のないrunにハーネスが当てる確保量の上限。ファイルは並列に流すので、際限なく確保するプログラムに
/// `eml run`の既定 (物理メモリの80%) を許すと、機械のメモリを使い切る (docs/implementation/testing.mdの「UI テスト」)。
pub(crate) const HARNESS_MAX_BYTES: usize = 1 << 30;

/// seed の方針で流すテストの seed (docs/implementation/testing.md の「seed で流す」)。
const SEEDS: [u64; 2] = [1, 2026];

/// `par/` と `async/` を流す worker の数と方針。スナップショットと比べるのは N = 1 の run で、これらの run はその
/// 結果と比べる (docs/implementation/testing.md の「seed で流す」)。
const WORKER_RUNS: [(&str, &[(usize, Sched)]); 2] = [
    ("par/", &[(2, Sched::Sequential), (8, Sched::Sequential)]),
    ("async/", &[(2, Sched::Sequential), (8, Sched::Sequential)]),
];

/// 分類 `suffix` の worker の run。
fn worker_runs(suffix: &str) -> &'static [(usize, Sched)] {
    WORKER_RUNS
        .iter()
        .find(|(category, _)| suffix.starts_with(category))
        .map_or(&[], |(_, runs)| runs)
}

/// 複数の worker で流すのは、`par/` と `async/` のうち印 `-- workers: skip (<理由>)` のないファイルである。印は
/// この2つの分類でしか意味がないので、ほかの分類の印は誤りにする (docs/implementation/testing.md の「seed で流す」)。
fn workers_run(suffix: &str, skip: bool) -> bool {
    let category = suffix.starts_with("par/") || suffix.starts_with("async/");
    assert!(
        category || !skip,
        "{suffix}: the workers mark is only for par/ and async/"
    );
    category && !skip
}

fn workers_label(workers: usize, sched: Sched, signals: &[VirtualSignal]) -> String {
    let marks = if signals.is_empty() {
        ""
    } else {
        " with the signal marks of the file"
    };
    format!(
        "{workers} workers under `Sched::{sched:?}` in checked mode on the virtual driver{marks}"
    )
}

/// 逐次の N = 1 の検査モードの結果を、`WORKER_RUNS` の検査モードの run と比べる。どの方針も横取りは求めない。
/// `par/` で比べる欄は seed の run と同じである。`async/` は、タスクを置く worker がスケジュールで決まるので
/// `RunStats` を比べず、代わりにタスクを始めた worker と違う worker に置いたことを確かめる。置かなければ worker 0 の
/// 上だけで流したことになる (docs/implementation/testing.md の「seed で流す」)。
fn assert_workers_agree(
    suffix: &str,
    program: &eml_lir::Trusted,
    path: &Path,
    root: &Path,
    marks: &Marks,
    checked: &Ran,
) {
    for &(workers, sched) in worker_runs(suffix) {
        let ran = execute_in(program, path, root, marks, true, sched, workers, Engine::Vm);
        let compare = if suffix.starts_with("async/") {
            Compare::Nothing
        } else {
            compares_stats(checked, &ran)
        };
        let label = format!(
            "{}; {}",
            workers_label(workers, sched, &marks.signals),
            rerun_hint(path)
        );
        assert_agrees(suffix, &label, &ran, checked, compare);
        // `run-fail/` の run は誤りで終わるので `finished` を持たない
        if suffix.starts_with("async/")
            && let Some(finished) = ran.finished
        {
            assert!(
                finished.workers >= 1 && finished.placed_tasks > 0,
                "{suffix}: placed no task on another worker with {workers} workers; start a task (docs/implementation/testing.md の「seed で流す」)"
            );
        }
    }
}

/// 検査モードと速いモードのほかに流す run (docs/implementation/testing.md の「seed で流す」)。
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

/// seed の方針でも流すのは `par/` と `async/` の分類だけである。`par` も `Async` のタスクもないプログラムは
/// 切り替えないので、流しても確かめることがない。
fn seeded(suffix: &str) -> bool {
    suffix.starts_with("par/") || suffix.starts_with("async/")
}

/// シグナルの印は CLI で書けないので、印のあるファイルではそのことを添える。
fn seeded_label(seed: u64, signals: &[VirtualSignal]) -> String {
    let marks = if signals.is_empty() {
        ""
    } else {
        " with the signal marks of the file"
    };
    format!("seed {seed} in checked mode on the virtual driver{marks}")
}

/// 食い違ったときの文言に、`path`のrunを流し直すコマンドを書く。seedとworkerの方針のrunはCLIで選べないので、
/// ファイルを流すテストごと流し直す。テストの名前は`path`の上の階層 (`run-fail/`か、`run/`の分類) で決まる。
fn rerun_hint(path: &Path) -> String {
    let test = if path.starts_with(ui_root().join("run-fail")) {
        "run_fail".to_string()
    } else {
        let category = RUN_CATEGORIES
            .iter()
            .find(|test| path.starts_with(category_dir(test)))
            .expect("a file under run/ is in a listed category");
        format!("run::{category}")
    };
    format!(
        "rerun with `EML_UI_FILTER=<file> cargo nextest run -p eml_cli --test integration -E 'test(=ui::{test})'`"
    )
}

/// 逐次の検査モードの結果を、seed ごとの検査モードの run と比べる。成功した run は、スケジュールによらない
/// `RunStats` も比べ、少なくとも1回横取りしたことを確かめる。横取りがなければ、逐次と同じ順で流しただけになる。
/// `async/` の run が `exit` で終わったときは `RunStats` を比べない。タスクの `exit` はほかのタスクをスケジュールで
/// 決まる位置で捨てるので、終わりの統計がその位置で変わる (docs/implementation/testing.md の「seed で流す」)。
/// 速いモードでは流さない。スケジューラの誤りが速いモードで未定義の動作になると、同じプロセスのほかのテストを壊す。
fn assert_seeds_agree(
    suffix: &str,
    program: &eml_lir::Trusted,
    path: &Path,
    root: &Path,
    marks: &Marks,
    checked: &Ran,
) {
    let compare_stats = !(suffix.starts_with("async/") && matches!(checked.result, Ok(Some(_))));
    for seed in SEEDS {
        let ran = execute_in(
            program,
            path,
            root,
            marks,
            true,
            Sched::Seeded(seed),
            1,
            Engine::Vm,
        );
        let compare = if compare_stats {
            compares_stats(checked, &ran)
        } else {
            Compare::Nothing
        };
        let label = format!(
            "{}; {}",
            seeded_label(seed, &marks.signals),
            rerun_hint(path)
        );
        assert_agrees(suffix, &label, &ran, checked, compare);
        if let Some(finished) = ran.finished {
            assert!(
                finished.preemptions > 0,
                "{suffix}: never preempted under seed {seed}; give a par left child, or an Async task while another task is ready, 16 or more safepoints (docs/implementation/testing.md の「seed で流す」)"
            );
        }
    }
}

/// 比べる `RunStats` の欄を選ぶ。取り消しの届いた run は比べない。届いた時点で、それぞれのタスクがした仕事が
/// 変わる。channel を使った run は、スケジュールによらない少しの欄だけを比べる。driver の操作を使った run は、
/// 仕事の回数を比べない (docs/implementation/testing.md の「seed で流す」)。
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
    /// 2つの実行系のrun。`forks`は流したプログラムが`par`を持つかで、`schedule`は、逐次の1つのworkerのrunでないので
    /// スケジュールで変わる欄も除くかである。
    EngineIndependent {
        forks: bool,
        schedule: bool,
    },
    /// ネイティブのコードのseedのrun。`driver`がなければ`EngineIndependent`の`schedule`と、あれば
    /// `DriverIndependent`と同じ欄を比べ、どちらも`parks`を除く。
    NativeSeeded {
        forks: bool,
        driver: bool,
    },
}

impl Compare {
    fn kept(self, stats: RunStats) -> RunStats {
        match self {
            Compare::Nothing => RunStats::default(),
            Compare::ScheduleIndependent => eml_test_support::schedule_independent(stats),
            Compare::ChannelIndependent => eml_test_support::channel_independent(stats),
            Compare::DriverIndependent => eml_test_support::driver_independent(stats),
            Compare::EngineIndependent { forks, schedule } => {
                let stats = eml_test_support::engine_independent(stats, forks);
                if schedule {
                    eml_test_support::schedule_independent(stats)
                } else {
                    stats
                }
            }
            Compare::NativeSeeded { forks, driver } => {
                let mut stats = if driver {
                    eml_test_support::driver_independent(stats)
                } else {
                    let stats = eml_test_support::engine_independent(stats, forks);
                    eml_test_support::schedule_independent(stats)
                };
                // seedの下では、項の予算が切れて譲ったタスクの再開がタスクの予算を戻すので、`parks`はVMと違いうる
                // (docs/spec/native.mdの「VMとの違い」の2)
                stats.parks = 0;
                stats
            }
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
                preemptions: 1,
                workers: 0,
                placed: 0,
                placed_tasks: 0,
                pinned_tasks: 0,
                placed_jobs: 0,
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
            finished: Some(Finished {
                stats,
                exit: None,
                preemptions: 1,
                workers: 0,
                placed: 0,
                placed_tasks: 0,
                pinned_tasks: 0,
                placed_jobs: 0,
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

/// 速いモードも同じ誤りを報告するか。漏れ、内部の誤り、ヒープの誤りは検査モードだけが見つける。これらは VM 自身の
/// 誤りを意味するので、速いモードで流すとメモリを壊すことがある。
fn fast_mode_reports(error: &RuntimeError) -> bool {
    !matches!(
        error,
        RuntimeError::Leak(_)
            | RuntimeError::Fault {
                fault: RunFault::Internal(_) | RunFault::Extern(Fault::Heap(_)),
                ..
            }
    )
}

/// `run/`の分類の名前を並べ、分類ごとにVMで流すテスト (`ui::run::<分類>`)、ネイティブで流すテスト
/// (`ui::run_native::<分類>`)、検査モードのネイティブで流すテスト (`ui::run_native_checked::<分類>`) を作る。
/// どのテストも時間の条件を守るようにするためである (docs/implementation/testing.mdの「性能のテスト」)。
/// 分類が`async`のようにRustのキーワードなら、`r#`を付けて書く。
macro_rules! run_categories {
    ($($category:ident)*) => {
        const RUN_CATEGORIES: &[&str] = &[$(stringify!($category)),*];

        mod run {
            $(#[test]
            fn $category() {
                super::run_category(stringify!($category));
            })*
        }

        mod run_native {
            $(#[test]
            fn $category() {
                super::run_native_category(stringify!($category));
            })*
        }

        mod run_native_checked {
            $(#[test]
            fn $category() {
                super::run_native_checked_category(stringify!($category));
            })*
        }
    };
}

run_categories! {
    arrays r#async basics bits borrow byte bytes chars classes data effects ffi files float functions gui http io
    kinds linearity lists modules panic par records reuse runtime scripts std strings tls unboxed unwind var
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

/// `run/`の1つのファイルを流す。
fn run_file(path: &Path, marks: &Marks) {
    let Entry::Test(suffix) = classify(path, "run") else {
        return;
    };
    let extra = extra_runs(&suffix, marks);
    let (program, root, diagnostics) = compile(path, &suffix);
    let ran = execute_in(
        &program,
        path,
        &root,
        marks,
        true,
        Sched::Sequential,
        1,
        Engine::Vm,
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
    if extra.seeds {
        assert_seeds_agree(&suffix, &program, path, &root, marks, &ran);
    }
    if extra.workers {
        assert_workers_agree(&suffix, &program, path, &root, marks, &ran);
    }
}

#[test]
fn run_fail() {
    for_each_file(&ui_root().join("run-fail"), "em", true, run_fail_file);
}

/// `run-fail/` の1つのファイルを流す。worker の印の分類は、プログラムを流す前に確かめる。VM の誤りで終わるファイルは
/// 速いモードからあとの run を流さないので、そこで確かめると、ほかの分類の印が黙って通ってしまう。
fn run_fail_file(path: &Path, marks: &Marks) {
    let Entry::Test(suffix) = classify(path, "run-fail") else {
        return;
    };
    let extra = extra_runs(&suffix, marks);
    let (program, root, diagnostics) = compile(path, &suffix);
    let ran = execute_in(
        &program,
        path,
        &root,
        marks,
        true,
        Sched::Sequential,
        1,
        Engine::Vm,
    );
    let Err(error) = &ran.result else {
        panic!("expected a runtime error");
    };
    let (stdout, stderr, written) = (&ran.stdout, &ran.stderr, &ran.written);
    // insta は名前のないスナップショットを囲む関数の名前で呼ぶので、テストの名前 `run_fail` を書く
    snapshot_settings(path, &suffix).bind(|| {
        insta::assert_snapshot!(
            "run_fail",
            format!(
                "--- stdout ---\n{stdout}--- stderr ---\n{diagnostics}{stderr}--- runtime error ---\n{error}\n{written}"
            )
        );
    });
    // VM の誤りの文言は worker ID を含みうる。ID はスケジュールで変わるので、seed の run とも比べない
    if fast_mode_reports(error) {
        assert_fast_mode_agrees(&suffix, &program, path, &root, marks, &ran);
        if extra.seeds {
            assert_seeds_agree(&suffix, &program, path, &root, marks, &ran);
        }
        if extra.workers {
            assert_workers_agree(&suffix, &program, path, &root, marks, &ran);
        }
    }
}

/// `run/`と`run-fail/`のエントリを、ネイティブのコードが受け入れるか、印で外すかで数える。数えるのはOSによらないので、
/// `windows: skip`のファイルも数える。`run_fail_native`は、受け入れたファイルのうち、VMの検査モードの実行が
/// 検査モードだけが見つける誤りで終わったものを`checked only`に数える。`run_native_counts`は、ネイティブのコードが下ろす行のうち、
/// 受け入れたどのファイルも持たないものを`unlowered`に挙げる (docs/implementation/testing.mdの「ネイティブで流す」)。
#[derive(Debug, Default)]
struct NativeTally {
    accepted: usize,
    checked_only: usize,
    skipped: usize,
    /// 受け入れたファイルが持つstdの行の和。
    rows: HashSet<Extern>,
}

impl NativeTally {
    fn render(&self, run_fail: bool) -> String {
        let mut text = format!("accepted {}\n", self.accepted);
        if run_fail {
            text += &format!("checked only {}\n", self.checked_only);
        }
        text += &format!("skipped {}\n", self.skipped);
        if !run_fail {
            // ネイティブのコードが下ろすのに、受け入れたどの`run/`のファイルも持たない行
            let unlowered: Vec<Extern> = Extern::ALL
                .iter()
                .copied()
                .filter(|&row| lowering(row).is_some() && !self.rows.contains(&row))
                .collect();
            text += &format!("unlowered {}\n", unlowered.len());
            for row in unlowered {
                text += &format!("  {row:?}\n");
            }
        }
        text
    }
}

/// `program`の`let`が呼ぶstdの行。
fn std_rows(program: &eml_lir::Program) -> impl Iterator<Item = Extern> + '_ {
    program
        .functions
        .iter()
        .flat_map(|function| &function.blocks)
        .flat_map(|block| &block.stmts)
        .filter_map(|stmt| match stmt {
            Stmt::Let {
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

/// ネイティブのテストが受け入れたファイル。パス、先頭の印、分類のパス、プログラム、入力のファイルを置くディレクトリである。
struct NativeFile<'a> {
    path: &'a Path,
    marks: &'a Marks,
    suffix: String,
    program: eml_lir::Trusted,
    root: PathBuf,
}

/// 「ネイティブで流す」の手順1から3で、ネイティブのコードがどのファイルを流すかを決める唯一の所である。`native: skip`の
/// 印のファイルを除き、受け入れた`run-fail`のファイルがWindowsの印を持たないことを求める。`top`の下の`dir`にある
/// ファイルのうち、このOSで流せる受け入れた各ファイルで`body`を呼び、印で外したファイルも含めて数えた結果を返す
/// (docs/implementation/testing.mdの「ネイティブで流す」)。
fn for_each_native_file(top: &str, dir: &Path, body: impl Fn(&NativeFile) + Sync) -> NativeTally {
    let run_fail = top == "run-fail";
    let marked = marked_files(&ui_root().join(top), dir, "em", true);
    let tally = Mutex::new(NativeTally::default());
    run_marked(&marked, |path, marks| {
        let Entry::Test(suffix) = classify(path, top) else {
            return;
        };
        // ネイティブのコードが流さないファイルは、native-statsの印を持てない。そこでも印が理由より長く残らないためである
        let not_run = || {
            assert!(
                !marks.native_stats_skip,
                "{suffix}: the native-stats mark needs a file native code runs"
            );
        };
        assert_native_stats_mark_checks(&suffix, marks);
        if marks.native_skip {
            not_run();
            tally.lock().unwrap().skipped += 1;
            return;
        }
        let (program, root, _) = compile(path, &suffix);
        // `checked only`の数は流して決まるので、Windowsで流せない`run-fail/`のファイルを受け入れると、スナップショットが
        // OSで変わる。`run/`のファイルは流さなくても数えられる
        assert!(
            !(run_fail && marks.windows_skip),
            "{suffix}: an accepted file has a windows mark, so the native counts would differ by OS"
        );
        {
            let mut tally = tally.lock().unwrap();
            tally.accepted += 1;
            tally.rows.extend(std_rows(&program));
        }
        if cfg!(windows) && marks.windows_skip {
            return;
        }
        body(&NativeFile {
            path,
            marks,
            suffix,
            program,
            root,
        });
    });
    tally.into_inner().unwrap()
}

/// `ui::run_native::<分類>`と`run_fail_native`の本体。受け入れるファイルは`for_each_native_file`が決める。受け入れた各ファイルを
/// VMの速いモードとネイティブで流し、2つの実行が同じになることを確かめる。`run-fail`のファイルは、先にVMの検査モードで
/// 流す。その実行が検査モードだけが見つける誤りを報告したら、VM自身の誤りなので、ネイティブでは流さない
/// (docs/implementation/testing.mdの「ネイティブで流す」)。
fn native_entries(top: &str, dir: &Path) -> NativeTally {
    let run_fail = top == "run-fail";
    let checked_only = AtomicUsize::new(0);
    let mut tally = for_each_native_file(top, dir, |file| {
        let run = |debug_heap, sched, engine| {
            execute_in(
                &file.program,
                file.path,
                &file.root,
                file.marks,
                debug_heap,
                sched,
                1,
                engine,
            )
        };
        if run_fail {
            let checked = run(true, Sched::Sequential, Engine::Vm);
            let Err(error) = &checked.result else {
                panic!("expected a runtime error");
            };
            if !fast_mode_reports(error) {
                checked_only.fetch_add(1, Ordering::Relaxed);
                return;
            }
        }
        let fast = run(false, Sched::Normal, Engine::Vm);
        let native = run(false, Sched::Normal, Engine::Native);
        assert_native_agrees(
            &file.suffix,
            "native code",
            &native,
            &fast,
            Compare::Nothing,
        );
    });
    tally.checked_only = checked_only.into_inner();
    tally
}

/// 数をスナップショットの`name`と比べる。
fn assert_native_counts(name: &str, tally: &NativeTally, run_fail: bool) {
    // 一部のファイルだけを流したときの数は、スナップショットの数と合わない
    if std::env::var_os("EML_UI_FILTER").is_none() {
        insta::assert_snapshot!(name, tally.render(run_fail));
    }
}

/// `ui::run_native_checked::<分類>`と`run_fail_native_checked`の本体 (手順6)。受け入れた各ファイルを、もう1回、VMとネイティブの
/// 検査モードで、1つのworkerと`Sched::Sequential`で流す (docs/implementation/testing.mdの「ネイティブで流す」)。
fn native_checked_entries(top: &str, dir: &Path) {
    let run_fail = top == "run-fail";
    for_each_native_file(top, dir, |file| {
        assert_checked_native_agrees(file, run_fail, Sched::Sequential, 1);
    });
}

/// `file`をVMとネイティブの検査モードで`sched`と`workers`で流し、2つの実行の標準出力、標準エラー、書いたファイル、結果、
/// `peak_stack`のほかのどの数も同じことを確かめる。`run-fail`のファイルはVMで失敗しなければならない。検査モードの
/// ネイティブのコードは監査するので、VMの実行が検査モードだけが見つける誤りで終わるファイルも比べる。
/// `native-stats: skip`の印のファイルは数を除いて比べ、1つのworkerの逐次のrunでは、その数は違わなければならない。
/// だから印は理由より長く残らない。workerの数とseedを変えたrun (手順7) で比べる数は`extra_native_compare`が決める
/// (docs/implementation/testing.mdの「ネイティブで流す」)。
fn assert_checked_native_agrees(file: &NativeFile, run_fail: bool, sched: Sched, workers: usize) {
    let run = |engine| {
        execute_in(
            &file.program,
            file.path,
            &file.root,
            file.marks,
            true,
            sched,
            workers,
            engine,
        )
    };
    let vm = run(Engine::Vm);
    if run_fail && vm.result.is_ok() {
        panic!("expected a runtime error");
    }
    let native = run(Engine::Native);
    let suffix = &file.suffix;
    let forks = file.program.forks();
    let compare = checked_native_compare(file.marks, forks, &native, &vm);
    let sequential = workers == 1 && sched == Sched::Sequential;
    if sequential {
        assert_native_agrees(suffix, "checked native code", &native, &vm, compare);
    } else {
        let compare = extra_native_compare(suffix, compare, sched, workers, &native, &vm);
        let label = extra_native_label(file, "checked", sched, workers);
        assert_native_agrees(suffix, &label, &native, &vm, compare);
        assert_native_workers(suffix, &native, workers);
    }
    if !(file.marks.native_stats_skip && sequential) {
        return;
    }
    let counters = |ran: &Ran| {
        let finished = ran
            .finished
            .unwrap_or_else(|| panic!("{suffix}: a file with the native-stats mark must finish"));
        eml_test_support::engine_independent(finished.stats, forks)
    };
    assert_ne!(
        counters(&native),
        counters(&vm),
        "{suffix}: the native-stats mark is stale"
    );
}

/// 手順6で、印`marks`のファイルのVMとネイティブの検査モードのrun (`native`と`vm`) を比べる`RunStats`の欄。`forks`は
/// プログラムが`par`を持つかである。本物の時計のrunの数は、OSがpipeのデータを読みに分ける分け方に従うので、同じ
/// 実行系の2つのrunでも違う。そのため比べない。`native-stats: skip`の印のファイルも比べない。2つのrunが`exit`で
/// 終わり、どちらかが固定したタスクを始めていれば、それも比べない。メインのworkerは呼ぶスレッドでworker 0のスレッドと
/// 並んで動くので、workerが1つでも、`exit`がほかのタスクを捨てる位置は本当のタイミングで決まる
/// (docs/implementation/testing.mdの「ネイティブで流す」)。
fn checked_native_compare(marks: &Marks, forks: bool, native: &Ran, vm: &Ran) -> Compare {
    let runs = [native, vm];
    let pinned_exit = runs.iter().all(|ran| matches!(ran.result, Ok(Some(_))))
        && runs.iter().any(|ran| {
            ran.finished
                .as_ref()
                .is_some_and(|finished| finished.pinned_tasks > 0)
        });
    if marks.real_clock || marks.native_stats_skip || pinned_exit {
        Compare::Nothing
    } else {
        Compare::EngineIndependent {
            forks,
            schedule: false,
        }
    }
}

/// 本物の時計のファイルの数は比べないので、そのファイルは`native-stats: skip`の印を持てない。持てば、印が古く
/// なっても見つからない (docs/implementation/testing.mdの「ネイティブで流す」)。
fn assert_native_stats_mark_checks(suffix: &str, marks: &Marks) {
    assert!(
        !(marks.real_clock && marks.native_stats_skip),
        "{suffix}: a clock: real file's counts are not compared"
    );
}

fn run_native_category(test: &str) {
    native_entries("run", &category_dir(test));
}

/// `run/`のファイルは分類ごとのテストが流すので、`run/`全体の数は、流さずに数えるこのテストが比べる。
#[test]
fn run_native_counts() {
    let tally = for_each_native_file("run", &ui_root().join("run"), |_| {});
    assert_native_counts("run_native", &tally, false);
}

#[test]
fn run_fail_native() {
    let tally = native_entries("run-fail", &ui_root().join("run-fail"));
    assert_native_counts("run_fail_native", &tally, true);
}

fn run_native_checked_category(test: &str) {
    native_checked_entries("run", &category_dir(test));
}

#[test]
fn run_fail_native_checked() {
    native_checked_entries("run-fail", &ui_root().join("run-fail"));
}

/// 手順7で、VMとネイティブの検査モードのrunを比べる`RunStats`の欄。`compare`は手順6の規則が選んだ欄で、手順6が
/// 数を比べないrunは、ここでも比べない。`async/`のファイルは、2つ以上のworkerのrunと、`exit`で終わったseedのrunでは
/// 数を比べない。タスクを置くworkerと、`exit`がほかのタスクを捨てる位置がスケジュールで決まるためである。そのほかの
/// runでは、VMのseedとworkerのrunと同じ規則 (`compares_stats`) で欄を選ぶ。forkするrunも、1つのworkerのrunと同じ欄を
/// 比べる。seedのrunは`parks`を比べない (docs/spec/native.mdの「VMとの違い」の2、docs/implementation/testing.mdの
/// 「ネイティブで流す」)。
fn extra_native_compare(
    suffix: &str,
    compare: Compare,
    sched: Sched,
    workers: usize,
    native: &Ran,
    vm: &Ran,
) -> Compare {
    let Compare::EngineIndependent { forks, .. } = compare else {
        return compare;
    };
    if suffix.starts_with("async/") && (workers > 1 || matches!(vm.result, Ok(Some(_)))) {
        return Compare::Nothing;
    }
    let seeded = matches!(sched, Sched::Seeded(_));
    match compares_stats(vm, native) {
        Compare::ScheduleIndependent if seeded => Compare::NativeSeeded {
            forks,
            driver: false,
        },
        Compare::DriverIndependent if seeded => Compare::NativeSeeded {
            forks,
            driver: true,
        },
        Compare::ScheduleIndependent => Compare::EngineIndependent {
            forks,
            schedule: true,
        },
        other => other,
    }
}

/// 手順7のrunの名前。食い違ったときの文言に入れ、そのrunを流し直すテストを添える。
fn extra_native_label(file: &NativeFile, mode: &str, sched: Sched, workers: usize) -> String {
    let kind = if matches!(sched, Sched::Seeded(_)) {
        "seeds"
    } else {
        "workers"
    };
    let test = if file.path.starts_with(ui_root().join("run-fail")) {
        format!("run_fail_native_{kind}")
    } else {
        let category = RUN_CATEGORIES
            .iter()
            .find(|test| file.path.starts_with(category_dir(test)))
            .expect("a file under run/ is in a listed category");
        let checked = if mode == "checked" { "_checked" } else { "" };
        format!("run_native_{kind}{checked}::{category}")
    };
    format!(
        "{mode} native code at {workers} workers under `Sched::{sched:?}`; rerun with `EML_UI_FILTER=<file> cargo nextest run -p eml_cli --test integration -E 'test(=ui::{test})'`"
    )
}

/// 通ったネイティブのrunは、worker 1..N-1のスレッドを始めている。始めなければ、1つのworkerで流しただけになる。
fn assert_native_workers(suffix: &str, native: &Ran, workers: usize) {
    if let Some(finished) = native.finished {
        assert_eq!(
            finished.workers,
            workers - 1,
            "{suffix}: native code started another number of workers"
        );
    }
}

/// `par/`と`async/`のファイルをネイティブで流すworkerの数と方針。VMのworkerのrunと同じ表`WORKER_RUNS`で、印は
/// `extra_runs`が読む (「seed で流す」)。
fn native_worker_runs(suffix: &str, marks: &Marks) -> Vec<(usize, Sched)> {
    if extra_runs(suffix, marks).workers {
        worker_runs(suffix).to_vec()
    } else {
        Vec::new()
    }
}

/// `async/`のファイルをネイティブで流すseed。`par/`は流さない。seedが変えるのは準備のできた列の順と項の予算だけで
/// (docs/spec/native.mdの「VMとの違い」の2)、`par/`のプログラムは準備のできた列にタスクを置かず、予算を使う行も
/// 呼ばない。
fn native_seed_runs(suffix: &str, marks: &Marks) -> Vec<(usize, Sched)> {
    if extra_runs(suffix, marks).seeds && suffix.starts_with("async/") {
        SEEDS.iter().map(|&seed| (1, Sched::Seeded(seed))).collect()
    } else {
        Vec::new()
    }
}

/// 手順7の本体。`top`の下の`dir`の受け入れた各ファイルを、`runs`が返すworkerの数と方針で、`modes`の各モードで流す。
/// 検査モードのrunは同じworkerの数と方針のVMの検査モードのrunと比べ (`assert_checked_native_agrees`)、速いモードの
/// runは手順5と同じくVMの速いモードの1つのworkerのrunと比べる。`run-fail/`のファイルは、VMの逐次の検査モードのrunが
/// `fast_mode_reports`を満たさない誤りで終われば流さない。VMのseedとworkerのrunと同じく、誤りの文言がworker IDを
/// 含みうるためである (docs/implementation/testing.mdの「ネイティブで流す」)。
fn native_extra_entries(
    top: &str,
    dir: &Path,
    modes: &[bool],
    runs: fn(&str, &Marks) -> Vec<(usize, Sched)>,
) {
    let run_fail = top == "run-fail";
    for_each_native_file(top, dir, |file| {
        let runs = runs(&file.suffix, file.marks);
        if runs.is_empty() {
            return;
        }
        let run = |debug_heap, sched, workers, engine| {
            execute_in(
                &file.program,
                file.path,
                &file.root,
                file.marks,
                debug_heap,
                sched,
                workers,
                engine,
            )
        };
        if run_fail {
            let checked = run(true, Sched::Sequential, 1, Engine::Vm);
            let Err(error) = &checked.result else {
                panic!("expected a runtime error");
            };
            if !fast_mode_reports(error) {
                return;
            }
        }
        for &checked in modes {
            if checked {
                for &(workers, sched) in &runs {
                    assert_checked_native_agrees(file, run_fail, sched, workers);
                }
                continue;
            }
            let fast = run(false, Sched::Normal, 1, Engine::Vm);
            for &(workers, sched) in &runs {
                let native = run(false, sched, workers, Engine::Native);
                let label = extra_native_label(file, "fast", sched, workers);
                assert_native_agrees(&file.suffix, &label, &native, &fast, Compare::Nothing);
                assert_native_workers(&file.suffix, &native, workers);
            }
        }
    });
}

/// 手順7の`run/`の分類ごとのテスト。どれも1秒の条件を守るように、workerのrunとseedのrunを分け、モードでも分ける
/// (docs/implementation/testing.mdの「性能のテスト」)。
macro_rules! extra_native_categories {
    ($($test:ident: $runs:ident, $checked:literal, [$($category:ident)*];)*) => {
        $(mod $test {
            $(#[test]
            fn $category() {
                super::native_extra_entries(
                    "run",
                    &super::category_dir(stringify!($category)),
                    &[$checked],
                    super::$runs,
                );
            })*
        })*
    };
}

extra_native_categories! {
    run_native_workers: native_worker_runs, false, [par r#async];
    run_native_workers_checked: native_worker_runs, true, [par r#async];
    run_native_seeds: native_seed_runs, false, [r#async];
    run_native_seeds_checked: native_seed_runs, true, [r#async];
}

#[test]
fn run_fail_native_workers() {
    for category in ["par", "async"] {
        let dir = ui_root().join("run-fail").join(category);
        native_extra_entries("run-fail", &dir, &[true, false], native_worker_runs);
    }
}

#[test]
fn run_fail_native_seeds() {
    native_extra_entries(
        "run-fail",
        &ui_root().join("run-fail/async"),
        &[true, false],
        native_seed_runs,
    );
}

/// ネイティブのコードで`-- max-depth:`の印のファイルを流すときの、workerのスタックのバイト数。
const DEPTH_STACK: usize = 8 << 20;

/// `-- max-depth:`の印のファイルは、どれも印`native: skip`を持ち、手順1で外れる。このテストはそれらをネイティブの
/// 速いモードで、workerのスタックを`DEPTH_STACK`にして流し、VMの速いモードのrunと比べる。深さの上限はVMでは語の数、
/// ネイティブではworkerのスタックで、上限に当たったときの出力と終わり方は同じである (docs/spec/native.mdの
/// 「VMとの違い」の1、docs/implementation/testing.mdの「ネイティブで流す」)。
#[test]
fn limit_depth_native() {
    let ran = AtomicUsize::new(0);
    for top in ["run", "run-fail"] {
        let root = ui_root().join(top);
        let marked: Vec<(PathBuf, Marks)> = marked_files(&root, &root, "em", true)
            .into_iter()
            .filter(|(_, marks)| marks.max_depth.is_some())
            .collect();
        run_marked(&marked, |path, marks| {
            let Entry::Test(suffix) = classify(path, top) else {
                return;
            };
            assert!(
                marks.native_skip,
                "{suffix}: a file with the max-depth mark has the native mark"
            );
            let (program, root, _) = compile(path, &suffix);
            let run = |debug_heap, sched, engine| {
                execute_in(&program, path, &root, marks, debug_heap, sched, 1, engine)
            };
            if top == "run-fail" {
                let checked = run(true, Sched::Sequential, Engine::Vm);
                let Err(error) = &checked.result else {
                    panic!("expected a runtime error");
                };
                assert!(fast_mode_reports(error), "{suffix}: {error}");
            }
            let fast = run(false, Sched::Normal, Engine::Vm);
            let native = run(false, Sched::Normal, Engine::Native);
            assert_native_agrees(
                &suffix,
                "native code on a worker stack of 8 MiB",
                &native,
                &fast,
                Compare::Nothing,
            );
            ran.fetch_add(1, Ordering::Relaxed);
        });
    }
    if std::env::var_os("EML_UI_FILTER").is_none() {
        assert!(ran.into_inner() > 0, "no file has the max-depth mark");
    }
}

/// seedの方針は、準備のできた2つのタスクの順を入れ替えうる。入れ替えたrunは`Finished.reorders`に数える。逐次の
/// runは入れ替えず、数えない (docs/spec/scheduler.mdの「workerのループ」)。
#[test]
fn a_seed_reorders_two_ready_tasks() {
    let source = "import Async (Async)\n\nmain : Unit -> <IO, Panic, Async> Unit\nmain () =\n  let a = Async.start (fn () -> println \"a\")\n  let b = Async.start (fn () -> println \"b\")\n  Async.await a\n  Async.await b\n";
    let session = Session::load(
        "run/async/two_ready.em",
        source,
        &eml_cli::MemorySource(&[]),
    );
    let program = session.compile().program.expect("the program compiles");
    let root = ui_root().join("run/async");
    let path = root.join("two_ready.em");
    let run = |sched| {
        let ran = execute_in(
            &program,
            &path,
            &root,
            &Marks::default(),
            true,
            sched,
            1,
            Engine::Native,
        );
        let finished = ran.finished.expect("the run finishes");
        (ran.stdout, finished.reorders)
    };
    assert_eq!(run(Sched::Sequential), ("a\nb\n".to_string(), 0));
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
fn seeded_runs_cover_par_and_async() {
    assert!(seeded("par/x.em"));
    assert!(seeded("par/dir"));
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
        [(2, Sched::Sequential), (8, Sched::Sequential)]
    );
    assert_eq!(
        worker_runs("async/x.em"),
        [(2, Sched::Sequential), (8, Sched::Sequential)]
    );
    assert!(worker_runs("io/x.em").is_empty());
}

/// ネイティブのworkerのrunは`par/`と`async/`のVMと同じ表で、seedのrunは`async/`だけである。印でVMと同じく外れる。
#[test]
fn native_extra_runs_cover_par_and_async() {
    let none = Marks::default();
    let skip = Marks {
        workers_skip: true,
        ..Marks::default()
    };
    let real = Marks {
        real_clock: true,
        ..Marks::default()
    };
    let workers = [(2, Sched::Sequential), (8, Sched::Sequential)];
    let seeds = [(1, Sched::Seeded(1)), (1, Sched::Seeded(2026))];
    assert_eq!(native_worker_runs("par/x.em", &none), workers);
    assert_eq!(native_worker_runs("async/x.em", &none), workers);
    assert!(native_worker_runs("async/x.em", &skip).is_empty());
    assert!(native_worker_runs("async/x.em", &real).is_empty());
    assert!(native_worker_runs("io/x.em", &none).is_empty());
    assert_eq!(native_seed_runs("async/x.em", &none), seeds);
    assert_eq!(native_seed_runs("async/x.em", &skip), seeds);
    assert!(native_seed_runs("async/x.em", &real).is_empty());
    assert!(native_seed_runs("par/x.em", &none).is_empty());
    assert!(native_seed_runs("io/x.em", &none).is_empty());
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
        "eml_fixture_handle_new",
        "eml_fixture_frees",
        "eml_fixture_gate_open",
        "eml_fixture_gate_wait",
    ];
    const SECOND_ARGUMENT: [&str; 1] = ["eml_fixture_handle_wait"];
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
            max_depth: None,
            max_bytes: None,
            gui_stub: false,
            native_skip: false,
            native_stats_skip: false,
        })
    );
}

/// `Async.scope`だけのプログラムはタスクを置かず、ハーネスが落とす。
#[test]
#[should_panic(expected = "placed no task on another worker")]
fn an_async_file_that_places_no_task_fails() {
    let source = "import Async\n\nmain : Unit -> <IO, Panic, Async.Async> Unit\nmain () = println (show (Async.scope (fn _ -> 1)))\n";
    let session = Session::load("run/async/short.em", source, &eml_cli::MemorySource(&[]));
    let program = session.compile().program.expect("the program compiles");
    let root = ui_root().join("run/async");
    let path = root.join("short.em");
    let checked = execute_in(
        &program,
        &path,
        &root,
        &Marks::default(),
        true,
        Sched::Sequential,
        1,
        Engine::Vm,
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
#[should_panic(expected = "seed 7 in checked mode on the virtual driver")]
fn a_seeded_mismatch_names_the_seed() {
    let ran = |stdout: &str| Ran {
        stdout: stdout.to_string(),
        stderr: String::new(),
        written: String::new(),
        result: Ok(None),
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

/// 横取りされない`par/`のファイルは、ハーネスが落とす。
#[test]
#[should_panic(expected = "never preempted under seed ")]
fn a_par_file_that_is_never_preempted_fails() {
    let source = "main : Unit -> <IO, Panic> Unit\nmain () = println (show (1 + 2))\n";
    let session = Session::load("run/par/short.em", source, &eml_cli::MemorySource(&[]));
    let program = session.compile().program.expect("the program compiles");
    let root = ui_root().join("run/par");
    let path = root.join("short.em");
    let checked = execute_in(
        &program,
        &path,
        &root,
        &Marks::default(),
        true,
        Sched::Sequential,
        1,
        Engine::Vm,
    );
    assert_seeds_agree(
        "par/short.em",
        &program,
        &path,
        &root,
        &Marks::default(),
        &checked,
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
    let session = Session::load("run/basics/hello.em", "", &eml_cli::MemorySource(&[]));
    assert!(session.module_names().count() > session.user_module_names().count());
    assert_single_file(&session, "basics/hello.em");
}

#[test]
#[should_panic(expected = "basics/imports.em imports Util")]
fn a_single_file_test_that_imports_a_module_fails() {
    let source = eml_cli::MemorySource(&[("Util.em", "")]);
    let session = Session::load("run/basics/imports.em", "import Util\n", &source);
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
            max_depth: None,
            max_bytes: None,
            gui_stub: false,
            native_skip: false,
            native_stats_skip: false,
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
fn the_max_depth_mark_sets_the_limit() {
    let marks = leading_marks("-- max-depth: 4096\nmain () = ()\n", "--").unwrap();
    assert_eq!(marks.max_depth, Some(4096));
    assert_eq!(
        leading_marks("main () = ()\n", "--").unwrap().max_depth,
        None
    );
    let mixed = leading_marks(
        "#!/usr/bin/env eml\n-- signal: interrupt at 5\n-- max-depth: 8192\n-- windows: skip (x)\n",
        "--",
    )
    .unwrap();
    assert_eq!((mixed.max_depth, mixed.windows_skip), (Some(8192), true));

    let program = {
        let source = "main : Unit -> <IO, Panic> Unit\nmain () = println (show (deep 100000))\n\ndeep : Int -> <Panic> Int\ndeep n = if n == 0 then 0 else 1 + deep (n - 1)\n";
        let session = Session::load("run/basics/deep.em", source, &eml_cli::MemorySource(&[]));
        session.compile().program.expect("the program compiles")
    };
    let root = ui_root().join("run/basics");
    let path = root.join("deep.em");
    let limited = Marks {
        max_depth: Some(1024),
        ..Marks::default()
    };
    let ran = execute_in(
        &program,
        &path,
        &root,
        &limited,
        true,
        Sched::Sequential,
        1,
        Engine::Vm,
    );
    assert!(ran.result.is_err(), "the mark did not lower the limit");
    let free = execute_in(
        &program,
        &path,
        &root,
        &Marks::default(),
        true,
        Sched::Sequential,
        1,
        Engine::Vm,
    );
    assert!(free.result.is_ok(), "{:?}", free.result);
}

#[test]
fn a_malformed_max_depth_mark_panics() {
    for wrong in [
        "-- max-depth: 0",
        "-- max-depth: +5",
        "-- max-depth: -5",
        "-- max-depth: 5 ",
        "-- max-depth:5",
        "-- max-depth: ",
        "-- max-depth: 4k",
    ] {
        let message = leading_marks(wrong, "--").expect_err(wrong);
        assert_eq!(
            message,
            format!("the max-depth mark is `-- max-depth: <words>`, not `{wrong}`")
        );
    }
}

#[test]
#[should_panic(expected = "x.repl: max-depth marks are not supported here")]
fn a_max_depth_mark_in_a_transcript_panics() {
    marks_of("x.repl", "# max-depth: 4096\n> 1\n", "#", false);
}

#[test]
fn a_repeated_max_depth_or_max_bytes_mark_panics() {
    assert_eq!(
        leading_marks("-- max-depth: 4096\n-- max-depth: 8192\n", "--").unwrap_err(),
        "the max-depth mark is written twice, at `-- max-depth: 8192`"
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
        "#!/usr/bin/env eml\n-- max-depth: 4096\n-- max-bytes: 100\n-- windows: skip (x)\n",
        "--",
    )
    .unwrap();
    assert_eq!(
        (mixed.max_depth, mixed.max_bytes, mixed.windows_skip),
        (Some(4096), Some(100), true)
    );

    // 8 MiB の上限の下で、標準の上限なら通るプログラムを流す
    let program = {
        let source = "main : Unit -> <IO, Panic> Unit\nmain () = println (show (length (build 3000000 [])))\n\nbuild : Int -> List Int -> <Panic> List Int\nbuild n acc = if n == 0 then acc else build (n - 1) (n :: acc)\n\nlength : List Int -> <Panic> Int\nlength xs = count xs 0\n\ncount : List Int -> Int -> <Panic> Int\ncount xs n = match xs with\n  | [] -> n\n  | _ :: rest -> count rest (n + 1)\n";
        let session = Session::load("run/basics/big.em", source, &eml_cli::MemorySource(&[]));
        session.compile().program.expect("the program compiles")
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
        false,
        Sched::Sequential,
        1,
        Engine::Vm,
    );
    assert!(ran.result.is_err(), "the mark did not lower the hard limit");
    let free = execute_in(
        &program,
        &path,
        &root,
        &Marks::default(),
        false,
        Sched::Sequential,
        1,
        Engine::Vm,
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

/// `-- native: skip (<理由>)`は、ネイティブで流さない印である (docs/implementation/testing.mdの「ネイティブで流す」)。
#[test]
fn a_native_mark_is_read() {
    let marks = leading_marks(
        "-- native: skip (the depth limit is the thread's stack)\nmain () = ()\n",
        "--",
    )
    .unwrap();
    assert!(marks.native_skip);
    assert!(!leading_marks("main () = ()\n", "--").unwrap().native_skip);
    let mixed = leading_marks(
        "-- windows: skip (x)\n-- native: skip (y)\n-- max-depth: 100\n",
        "--",
    )
    .unwrap();
    assert!(mixed.native_skip && mixed.windows_skip && mixed.max_depth == Some(100));
    for wrong in [
        "-- native: skip",
        "-- native: skip ()",
        "-- native: run (x)",
        "-- native:skip (x)",
    ] {
        assert_eq!(
            leading_marks(wrong, "--"),
            Err(format!(
                "the native mark is `-- native: skip (<reason>)`, not `{wrong}`"
            )),
            "{wrong}"
        );
    }
}

#[test]
#[should_panic(expected = "x.repl: native marks are not supported here")]
fn a_native_mark_outside_a_run_entry_panics() {
    marks_of("x.repl", "# native: skip (x)\n> 1\n", "#", false);
}

/// 数`stats`で終わったrun。
fn finished_with(stats: RunStats) -> Ran {
    Ran {
        stdout: String::new(),
        stderr: String::new(),
        written: String::new(),
        result: Ok(None),
        finished: Some(Finished {
            stats,
            exit: None,
            preemptions: 0,
            workers: 0,
            placed: 0,
            placed_tasks: 0,
            pinned_tasks: 0,
            placed_jobs: 0,
            holds_raised: 0,
            holds_lowered: 0,
            claims: 0,
            join_waits: 0,
            reorders: 0,
        }),
    }
}

/// 2つの実行系の検査モードのrunで違う数は、失敗である。
#[test]
#[should_panic(expected = "x.em: checked native code did other work")]
fn a_stats_difference_between_the_engines_fails() {
    let native = finished_with(RunStats {
        boxes: 3,
        ..RunStats::default()
    });
    let vm = finished_with(RunStats {
        boxes: 4,
        ..RunStats::default()
    });
    assert_agrees(
        "x.em",
        "checked native code",
        &native,
        &vm,
        Compare::EngineIndependent {
            forks: false,
            schedule: false,
        },
    );
}

/// 手順7は、VMのseedとworkerのrunと同じ規則で比べる欄を選ぶ。2つ以上のworkerでforkするrunも、共有の印と
/// reuseを含めて比べる。seedのrunだけは`parks`を比べない (docs/implementation/testing.mdの「ネイティブで流す」)。
#[test]
fn extra_native_runs_compare_what_the_vms_runs_compare() {
    let ran = |stats: RunStats| finished_with(stats);
    let quiet = ran(RunStats::default());
    let mut exited = ran(RunStats::default());
    exited.result = Ok(Some(3));
    let channels = ran(RunStats {
        channel_ops: 2,
        ..RunStats::default()
    });
    let driver = ran(RunStats {
        completions: 2,
        ..RunStats::default()
    });
    let cancelled = ran(RunStats {
        cancels: 1,
        ..RunStats::default()
    });
    let step6 = Compare::EngineIndependent {
        forks: true,
        schedule: false,
    };
    let seed = Sched::Seeded(1);
    let extra = |suffix, sched, workers, native: &Ran, vm: &Ran| {
        extra_native_compare(suffix, step6, sched, workers, native, vm)
    };
    let workers = Compare::EngineIndependent {
        forks: true,
        schedule: true,
    };
    assert_eq!(
        extra("par/x.em", Sched::Sequential, 2, &quiet, &quiet),
        workers
    );
    assert_eq!(
        extra("par/x.em", Sched::Sequential, 2, &driver, &quiet),
        Compare::DriverIndependent
    );
    assert_eq!(
        extra("async/x.em", Sched::Sequential, 2, &quiet, &quiet),
        Compare::Nothing
    );
    assert_eq!(
        extra("async/x.em", seed, 1, &exited, &exited),
        Compare::Nothing
    );
    assert_eq!(
        extra("async/x.em", seed, 1, &quiet, &quiet),
        Compare::NativeSeeded {
            forks: true,
            driver: false
        }
    );
    assert_eq!(
        extra("async/x.em", seed, 1, &driver, &quiet),
        Compare::NativeSeeded {
            forks: true,
            driver: true
        }
    );
    assert_eq!(
        extra("async/x.em", seed, 1, &channels, &quiet),
        Compare::ChannelIndependent
    );
    assert_eq!(
        extra("async/x.em", seed, 1, &cancelled, &quiet),
        Compare::Nothing
    );
    // 手順6が数を比べないrun (`native-stats: skip`、本物の時計、固定したタスクの`exit`) は、手順7でも比べない
    assert_eq!(
        extra_native_compare(
            "par/x.em",
            Compare::Nothing,
            Sched::Sequential,
            2,
            &quiet,
            &quiet
        ),
        Compare::Nothing
    );
    // 2つ以上のworkerでforkするrunで、共有の印かreuseだけが違えば失敗する
    for differ in [
        RunStats {
            shared_objects: 1,
            ..RunStats::default()
        },
        RunStats {
            reuses: 1,
            ..RunStats::default()
        },
    ] {
        let failed = std::panic::catch_unwind(|| {
            assert_native_agrees("x.em", "native code", &ran(differ), &quiet, workers)
        });
        assert!(failed.is_err(), "{differ:?}");
    }
    // seedのrunでは`parks`だけの違いは通り、ほかの欄の違いは失敗する
    let parked = ran(RunStats {
        parks: 4,
        ..RunStats::default()
    });
    let seeded = Compare::NativeSeeded {
        forks: false,
        driver: false,
    };
    assert_native_agrees("x.em", "native code", &parked, &quiet, seeded);
    let boxed = ran(RunStats {
        boxes: 1,
        ..RunStats::default()
    });
    let failed = std::panic::catch_unwind(|| {
        assert_native_agrees("x.em", "native code", &boxed, &quiet, seeded)
    });
    assert!(failed.is_err());
}

/// 止まりの`fault`で、関数`function`を名指して終わったrun。
fn stopped_in(fault: RunFault, function: &str) -> Ran {
    Ran {
        result: Err(RuntimeError::Fault {
            fault,
            function: function.into(),
            at: None,
        }),
        ..finished_with(RunStats::default())
    }
}

/// ネイティブのコードが`<native code>`を名指す割り込みは、VMが名指す関数によらず、同じ割り込みと合う
/// (docs/spec/native.mdの「VMとの違い」の4)。
#[test]
fn a_native_stop_in_native_code_is_compared_by_its_fault() {
    let interrupted = || RunFault::Stopped(Stop::Interrupted);
    assert_native_agrees(
        "x.em",
        "native code",
        &stopped_in(interrupted(), "<native code>"),
        &stopped_in(interrupted(), "f"),
        Compare::Nothing,
    );
}

/// 誤りの違う止まりは合わない。
#[test]
#[should_panic(expected = "x.em: native code ended otherwise")]
fn a_native_stop_in_native_code_needs_the_same_fault() {
    assert_native_agrees(
        "x.em",
        "native code",
        &stopped_in(RunFault::Stopped(Stop::Interrupted), "<native code>"),
        &stopped_in(RunFault::Stopped(Stop::Terminated), "f"),
        Compare::Nothing,
    );
}

/// ネイティブのコードが関数を名指す止まりは、そのまま比べる。
#[test]
#[should_panic(expected = "x.em: native code ended otherwise")]
fn a_native_stop_naming_a_function_is_compared_exactly() {
    let interrupted = || RunFault::Stopped(Stop::Interrupted);
    assert_native_agrees(
        "x.em",
        "native code",
        &stopped_in(interrupted(), "g"),
        &stopped_in(interrupted(), "f"),
        Compare::Nothing,
    );
}

/// 止まりでない誤りは、`<native code>`を名指してもそのまま比べる。
#[test]
#[should_panic(expected = "x.em: native code ended otherwise")]
fn a_native_fault_in_native_code_is_compared_exactly() {
    let internal = || RunFault::Internal("x");
    assert_native_agrees(
        "x.em",
        "native code",
        &stopped_in(internal(), "<native code>"),
        &stopped_in(internal(), "f"),
        Compare::Nothing,
    );
}

/// 割り込みと終了の求めのほかの止まりは、`<native code>`を名指してもそのまま比べる。緩い比べは2つの止まりだけに当たる。
#[test]
#[should_panic(expected = "x.em: native code ended otherwise")]
fn a_native_memory_limit_in_native_code_is_compared_exactly() {
    let limit = || RunFault::Stopped(Stop::MemoryLimit);
    assert_native_agrees(
        "x.em",
        "native code",
        &stopped_in(limit(), "<native code>"),
        &stopped_in(limit(), "f"),
        Compare::Nothing,
    );
}

/// 本物の時計のファイルは、手順6で数を比べない。ほかのファイルは比べる。
#[test]
fn a_real_clock_file_is_compared_without_stats() {
    let real = Marks {
        real_clock: true,
        ..Default::default()
    };
    let ran = finished_with(RunStats::default());
    assert_eq!(
        checked_native_compare(&real, false, &ran, &ran),
        Compare::Nothing
    );
    assert_eq!(
        checked_native_compare(&Marks::default(), true, &ran, &ran),
        Compare::EngineIndependent {
            forks: true,
            schedule: false,
        }
    );
}

/// `exit`で終わり、固定したタスクを始めたrunは、手順6で数を比べない。`exit`で終わっても固定したタスクのないrunと、
/// 固定したタスクがあっても`exit`で終わらないrunは比べる。
#[test]
fn a_pinned_run_ending_in_exit_is_compared_without_stats() {
    let ran = |exit: bool, pinned: u64| {
        let mut ran = finished_with(RunStats::default());
        if exit {
            ran.result = Ok(Some(4));
        }
        if let Some(finished) = ran.finished.as_mut() {
            finished.pinned_tasks = pinned;
        }
        ran
    };
    let marks = Marks::default();
    let compared = Compare::EngineIndependent {
        forks: false,
        schedule: false,
    };
    assert_eq!(
        checked_native_compare(&marks, false, &ran(true, 1), &ran(true, 0)),
        Compare::Nothing
    );
    assert_eq!(
        checked_native_compare(&marks, false, &ran(true, 0), &ran(true, 2)),
        Compare::Nothing
    );
    assert_eq!(
        checked_native_compare(&marks, false, &ran(true, 0), &ran(true, 0)),
        compared
    );
    assert_eq!(
        checked_native_compare(&marks, false, &ran(false, 1), &ran(false, 1)),
        compared
    );
}

/// 本物の時計のファイルは`native-stats: skip`の印を持てない。
#[test]
#[should_panic(expected = "x.em: a clock: real file's counts are not compared")]
fn a_real_clock_file_cannot_skip_native_stats() {
    let marks = Marks {
        real_clock: true,
        native_stats_skip: true,
        ..Default::default()
    };
    assert_native_stats_mark_checks("x.em", &marks);
}

/// 2つの実行系の検査モードのrunは、`peak_stack`のほかのどの数でも比べる。
#[test]
fn native_stats_are_compared_without_peak_stack() {
    let stats = RunStats {
        evidence_steps: 1,
        yields: 2,
        yield_frames: 3,
        unwound_frames: 4,
        string_bytes_copied: 5,
        rc_increments: 6,
        rc_decrements: 7,
        boxes: 8,
        unboxes: 9,
        allocations: 10,
        reuses: 11,
        peak_objects: 12,
        peak_stack: 13,
        tasks: 14,
        parks: 15,
        dropped_failures: 16,
        cancels: 17,
        timers: 18,
        shared_objects: 19,
        channel_ops: 20,
        channel_waits: 21,
        channels_swept: 22,
        completions: 23,
    };
    let native = finished_with(RunStats {
        peak_stack: 0,
        ..stats
    });
    assert_agrees(
        "x.em",
        "checked native code",
        &native,
        &finished_with(stats),
        Compare::EngineIndependent {
            forks: false,
            schedule: false,
        },
    );
    let kept = Compare::EngineIndependent {
        forks: false,
        schedule: false,
    }
    .kept(stats);
    for ((name, kept), (_, value)) in kept.fields().into_iter().zip(stats.fields()) {
        let expected = if name == "peak_stack" { 0 } else { value };
        assert_eq!(kept, expected, "{name}");
    }
}

/// `par`を持つプログラムのrunでは`peak_objects`を比べず、ほかの欄は比べる。持たないプログラムのrunでは比べる
/// (docs/implementation/testing.mdの「ネイティブで流す」)。
#[test]
fn native_stats_of_a_forking_run_leave_out_peak_objects() {
    let stats = RunStats {
        peak_objects: 7,
        shared_objects: 3,
        ..RunStats::default()
    };
    let kept = |forks| {
        Compare::EngineIndependent {
            forks,
            schedule: false,
        }
        .kept(stats)
    };
    assert_eq!(kept(true).peak_objects, 0);
    assert_eq!(kept(true).shared_objects, 3);
    assert_eq!(kept(false).peak_objects, 7);
}

/// `-- native-stats: skip (<理由>)`は、2つの実行系を検査モードで比べるとき、ファイルの数を比べない印である。理由が要り、
/// `run`と`run-fail`のエントリのほかでは断る (docs/implementation/testing.mdの「ネイティブで流す」)。
#[test]
fn a_native_stats_mark_is_read() {
    let marks = leading_marks(
        "-- native-stats: skip (an over-application)\n-- windows: skip (x)\nmain () = ()\n",
        "--",
    )
    .unwrap();
    assert!(marks.native_stats_skip && marks.windows_skip && !marks.native_skip);
    assert!(
        !leading_marks("-- native: skip (x)\n", "--")
            .unwrap()
            .native_stats_skip
    );
    for wrong in [
        "-- native-stats: skip",
        "-- native-stats: skip ()",
        "-- native-stats: run (x)",
        "-- native-stats:skip (x)",
    ] {
        assert_eq!(
            leading_marks(wrong, "--"),
            Err(format!(
                "the native-stats mark is `-- native-stats: skip (<reason>)`, not `{wrong}`"
            )),
            "{wrong}"
        );
    }
    let refused = std::panic::catch_unwind(|| {
        marks_of("x.repl", "# native-stats: skip (x)\n> 1\n", "#", false)
    })
    .expect_err("a transcript has no native-stats mark");
    assert_eq!(
        refused.downcast_ref::<String>().map(String::as_str),
        Some("x.repl: native-stats marks are not supported here")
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

    /// `run/par/`の各ファイルを、ネイティブのコードで2つと8つのworkerで繰り返し流す。検査モードのrunは終わりの検査で、
    /// 速いモードのrunはcensusで終わる。どちらも同じモードのVMのrunと、出力、標準エラー、書いたファイル、終わり方で
    /// 比べる。検査モードのrunは、「ネイティブで流す」の手順7と同じ`RunStats`の欄も比べる。`-- workers: skip`の印の
    /// ファイルは流さない (docs/implementation/testing.mdの「seedで流す」)。
    #[test]
    #[ignore = "a stress run of par/ at many workers; CI runs it in release (docs/implementation/testing.md の「CI」)"]
    fn par_at_eight_workers_checked() {
        let dir = category_dir("par");
        // ファイルが1つも流れなければ何も確かめていないので、流したファイルを数えて0でないことを確かめる
        let ran = std::sync::atomic::AtomicUsize::new(0);
        let tally = for_each_native_file("run", &dir, |file| {
            if !workers_run(&file.suffix, file.marks.workers_skip) {
                return;
            }
            ran.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            for round in 0..ROUNDS {
                for workers in [2, 8] {
                    for debug_heap in [true, false] {
                        let run = |engine| {
                            execute_in(
                                &file.program,
                                file.path,
                                &file.root,
                                file.marks,
                                debug_heap,
                                Sched::Sequential,
                                workers,
                                engine,
                            )
                        };
                        let vm = run(Engine::Vm);
                        let native = run(Engine::Native);
                        let mode = if debug_heap { "checked" } else { "fast" };
                        let label =
                            format!("native code at {workers} workers, {mode}, round {round}");
                        let compare = if debug_heap {
                            let forks = file.program.forks();
                            let compare = checked_native_compare(file.marks, forks, &native, &vm);
                            extra_native_compare(
                                &file.suffix,
                                compare,
                                Sched::Sequential,
                                workers,
                                &native,
                                &vm,
                            )
                        } else {
                            Compare::Nothing
                        };
                        assert_native_agrees(&file.suffix, &label, &native, &vm, compare);
                    }
                }
            }
        });
        let ran = ran.into_inner();
        assert!(
            tally.accepted > 0 && ran > 0,
            "accepted {}, ran {ran}",
            tally.accepted
        );
    }
}
