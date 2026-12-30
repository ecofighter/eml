use std::fs;
use std::io::{self, Read, Write as _};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use eml_cli::{Clock, CompileMode, RunConfig, Signal, VirtualSignal};
use eml_test_support::{capture, execute, link};

/// 1つのテストが多くのファイルを流すので、この時間を超えて走るファイルの名前を出し、どこで止まったかを分かるようにする
/// (docs/implementation/testing.md の「UI テスト」)。
const SLOW: Duration = Duration::from_secs(10);

fn collect(dir: &Path, extension: &str, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, extension, out);
        } else if path.extension().is_some_and(|ext| ext == extension) {
            out.push(path);
        }
    }
}

pub fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// translateか`optimize`の出力のCore IRを残りのパスで下ろし、検査モードで流した標準出力。
pub fn core_output(core: eml_core_ir::Program) -> String {
    let lir = eml_core_ir::lower_from(core);
    // SAFETY: 誤りのないソースからtranslateが作ったCore IRを、パイプラインと同じパスで下ろしたLIRである。飛ばせるのは
    // 意味を変えない`optimize`だけである
    let program = unsafe { eml_lir::Trusted::new(lir) }.unwrap_or_else(|error| panic!("{error}"));
    let host = capture();
    let out = host.output();
    let config = RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
    execute(&program, &link(&program), &config, host.into_ref())
        .unwrap_or_else(|error| panic!("{}\n{error:?}", out.contents()));
    out.contents()
}

fn shown(path: &Path) -> String {
    path.strip_prefix(workspace())
        .unwrap_or(path)
        .display()
        .to_string()
        .replace('\\', "/")
}

/// フィルタの打ち間違いで、どのテストも0個のファイルを流して通ってしまわないようにする。環境変数はプロセスで1つ
/// なので、読むのは呼ぶ側にし、この関数を直接試せるようにする。
pub fn assert_filter_matches(filter: &str) {
    let mut all = Vec::new();
    collect(&workspace().join("tests/ui"), "em", &mut all);
    collect(
        &workspace().join("crates/eml_cli/tests/repl"),
        "repl",
        &mut all,
    );
    assert!(
        all.iter().any(|path| shown(path).contains(filter)),
        "EML_UI_FILTER={filter} matches no UI test or transcript"
    );
}

/// `root` の下の `.<extension>` を名前の順に集め、`EML_UI_FILTER` の部分文字列がワークスペースからの相対パスに
/// 含まれるものだけを `run_all` で流す。`test` にはファイルとその先頭の印を渡す。シグナルの印と worker の印を
/// 許すのは、`run_entry` が真のときのエントリだけである (docs/implementation/testing.md の「UI テスト」)。
///
/// insta の `glob!` は失敗の数をプロセスで1つのスタック (insta 1.49 の `GLOB_STACK`) に数える。並んで走ると、
/// ほかのテストの失敗を自分の失敗として報告する。そのため UI テストとトランスクリプトのファイルは、`glob!` を使わずに
/// ここで集めて並べて流し、失敗をまとめて報告する (docs/implementation/testing.md の「UI テスト」)。
pub fn for_each_file(
    root: &Path,
    extension: &str,
    run_entry: bool,
    test: impl Fn(&Path, &Marks) + Sync,
) {
    for_each_file_under(root, root, extension, run_entry, test);
}

/// `for_each_file`と同じだが、`root`の下の`dir`にあるファイルだけを流す。エントリかどうかは`root`から決める
/// (docs/implementation/testing.mdの「UI テスト」)。
pub fn for_each_file_under(
    root: &Path,
    dir: &Path,
    extension: &str,
    run_entry: bool,
    test: impl Fn(&Path, &Marks) + Sync,
) {
    let mut marked = marked_files(root, dir, extension, run_entry);
    marked.retain(|(_, marks)| !(cfg!(windows) && marks.windows_skip));
    run_marked(&marked, test);
}

/// `for_each_file_under`と同じファイルを、`windows: skip`のファイルも残して、印と一緒に返す。数え方はOSによらないので、
/// 数える側はどのOSでも同じファイルを見る (docs/implementation/testing.mdの「数」)。
pub fn marked_files(
    root: &Path,
    dir: &Path,
    extension: &str,
    run_entry: bool,
) -> Vec<(PathBuf, Marks)> {
    let mut files = Vec::new();
    collect(dir, extension, &mut files);
    files.sort();
    assert!(
        !files.is_empty(),
        "no .{extension} file under {}",
        dir.display()
    );
    if let Ok(filter) = std::env::var("EML_UI_FILTER") {
        assert_filter_matches(&filter);
        files.retain(|path| shown(path).contains(&filter));
    }
    let leader = if extension == "repl" { "#" } else { "--" };
    files
        .into_iter()
        .map(|path| {
            let marks = marks_of(
                &shown(&path),
                &fs::read_to_string(&path).unwrap(),
                leader,
                run_entry && is_entry(root, &path, extension),
            );
            (path, marks)
        })
        .collect()
}

/// `marked_files`が返したファイルを`run_all`で流す。
pub fn run_marked(marked: &[(PathBuf, Marks)], test: impl Fn(&Path, &Marks) + Sync) {
    let files: Vec<PathBuf> = marked.iter().map(|(path, _)| path.clone()).collect();
    run_all(&files, |path| {
        let (_, marks) = marked
            .iter()
            .find(|(p, _)| p == path)
            .expect("a file to run was collected");
        test(path, marks);
    });
}

/// ファイルの先頭の印の行が書いたもの (docs/implementation/testing.md の「OS ごとのテスト」と「UI テスト」)。
#[derive(Debug, Default, PartialEq)]
pub struct Marks {
    pub windows_skip: bool,
    /// workerの数N = 2以上のrunから外す (docs/implementation/testing.mdの「workerとseed」)。
    pub workers_skip: bool,
    /// 本物の時計で流す。検査モードと速いモードの run だけを流す (docs/implementation/testing.md の「UI テスト」)。
    pub real_clock: bool,
    /// 行の順のシグナルの予定。
    pub signals: Vec<VirtualSignal>,
    /// workerのスタックのバイト数 (`Options.stack`)。無ければ既定の大きさを使う。
    pub stack: Option<usize>,
    /// 確保量の上限。無ければ既定の上限を使う。
    pub max_bytes: Option<usize>,
    /// GUIのstubの`Park`を置いて流す。筋書きは`<名前>.gui`に書く (docs/implementation/testing.mdの「UI テスト」)。
    pub gui_stub: bool,
    /// パッケージのテストでふだんの実行から外す理由。読むのはパッケージのテストだけで、UIのファイルには書けない
    /// (docs/implementation/testing.mdの「パッケージのテスト」)。
    pub ignore: Option<String>,
}

/// テストのエントリか。分類の直下のファイルか、ディレクトリのテストの `main.<extension>` である。ディレクトリの
/// テストのほかのファイルは import するモジュールで、シグナルの印も worker の印も書けない (docs/implementation/testing.md の「UI テスト」)。
pub fn is_entry(root: &Path, path: &Path, extension: &str) -> bool {
    let depth = path
        .strip_prefix(root)
        .map_or(0, |relative| relative.components().count());
    depth == 2
        || path
            .file_name()
            .is_some_and(|name| name.to_string_lossy() == format!("main.{extension}"))
}

/// `leading_marks`の誤りと、許さない場所のシグナルの印とworkerの印と時計の印とスタックの印と確保量の印とGUIの印で
/// panicする。`shown`は文言に出すファイルの名前である。この6つの印を許すのは、`run_entry`が真のとき (`run/`と`run-fail/`の
/// エントリ) だけである。ignoreの印はパッケージのテストだけが読むので、UIのファイルとトランスクリプトではどこでもpanicする。
pub fn marks_of(shown: &str, text: &str, leader: &str, run_entry: bool) -> Marks {
    let marks = leading_marks(text, leader).unwrap_or_else(|message| panic!("{shown}: {message}"));
    if !run_entry && !marks.signals.is_empty() {
        panic!("{shown}: signal marks are not supported here");
    }
    if !run_entry && marks.workers_skip {
        panic!("{shown}: workers marks are not supported here");
    }
    if !run_entry && marks.real_clock {
        panic!("{shown}: clock marks are not supported here");
    }
    if !run_entry && marks.stack.is_some() {
        panic!("{shown}: stack marks are not supported here");
    }
    if !run_entry && marks.max_bytes.is_some() {
        panic!("{shown}: max-bytes marks are not supported here");
    }
    if !run_entry && marks.gui_stub {
        panic!("{shown}: gui marks are not supported here");
    }
    if marks.ignore.is_some() {
        panic!("{shown}: ignore marks are not supported here");
    }
    marks
}

/// 先頭の印の行を読む。印の行は、shebang の行があればその後ろから続く、`<leader> windows:`、`<leader> signal:`、
/// `<leader> workers:`、`<leader> clock:`、`<leader> stack:`、`<leader> max-bytes:`、`<leader> gui:`で始まる行と
/// ignoreの印の行 (`is_ignore_line`) の並びで、8種類をどの順に混ぜてもよい。
/// スタックの印と確保量の印とignoreの印は1つずつしか書けない。後ろの印が黙って前の印を上書きしないよう、重ねて書くと誤りにする。
/// shebang は1行目にしか書けないので、印はその後ろに置く。
pub fn leading_marks(text: &str, leader: &str) -> Result<Marks, String> {
    let mut lines = text.lines().peekable();
    let _shebang = lines.next_if(|line| line.starts_with("#!"));
    let mut marks = Marks::default();
    let starts = |line: &str, kind: &str| {
        line.strip_prefix(leader)
            .is_some_and(|rest| rest.starts_with(kind))
    };
    for line in lines {
        if starts(line, " windows:") {
            marks.windows_skip |= windows_skip(line, leader)?;
        } else if starts(line, " workers:") {
            marks.workers_skip |= workers_skip(line, leader)?;
        } else if starts(line, " clock:") {
            marks.real_clock |= clock_real(line, leader)?;
        } else if starts(line, " signal:") {
            marks.signals.push(signal_mark(line, leader)?);
        } else if starts(line, " stack:") {
            let bytes = stack_mark(line, leader)?;
            if marks.stack.replace(bytes).is_some() {
                return Err(format!("the stack mark is written twice, at `{line}`"));
            }
        } else if starts(line, " max-bytes:") {
            let bytes = max_bytes_mark(line, leader)?;
            if marks.max_bytes.replace(bytes).is_some() {
                return Err(format!("the max-bytes mark is written twice, at `{line}`"));
            }
        } else if starts(line, " gui:") {
            marks.gui_stub |= gui_stub(line, leader)?;
        } else if is_ignore_line(line, leader) {
            let reason = ignore_mark(line, leader)?;
            if marks.ignore.replace(reason).is_some() {
                return Err(format!("the ignore mark is written twice, at `{line}`"));
            }
        } else {
            break;
        }
    }
    Ok(marks)
}

/// 先頭の印の行の1つが `<leader> windows: skip (<理由>)` なら Windows で流さない (docs/implementation/testing.md の「OS ごとのテスト」)。
/// 綴りを誤った印が黙ってテストを流し続けないよう、`<leader> windows:` で始まる行は正しい形でなければ誤りにする。
pub fn windows_skip(line: &str, leader: &str) -> Result<bool, String> {
    reason_mark(line, leader, "windows", "skip").ok_or_else(|| {
        format!("the Windows mark is `{leader} windows: skip (<reason>)`, not `{line}`")
    })
}

/// 先頭の印の行の1つが`<leader> workers: skip (<理由>)`ならworkerの数N = 2以上で流さない
/// (docs/implementation/testing.mdの「workerとseed」)。綴りの誤りは`windows_skip`と同じく誤りにする。
pub fn workers_skip(line: &str, leader: &str) -> Result<bool, String> {
    reason_mark(line, leader, "workers", "skip").ok_or_else(|| {
        format!("the workers mark is `{leader} workers: skip (<reason>)`, not `{line}`")
    })
}

/// 先頭の印の行の1つが `<leader> clock: real (<理由>)` なら本物の時計で流す
/// (docs/implementation/testing.mdの「UI テスト」)。綴りの誤りは`windows_skip`と同じく誤りにする。
pub fn clock_real(line: &str, leader: &str) -> Result<bool, String> {
    reason_mark(line, leader, "clock", "real")
        .ok_or_else(|| format!("the clock mark is `{leader} clock: real (<reason>)`, not `{line}`"))
}

/// 先頭の印の行の1つが`<leader> gui: stub (<理由>)`ならGUIのstubの`Park`を置いて流す
/// (docs/implementation/testing.mdの「UI テスト」)。綴りの誤りは`windows_skip`と同じく誤りにする。
pub fn gui_stub(line: &str, leader: &str) -> Result<bool, String> {
    reason_mark(line, leader, "gui", "stub")
        .ok_or_else(|| format!("the gui mark is `{leader} gui: stub (<reason>)`, not `{line}`"))
}

/// `<leader> <kind>: <word> (<理由>)` を読む。`<leader> <kind>:` で始まらない行は `Some(false)`、始まるのに形が
/// 違うか理由が空なら `None` である。
fn reason_mark(line: &str, leader: &str, kind: &str, word: &str) -> Option<bool> {
    let Some(rest) = line
        .strip_prefix(leader)
        .and_then(|rest| rest.strip_prefix(' '))
        .and_then(|rest| rest.strip_prefix(kind))
        .and_then(|rest| rest.strip_prefix(':'))
    else {
        return Some(false);
    };
    rest.strip_prefix(' ')
        .and_then(|rest| rest.strip_prefix(word))
        .and_then(|rest| rest.strip_prefix(" ("))
        .and_then(|reason| reason.strip_suffix(')'))
        .filter(|reason| !reason.trim().is_empty())
        .map(|_| true)
}

/// `<leader> signal: <interrupt|terminate> at <ms>` の印を読む。`ms` は10進の数字だけで、空白は1つずつである。
/// 綴りを誤った印が黙って予定を落とさないよう、`<leader> signal:` で始まる行は正しい形でなければ誤りにする。
pub fn signal_mark(line: &str, leader: &str) -> Result<VirtualSignal, String> {
    line.strip_prefix(leader)
        .and_then(|rest| rest.strip_prefix(" signal: "))
        .and_then(|rest| rest.split_once(" at "))
        .and_then(|(kind, ms)| {
            let signal = match kind {
                "interrupt" => Signal::Interrupt,
                "terminate" => Signal::Terminate,
                _ => return None,
            };
            // `u64::from_str` は先頭の `+` も読むので、数字だけの綴りに限る
            ms.bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| ms.parse().ok())
                .flatten()
                .map(|at_ms| VirtualSignal { at_ms, signal })
        })
        .ok_or_else(|| {
            format!(
                "the signal mark is `{leader} signal: <interrupt|terminate> at <ms>`, not `{line}`"
            )
        })
}

/// `<leader> ignore`の後が行の終わりか、識別子に使わない文字 (`:`や空白) である行はignoreの印の行である。`<leader> ignored`
/// のような別の語は印でない。
fn is_ignore_line(line: &str, leader: &str) -> bool {
    line.strip_prefix(leader)
        .and_then(|rest| rest.strip_prefix(" ignore"))
        .is_some_and(|rest| {
            rest.chars()
                .next()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
        })
}

/// `<leader> ignore: <理由>`の印を読み、空白を除いた理由を返す。綴りの誤りと空の理由は誤りにする。印が黙って
/// 消え、外したはずのファイルがふだんの実行で流れないようにするためである。
pub fn ignore_mark(line: &str, leader: &str) -> Result<String, String> {
    line.strip_prefix(leader)
        .and_then(|rest| rest.strip_prefix(" ignore: "))
        .map(str::trim)
        .filter(|reason| !reason.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("the ignore mark is `{leader} ignore: <reason>`, not `{line}`"))
}

/// `<leader> stack: <bytes>`の印を読む。`bytes`は正の10進の数字だけで、空白は1つである。
/// 綴りを誤った印が黙って既定の大きさに戻らないよう、`<leader> stack:`で始まる行は正しい形でなければ誤りにする。
pub fn stack_mark(line: &str, leader: &str) -> Result<usize, String> {
    line.strip_prefix(leader)
        .and_then(|rest| rest.strip_prefix(" stack: "))
        .filter(|bytes| bytes.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|bytes| bytes.parse().ok())
        .filter(|&bytes| bytes > 0)
        .ok_or_else(|| format!("the stack mark is `{leader} stack: <bytes>`, not `{line}`"))
}

/// `<leader> max-bytes: <bytes>` の印を読む。`bytes` は正の10進の数字だけで、空白は1つである。
/// 綴りを誤った印が黙って既定の上限に戻らないよう、`<leader> max-bytes:` で始まる行は正しい形でなければ誤りにする。
pub fn max_bytes_mark(line: &str, leader: &str) -> Result<usize, String> {
    line.strip_prefix(leader)
        .and_then(|rest| rest.strip_prefix(" max-bytes: "))
        .filter(|bytes| bytes.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|bytes| bytes.parse().ok())
        .filter(|&bytes| bytes > 0)
        .ok_or_else(|| format!("the max-bytes mark is `{leader} max-bytes: <bytes>`, not `{line}`"))
}

/// 失敗したファイルをすべて挙げるため、ファイルごとの panic を捕まえて最後まで流し、終わりに1回だけ panic する。
pub fn run_all(files: &[PathBuf], test: impl Fn(&Path) + Sync) {
    // `RUST_TEST_THREADS=1` で、1つずつ流した時間を測ったり失敗を読んだりできるようにする
    let threads = std::env::var("RUST_TEST_THREADS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, usize::from))
        .min(files.len());
    // `EML_UI_TIMES`を置くと、ファイルごとに流す前にパスを出し、終わったら`<ms> <path>`を出す。`sort -n`で遅いファイルが並び、
    // 生成したコードがプロセスを落としたときは、時間のない最後のパスがそのファイルである (docs/implementation/testing.mdの「UI テスト」)
    let times = std::env::var_os("EML_UI_TIMES").is_some();
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let running: Vec<Mutex<Option<(usize, Instant)>>> =
        (0..threads).map(|_| Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        let (done, wait) = mpsc::channel::<()>();
        let running = &running;
        scope.spawn(move || {
            let mut reported = vec![usize::MAX; threads];
            while let Err(RecvTimeoutError::Timeout) = wait.recv_timeout(Duration::from_millis(200))
            {
                for (worker, slot) in running.iter().enumerate() {
                    let current = *slot.lock().unwrap();
                    if let Some((index, start)) = current
                        && start.elapsed() >= SLOW
                        && reported[worker] != index
                    {
                        reported[worker] = index;
                        // libtest は止まったテストの出力を出さないので、標準エラーに直接書く。nextest の下では、
                        // テストを止めたときの要約か `--no-capture` で見える
                        let _ = writeln!(
                            io::stderr(),
                            "still running after {}s: {}",
                            SLOW.as_secs(),
                            shown(&files[index])
                        );
                    }
                }
            }
        });
        let workers: Vec<_> = running
            .iter()
            .map(|slot| {
                scope.spawn(|| {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(path) = files.get(index) else { break };
                        *slot.lock().unwrap() = Some((index, Instant::now()));
                        if times {
                            let _ = writeln!(io::stderr(), "{}", shown(path));
                        }
                        let start = Instant::now();
                        let result = catch_unwind(AssertUnwindSafe(|| test(path)));
                        if times {
                            let _ = writeln!(
                                io::stderr(),
                                "{} {}",
                                start.elapsed().as_millis(),
                                shown(path)
                            );
                        }
                        *slot.lock().unwrap() = None;
                        if let Err(payload) = result {
                            let message = payload
                                .downcast_ref::<String>()
                                .map(String::as_str)
                                .or_else(|| payload.downcast_ref::<&str>().copied())
                                .unwrap_or("(no message)")
                                .to_string();
                            failures
                                .lock()
                                .unwrap()
                                .push(format!("{}: {message}", shown(path)));
                        }
                    }
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap();
        }
        drop(done);
    });
    let mut failures = failures.into_inner().unwrap();
    failures.sort();
    assert!(
        failures.is_empty(),
        "{} of {} files failed:\n{}",
        failures.len(),
        files.len(),
        failures.join("\n")
    );
}

/// 一時ディレクトリに `(根からの相対パス, 本文)` のファイルを置く。結合テストは1つのプロセスの中で並んで走るので、
/// `name` でディレクトリを分ける。
pub fn temp_project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("eml-cli-{name}-{}", std::process::id()));
    // 前の実行が途中で止まって残したファイルを読まないため
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (path, text) in files {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

/// 動いている子のプロセス。テストが途中で失敗しても、落とすときに止めて回収する。
pub struct Guard(pub Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Guard {
    pub fn spawn(command: &mut Command) -> Guard {
        Guard(
            command
                .spawn()
                .unwrap_or_else(|error| panic!("{command:?}: {error}")),
        )
    }

    /// 終わりを`limit`まで待つ。終わらなければ`None`である。
    pub fn wait_for(&mut self, limit: Duration) -> Option<ExitStatus> {
        let start = Instant::now();
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                return Some(status);
            }
            if start.elapsed() > limit {
                return None;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

/// `pipe`を読み切るスレッド。読んだものは途中でも見えるように、共有の場所に足していく。
pub fn drain(
    mut pipe: impl Read + Send + 'static,
) -> (Arc<Mutex<Vec<u8>>>, thread::JoinHandle<()>) {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&bytes);
    let reader = thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        while let Ok(n @ 1..) = pipe.read(&mut chunk) {
            sink.lock().unwrap().extend_from_slice(&chunk[..n]);
        }
    });
    (bytes, reader)
}

/// `command`を動かして出力を集める。`limit`のうちに終わらなければ止め、そこまでの出力を添えて失敗にする。
/// どのOSでも動くので、子のプロセスを流すテストはこれを使う。
pub fn collect_within(command: &mut Command, limit: Duration) -> Output {
    let mut child = Guard::spawn(command.stdout(Stdio::piped()).stderr(Stdio::piped()));
    let (stdout, out_reader) = drain(child.0.stdout.take().unwrap());
    let (stderr, err_reader) = drain(child.0.stderr.take().unwrap());
    let Some(status) = child.wait_for(limit) else {
        panic!(
            "{command:?} did not end within {limit:?}\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&stdout.lock().unwrap()),
            String::from_utf8_lossy(&stderr.lock().unwrap())
        );
    };
    // 子が終わった後も、受け継いだ孫のプロセスがpipeを開いたままなら、読み手は終わらない。少し待って終わらなければ、
    // そこまでの出力を添えて失敗にする
    let start = Instant::now();
    while !(out_reader.is_finished() && err_reader.is_finished()) {
        if start.elapsed() > Duration::from_secs(5) {
            panic!(
                "{command:?} ended ({status:?}) but its pipes stayed open\nstdout: {}\nstderr: {}",
                String::from_utf8_lossy(&stdout.lock().unwrap()),
                String::from_utf8_lossy(&stderr.lock().unwrap())
            );
        }
        thread::sleep(Duration::from_millis(10));
    }
    out_reader.join().unwrap();
    err_reader.join().unwrap();
    let take = |bytes: Arc<Mutex<Vec<u8>>>| std::mem::take(&mut *bytes.lock().unwrap());
    Output {
        status,
        stdout: take(stdout),
        stderr: take(stderr),
    }
}
