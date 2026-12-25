use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Output};

use crate::common::temp_project;

/// UTF-8 でないバイト列の `OsString`。
#[cfg(unix)]
fn not_utf8() -> std::ffi::OsString {
    use std::os::unix::ffi::OsStringExt;
    std::ffi::OsString::from_vec(vec![b'a', 0xff])
}

/// UTF-8 でないバイト列の `OsString`。孤立した surrogate は UTF-16 として正しくない。
#[cfg(windows)]
fn not_utf8() -> std::ffi::OsString {
    use std::os::windows::ffi::OsStringExt;
    std::ffi::OsString::from_wide(&[0x61, 0xD800])
}

fn eml(args: &[&str]) -> Output {
    eml_in(
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/ui")),
        args,
    )
}

fn eml_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_eml"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

#[test]
fn check_succeeds_on_a_valid_file() {
    let output = eml(&["check", "run/basics/comments_only.em"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
}

#[test]
fn check_fails_with_diagnostics() {
    let output = eml(&["check", "check-fail/syntax/multiple_errors.em"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("[E0001]"));
}

#[test]
fn run_succeeds_on_a_valid_file() {
    let output = eml(&["run", "--debug", "run/basics/comments_only.em"]);
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn run_does_not_execute_a_file_with_errors() {
    let output = eml(&["run", "check-fail/syntax/multiple_errors.em"]);
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn unreadable_file_is_a_usage_error() {
    let output = eml(&["check", "does/not/exist.em"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot read `does/not/exist.em`"));
}

#[test]
fn missing_arguments_are_a_usage_error() {
    assert_eq!(eml(&[]).status.code(), Some(2));
    assert_eq!(eml(&["check"]).status.code(), Some(2));
    assert_eq!(eml(&["frobnicate"]).status.code(), Some(2));
}

#[test]
fn non_utf8_file_is_a_usage_error() {
    let path = std::env::temp_dir().join(format!("eml-cli-test-{}.em", std::process::id()));
    std::fs::write(&path, [0x66, 0x6e, 0xff, 0xfe]).unwrap();
    let output = eml(&["check", path.to_str().unwrap()]);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot read"));
}

#[test]
fn run_fails_without_main_but_check_succeeds() {
    let path = std::env::temp_dir().join(format!("eml-cli-no-main-{}.em", std::process::id()));
    std::fs::write(&path, "f : Int -> Int\nf x = x\n").unwrap();
    let path_text = path.to_str().unwrap();
    assert_eq!(eml(&["check", path_text]).status.code(), Some(0));
    let output = eml(&["run", path_text]);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("E2003"));
}

#[test]
fn runtime_errors_exit_with_one() {
    let output = eml(&["run", "--debug", "run-fail/basics/division_by_zero.em"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(
            "runtime error: division by zero\n  at run-fail/basics/division_by_zero.em:3:16"
        ),
        "{stderr}"
    );
}

#[test]
fn run_prints_the_program_output() {
    let output = eml(&["run", "--debug", "run/basics/hello.em"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "Hello, world!\n");
}

#[test]
fn run_opens_an_absolute_path_as_is() {
    // UI テストは基準ディレクトリからの相対パスだけを使うので、絶対パスはここで確かめる (docs/spec/effects.md)
    let dir = std::env::temp_dir().join(format!("eml-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("input.txt");
    std::fs::write(&input, "from an absolute path").unwrap();
    let program = dir.join("absolute.em");
    let source = format!(
        "import std.FileIn\nmain : Unit -> <IO> Unit\nmain () =\n  let f = FileIn.open \"{}\"\n  let (text, f) = FileIn.read_all f\n  FileIn.close f\n  println text\n",
        input.display().to_string().replace('\\', "\\\\")
    );
    std::fs::write(&program, source).unwrap();
    let output = eml(&["run", "--debug", program.to_str().unwrap()]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "from an absolute path\n"
    );
}

/// Windows の std の metadata は名前付きパイプを通常のファイルと見うるが、`Stream.open` はプールの仕事を出す前に
/// 通常のファイルでないと断る (docs/spec/stdlib.md の「`std.Stream`」、docs/spec/io.md の「時計と driver」)。
/// パイプのサーバーの端はこのテストが作り、`eml run` が同じ名前を読むために開く。
#[cfg(windows)]
#[test]
fn stream_open_refuses_a_named_pipe() {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_OUTBOUND;
    use windows_sys::Win32::System::Pipes::{
        CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
    };

    let name = format!("\\\\.\\pipe\\eml-cli-test-{}", std::process::id());
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: `wide` は 0 で終わる UTF-16 で、OS は戻るまでの間だけ読む。`SECURITY_ATTRIBUTES` は null である
    let raw = unsafe {
        CreateNamedPipeW(
            wide.as_ptr(),
            PIPE_ACCESS_OUTBOUND,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            4096,
            4096,
            0,
            std::ptr::null(),
        )
    };
    assert_ne!(
        raw,
        INVALID_HANDLE_VALUE,
        "{}",
        std::io::Error::last_os_error()
    );
    // SAFETY: `raw` は今作ったパイプで、ほかに所有者がいない
    let server = unsafe { OwnedHandle::from_raw_handle(raw) };
    let dir = std::env::temp_dir().join(format!("eml-cli-pipe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let program = dir.join("pipe.em");
    let source = format!(
        "import std.Async (Async)\nimport std.Stream\nmain : Unit -> <IO, Panic, Async> Unit\nmain () = Async.scope (fn _ ->\n  match try_io (fn () -> Stream.close (Stream.open \"{}\")) with\n    | Ok _ -> println \"opened\"\n    | Err e -> println \"\\{{show e.kind}}: \\{{e.message}}\")\n",
        name.replace('\\', "\\\\")
    );
    std::fs::write(&program, source).unwrap();
    let output = eml(&["run", "--debug", program.to_str().unwrap()]);
    drop(server);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("NotAvailable: cannot open `{name}`: not a regular file\n")
    );
}

#[test]
fn exit_ends_with_its_code_modulo_256() {
    let output = eml(&["run", "--debug", "run/io/exit_code.em"]);
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "before\n");
    let dir = temp_project(
        "cli-exit",
        &[("main.em", "main : Unit -> <IO> Unit\nmain () = exit 259\n")],
    );
    let output = eml_in(&dir, &["main.em"]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(output.status.code(), Some(3));
}

#[test]
fn a_missing_module_is_a_diagnostic_error() {
    let dir = temp_project("cli-missing", &[("main.em", "import Missing\n")]);
    let output = eml_in(&dir, &["check", "main.em"]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("[E1026]"));
}

#[test]
fn modules_are_read_from_the_entry_directory() {
    let dir = temp_project(
        "cli-root",
        &[
            (
                "app/main.em",
                "import Report.Csv\n\nmain : Unit -> <IO> Unit\nmain () = println \"ok\"\n",
            ),
            ("app/Report/Csv.em", "pub x : Int\nx = 1\n"),
        ],
    );
    let nested = eml_in(&dir, &["run", "--debug", "app/main.em"]);
    // ディレクトリのないエントリのパスでは、根が作業ディレクトリになる
    let bare = eml_in(&dir.join("app"), &["check", "main.em"]);
    let dotted = eml_in(&dir, &["check", "./app/main.em"]);
    let absolute_path = dir.join("app/main.em");
    let absolute = eml_in(&dir, &["check", absolute_path.to_str().unwrap()]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(dotted.status.code(), Some(0), "{dotted:?}");
    assert_eq!(absolute.status.code(), Some(0), "{absolute:?}");
    assert_eq!(nested.status.code(), Some(0), "{nested:?}");
    assert_eq!(String::from_utf8_lossy(&nested.stdout), "ok\n");
    assert_eq!(bare.status.code(), Some(0), "{bare:?}");
}

#[test]
fn a_miscased_entry_path_is_still_the_entry() {
    // 大文字小文字を区別しないファイルシステムでは `t/server.em` で `t/Server.em` を開ける。そのときも依存先の
    // `import Server`はエントリを指すE1030で、エントリをモジュール`Server`として2回読まない (docs/spec/modules.mdの「モジュール」)
    let dir = temp_project(
        "cli-entry-case",
        &[
            ("t/Server.em", "import Util\n"),
            ("t/Util.em", "import Server\n"),
        ],
    );
    let output = eml_in(&dir, &["check", "t/server.em"]);
    std::fs::remove_dir_all(&dir).unwrap();
    // 大文字小文字を区別するファイルシステムでは、エントリが読めない使い方の誤りになる
    if output.status.code() == Some(2) {
        return;
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert_eq!(stderr.matches("[E1030]").count(), 1, "{stderr}");
    assert!(stderr.contains("t/Server.em"), "{stderr}");
}

#[test]
fn run_in_fast_mode_prints_the_program_output() {
    let output = eml(&["run", "run/basics/hello.em"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "Hello, world!\n");
}

#[test]
fn run_with_stats_prints_one_stats_line() {
    let plain = eml(&["run", "run/basics/hello.em"]);
    let output = eml(&["run", "--stats", "run/basics/hello.em"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(output.stdout, plain.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<&str> = stderr
        .lines()
        .filter(|line| line.starts_with("stats: "))
        .collect();
    assert_eq!(lines.len(), 1, "{stderr}");
    for name in ["parks=", "completions="] {
        assert!(lines[0].contains(name), "{}", lines[0]);
    }
    assert!(!String::from_utf8_lossy(&plain.stderr).contains("stats: "));
}

#[test]
fn a_runtime_error_in_fast_mode_exits_with_one() {
    let output = eml(&["run", "run-fail/basics/division_by_zero.em"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.starts_with("runtime error: division by zero\n  at "),
        "{stderr}"
    );
}

/// 終わらない自己末尾呼び出しのループで、行を出力し続ける。
#[cfg(unix)]
const SPIN: &str = "\
spin : Int -> <IO, Panic> Unit
spin n =
  println (show n)
  spin (n + 1)

main : Unit -> <IO, Panic> Unit
main () = spin 0
";

/// 名前付きパイプ `fifo` を開いて全部読む。書き手が何も書かずに開いたままなら、読みの中で待ち続ける。
#[cfg(unix)]
const READ_FIFO: &str = "\
import std.FileIn

main : Unit -> <IO> Unit
main () =
  let f = FileIn.open \"fifo\"
  let (text, f) = FileIn.read_all f
  FileIn.close f
  println text
";

/// 止まりの見張りが子を殺すまでの時間。止まったテストが自分のメッセージで終わるためだけのもので、どのテストもこれで
/// 時間を測らない。nextestがテストを殺す60秒 (`.config/nextest.toml`) より短いので、メッセージはCIのログにも届く。
/// 負荷の下でこれらのテストのどの待ちにかかる時間よりもずっと長い。
#[cfg(unix)]
const HANG_GUARD: std::time::Duration = std::time::Duration::from_secs(45);

/// `HANG_GUARD`の間に子が終わらないとき、または`wait`の前に見張りが落とされたとき (テストがpanicしたとき) に、子を
/// SIGKILLで殺す止まりの見張り。テストの待ちはどれも子が出力を書くか終わると戻るので、止まったテストも失敗として終わる。
#[cfg(unix)]
pub(crate) struct HangGuard {
    pid: libc::pid_t,
    state: std::sync::Arc<(std::sync::Mutex<GuardState>, std::sync::Condvar)>,
    thread: Option<std::thread::JoinHandle<()>>,
}

#[cfg(unix)]
#[derive(Default)]
struct GuardState {
    ended: bool,
    fired: bool,
}

#[cfg(unix)]
impl HangGuard {
    pub(crate) fn new(child: &std::process::Child) -> HangGuard {
        let pid = libc::pid_t::try_from(child.id()).unwrap();
        let state = std::sync::Arc::new((
            std::sync::Mutex::new(GuardState::default()),
            std::sync::Condvar::new(),
        ));
        let watched = std::sync::Arc::clone(&state);
        let thread = std::thread::spawn(move || {
            let (lock, changed) = &*watched;
            let (mut guarded, _) = changed
                .wait_timeout_while(lock.lock().unwrap(), HANG_GUARD, |guarded| !guarded.ended)
                .unwrap();
            if !guarded.ended {
                guarded.fired = true;
                eprintln!("the test hung: killed the program after {HANG_GUARD:?}");
                // 子は`wait`が錠を取って`ended`を立てた後にしか回収されないので、子のプロセスの番号は
                // ほかのプロセスに使い回されていない
                unsafe { libc::kill(pid, libc::SIGKILL) };
            }
        });
        HangGuard {
            pid,
            state,
            thread: Some(thread),
        }
    }

    /// 子が終わっていれば、その終了の状態。子を回収しないので、見張りと後の`wait`は子をまだ見られる。
    pub(crate) fn exited(&self) -> Option<std::process::ExitStatus> {
        self.wait_unreaped(libc::WNOHANG)
    }

    /// 子が終わるのを待ち、回収する。見張りが子を殺したときはテストを失敗にする。
    pub(crate) fn wait(mut self, child: &mut std::process::Child) -> std::process::ExitStatus {
        // 回収せずに待ち、回収の前に見張りを止める。そのため、見張りが殺すプロセスの番号はほかのプロセスに
        // 使い回されていない
        assert!(self.wait_unreaped(0).is_some());
        let fired = self.stop();
        let status = child.wait().unwrap();
        assert!(
            !fired,
            "the test hung: killed the program after {HANG_GUARD:?}"
        );
        status
    }

    fn wait_unreaped(&self, flags: libc::c_int) -> Option<std::process::ExitStatus> {
        use std::os::unix::process::ExitStatusExt;

        loop {
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            let done = unsafe {
                libc::waitid(
                    libc::P_PID,
                    self.pid as libc::id_t,
                    &mut info,
                    libc::WEXITED | libc::WNOWAIT | flags,
                )
            };
            if done == 0 {
                // WNOHANGでは、子が動いている間は`si_pid`が0のままである
                if unsafe { info.si_pid() } == 0 {
                    return None;
                }
                let value = unsafe { info.si_status() };
                let raw = match info.si_code {
                    libc::CLD_EXITED => value << 8,
                    libc::CLD_DUMPED => value | 0x80,
                    _ => value,
                };
                return Some(std::process::ExitStatus::from_raw(raw));
            }
            let error = std::io::Error::last_os_error();
            assert_eq!(error.kind(), std::io::ErrorKind::Interrupted, "{error}");
        }
    }

    /// 見張りを止め、子を殺したかどうかを返す。panicしたテストの巻き戻しの中で`Drop`が呼ぶので、panicしない。
    fn stop(&mut self) -> bool {
        let Some(thread) = self.thread.take() else {
            return false;
        };
        let (lock, changed) = &*self.state;
        let fired = {
            let mut guarded = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guarded.ended = true;
            guarded.fired
        };
        changed.notify_one();
        let _ = thread.join();
        fired
    }
}

#[cfg(unix)]
impl Drop for HangGuard {
    fn drop(&mut self) {
        if self.thread.is_some() {
            self.stop();
            // `wait`の前に見張りが落とされたので、子は回収されておらず、プロセスの番号も使い回されていない。
            // ゾンビを残さないように、殺した後で回収する
            unsafe {
                libc::kill(self.pid, libc::SIGKILL);
                libc::waitpid(self.pid, std::ptr::null_mut(), 0);
            }
        }
    }
}

#[cfg(unix)]
fn spawn_run(dir: &Path, stdout: std::process::Stdio) -> std::process::Child {
    Command::new(env!("CARGO_BIN_EXE_eml"))
        .args(["run", "main.em"])
        .current_dir(dir)
        .stdout(stdout)
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap()
}

#[cfg(unix)]
pub(crate) fn sigint(child: &std::process::Child) {
    let pid = libc::pid_t::try_from(child.id()).unwrap();
    // 子はまだ待っていないので、終わっていても pid はほかのプロセスに使い回されていない
    assert_eq!(unsafe { libc::kill(pid, libc::SIGINT) }, 0);
}

#[cfg(unix)]
fn sigterm(child: &std::process::Child) {
    let pid = libc::pid_t::try_from(child.id()).unwrap();
    // 子はまだ待っていないので、終わっていても pid はほかのプロセスに使い回されていない
    assert_eq!(unsafe { libc::kill(pid, libc::SIGTERM) }, 0);
}

#[cfg(unix)]
fn stderr_of(child: &mut std::process::Child) -> String {
    use std::io::Read;
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    stderr
}

/// 1回目の SIGINT で、run は次の安全点で止まり、終了コード 130 で終わる。標準出力はパイプなので 64 KiB ごとにしか
/// 書かれない。パイプが詰まると子は `write` の中で止まって安全点に来ないので、別のスレッドで読み続ける。
#[cfg(unix)]
#[test]
fn an_interrupt_stops_a_running_program_with_130() {
    use std::io::Read;

    let dir = temp_project("cli-sigint-loop", &[("main.em", SPIN)]);
    let mut child = spawn_run(&dir, std::process::Stdio::piped());
    let guard = HangGuard::new(&child);
    let mut stdout = child.stdout.take().unwrap();
    let (first_output, arrived) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut buffer = vec![0; 64 * 1024];
        while let Ok(n @ 1..) = stdout.read(&mut buffer) {
            let _ = first_output.send(n);
        }
    });
    if arrived.recv().is_err() {
        panic!("the program ended before any output arrived");
    }
    sigint(&child);
    let status = guard.wait(&mut child);
    reader.join().unwrap();
    let stderr = stderr_of(&mut child);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status.code(), Some(130), "{stderr}");
    assert!(stderr.contains("interrupted"), "{stderr}");
}

/// 左の子が回り続ける `par`。子のrowは`<Panic>`なので出力できない。親が子の前に標準エラーへ1行書くので、テストは
/// その行を待ってから SIGINT を送れる。
#[cfg(unix)]
const SPIN_IN_PAR: &str = "\
import std.Par

spin : Int -> <Panic> Int
spin n = spin (n + 1)

main : Unit -> <IO, Panic> Unit
main () =
  let (x, y) = Par.par (fn () -> 1) (fn () -> 2)
  eprintln (show (x + y))
  let (a, b) = Par.par (fn () -> spin 0) (fn () -> spin 0)
  println (show (a + b))
";

/// 既定の方針 (`normal`) では、監視のスレッドとworkerはrunの始めに動き始める。合図の行は最初の`par`の後に書くので、
/// 回り続ける`par`のrunも1回目のSIGINTで次の安全点に止まり、終了コード130で終わる (docs/spec/scheduler.mdの「上限と割り込み」)。
#[cfg(unix)]
#[test]
fn an_interrupt_stops_a_par_program_with_130() {
    use std::io::{BufRead, BufReader};

    let dir = temp_project("cli-sigint-par", &[("main.em", SPIN_IN_PAR)]);
    let mut child = spawn_run(&dir, std::process::Stdio::null());
    let guard = HangGuard::new(&child);
    let stderr = child.stderr.take().unwrap();
    let (lines, arrived) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let _ = lines.send(());
            text.push_str(&line);
            text.push('\n');
        }
        text
    });
    if arrived.recv().is_err() {
        panic!("the program ended before it started");
    }
    sigint(&child);
    let status = guard.wait(&mut child);
    let stderr = reader.join().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status.code(), Some(130), "{stderr}");
    assert!(stderr.contains("interrupted"), "{stderr}");
}

/// 眠るタスクしかない run は、空きのループで本物の時計の上限付きの眠りを繰り返す。ループが毎回割り込みを読むので、
/// 1回目の SIGINT で止まり、終了コードは 130 である (docs/spec/io.md の「時計と driver」)。
#[cfg(unix)]
#[test]
fn an_interrupt_stops_a_sleeping_program_with_130() {
    use std::io::{BufRead, BufReader};

    let text = "\
import std.Async

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  eprintln \"sleeping\"
  Async.scope (fn _ -> Async.sleep_ms 100000)
";
    let dir = temp_project("cli-sigint-sleep", &[("main.em", text)]);
    let mut child = spawn_run(&dir, std::process::Stdio::null());
    let guard = HangGuard::new(&child);
    let stderr = child.stderr.take().unwrap();
    let (lines, arrived) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let _ = lines.send(());
            text.push_str(&line);
            text.push('\n');
        }
        text
    });
    if arrived.recv().is_err() {
        panic!("the program ended before it started");
    }
    sigint(&child);
    let status = guard.wait(&mut child);
    let stderr = reader.join().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status.code(), Some(130), "{stderr}");
    assert!(stderr.contains("interrupted"), "{stderr}");
}

/// 読みの中で待つプログラムは、1回目の SIGINT で読みが `EINTR` で戻って止まり、終了コードは 130 である。読みに入る
/// 直前に届いた SIGINT は読みを止めないが、2回目の SIGINT でハンドラがその場で終わらせ、終了コードは同じく 130 である
/// (docs/spec/scheduler.md の「上限と割り込み」)。続けて届いた2つの SIGINT は1つにまとまることがあるので、終わるまで
/// 100 ms ごとに送り続ける。
#[cfg(unix)]
#[test]
fn repeated_interrupts_end_a_program_waiting_in_a_read_with_130() {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::OpenOptionsExt;
    use std::time::Duration;

    let dir = temp_project("cli-sigint-fifo", &[("main.em", READ_FIFO)]);
    let fifo = dir.join("fifo");
    let path = std::ffi::CString::new(fifo.as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
    let mut child = spawn_run(&dir, std::process::Stdio::null());
    let guard = HangGuard::new(&child);
    // 子の `FileIn.open` は書き手が開くまで待つ。読み手のいないパイプを書き込み用に非同期で開くと ENXIO なので、開けた
    // 時点で子は実行を始めている。何も書かずに開いたままにして、子を読みの中で待たせる
    let writer = loop {
        match std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&fifo)
        {
            Ok(writer) => break writer,
            Err(error) if error.raw_os_error() == Some(libc::ENXIO) => {
                if let Some(status) = guard.exited() {
                    panic!("the program ended before it opened the pipe: {status}");
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("{error}"),
        }
    };
    loop {
        sigint(&child);
        std::thread::sleep(Duration::from_millis(100));
        if guard.exited().is_some() {
            break;
        }
    }
    let status = guard.wait(&mut child);
    drop(writer);
    let stderr = stderr_of(&mut child);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status.code(), Some(130), "{stderr}");
}

/// 引数を1行に書く。
const SHOW_ARGS: &str = "\
import std.Env

main : Unit -> <IO, Panic> Unit
main () = println (show (Env.args ()))
";

/// `eml FILE ARGS...` は `eml run FILE ARGS...` と同じで、ファイルより後ろの引数は `-` で始まってもそのまま渡す
/// (docs/spec/stdlib.md の「起動」)。
#[test]
fn a_file_runs_directly_with_its_arguments() {
    let dir = temp_project("cli-args", &[("main.em", SHOW_ARGS)]);
    let direct = eml_in(&dir, &["main.em", "a", "-b", "--c"]);
    let run = eml_in(&dir, &["run", "--debug", "main.em", "x", "--debug"]);
    let check = eml_in(&dir, &["check", "main.em", "--", "x"]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(direct.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&direct.stdout),
        "[\"a\", \"-b\", \"--c\"]\n"
    );
    assert_eq!(run.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "[\"x\", \"--debug\"]\n"
    );
    // サブコマンドの名前はファイルとして読まない
    assert_eq!(check.status.code(), Some(2));
}

/// ファイルの直後の引数が `-` で始まっても、clap のフラグとして読まずにスクリプトへ渡す (docs/spec/stdlib.md の「起動」)。
#[test]
fn a_hyphen_led_first_argument_reaches_the_script() {
    let dir = temp_project("cli-hyphen", &[("main.em", SHOW_ARGS)]);
    let cases: [(&[&str], &str); 4] = [
        (&["main.em", "--help"], "[\"--help\"]\n"),
        (&["main.em", "--debug"], "[\"--debug\"]\n"),
        (&["main.em", "--", "x"], "[\"--\", \"x\"]\n"),
        (&["run", "--debug", "main.em", "-h"], "[\"-h\"]\n"),
    ];
    let outputs: Vec<_> = cases.iter().map(|(args, _)| eml_in(&dir, args)).collect();
    std::fs::remove_dir_all(&dir).unwrap();
    for ((args, expected), output) in cases.iter().zip(&outputs) {
        assert_eq!(output.status.code(), Some(0), "{args:?}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            *expected,
            "{args:?}"
        );
    }
}

/// `-` で始まる最初の引数はフラグとして読むので、綴りを誤ったフラグは使い方の誤りである。
#[test]
fn a_misspelled_flag_is_a_usage_error() {
    assert_eq!(eml(&["--verison"]).status.code(), Some(2));
    assert_eq!(eml(&["--version"]).status.code(), Some(0));
}

/// `--workers` は `run` だけのフラグで、`EML_WORKERS` より先に読む。0 と数でない値は、フラグでも環境変数でも
/// 使い方の誤りである。値を取るフラグは値を次の引数か `=` の後に取り、ファイルは値でない最初の引数で、ファイルより
/// 後ろのフラグはスクリプトに渡す。消したフラグは知らないフラグと同じに扱う (docs/spec/stdlib.md の「起動」)。
#[test]
fn workers_flag_is_accepted_and_rejected() {
    let dir = temp_project("cli-workers", &[("main.em", SHOW_ARGS)]);
    // (引数, 環境変数 EML_WORKERS, 終了コード, 標準出力)
    let cases: [(&[&str], Option<&str>, i32, &str); 25] = [
        (&["run", "--workers", "1", "main.em"], None, 0, "[]\n"),
        (
            &["run", "--workers", "2", "main.em", "a"],
            None,
            0,
            "[\"a\"]\n",
        ),
        (&["run", "--workers=8", "main.em"], None, 0, "[]\n"),
        (
            &["run", "--debug", "--workers", "3", "main.em"],
            None,
            0,
            "[]\n",
        ),
        (&["main.em"], Some("2"), 0, "[]\n"),
        // フラグが環境変数に勝つ
        (&["run", "--workers", "1", "main.em"], Some("0"), 0, "[]\n"),
        (
            &["run", "main.em", "--workers", "0"],
            None,
            0,
            "[\"--workers\", \"0\"]\n",
        ),
        (&["run", "--workers", "0", "main.em"], None, 2, ""),
        (&["run", "--workers", "many", "main.em"], None, 2, ""),
        (&["run", "--workers", "-1", "main.em"], None, 2, ""),
        (&["run", "--workers", "1025", "main.em"], None, 2, ""),
        (&["run", "main.em"], Some("0"), 2, ""),
        (&["run", "main.em"], Some("many"), 2, ""),
        // 上限はrunが受け付ける`eml_heap::MAX_WORKERS`である
        (&["run", "main.em"], Some("1025"), 2, ""),
        (&["repl", "--workers", "2"], None, 2, ""),
        (
            &["run", "--workers", "1", "--debug", "main.em"],
            None,
            0,
            "[]\n",
        ),
        (
            &["main.em", "--workers", "1"],
            None,
            0,
            "[\"--workers\", \"1\"]\n",
        ),
        (
            &["run", "main.em", "--workers"],
            None,
            0,
            "[\"--workers\"]\n",
        ),
        (
            &["run", "--workers", "1", "--workers", "2", "main.em"],
            None,
            2,
            "",
        ),
        (&["run", "--workers"], None, 2, ""),
        (&["run", "--workers", "1"], None, 2, ""),
        (&["--workers", "1", "main.em"], None, 2, ""),
        (&["check", "--workers", "1", "main.em"], None, 2, ""),
        (&["run", "--sched", "normal", "main.em"], None, 2, ""),
        (
            &["run", "main.em", "--sched", "bogus"],
            None,
            0,
            "[\"--sched\", \"bogus\"]\n",
        ),
    ];
    let dir_ref = &dir;
    let outputs: Vec<Output> = std::thread::scope(|scope| {
        let handles: Vec<_> = cases
            .iter()
            .map(|(args, env, _, _)| {
                scope.spawn(move || {
                    let mut command = Command::new(env!("CARGO_BIN_EXE_eml"));
                    command
                        .args(*args)
                        .current_dir(dir_ref)
                        .env_remove("EML_WORKERS");
                    if let Some(value) = env {
                        command.env("EML_WORKERS", value);
                    }
                    command.output().unwrap()
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect()
    });
    std::fs::remove_dir_all(&dir).unwrap();
    for ((args, env, code, stdout), output) in cases.iter().zip(&outputs) {
        let what = format!("{args:?} EML_WORKERS={env:?}: {output:?}");
        assert_eq!(output.status.code(), Some(*code), "{what}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), *stdout, "{what}");
    }
}

/// `--gui`は`native`か`stub`で、`EML_GUI`より先に読む。ほかの値は、フラグでも環境変数でも使い方の誤りで、
/// 環境変数の誤りには`EML_GUI: `を付ける (docs/spec/stdlib.mdの「起動」)。
#[test]
fn a_bogus_gui_backend_is_a_usage_error() {
    let run = |args: &[&str], env: Option<&str>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_eml"));
        command
            .args(args)
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/ui"))
            .env_remove("EML_GUI");
        if let Some(value) = env {
            command.env("EML_GUI", value);
        }
        command.output().unwrap()
    };
    let file = "run/basics/comments_only.em";
    let flag = run(&["run", "--gui", "bogus", file], None);
    assert_eq!(flag.status.code(), Some(2), "{flag:?}");
    assert!(
        String::from_utf8_lossy(&flag.stderr)
            .contains("`bogus` is not a GUI backend (native or stub)"),
        "{flag:?}"
    );
    let env = run(&["run", file], Some("bogus"));
    assert_eq!(env.status.code(), Some(2), "{env:?}");
    assert!(
        String::from_utf8_lossy(&env.stderr)
            .contains("EML_GUI: `bogus` is not a GUI backend (native or stub)"),
        "{env:?}"
    );
    // フラグが環境変数に勝つ
    let flag_wins = run(&["run", "--gui", "stub", file], Some("bogus"));
    assert_eq!(flag_wins.status.code(), Some(0), "{flag_wins:?}");
    assert_eq!(run(&["repl", "--gui", "stub"], None).status.code(), Some(2));
}

/// 筋書きのないstubは、窓を開くと閉じる要求を1回送る。`EML_GUI`でも選べる。
#[cfg(feature = "gui")]
#[test]
fn the_stub_backend_closes_a_window_that_has_no_script() {
    let counter = "run/gui/counter.em";
    let flag = eml(&["run", "--gui", "stub", counter]);
    assert_eq!(flag.status.code(), Some(0), "{flag:?}");
    assert_eq!(String::from_utf8_lossy(&flag.stdout), "final 0\n");
    let output = Command::new(env!("CARGO_BIN_EXE_eml"))
        .args(["run", counter])
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/ui"))
        .env("EML_GUI", "stub")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "final 0\n");
}

/// `run` が持たないフラグも、ファイルより後ろならそのままスクリプトに渡す (docs/spec/stdlib.md の「起動」)。
#[test]
fn flags_after_the_file_go_to_the_script() {
    let dir = temp_project("cli-after-file", &[("main.em", SHOW_ARGS)]);
    let output = eml_in(&dir, &["run", "main.em", "--anything", "x"]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "[\"--anything\", \"x\"]\n"
    );
}

#[test]
fn a_script_reads_the_standard_input_and_writes_the_standard_error() {
    use std::io::Write;
    let text = "import std.Stdin\n\
main : Unit -> <IO, Panic> Unit
main () =
  eprintln \"to stderr\"
  let (line, h) = Stdin.read_line (Stdin.open ())
  println (show line)
  let (rest, h) = Stdin.read_all h
  Stdin.close h
  println rest
";
    let dir = temp_project("cli-stdin", &[("main.em", text)]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_eml"))
        .arg("main.em")
        .current_dir(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"first\r\nrest\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "Some \"first\"\nrest\n\n"
    );
    assert_eq!(String::from_utf8_lossy(&output.stderr), "to stderr\n");
}

/// `Fs.write_text` は実際のディスクに書く。書くファイルを開けなければ `cannot open` の実行時エラーになる。
#[test]
fn a_script_writes_a_file_and_reports_a_failed_write() {
    let write = "import std.Fs\n\
main : Unit -> <IO> Unit
main () =
  Fs.write_text \"out.txt\" \"日本\\n\"
  println (Fs.read_text \"out.txt\")
";
    let fail = "import std.Fs\n\
main : Unit -> <IO> Unit
main () = Fs.write_text \"missing-dir/x.txt\" \"x\"
";
    let dir = temp_project("cli-write", &[("write.em", write), ("fail.em", fail)]);
    let ok = eml_in(&dir, &["write.em"]);
    let bad = eml_in(&dir, &["fail.em"]);
    let written = std::fs::read_to_string(dir.join("out.txt"));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(ok.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&ok.stdout), "日本\n\n");
    assert_eq!(written.unwrap(), "日本\n");
    assert_eq!(bad.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&bad.stderr);
    assert!(
        stderr.starts_with("runtime error: cannot open `missing-dir/x.txt`: not found"),
        "{stderr}"
    );
}

/// `FileOut` は実際のディスクに書く。`close` で書き出し、閉じないまま `exit` しても、ヒープを落とすときの破棄処理が
/// buffer を書き出す。
#[test]
fn a_file_out_is_written_out_at_exit_and_at_the_end() {
    let closed = "import std.FileOut\n\
main : Unit -> <IO> Unit
main () =
  FileOut.close (FileOut.write_line \"1\" (FileOut.create \"log.txt\"))
  FileOut.close (FileOut.write_line \"2\" (FileOut.append \"log.txt\"))
";
    let open = "import std.FileOut\n\
main : Unit -> <IO> Unit
main () =
  let f = FileOut.write_line \"kept\" (FileOut.create \"kept.txt\")
  exit 3
";
    let dir = temp_project("cli-file-out", &[("closed.em", closed), ("open.em", open)]);
    let closed = eml_in(&dir, &["closed.em"]);
    let open = eml_in(&dir, &["open.em"]);
    let log = std::fs::read_to_string(dir.join("log.txt"));
    let kept = std::fs::read_to_string(dir.join("kept.txt"));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(closed.status.code(), Some(0), "{closed:?}");
    assert_eq!(log.unwrap(), "1\n2\n");
    assert_eq!(open.status.code(), Some(3), "{open:?}");
    assert_eq!(kept.unwrap(), "kept\n");
}

/// テストのビルドの `eml` を先頭に置いた `PATH`。子のプロセスが `eml` を探せるようにする。
fn path_with_eml() -> OsString {
    let bin = Path::new(env!("CARGO_BIN_EXE_eml")).parent().unwrap();
    std::env::join_paths(
        std::iter::once(bin.to_path_buf()).chain(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        )),
    )
    .unwrap()
}

/// 1行目が `#!/usr/bin/env eml` の実行できるファイルは、そのまま動かせる。
#[cfg(unix)]
#[test]
fn a_script_with_a_shebang_runs_directly() {
    use std::os::unix::fs::PermissionsExt;
    let text = format!("#!/usr/bin/env eml\n{SHOW_ARGS}");
    let dir = temp_project("cli-shebang", &[("script.em", &text)]);
    let script = dir.join("script.em");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(&script)
        .args(["1", "-2"])
        .env("PATH", path_with_eml())
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "[\"1\", \"-2\"]\n");
}

/// `eml run` の Host (`StdHost`) は、パイプラインの段を OS の pipe でつないで起動する。最後の段の標準出力は、`capture`
/// では pipe に、`run` では eml の標準出力にそのまま出る (docs/spec/stdlib.md の「`Proc`」)。
#[test]
fn a_pipeline_runs_through_the_real_host() {
    let text = "import std.Env\n\
import std.Proc ((.|))
import std.Stdin
import std.String

main : Unit -> <IO, Panic> Unit
main () =
  match Env.args () with
    | [\"tag\"] -> tag (Stdin.open ())
    | _ ->
      let tag = `eml pipe.em tag`
      println (String.trim (Proc.capture (Proc.stdin_text \"a\\nb\\n\" (tag .| tag))))
      println (show (Proc.run (Proc.stdin_text \"c\\n\" (tag .| tag .| tag))))

tag : Stdin.Stdin -> <IO, Panic> Unit
tag h =
  match Stdin.read_line h with
    | (Some line, h) ->
      println \"> \\{line}\"
      tag h
    | (None, h) -> Stdin.close h
";
    let dir = temp_project("cli-pipeline", &[("pipe.em", text)]);
    let output = Command::new(env!("CARGO_BIN_EXE_eml"))
        .arg("pipe.em")
        .env("PATH", path_with_eml())
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "> > a\n> > b\n> > > c\n0\n"
    );
}

/// UTF-8 でない引数と環境変数の値は、読んだときに実行時エラーにする。
#[test]
fn arguments_and_variables_that_are_not_utf8_are_runtime_errors() {
    use std::ffi::OsStr;
    let get = "import std.Env\n\
main : Unit -> <IO> Unit
main () = println (show (Env.get \"BAD\"))
";
    let dir = temp_project("cli-not-utf8", &[("args.em", SHOW_ARGS), ("get.em", get)]);
    let bad = not_utf8();
    let bad = bad.as_os_str();
    let eml = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_eml"));
        command.current_dir(&dir);
        command
    };
    let args = eml()
        .args([OsStr::new("args.em"), OsStr::new("ok"), bad])
        .output()
        .unwrap();
    let get = eml().arg("get.em").env("BAD", bad).output().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(args.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&args.stderr)
            .starts_with("runtime error: argument 1 is not valid UTF-8\n"),
        "{args:?}"
    );
    assert_eq!(get.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&get.stderr)
            .starts_with("runtime error: environment variable `BAD` is not valid UTF-8\n"),
        "{get:?}"
    );
}

/// 子のプロセスを待つ間にSIGINTが来ると、子が終わった後で止まり、終了コード130で終わる。OSは端末のCtrl-Cをグループの
/// プロセスごとに別々に届け、emlが受け取る前に子が終わるとrunは自分の終了コードで終わることがあるので、emlに送ってから
/// 子に送る。子もSIGINTで終わるので、emlは待ちから戻る。子が標準エラーに書いたプロセスの番号を読んで、子が動いてから送る
/// (docs/spec/stdlib.mdの「`Proc`」)。
#[cfg(unix)]
#[test]
fn an_interrupt_stops_a_program_waiting_for_a_child_with_130() {
    use std::io::{BufRead, BufReader, Read};

    let text = "import std.Proc\n\
main : Unit -> <IO, Panic> Unit
main () = println (show (Proc.run `sh -c 'echo $$ >&2; exec sleep 30'`))
";
    let dir = temp_project("cli-sigint-child", &[("main.em", text)]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_eml"))
        .arg("main.em")
        .current_dir(&dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let guard = HangGuard::new(&child);
    let mut stderr = BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    stderr.read_line(&mut line).unwrap();
    let grandchild: libc::pid_t = line
        .trim_end()
        .parse()
        .unwrap_or_else(|_| panic!("not a process ID: {line:?}"));
    let eml = libc::pid_t::try_from(child.id()).unwrap();
    // 子はテストが送るまで終わらず、emlはその後でしか回収しないので、子の番号はほかのプロセスに使い回されていない
    assert_eq!(unsafe { libc::kill(eml, libc::SIGINT) }, 0);
    assert_eq!(unsafe { libc::kill(grandchild, libc::SIGINT) }, 0);
    let status = guard.wait(&mut child);
    let mut rest = String::new();
    stderr.read_to_string(&mut rest).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status.code(), Some(130), "{rest}");
    assert!(rest.starts_with("runtime error: interrupted\n"), "{rest}");
}

/// workerが2つのとき、`Async.start`のタスク (worker 1) と`Async.start_on_main`のタスク (メインのworker) が始めた子は、
/// SIGTERMを塞がずに始まるので、自分にSIGTERMを送るシェルは143で終わり、何も書かない。`eml run`のHost
/// (`script_host`) が子を作るフックで塞ぎを外す道を通る (docs/spec/stdlib.mdの「`Proc`」)。
#[cfg(unix)]
#[test]
fn children_of_tasks_off_worker_0_start_with_signals_unblocked() {
    let text = "\
import std.Async (Async)
import std.Async
import std.Exec
import std.Proc

report : String -> Unit -> <IO, Async> Unit
report name () =
  let (out, code) = Proc.output `sh -c 'kill -TERM $$; echo survived'`
  println \"\\{name} Proc: \\{show out} exit \\{show code}\"
  let (out, code) = Exec.output `sh -c 'kill -TERM $$; echo survived'`
  println \"\\{name} Exec: \\{show out} exit \\{show code}\"

body : Unit -> <IO, Panic, Async> Unit
body () =
  Async.await (Async.start (report \"started\"))
  Async.await (Async.start_on_main (report \"main-worker\"))

main : Unit -> <IO, Panic, Async> Unit
main () = body ()
";
    let dir = temp_project("cli-child-signals", &[("main.em", text)]);
    let output = eml_in(&dir, &["run", "--workers", "2", "main.em"]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "started Proc: \"\" exit 143\n\
started Exec: \"\" exit 143\n\
main-worker Proc: \"\" exit 143\n\
main-worker Exec: \"\" exit 143\n",
        "{output:?}"
    );
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

/// `Exec.wait` で待つプログラムは、SIGINT を eml だけに送っても、次の安全点で止まり、終了コード 130 で終わる。待ちは
/// driver の中にあり、タスクのスレッドは OS の中で止まらないためである。巻き戻しが落とす子は kill するので、30 秒
/// 眠る子を待たない。子が標準エラーに書いた行を読んで、子が動いてから送る (docs/spec/stdlib.md の「`std.Exec`」)。
#[cfg(unix)]
#[test]
fn an_interrupt_stops_a_program_waiting_in_exec_wait_with_130() {
    use std::io::{BufRead, BufReader, Read};

    let text = "\
import std.Async (Async)
import std.Async
import std.Exec

main : Unit -> <IO, Panic, Async> Unit
main () = println (show (Async.scope (fn _ -> Exec.run `sh -c 'echo started >&2; exec sleep 30'`)))
";
    let dir = temp_project("cli-sigint-exec", &[("main.em", text)]);
    let mut child = spawn_run(&dir, std::process::Stdio::null());
    let guard = HangGuard::new(&child);
    let mut stderr = BufReader::new(child.stderr.take().unwrap());
    let mut started = String::new();
    stderr.read_line(&mut started).unwrap();
    assert_eq!(started, "started\n");
    sigint(&child);
    let status = guard.wait(&mut child);
    let mut rest = String::new();
    stderr.read_to_string(&mut rest).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status.code(), Some(130), "{rest}");
    assert!(rest.starts_with("runtime error: interrupted"), "{rest}");
}

/// 標準入力の読みの中で待つプログラムも、`FileIn.read_all` と同じく SIGINT で止まり、終了コードは 130 である。読みに入る
/// 直前に届いた SIGINT は読みを止めないので、終わるまで 100 ms ごとに送り続ける (2回目の SIGINT はその場で終わらせる。
/// `repeated_interrupts_end_a_program_waiting_in_a_read_with_130` と同じ)。
#[cfg(unix)]
#[test]
fn repeated_interrupts_end_a_program_waiting_for_the_standard_input_with_130() {
    use std::io::{BufRead, BufReader};
    use std::time::Duration;

    let text = "import std.Stdin\n\
main : Unit -> <IO, Panic> Unit
main () =
  eprintln \"ready\"
  let (line, h) = Stdin.read_line (Stdin.open ())
  Stdin.close h
  println (show line)
";
    let dir = temp_project("cli-sigint-stdin", &[("main.em", text)]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_eml"))
        .arg("main.em")
        .current_dir(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let guard = HangGuard::new(&child);
    // 書き手を開いたままにして、読みを待たせる
    let writer = child.stdin.take();
    // ハンドラを入れる前の SIGINT はプロセスを殺すので、スクリプトが書いた行を読んでから送る
    let mut ready = String::new();
    BufReader::new(child.stderr.as_mut().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert_eq!(ready, "ready\n");
    loop {
        sigint(&child);
        std::thread::sleep(Duration::from_millis(100));
        if guard.exited().is_some() {
            break;
        }
    }
    let status = guard.wait(&mut child);
    drop(writer);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status.code(), Some(130));
}

/// 待つタスクのない SIGTERM は、割り込みと同じ止め方で run を止め、終了コードは 143 である。眠るタスクしかない run は
/// 空きのループの上限付きの眠りの後に止める語を読むので、1回目の SIGTERM で止まる (docs/spec/scheduler.md の「上限と割り込み」)。
#[cfg(unix)]
#[test]
fn a_terminate_ends_an_idle_program_with_143() {
    use std::io::{BufRead, BufReader};

    let text = "\
import std.Async

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  eprintln \"ready\"
  Async.sleep_ms 600000
";
    let dir = temp_project("cli-sigterm-sleep", &[("main.em", text)]);
    let mut child = spawn_run(&dir, std::process::Stdio::null());
    let guard = HangGuard::new(&child);
    let mut stderr = BufReader::new(child.stderr.take().unwrap());
    // ハンドラを入れる前の SIGTERM はプロセスを殺すので、スクリプトが書いた行を読んでから送る
    let mut ready = String::new();
    stderr.read_line(&mut ready).unwrap();
    assert_eq!(ready, "ready\n");
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        for line in stderr.lines().map_while(Result::ok) {
            text.push_str(&line);
            text.push('\n');
        }
        text
    });
    sigterm(&child);
    let status = guard.wait(&mut child);
    let stderr = reader.join().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status.code(), Some(143), "{stderr}");
    // 安全点で止めたので、文言の後には止めたときの関数の名前が続く (docs/spec/scheduler.md の「誤り、止めること、終わり」)
    assert!(
        stderr.starts_with("runtime error: terminated in `"),
        "{stderr}"
    );
}

/// 2つの worker の `eml run` で、worker 1 に置いたタスクが眠る間に届いた、待つタスクのないシグナルは run を止める。
/// 終了コードはシグナルの種類で決まり、置き方によらない (docs/spec/scheduler.md の「上限と割り込み」)。
#[cfg(unix)]
fn an_unheard_signal_stops_a_program_with_a_task_on_worker_1(
    name: &str,
    send: fn(&std::process::Child),
    code: i32,
) {
    let text = "\
import std.Async

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () ->
    eprintln \"ready\"
    Async.sleep_ms 600000)
  Async.await t
";
    let dir = temp_project(name, &[("main.em", text)]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_eml"))
        .args(["run", "--workers", "2", "main.em"])
        .current_dir(&dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let guard = HangGuard::new(&child);
    let lines = read_after_ready(&mut child);
    send(&child);
    let status = guard.wait(&mut child);
    let rest: Vec<String> = lines.iter().collect();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status.code(), Some(code), "{rest:?}");
}

#[cfg(unix)]
#[test]
fn an_unheard_terminate_stops_a_program_with_a_task_on_worker_1_with_143() {
    an_unheard_signal_stops_a_program_with_a_task_on_worker_1("cli-sigterm-worker-1", sigterm, 143);
}

#[cfg(unix)]
#[test]
fn an_unheard_interrupt_stops_a_program_with_a_task_on_worker_1_with_130() {
    an_unheard_signal_stops_a_program_with_a_task_on_worker_1("cli-sigint-worker-1", sigint, 130);
}

/// 4つのworkerの`eml run` (既定の方針と本物の時計) で、16の計算のタスクと、ループバックのリスナーのタスクが
/// workerに散り、クライアントとの1往復を終える。各workerが自分のdriverを持つrunである (docs/spec/io.mdの
/// 「時計と driver」)。止まりの見張りは止まったテストを終わらせるだけで、時間は確かめない。
#[cfg(unix)]
#[test]
fn eml_run_spreads_tasks_over_four_workers() {
    use std::io::Read;

    let text = "\
import std.Async (Async)
import std.Async
import std.Bytes
import std.Net
import std.String

fib : Int -> <Panic> Int
fib n = if n < 2 then n else fib (n - 1) + fib (n - 2)

start_all : Int -> <IO, Panic, Async> List (Async.Task Int)
start_all n = if n == 0 then [] else Async.start (fn () -> fib (n + 4)) :: start_all (n - 1)

sum_all : List (Async.Task Int) -> Int -> <IO, Panic, Async> Int
sum_all ts acc = match ts with
  | [] -> acc
  | t :: rest -> sum_all rest (acc + Async.await t)

drain : Bytes -> Net.TcpStream -> <IO, Panic, Async> (Bytes, Net.TcpStream)
drain buf s =
  let n = Bytes.length buf
  let (buf, s) = Net.read_chunk buf s
  if Bytes.length buf == n then (buf, s) else drain buf s

main : Unit -> <IO, Panic, Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let server = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    let (buf, s) = drain (Bytes.of_string \"echo: \") s
    let (_, s) = Net.write_bytes buf s
    Net.close s)
  let ts = start_all 16
  let a = Net.connect \"127.0.0.1\" port
  let a = Net.shutdown_write (Net.write \"ping\" a)
  let (buf, a) = drain (Bytes.empty ()) a
  Net.close a
  Async.await server
  println (show (sum_all ts 0))
  println (String.decode buf)
";
    let dir = temp_project("cli-four-workers", &[("main.em", text)]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_eml"))
        .args(["run", "--workers", "4", "main.em"])
        .current_dir(&dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let guard = HangGuard::new(&child);
    let status = guard.wait(&mut child);
    let mut stdout = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut stdout)
        .unwrap();
    let stderr = stderr_of(&mut child);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status.code(), Some(0), "{stderr}");
    assert_eq!(stdout, "17703\necho: ping\n", "{stderr}");
}

/// 標準入力の読みの中で待つプログラムも SIGTERM で止まり、終了コードは 143 である。読みに入る直前に届いた SIGTERM は
/// 読みを止めないが、2回目の SIGTERM でハンドラがその場で終わらせ、終了コードは同じく 143 である。そのため、終わるまで
/// 100 ms ごとに送り続ける (`repeated_interrupts_end_a_program_waiting_for_the_standard_input_with_130` と同じ)。
#[cfg(unix)]
#[test]
fn repeated_terminates_end_a_program_waiting_for_the_standard_input_with_143() {
    use std::io::{BufRead, BufReader};
    use std::time::Duration;

    let text = "import std.Stdin\n\
main : Unit -> <IO, Panic> Unit
main () =
  eprintln \"ready\"
  let (line, h) = Stdin.read_line (Stdin.open ())
  Stdin.close h
  println (show line)
";
    let dir = temp_project("cli-sigterm-stdin", &[("main.em", text)]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_eml"))
        .arg("main.em")
        .current_dir(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let guard = HangGuard::new(&child);
    // 書き手を開いたままにして、読みを待たせる
    let writer = child.stdin.take();
    // ハンドラを入れる前の SIGTERM はプロセスを殺すので、スクリプトが書いた行を読んでから送る
    let mut ready = String::new();
    BufReader::new(child.stderr.as_mut().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert_eq!(ready, "ready\n");
    loop {
        sigterm(&child);
        std::thread::sleep(Duration::from_millis(100));
        if guard.exited().is_some() {
            break;
        }
    }
    let status = guard.wait(&mut child);
    drop(writer);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status.code(), Some(143));
}

/// `ready` の行を読んでから、残りの標準エラーを別のスレッドで読み続ける。ハンドラを入れる前のシグナルはプロセスを殺すので、
/// シグナルを送るのは `ready` の後にする。
#[cfg(unix)]
fn read_after_ready(child: &mut std::process::Child) -> std::sync::mpsc::Receiver<String> {
    use std::io::{BufRead, BufReader};

    let mut stderr = BufReader::new(child.stderr.take().unwrap());
    let mut ready = String::new();
    stderr.read_line(&mut ready).unwrap();
    assert_eq!(ready, "ready\n");
    let (lines, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in stderr.lines().map_while(Result::ok) {
            if lines.send(line).is_err() {
                return;
            }
        }
    });
    received
}

/// `eml run`では、SIGTERMは`Signal.wait Terminate`で待つタスクに届き、runは続く (docs/spec/stdlib.mdの
/// 「`std.Signal`」)。`eml run`の逐次の方針でworkerを1つに固め、`yield_now`で待ち手に順を渡すので、待ち手が
/// 待ちに入ってから`ready`を書く。逐次の方針は自分からは切り替えないので、この順は崩れない。
#[cfg(unix)]
#[test]
fn a_terminate_reaches_a_waiting_task() {
    let text = "\
import std.Async
import std.Signal

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () ->
    Signal.wait Signal.Terminate
    eprintln \"got\")
  Async.yield_now ()
  eprintln \"ready\"
  Async.await t
";
    let dir = temp_project("cli-sigterm-wait", &[("main.em", text)]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_eml"))
        .args(["run", "--workers", "1", "main.em"])
        .current_dir(&dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let guard = HangGuard::new(&child);
    let lines = read_after_ready(&mut child);
    sigterm(&child);
    let status = guard.wait(&mut child);
    let rest: Vec<String> = lines.iter().collect();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status.code(), Some(0), "{rest:?}");
    assert_eq!(rest, ["got"]);
}

/// 届けた後のシグナルは1回目として扱う。待つタスクがもういないので、2回目の Ctrl-C は run を止め、終了コードは 130 で
/// ある (docs/spec/scheduler.md の「上限と割り込み」)。worker を1つに固め、`yield_now` で待ち手に順を渡す。順が崩れうるのは、
/// `a_terminate_reaches_a_waiting_task` と同じく、待ち手が待ちに入る前にプロセスが1刻み以上止まったときだけである。
#[cfg(unix)]
#[test]
fn an_interrupt_after_a_delivered_one_ends_the_program_with_130() {
    let text = "\
import std.Async
import std.Signal

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () ->
    Signal.wait Signal.Interrupt
    eprintln \"got\")
  Async.yield_now ()
  eprintln \"ready\"
  Async.await t
  Async.sleep_ms 600000
";
    let dir = temp_project("cli-sigint-delivered", &[("main.em", text)]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_eml"))
        .args(["run", "--workers", "1", "main.em"])
        .current_dir(&dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let guard = HangGuard::new(&child);
    let lines = read_after_ready(&mut child);
    sigint(&child);
    let got = lines.recv();
    assert_eq!(got.as_deref(), Ok("got"), "the waiting task did not wake");
    // `got` は届けた後にしか書かれず、届けた集める地点が見張りの語も空にしている
    sigint(&child);
    let status = guard.wait(&mut child);
    let rest: Vec<String> = lines.iter().collect();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status.code(), Some(130), "{rest:?}");
    // 眠る main の空きのループが止めるので、誤りには切り替えに入った命令の位置が付き、文言の後にその関数の名前が続く
    // (docs/spec/io.md の「時計と driver」)
    assert!(
        rest.first()
            .is_some_and(|line| line.starts_with("runtime error: interrupted in `")),
        "{rest:?}"
    );
}

/// 待つタスクがいても、workerが標準入力の読みで止まっていれば、シグナルは読みが戻るまで届かない。届けていない間の
/// 2回目のシグナルは、ハンドラがその場で終わらせる (docs/spec/scheduler.mdの「上限と割り込み」)。workerを1つに固め、
/// `yield_now`で待ち手に順を渡す。
#[cfg(unix)]
fn a_second_signal_ends_a_program_whose_waiter_cannot_be_reached(
    name: &str,
    kind: &str,
    send: fn(&std::process::Child),
    code: i32,
) {
    use std::time::Duration;

    let text = format!(
        "\
import std.Async
import std.Signal
import std.Stdin

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.spawn (fn () -> Signal.wait Signal.{kind})
  Async.yield_now ()
  eprintln \"ready\"
  let (line, h) = Stdin.read_line (Stdin.open ())
  Stdin.close h
  println (show line)
"
    );
    let dir = temp_project(name, &[("main.em", &text)]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_eml"))
        .args(["run", "--workers", "1", "main.em"])
        .current_dir(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let guard = HangGuard::new(&child);
    // 書き手を開いたままにして、読みを待たせる
    let writer = child.stdin.take();
    let lines = read_after_ready(&mut child);
    loop {
        send(&child);
        std::thread::sleep(Duration::from_millis(100));
        if guard.exited().is_some() {
            break;
        }
    }
    let status = guard.wait(&mut child);
    drop(writer);
    let rest: Vec<String> = lines.iter().collect();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status.code(), Some(code), "{rest:?}");
    // ハンドラの `_exit` は何も書かない。止める語で止まったのなら、実行時エラーの文言が出る
    assert!(rest.is_empty(), "{rest:?}");
}

#[cfg(unix)]
#[test]
fn a_second_ctrl_c_ends_a_program_whose_waiter_cannot_be_reached() {
    a_second_signal_ends_a_program_whose_waiter_cannot_be_reached(
        "cli-sigint-unreached",
        "Interrupt",
        sigint,
        130,
    );
}

#[cfg(unix)]
#[test]
fn a_second_terminate_ends_a_program_whose_waiter_cannot_be_reached() {
    a_second_signal_ends_a_program_whose_waiter_cannot_be_reached(
        "cli-sigterm-unreached",
        "Terminate",
        sigterm,
        143,
    );
}

/// 標準出力を受け継ぐ `run (merge_stderr c)` の子は、標準エラーを eml の標準出力に書く。`before` が子の行より前に
/// 並ぶのは、起動の前に標準出力を書き出す規則による (docs/spec/stdlib.md の「`Proc`」の「起動」)。
#[test]
fn a_run_child_with_merged_errors_writes_them_to_the_standard_output() {
    let main = "import std.Proc\n\
main : Unit -> <IO, Panic> Unit
main () =
  println \"before\"
  println \"exit \\{show (Proc.run (Proc.merge_stderr `eml run child.em`))}\"
";
    let child = "main : Unit -> <IO> Unit\nmain () =\n  eprintln \"child error\"\n  exit 3\n";
    let dir = temp_project("cli-merged-run", &[("main.em", main), ("child.em", child)]);
    let output = Command::new(env!("CARGO_BIN_EXE_eml"))
        .args(["run", "main.em"])
        .env("PATH", path_with_eml())
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "before\nchild error\nexit 3\n"
    );
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

/// 動いている OS の C の数学のライブラリ。`--link` の VALUE に渡す。
#[cfg(target_os = "linux")]
pub const LIBM: &str = "libm.so.6";
#[cfg(target_os = "macos")]
pub const LIBM: &str = "libm.dylib";
#[cfg(windows)]
pub const LIBM: &str = "ucrtbase.dll";

/// つなげないプログラムのファイルは `tests/ffi` に置き、UI テストには入れない。つなぐ失敗は実行時エラーでないので、
/// UI の run-fail の道に載らないためである。
fn eml_ffi(args: &[&str]) -> Output {
    eml_in(
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/ffi")),
        args,
    )
}

#[test]
fn a_c_program_runs_through_the_binary() {
    let output = eml(&["run", "run/ffi/libm_sqrt.em"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "3\n");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

/// `--link KEY=VALUE` は、`link` に KEY と書いたライブラリの代わりに VALUE を開く (docs/spec/native.md の「`--link`」)。
#[test]
fn link_override_replaces_the_library() {
    let main = "link on linux \"eml_override_me\"
link on macos \"eml_override_me\"
link on windows \"eml_override_me\"

extern \"C\" pure sqrt : Float -> Float

main : Unit -> <IO> Unit
main () = println (show (sqrt 16.0))
";
    let dir = temp_project("cli-link-override", &[("main.em", main)]);
    let overridden = format!("eml_override_me={LIBM}");
    let replaced = eml_in(&dir, &["run", "--link", &overridden, "main.em"]);
    let written = eml_in(&dir, &["run", "main.em"]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(replaced.status.code(), Some(0), "{replaced:?}");
    assert_eq!(String::from_utf8_lossy(&replaced.stdout), "4.0\n");
    assert_eq!(String::from_utf8_lossy(&replaced.stderr), "");
    assert_eq!(written.status.code(), Some(2), "{written:?}");
    assert_eq!(
        String::from_utf8_lossy(&written.stderr),
        "link error: library \"eml_override_me\" was not found\n"
    );
}

/// `run` は、どの `link` の item にも書いていない KEY を書き誤りとして断る。C の関数のないプログラムでも同じである。
#[test]
fn an_unknown_link_key_is_a_link_error() {
    for file in ["run/ffi/libm_sqrt.em", "run/basics/comments_only.em"] {
        let output = eml(&["run", "--link", "eml_unwritten=libm.so.6", file]);
        assert_eq!(output.status.code(), Some(2), "{file}: {output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "", "{file}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            "link error: --link names no library \"eml_unwritten\" linked by a C declaration the compiled program keeps\n",
            "{file}"
        );
    }
}

/// `=` のない値と、空の KEY か VALUE は、`run` でも `repl` でも使い方の誤りである (docs/spec/stdlib.md の「起動」)。
#[test]
fn a_malformed_link_flag_is_a_usage_error() {
    for value in ["libm", "=libm", "libm="] {
        for command in ["run", "repl"] {
            let output = eml(&[command, "--link", value, "run/ffi/libm_sqrt.em"]);
            assert_eq!(
                output.status.code(),
                Some(2),
                "{command} {value}: {output:?}"
            );
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.contains(&format!("`{value}` is not KEY=VALUE")),
                "{command} {value}: {stderr}"
            );
        }
    }
}

/// `eml check` はライブラリを開かないので、開けないライブラリを書いたファイルも通る。
#[test]
fn check_loads_no_library() {
    let output = eml_ffi(&["check", "missing_library.em"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

/// つなぐ失敗の文言は OS によらない (docs/spec/native.md の「ライブラリと記号」)。
#[test]
fn a_missing_library_is_a_link_error() {
    let output = eml_ffi(&["run", "missing_library.em"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "link error: library \"eml_no_such_library\" was not found\n"
    );
}

#[test]
fn a_missing_symbol_is_a_link_error() {
    let output = eml_ffi(&["run", "missing_symbol.em"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "link error: symbol \"no_such_symbol\" was not found\n"
    );
}

/// BLAS を開く例のファイルは `tests/blas` に置く。ライブラリを入れていない機械では流せないので、UI テストには入れない。
fn eml_blas(file: &str) -> Output {
    eml_in(
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/blas")),
        &["run", file],
    )
}

#[test]
#[ignore = "needs a BLAS library"]
fn blas_dgemm() {
    let output = eml_blas("dgemm.em");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "19\n22\n43\n50\n");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

/// `eml.exe`のメインのスレッドはフロントエンドのために8 MiBを予約する (`crates/eml_cli/build.rs`の`/STACK`)。PEの
/// 見出しの`SizeOfStackReserve`を読む。`e_lfanew`は0x3Cにあり、PE32+の任意の見出しは署名とCOFFの見出しの24バイト
/// 後に始まり、`SizeOfStackReserve`はその72バイト目のu64である (docs/implementation/testing.md の「OS ごとのテスト」)。
#[cfg(windows)]
#[test]
fn eml_exe_reserves_an_8_mib_main_stack() {
    let image = std::fs::read(env!("CARGO_BIN_EXE_eml")).unwrap();
    let u32_at = |at: usize| u32::from_le_bytes(image[at..at + 4].try_into().unwrap()) as usize;
    let pe = u32_at(0x3C);
    assert_eq!(&image[pe..pe + 4], b"PE\0\0");
    let optional = pe + 24;
    assert_eq!(
        u16::from_le_bytes(image[optional..optional + 2].try_into().unwrap()),
        0x20B,
        "not PE32+"
    );
    let reserve = u64::from_le_bytes(image[optional + 72..optional + 80].try_into().unwrap());
    assert_eq!(reserve, 8 << 20);
}

#[test]
#[ignore = "needs Accelerate"]
#[cfg(target_os = "macos")]
fn blas_dgesv() {
    let output = eml_blas("dgesv_ilp64.em");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "8\n14\n0\n");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

/// 環境変数を呼び手から引き継がない run。
fn isolated(args: &[&str], dir: &Path, env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_eml"));
    command
        .args(args)
        .current_dir(dir)
        .env_remove("EML_WORKERS")
        .env_remove("EML_GUI");
    for (name, value) in env {
        command.env(name, value);
    }
    command.output().unwrap()
}

/// `isolated`の run の引数と環境変数。
type Case<'a> = (&'a [&'a str], &'a [(&'a str, &'a str)]);

/// 独立した run を並べて流し、プロセスの起動を待つ時間を重ねる。
fn isolated_each(cases: &[Case], dir: &Path) -> Vec<Output> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = cases
            .iter()
            .map(|(args, env)| scope.spawn(|| isolated(args, dir, env)))
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect()
    })
}

const COUNTED: &str = "import std.List\n\nmain : Unit -> <IO, Panic> Unit\nmain () = println (show (List.length [1, 2, 3]))\n";

const PAR: &str = "import std.Par\n\nmain : Unit -> <IO, Panic> Unit\nmain () =\n  let (a, b) = Par.par (fn () -> 1) (fn () -> 2)\n  println (show (a + b))\n";

/// `--load-only`は検査とコンパイルとロードをして、`main`を実行せずに終了コード0で終わる。
#[test]
fn load_only_loads_without_running_main() {
    let dir = temp_project(
        "load-only",
        &[(
            "a.em",
            "main : Unit -> <IO> Unit\nmain () = println \"hello\"\n",
        )],
    );
    let outputs = isolated_each(
        &[
            (&["run", "--load-only", "a.em"], &[]),
            (&["run", "--load-only", "--debug", "a.em"], &[]),
        ],
        &dir,
    );
    for output in outputs {
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 誤りのあるファイルは、フラグがないときと同じに診断を出して終了コード1で終わる。
#[test]
fn load_only_still_reports_errors() {
    let dir = temp_project("load-only-errors", &[("a.em", "main () = 1 +\n")]);
    let outputs = isolated_each(&[(&["run", "--load-only", "a.em"], &[])], &dir);
    for output in outputs {
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("[E0011]"),
            "{output:?}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `--stats`の`stats:`の行から、`skipped`の欄を除いたもの。プログラムは`3`を出して成功する。
fn stats_without(dir: &Path, args: &[&str], skipped: &[&str]) -> String {
    let output = isolated(args, dir, &[]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "3\n");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let line = stderr
        .lines()
        .find_map(|line| line.strip_prefix("stats: "))
        .unwrap_or_else(|| panic!("no stats line: {stderr}"))
        .to_string();
    line.split(' ')
        .filter(|field| {
            let name = field.split('=').next().unwrap_or_default();
            !skipped.contains(&name)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `--stats`は検査モードの数を出す。そのすべての欄を、固定した行と比べる (docs/spec/native.mdの「検査モード」)。
#[test]
fn stats_of_a_counted_program() {
    let dir = temp_project("stats-counted", &[("a.em", COUNTED)]);
    let stats = stats_without(&dir, &["run", "--stats", "a.em"], &[]);
    assert_eq!(
        stats,
        "evidence_steps=0 yields=0 yield_frames=0 unwound_frames=0 string_bytes_copied=1 \
         rc_increments=0 rc_decrements=4 boxes=3 unboxes=0 allocations=5 reuses=0 peak_objects=4 \
         tasks=0 parks=0 dropped_failures=0 cancels=0 timers=0 shared_objects=0 promotions=0 \
         channel_ops=0 channel_waits=0 channels_swept=0 completions=0"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 4つのworkerの`--stats`を、スケジュールで決まる欄を除いて、固定した行と比べる。除くのは`peak_objects`と`cancels`
/// (docs/implementation/testing.mdの「workerとseed」) である。
#[test]
fn stats_at_four_workers() {
    let dir = temp_project("stats-four", &[("a.em", PAR)]);
    let stats = stats_without(
        &dir,
        &["run", "--stats", "--workers", "4", "a.em"],
        &["peak_objects", "cancels"],
    );
    assert_eq!(
        stats,
        "evidence_steps=0 yields=0 yield_frames=0 unwound_frames=0 string_bytes_copied=1 \
         rc_increments=0 rc_decrements=2 boxes=2 unboxes=2 allocations=3 reuses=0 tasks=0 \
         parks=0 dropped_failures=0 timers=0 shared_objects=0 promotions=0 channel_ops=0 \
         channel_waits=0 channels_swept=0 completions=0"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

const TASKS_AND_PAR: &str = "\
import std.Async (Async)
import std.Async
import std.Par

fib : Int -> <Panic> Int
fib n = if n < 2 then n else fib (n - 1) + fib (n - 2)

start_all : Int -> <IO, Panic, Async> List (Async.Task Int)
start_all n = if n == 0 then [] else Async.start (fn () -> fib (n + 4)) :: start_all (n - 1)

sum_all : List (Async.Task Int) -> Int -> <IO, Panic, Async> Int
sum_all ts acc = match ts with
  | [] -> acc
  | t :: rest -> sum_all rest (acc + Async.await t)

main : Unit -> <IO, Panic, Async> Unit
main () =
  let (a, b) = Par.par (fn () -> fib 15) (fn () -> fib 16)
  println (show (a + b))
  println (show (sum_all (start_all 8) 0))
";

/// `--workers 4`のrunは、タスクと`par`の子をworkerに置いて流し、同じ結果を出す (docs/spec/stdlib.mdの「起動」)。
#[test]
fn runs_at_four_workers() {
    let dir = temp_project("four-workers", &[("a.em", TASKS_AND_PAR)]);
    let output = isolated(&["run", "--workers", "4", "a.em"], &dir, &[]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1597\n369\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `--workers`がなければ`EML_WORKERS`を読む。フラグが環境変数に勝ち、誤った値は環境変数を
/// 名指す使い方の誤りである (docs/spec/stdlib.mdの「起動」)。
#[test]
fn takes_eml_workers() {
    let dir = temp_project("eml-workers", &[("a.em", TASKS_AND_PAR)]);
    let outputs = isolated_each(
        &[
            (&["run", "a.em"], &[("EML_WORKERS", "4")]),
            (&["run", "--workers", "4", "a.em"], &[("EML_WORKERS", "0")]),
            (&["run", "a.em"], &[("EML_WORKERS", "0")]),
        ],
        &dir,
    );
    for output in &outputs[..2] {
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "1597\n369\n");
    }
    let refused = &outputs[2];
    assert_eq!(refused.status.code(), Some(2), "{refused:?}");
    assert!(refused.stdout.is_empty(), "{refused:?}");
    assert!(
        String::from_utf8_lossy(&refused.stderr)
            .contains("EML_WORKERS: the number of workers must be at least 1"),
        "{refused:?}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `--gui stub`はstubのbackendを開く。窓は閉じる要求を1回受ける (docs/spec/stdlib.mdの「起動」)。
#[cfg(feature = "gui")]
#[test]
fn opens_the_stub_gui() {
    let ui = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/ui"));
    let counter = "run/gui/counter.em";
    let outputs = isolated_each(
        &[
            (&["run", "--gui", "stub", counter], &[]),
            // `--gui`が`EML_GUI`に勝つ
            (&["run", "--gui", "stub", counter], &[("EML_GUI", "bogus")]),
        ],
        ui,
    );
    for output in &outputs {
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "final 0\n");
    }
}

/// `--gui`がなければ`EML_GUI`を読む。誤った値は環境変数を名指す使い方の誤りである
/// (docs/spec/stdlib.mdの「起動」)。
#[cfg(feature = "gui")]
#[test]
fn takes_eml_gui() {
    let ui = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/ui"));
    let counter = "run/gui/counter.em";
    let outputs = isolated_each(
        &[
            (&["run", counter], &[("EML_GUI", "stub")]),
            (&["run", counter], &[("EML_GUI", "bogus")]),
        ],
        ui,
    );
    let stub = &outputs[0];
    assert_eq!(stub.status.code(), Some(0), "{stub:?}");
    assert_eq!(String::from_utf8_lossy(&stub.stdout), "final 0\n");
    let refused = &outputs[1];
    assert_eq!(refused.status.code(), Some(2), "{refused:?}");
    assert!(refused.stdout.is_empty(), "{refused:?}");
    assert!(
        String::from_utf8_lossy(&refused.stderr)
            .contains("EML_GUI: `bogus` is not a GUI backend (native or stub)"),
        "{refused:?}"
    );
}

/// 50万段の再帰をする固定したタスク。ネイティブのコードは1段におよそ32バイトを使うので、およそ16 MiBが要る。Linuxの
/// 最初のスレッドの8 MiBより多く、macOSの`eml`が最初のスレッドにリンクする64 MiBよりずっと少ない。
const DEEP_PINNED: &str = "\
import std.Async (Async)

deep : Int -> <Panic> Int
deep n = if n == 0 then 0 else 1 + deep (n - 1)

main : Unit -> <IO, Panic, Async> Unit
main () = Async.scope (fn _ -> println (show (Async.run_on_main (fn () -> deep 500000))))
";

/// macOSでは、深い固定したタスクが通る。runのメインのworkerは最初のスレッドで動くので、このテストはリンクした
/// スタックの大きさとスタックの問い合わせを確かめる (docs/spec/native.mdの「メインのworker」)。
#[cfg(target_os = "macos")]
#[test]
fn runs_a_deep_pinned_task() {
    let dir = temp_project("deep-pinned", &[("a.em", DEEP_PINNED)]);
    let output = isolated(&["run", "--gui", "stub", "a.em"], &dir, &[]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "500000\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// runのメインのworkerは、どのビルドでもどのbackendでも最初のスレッドで動く。最初のスレッドはWindowsでは8 MiB
/// (`/STACK`)、Linuxでは高々8 MiBなので、深い固定したタスクは深さの誤りで終わる (docs/spec/native.mdの「メインのworker」)。
#[cfg(not(target_os = "macos"))]
#[test]
fn keeps_the_first_thread() {
    let dir = temp_project("first-thread", &[("a.em", DEEP_PINNED)]);
    let output = isolated(&["run", "a.em"], &dir, &[]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("runtime error: the call depth limit is exceeded"),
        "{output:?}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Linuxでも最初のスレッドがrunのメインのworkerを持つ。スタックのrlimitが無制限だと、glibcは使えるスタックより
/// ずっと下の`base`を報告するので、runは範囲をスタックポインタから8 MiB下で切る。深い固定したタスクはシグナルでなく
/// 深さの誤りで終わる (docs/spec/native.mdの「安全点」)。
#[cfg(target_os = "linux")]
#[test]
fn clamps_the_first_thread_under_an_unlimited_stack() {
    let dir = temp_project("clamped", &[("a.em", DEEP_PINNED)]);
    // 上限を上げられなければ、シェルは125で終わり、テストは落ちる
    let output = Command::new("sh")
        .args([
            "-c",
            "ulimit -s unlimited || exit 125; exec \"$0\" run a.em",
            env!("CARGO_BIN_EXE_eml"),
        ])
        .current_dir(&dir)
        .env_remove("EML_WORKERS")
        .env_remove("EML_GUI")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("runtime error: the call depth limit is exceeded"),
        "{output:?}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// emlが始まるときに塞がれて保留になっていたSIGINTは、既定の動作でプロセスを終わらせず、ハンドラを入れた後で受ける。
/// runは最初の安全点で止まり、130で終わる。塞ぎと保留のシグナルはどちらもexecを越えて残るので、テストはexecの前の子で
/// SIGINTを塞いで自分に送る (docs/spec/scheduler.mdの「上限と割り込み」)。
#[cfg(unix)]
#[test]
fn a_signal_pending_at_start_is_handled() {
    use std::io::Read;
    use std::os::unix::process::CommandExt;

    let text = "\
spin : Int -> <Panic> Int
spin n = spin (n + 1)

main : Unit -> <IO, Panic> Unit
main () = println (show (spin 0))
";
    let dir = temp_project("cli-pending-sigint", &[("main.em", text)]);
    let mut command = Command::new(env!("CARGO_BIN_EXE_eml"));
    command.args(["run", "main.em"]).current_dir(&dir);
    // SAFETY: forkの後で呼ぶのは、async-signal-safeな`sigemptyset`、`sigaddset`、`pthread_sigmask`、`raise`だけである
    unsafe {
        command.pre_exec(|| {
            let mut set: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut set);
            libc::sigaddset(&mut set, libc::SIGINT);
            libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
            libc::raise(libc::SIGINT);
            Ok(())
        });
    }
    let mut child = command
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let guard = HangGuard::new(&child);
    let status = guard.wait(&mut child);
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(status.code(), Some(130), "{status:?} {stderr}");
    assert!(stderr.starts_with("runtime error: interrupted"), "{stderr}");
}

/// プロファイルを書くはずのないファイル。テストごとに名前を分け、前の実行が残したものを消しておく。
fn unwritten_profile(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("eml-cli-{name}-{}.prof", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

/// 使い方の誤りで終わり、標準エラーが`wanted`のどれもを含み、プロファイルのファイルを作っていない。
fn assert_prof_usage_error(args: &[&str], profile: &Path, wanted: &[&str]) {
    let output = eml(args);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    for part in wanted {
        assert!(stderr.contains(part), "{part} is not in: {stderr}");
    }
    assert!(!profile.exists(), "{} was created", profile.display());
}

/// `eml repl --debug`はdebugモードのセッションで入力を評価する (docs/spec/repl.mdの「コマンドライン」)。
#[test]
fn repl_accepts_debug() {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_eml"))
        .args(["repl", "--debug"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"1\n").unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stdout).contains('1'),
        "{output:?}"
    );
}

/// `--debug`のrunはdebugモードで、samplerの採取はreleaseモードのコードを見る。だから組み合わせは使い方の誤りである
/// (docs/spec/profile.mdの「コマンド」)。
#[test]
fn prof_is_refused_with_debug() {
    let profile = unwritten_profile("prof-debug");
    let file = profile.to_str().unwrap();
    assert_prof_usage_error(
        &[
            "run",
            "--prof",
            file,
            "--debug",
            "run/basics/comments_only.em",
        ],
        &profile,
        &["--prof", "--debug"],
    );
}

/// `--stats`はdebugモードで動かすので、`--prof`とは組み合わせられない。
#[test]
fn prof_is_refused_with_stats() {
    let profile = unwritten_profile("prof-stats");
    let file = profile.to_str().unwrap();
    assert_prof_usage_error(
        &[
            "run",
            "--stats",
            "--prof",
            file,
            "run/basics/comments_only.em",
        ],
        &profile,
        &["--prof", "--stats"],
    );
}

/// `--prof-hz`は`--prof`の採取の速さなので、`--prof`なしでは使い方の誤りである。
#[test]
fn prof_hz_needs_prof() {
    let profile = unwritten_profile("prof-hz-alone");
    assert_prof_usage_error(
        &["run", "--prof-hz", "100", "run/basics/comments_only.em"],
        &profile,
        &["--prof"],
    );
}

/// `--prof-hz`は1から1000までである。
#[test]
fn prof_hz_out_of_range_is_refused() {
    let profile = unwritten_profile("prof-hz-range");
    let file = profile.to_str().unwrap();
    for hz in ["0", "1001", "fast"] {
        assert_prof_usage_error(
            &[
                "run",
                "--prof",
                file,
                "--prof-hz",
                hz,
                "run/basics/comments_only.em",
            ],
            &profile,
            &["--prof-hz"],
        );
    }
}

/// `prof`はサブコマンドで、スクリプトのファイルの名前ではない。`eml prof report`はどのビルドでもファイルを読む
/// (docs/spec/profile.mdの「道具の表示」)。
#[test]
fn prof_is_a_subcommand() {
    use eml_prof::record::{Beat, Header, MAGIC, Record};
    let dir = crate::common::temp_project("cli-prof-subcommand", &[]);
    let mut bytes = MAGIC.to_vec();
    let header = Header {
        version: eml_prof::record::VERSION,
        arch: "x86_64",
        os: "linux",
        hz: 1000,
        origin: 0,
        width: 8,
        states: vec!["run", "idle", "join", "park"],
        images: None,
    };
    let beat = Beat {
        tick: 3,
        time: 3_000_000,
        foreign: 0,
        unregistered: 0,
    };
    for record in [Record::Header(header), Record::Beat(beat)] {
        record.encode(&mut bytes).unwrap();
    }
    std::fs::write(dir.join("p.prof"), bytes).unwrap();
    let output = eml_in(&dir, &["prof", "report", "p.prof"]);
    std::fs::remove_dir_all(&dir).unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.starts_with("profile: x86_64 linux at 1000 Hz"),
        "{stdout}"
    );
}

/// 書き手の作らない大きな刻みでも、道具の算術は飽和してpanicしない (docs/spec/profile.mdの「数え方」)。
#[test]
fn prof_report_saturates_on_huge_ticks() {
    use eml_prof::record::{Header, MAGIC, Record, Sample, Start, Walk};
    let dir = crate::common::temp_project("cli-prof-saturates", &[]);
    let mut bytes = MAGIC.to_vec();
    let header = Header {
        version: eml_prof::record::VERSION,
        arch: "x86_64",
        os: "linux",
        hz: 1000,
        origin: 0,
        width: 8,
        states: vec!["run", "idle"],
        images: None,
    };
    Record::Header(header).encode(&mut bytes).unwrap();
    for reg in 0..2u64 {
        let start = Start {
            tick: 0,
            reg,
            id: reg as u32,
            state: 0,
        };
        let sample = Sample {
            tick: 1 << 63,
            reg,
            lost: 1 << 63,
            walk: Walk::Top,
            pc: 0x10,
            walked: 0,
            aux: [None, None],
            leaf: 0,
            slots: vec![],
        };
        Record::Start(start).encode(&mut bytes).unwrap();
        Record::Sample(sample).encode(&mut bytes).unwrap();
    }
    std::fs::write(dir.join("p.prof"), bytes).unwrap();
    let output = eml_in(&dir, &["prof", "report", "p.prof"]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// プロファイルでないファイルは誤りで、終了コードは2である。
#[test]
fn prof_report_fails_on_a_file_that_is_not_a_profile() {
    let output = eml(&["prof", "report", "run/basics/comments_only.em"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("not an eml profile"), "{stderr}");
    assert!(output.stdout.is_empty());
}

/// 既定のビルドにはsamplerがない。`--prof`は使い方の誤りで、メッセージはプロファイル用のビルドを作る2つの方法を
/// 名指す。ファイルは作らない (docs/spec/profile.mdの「コマンド」)。
#[cfg(not(eml_prof))]
mod without_the_profiler {
    use super::{assert_prof_usage_error, eml_in, unwritten_profile};
    use crate::common::temp_project;

    #[test]
    fn prof_needs_the_profiling_build() {
        let profile = unwritten_profile("prof-default-build");
        let file = profile.to_str().unwrap();
        assert_prof_usage_error(
            &["run", "--prof", file, "run/basics/comments_only.em"],
            &profile,
            &[
                "without the profiler",
                "nix build .#eml-prof",
                "cargo build --release -p eml_cli --config .cargo/prof.toml --target-dir target/prof",
            ],
        );
    }

    /// 断るのはフラグを読んだすぐ後なので、コンパイルの誤りのあるプログラムも、診断を出さずに使い方の誤りで終わる。
    #[test]
    fn prof_is_refused_before_compiling() {
        let dir = temp_project(
            "cli-prof-before-compiling",
            &[(
                "main.em",
                "main : Unit -> <IO> Unit\nmain () = not_defined\n",
            )],
        );
        let output = eml_in(&dir, &["run", "--prof", "p.prof", "main.em"]);
        let created = dir.join("p.prof").exists();
        std::fs::remove_dir_all(&dir).unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{stderr}");
        assert_eq!(stderr.lines().count(), 1, "{stderr}");
        assert!(stderr.contains("without the profiler"), "{stderr}");
        assert!(output.stdout.is_empty());
        assert!(!created);
    }
}

/// プロファイル用のビルドで記録するrun。ファイルは記録の区切りまで読む。
#[cfg(all(unix, eml_prof))]
pub(crate) mod recording {
    use std::path::Path;
    use std::process::Command;
    use std::time::{Duration, Instant};

    use eml_cli::prof::Load;
    use eml_prof::record::{Reader, Record, Stop};

    use super::{HangGuard, eml_in};
    use crate::common::temp_project;

    /// 見張り。ファイルに記録が現れるのをこれより長く待てば、テストは落ちる。
    const WATCHDOG: Duration = Duration::from_secs(20);

    const HELLO: &str = "\
main : Unit -> <IO> Unit
main () = println \"hello\"
";

    /// 3で終わる。
    const EXIT_3: &str = "\
main : Unit -> <IO> Unit
main () = exit 3
";

    /// 終わらないループ。
    const SPIN: &str = "\
spin : Int -> <Panic> Int
spin n = spin (n + 1)

main : Unit -> <IO, Panic> Unit
main () = println (show (spin 0))
";

    /// 記録の種類の名前。
    fn kind(record: &Record<'_>) -> &'static str {
        match record {
            Record::Header(_) => "Header",
            Record::Load(_) => "Load",
            Record::Start(_) => "Start",
            Record::State(_) => "State",
            Record::Sample(_) => "Sample",
            Record::Same(_) => "Same",
            Record::End(_) => "End",
            Record::Beat(_) => "Beat",
        }
    }

    /// ファイルの記録の種類と、読み手が止まった理由。
    fn kinds(bytes: &[u8]) -> (Vec<&'static str>, Option<Stop>) {
        let mut reader = Reader::new(bytes).expect("the file is a profile");
        let kinds = reader.by_ref().map(|record| kind(&record)).collect();
        (kinds, reader.stop())
    }

    /// 書けないファイルは、記録を始める前の失敗で、終了コードは2である。
    #[test]
    fn prof_fails_when_the_file_cannot_be_created() {
        let dir = temp_project("cli-prof-uncreatable", &[("main.em", HELLO)]);
        let output = eml_in(&dir, &["run", "--prof", "missing/p.prof", "main.em"]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(output.status.code(), Some(2), "{stderr}");
        assert!(
            stderr.contains("cannot create `missing/p.prof`"),
            "{stderr}"
        );
        assert!(output.stdout.is_empty());
    }

    /// `--load-only`のrunは`main`に入らないので、ファイルには`Header`、`Load`と吸い出しの`Beat`だけがある。
    #[test]
    fn prof_with_load_only_writes_the_header_and_the_load() {
        let dir = temp_project("cli-prof-load-only", &[("main.em", HELLO)]);
        let output = eml_in(&dir, &["run", "--load-only", "--prof", "p.prof", "main.em"]);
        let bytes = std::fs::read(dir.join("p.prof")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stdout.is_empty());
        let (kinds, stop) = kinds(&bytes);
        assert_eq!(stop, Some(Stop::End));
        assert!(kinds.len() >= 3, "{kinds:?}");
        assert_eq!(kinds[..2], ["Header", "Load"]);
        assert!(kinds[2..].iter().all(|kind| *kind == "Beat"), "{kinds:?}");
        let payload = Reader::new(&bytes)
            .unwrap()
            .find_map(|record| match record {
                Record::Load(payload) => Some(payload),
                _ => None,
            })
            .unwrap();
        let load = Load::decode(payload).expect("the Load record decodes");
        assert!(load.origins.functions().count() > 0);
        assert!(!load.symbols.is_empty());
        assert!(!load.entries.is_empty());
    }

    /// 終わったrunのファイルは、記録の区切りで終わり、最後は`Beat`である。
    #[test]
    fn a_profile_ends_with_a_beat() {
        let dir = temp_project("cli-prof-ends", &[("main.em", HELLO)]);
        let output = eml_in(
            &dir,
            &["run", "--workers", "2", "--prof", "p.prof", "main.em"],
        );
        let bytes = std::fs::read(dir.join("p.prof")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, b"hello\n");
        let (kinds, stop) = kinds(&bytes);
        assert_eq!(stop, Some(Stop::End));
        assert_eq!(kinds[..2], ["Header", "Load"]);
        assert_eq!(kinds.last(), Some(&"Beat"), "{kinds:?}");
    }

    /// 殺したプロセスのファイルも、最後の完全な記録まで読める。テストは採取が書かれるのを待ってから殺す。
    #[test]
    fn a_killed_run_leaves_a_readable_profile() {
        let dir = temp_project("cli-prof-killed", &[("main.em", SPIN)]);
        let profile = dir.join("p.prof");
        let mut child = Command::new(env!("CARGO_BIN_EXE_eml"))
            .args(["run", "--workers", "1", "--prof", "p.prof", "main.em"])
            .current_dir(&dir)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let guard = HangGuard::new(&child);
        wait_for(&profile, &guard, |records| {
            records
                .iter()
                .any(|record| matches!(record, Record::Sample(_)))
        });
        let pid = libc::pid_t::try_from(child.id()).unwrap();
        // 子はまだ回収していないので、pidはほかのプロセスに使い回されていない
        assert_eq!(unsafe { libc::kill(pid, libc::SIGKILL) }, 0);
        let status = guard.wait(&mut child);
        let bytes = std::fs::read(&profile).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            std::os::unix::process::ExitStatusExt::signal(&status),
            Some(libc::SIGKILL)
        );
        let (kinds, stop) = kinds(&bytes);
        assert!(
            matches!(stop, Some(Stop::End | Stop::Truncated)),
            "{stop:?} after {kinds:?}"
        );
        assert_eq!(kinds[..2], ["Header", "Load"]);
        assert!(kinds.contains(&"Sample"), "{kinds:?}");
    }

    /// 書き込みが`limit`バイトで止まるプロセスで`eml run --prof p.prof main.em`を流す。SIGXFSZは無視するので、
    /// 限りを超えた書き込みはプロセスを止めずに`EFBIG`で失敗する。限りを下げるのに特権は要らないので、子を始められ
    /// なければテストは失敗する。
    fn run_with_a_file_limit(
        dir: &Path,
        limit: libc::rlim_t,
    ) -> std::io::Result<std::process::Output> {
        use std::os::unix::process::CommandExt;
        let mut command = Command::new(env!("CARGO_BIN_EXE_eml"));
        command
            .args(["run", "--workers", "2", "--prof", "p.prof", "main.em"])
            .current_dir(dir);
        // SAFETY: forkとexecの間で呼ぶのは、async-signal-safeな`signal`と`setrlimit`だけである
        unsafe {
            command.pre_exec(move || {
                let limit = libc::rlimit {
                    rlim_cur: limit,
                    rlim_max: libc::RLIM_INFINITY,
                };
                if libc::signal(libc::SIGXFSZ, libc::SIG_IGN) == libc::SIG_ERR
                    || libc::setrlimit(libc::RLIMIT_FSIZE, &limit) != 0
                {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        command.output()
    }

    /// `Header`は書けて、`Load`の記録の途中で書けなくなる限り。`--load-only`のrunのファイルで、`Load`の記録の
    /// 中身が始まる位置と大きさを測る。
    fn a_limit_inside_the_load(dir: &Path) -> libc::rlim_t {
        let output = eml_in(dir, &["run", "--load-only", "--prof", "p.prof", "main.em"]);
        assert_eq!(output.status.code(), Some(0));
        let bytes = std::fs::read(dir.join("p.prof")).unwrap();
        std::fs::remove_file(dir.join("p.prof")).unwrap();
        let payload = Reader::new(&bytes)
            .unwrap()
            .find_map(|record| match record {
                Record::Load(payload) => Some(payload),
                _ => None,
            })
            .unwrap();
        let start = payload.as_ptr() as usize - bytes.as_ptr() as usize;
        libc::rlim_t::try_from(start + payload.len() / 2).unwrap()
    }

    /// 書けなくなったプロファイルは表示し、0で終わるはずのrunは2で終わる。
    #[test]
    fn an_unwritable_profile_fails_a_run_that_succeeds() {
        let dir = temp_project("cli-prof-unwritable", &[("main.em", HELLO)]);
        let limit = a_limit_inside_the_load(&dir);
        let output = run_with_a_file_limit(&dir, limit);
        std::fs::remove_dir_all(&dir).unwrap();
        let output = output.expect("eml starts with a file size limit");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{stderr}");
        assert!(
            stderr.contains("error: cannot write the profile:"),
            "{stderr}"
        );
        assert_eq!(output.stdout, b"hello\n");
    }

    /// 自分の0でない終了コードを持つrunは、プロファイルを書けなくてもそのコードで終わる。
    #[test]
    fn an_unwritable_profile_keeps_the_run_s_own_exit_code() {
        let dir = temp_project("cli-prof-unwritable-exit", &[("main.em", EXIT_3)]);
        let limit = a_limit_inside_the_load(&dir);
        let output = run_with_a_file_limit(&dir, limit);
        std::fs::remove_dir_all(&dir).unwrap();
        let output = output.expect("eml starts with a file size limit");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(3), "{stderr}");
        assert!(
            stderr.contains("error: cannot write the profile:"),
            "{stderr}"
        );
    }

    /// 子が書くファイルの記録が`found`を満たすまで読み直す。眠るのは読む間隔をあけるためだけで、待ちは記録で決まる。
    pub(crate) fn wait_for(path: &Path, guard: &HangGuard, found: impl Fn(&[Record<'_>]) -> bool) {
        let deadline = Instant::now() + WATCHDOG;
        loop {
            if let Ok(bytes) = std::fs::read(path)
                && let Ok(reader) = Reader::new(&bytes)
                && found(&reader.collect::<Vec<_>>())
            {
                return;
            }
            if let Some(status) = guard.exited() {
                panic!("the program ended before the record was written: {status}");
            }
            assert!(
                Instant::now() < deadline,
                "no such record within {WATCHDOG:?}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// `eml build`の誤りと、リンカを動かした後の振る舞い (docs/spec/build.mdの「誤りと終了コード」)。どのテストも、
/// 本物のリンカも本物の実行系のライブラリも要らない。リンカを動かすテストは、unixで偽のリンカのシェルスクリプトを渡す。
pub(crate) mod build {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};

    use eml_cli::build::Target;

    use crate::common::temp_project;

    const HELLO: &str = "main : Unit -> <IO> Unit\nmain () = println \"hi\"\n";
    const NOTICE: &str = "the runtime notice\n";

    /// `dir`で`eml build ARGS`を動かす。`runtime`は`EML_RUNTIME_DIR`の値である。
    fn build_in(dir: &Path, runtime: &Path, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_eml"))
            .arg("build")
            .args(args)
            .current_dir(dir)
            .env("EML_RUNTIME_DIR", runtime)
            .output()
            .unwrap()
    }

    fn stderr(output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }

    /// `base`の変種を持つ形の正しい実行系のディレクトリ。アーカイブは空のファイルである。`edit`でmanifestを変える。
    pub(crate) fn fake_runtime(project: &Path, edit: impl Fn(String) -> String) -> PathBuf {
        let host = Target::HOST.expect("the test machine is a target of eml build");
        let manifest = format!(
            "format 1\ntarget {}\nvariant base\nabi {}\narchive librt.a\nlink -lc\n",
            host.triple(),
            eml_runtime::abi::ID
        );
        let dir = project.join("runtime");
        fs::create_dir_all(dir.join("base")).unwrap();
        fs::write(dir.join("base/manifest"), edit(manifest)).unwrap();
        fs::write(dir.join("base/librt.a"), "").unwrap();
        fs::write(dir.join("base/THIRD-PARTY-LICENSES-runtime.md"), NOTICE).unwrap();
        dir
    }

    #[test]
    fn usage_errors_exit_with_two() {
        let dir = temp_project("build-usage", &[("main.em", HELLO)]);
        for args in [&[][..], &["--profile", "tui", "main.em"]] {
            let output = build_in(&dir, &dir, args);
            assert_eq!(
                output.status.code(),
                Some(2),
                "{args:?}: {}",
                stderr(&output)
            );
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn std_gui_needs_the_gui_profile() {
        let source = "import std.Async (Async)\nimport std.Gui\n\nmain : Unit -> <IO, Panic, Async> Unit\nmain () = Gui.run (fn () -> ())\n";
        let dir = temp_project("build-gui", &[("main.em", source)]);
        let output = build_in(&dir, &dir, &["main.em"]);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(
            stderr(&output),
            "error: `std.Gui` needs the gui profile (eml build --profile gui)\n"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn diagnostics_come_before_the_runtime_library() {
        let source = "main : Unit -> <IO> Unit\nmain () = println 1\n";
        let dir = temp_project("build-diagnostics", &[("main.em", source)]);
        let empty = dir.join("empty");
        fs::create_dir(&empty).unwrap();
        let output = build_in(&dir, &empty, &["main.em"]);
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        assert!(!stderr(&output).contains("runtime library"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn an_empty_runtime_dir_has_no_library() {
        let dir = temp_project("build-empty", &[("main.em", HELLO)]);
        let empty = dir.join("empty");
        fs::create_dir(&empty).unwrap();
        let output = build_in(&dir, &empty, &["main.em"]);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(
            stderr(&output),
            format!(
                "error: no `base` runtime library at `{}` (EML_RUNTIME_DIR names the directory)\n",
                empty.display()
            )
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_runtime_library_of_another_target_or_abi_is_refused() {
        let host = Target::HOST.unwrap().triple();
        let cases = [
            ("target", host, "riscv64gc-unknown-linux-gnu"),
            ("abi", eml_runtime::abi::ID, "0000000000000000"),
        ];
        for (key, expected, found) in cases {
            let dir = temp_project(&format!("build-{key}"), &[("main.em", HELLO)]);
            let runtime = fake_runtime(&dir, |text| text.replace(expected, found));
            let output = build_in(&dir, &runtime, &["main.em"]);
            assert_eq!(output.status.code(), Some(2));
            assert_eq!(
                stderr(&output),
                format!(
                    "error: the runtime library at `{}` does not match this eml: {key} is `{found}`, expected `{expected}`\n",
                    runtime.join("base").display()
                )
            );
            let _ = fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn an_unknown_link_key_is_refused() {
        let dir = temp_project("build-link", &[("main.em", HELLO)]);
        let runtime = fake_runtime(&dir, |text| text);
        let output = build_in(&dir, &runtime, &["--link", "nope=libnope.so", "main.em"]);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(
            stderr(&output),
            "link error: --link names no library \"nope\" linked by a C declaration the compiled program keeps\n"
        );
        let _ = fs::remove_dir_all(dir);
    }

    /// 出力も通知も、読んだソースのファイルを書き換えない。どれも、どのリンカより前に断る。
    #[test]
    fn the_output_may_not_overwrite_a_source_file() {
        let main = "import Util\nmain : Unit -> <IO> Unit\nmain () = println Util.text\n";
        let util = "pub text : String\ntext = \"hi\"\n";
        let files = [
            ("main", HELLO),
            ("app.em", main),
            ("Util.em", util),
            ("x-THIRD-PARTY-LICENSES.md", HELLO),
        ];
        let dir = temp_project("build-overwrite", &files);
        let runtime = fake_runtime(&dir, |text| text);
        // `-o`がなければ、出力は作業ディレクトリの`main`で、ソースそのものである。Windowsでは`.exe`が付くので
        // `-o`で書く。通知の名前が読んだファイルになる場合も断る
        let cases: [(&[&str], &str); 4] = [
            (&["-o", "main", "main"], "main"),
            (&["-o", "./main", "main"], "./main"),
            (&["-o", "Util.em", "app.em"], "Util.em"),
            (
                &["-o", "x", "x-THIRD-PARTY-LICENSES.md"],
                "x-THIRD-PARTY-LICENSES.md",
            ),
        ];
        for (args, path) in cases {
            let output = build_in(&dir, &runtime, args);
            assert_eq!(output.status.code(), Some(2), "{args:?}");
            assert_eq!(
                stderr(&output),
                format!("error: the output `{path}` would overwrite the source file (pass -o)\n"),
                "{args:?}"
            );
        }
        for (name, text) in files {
            assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), text);
        }
        let _ = fs::remove_dir_all(dir);
    }

    /// 読んだ依存のモジュールのファイルも、書き換えない。
    #[test]
    fn the_output_may_not_overwrite_a_dependency_file() {
        let util = "pub text : String\ntext = \"hi\"\n";
        let main = "import dep.Util\nmain : Unit -> <IO> Unit\nmain () = println Util.text\n";
        let files = [
            (
                "app/eml.toml",
                "[package]\nname = \"app\"\n[dependencies]\ndep = { path = \"../dep\" }\n",
            ),
            ("app/main.em", main),
            ("dep/eml.toml", "[package]\nname = \"dep\"\n"),
            ("dep/src/Util.em", util),
        ];
        let dir = temp_project("build-overwrite-dep", &files);
        let runtime = fake_runtime(&dir, |text| text);
        let app = dir.join("app");
        let output = build_in(&app, &runtime, &["-o", "../dep/src/Util.em", "main.em"]);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(
            stderr(&output),
            "error: the output `../dep/src/Util.em` would overwrite the source file (pass -o)\n"
        );
        assert_eq!(
            fs::read_to_string(dir.join("dep/src/Util.em")).unwrap(),
            util
        );
        let _ = fs::remove_dir_all(dir);
    }

    /// グラフのどのmanifestも、書き換えない。
    #[test]
    fn the_output_may_not_overwrite_a_manifest() {
        let root = "[package]\nname = \"app\"\n[dependencies]\ndep = { path = \"../dep\" }\n";
        let dep = "[package]\nname = \"dep\"\n";
        let main = "import dep.Util\nmain : Unit -> <IO> Unit\nmain () = println Util.text\n";
        let files = [
            ("app/eml.toml", root),
            ("app/main.em", main),
            ("dep/eml.toml", dep),
            ("dep/src/Util.em", "pub text : String\ntext = \"hi\"\n"),
        ];
        let dir = temp_project("build-overwrite-manifest", &files);
        let runtime = fake_runtime(&dir, |text| text);
        let app = dir.join("app");
        for (path, file, text) in [
            ("eml.toml", "app/eml.toml", root),
            ("../dep/eml.toml", "dep/eml.toml", dep),
        ] {
            let output = build_in(&app, &runtime, &["-o", path, "main.em"]);
            assert_eq!(output.status.code(), Some(2), "{path}");
            assert_eq!(
                stderr(&output),
                format!("error: the output `{path}` would overwrite the source file (pass -o)\n"),
                "{path}"
            );
            assert_eq!(fs::read_to_string(dir.join(file)).unwrap(), text);
        }
        let _ = fs::remove_dir_all(dir);
    }

    /// 出力は、実行系のディレクトリのどの変種にも、隣のプロファイル用の実行系のディレクトリにも書かない。
    #[test]
    fn the_output_may_not_go_into_the_runtime_library() {
        let dir = temp_project("build-into-runtime", &[("main.em", HELLO)]);
        let runtime = fake_runtime(&dir, |text| text);
        let twin = dir.join("runtime-prof");
        fs::create_dir_all(twin.join("base")).unwrap();
        fs::create_dir_all(runtime.join("tls")).unwrap();
        let base = runtime.join("base");
        let cases = [
            (base.join("THIRD-PARTY-LICENSES-runtime.md"), &runtime),
            (base.join("app"), &runtime),
            (runtime.join("tls").join("app"), &runtime),
            (twin.join("base").join("app"), &twin),
        ];
        for (output, guarded) in cases {
            let shown = output.display().to_string();
            let result = build_in(&dir, &runtime, &["-o", &shown, "main.em"]);
            assert_eq!(result.status.code(), Some(2));
            assert_eq!(
                stderr(&result),
                format!(
                    "error: the output `{shown}` would overwrite the runtime library at `{}` (pass -o)\n",
                    guarded.display()
                )
            );
        }
        assert_eq!(
            fs::read_to_string(base.join("THIRD-PARTY-LICENSES-runtime.md")).unwrap(),
            NOTICE
        );
        let _ = fs::remove_dir_all(dir);
    }

    /// シンボリックリンクを解いて比べる。
    #[cfg(unix)]
    #[test]
    fn an_output_linked_to_the_source_is_refused() {
        let dir = temp_project("build-symlink", &[("main.em", HELLO)]);
        let runtime = fake_runtime(&dir, |text| text);
        std::os::unix::fs::symlink(dir.join("main.em"), dir.join("app")).unwrap();
        let output = build_in(&dir, &runtime, &["-o", "app", "main.em"]);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(
            stderr(&output),
            "error: the output `app` would overwrite the source file (pass -o)\n"
        );
        assert_eq!(fs::read_to_string(dir.join("main.em")).unwrap(), HELLO);
        let _ = fs::remove_dir_all(dir);
    }

    /// リンカがないことは、一時ディレクトリを作る前に報告する。一時ディレクトリを作れない環境でも、リンカがないことの
    /// ほうが出る。リンカを探すのがobjectのコード生成より前であることは、`build::build`のコードの順で決まり、
    /// このテストは確かめない。
    #[test]
    fn the_linker_is_found_before_the_temporary_directory() {
        let dir = temp_project("build-linker", &[("main.em", HELLO)]);
        let runtime = fake_runtime(&dir, |text| text);
        let missing = dir.join("no-such-temp");
        let output = Command::new(env!("CARGO_BIN_EXE_eml"))
            .args(["build", "--linker", "eml-no-such-linker", "main.em"])
            .current_dir(&dir)
            .env("EML_RUNTIME_DIR", &runtime)
            .env("TMPDIR", &missing)
            .env("TMP", &missing)
            .env("TEMP", &missing)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(
            stderr(&output),
            "link error: no linker found: `eml-no-such-linker` is not on PATH (pass --linker)\n"
        );
        assert!(!dir.join("main").exists() && !dir.join("main.exe").exists());
        let _ = fs::remove_dir_all(dir);
    }

    /// 上と同じ環境でリンカをファイルで渡すと、一時ディレクトリを作るところで止まり、作ろうとしたディレクトリを
    /// 挙げる。上のテストが確かめる順を、こちらで裏から確かめる。
    #[test]
    fn without_a_temporary_directory_the_object_cannot_be_written() {
        let dir = temp_project("build-temp", &[("main.em", HELLO)]);
        let runtime = fake_runtime(&dir, |text| text);
        let missing = dir.join("no-such-temp");
        // 届かないはずのリンカだが、もし動いても何もしない
        let linker = fake_linker(&dir, "linker", "exit 3");
        let output = Command::new(env!("CARGO_BIN_EXE_eml"))
            .arg("build")
            .arg("--linker")
            .arg(&linker)
            .arg("main.em")
            .current_dir(&dir)
            .env("EML_RUNTIME_DIR", &runtime)
            .env("TMPDIR", &missing)
            .env("TMP", &missing)
            .env("TEMP", &missing)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        let prefix = format!(
            "error: cannot write `{}",
            missing.join("eml-build-").display()
        );
        assert!(stderr(&output).starts_with(&prefix), "{}", stderr(&output));
        let _ = fs::remove_dir_all(dir);
    }

    /// `dir/name`に、`body`を本体とするシェルスクリプトを書く。unixでは実行できるようにする。実行するファイルは
    /// 子のプロセスの`cp`に書かせる。このプロセスがそのファイルを書くために開くと、ほかのテストのスレッドの`fork`が
    /// その記述子を`exec`まで持ち、スクリプトの起動がETXTBSYで失敗しうるからである。
    pub(crate) fn fake_linker(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        let text = dir.join(format!("{name}.txt"));
        fs::write(&text, format!("#!/bin/sh\n{body}\n")).unwrap();
        #[cfg(unix)]
        {
            let status = Command::new("/bin/sh")
                .args(["-c", "cp \"$1\" \"$2\" && chmod 755 \"$2\"", "sh"])
                .arg(&text)
                .arg(&path)
                .status()
                .unwrap();
            assert!(status.success());
        }
        #[cfg(not(unix))]
        fs::copy(&text, &path).unwrap();
        path
    }

    /// `-o`の次の引数のファイルを書いて成功する偽のリンカ。書けなければ4で終わる。
    #[cfg(unix)]
    const WRITES_OUTPUT: &str = "while [ $# -gt 0 ]; do\n  if [ \"$1\" = -o ]; then out=$2; fi\n  shift\ndone\necho app > \"$out\" || exit 4";

    /// 偽のリンカで`eml build -o app main.em`を動かす。
    #[cfg(unix)]
    fn link_with(name: &str, body: &str, prepare: impl Fn(&Path)) -> (Output, PathBuf, PathBuf) {
        let dir = temp_project(name, &[("main.em", HELLO)]);
        let runtime = fake_runtime(&dir, |text| text);
        let linker = fake_linker(&dir, "linker", body);
        prepare(&dir);
        let output = build_in(
            &dir,
            &runtime,
            &["--linker", linker.to_str().unwrap(), "-o", "app", "main.em"],
        );
        (output, dir, linker)
    }

    #[cfg(unix)]
    #[test]
    fn a_successful_link_copies_the_notice() {
        let (output, dir, _) = link_with("build-notice", WRITES_OUTPUT, |_| {});
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        assert_eq!(fs::read_to_string(dir.join("app")).unwrap(), "app\n");
        assert_eq!(
            fs::read_to_string(dir.join("app-THIRD-PARTY-LICENSES.md")).unwrap(),
            NOTICE
        );
        let _ = fs::remove_dir_all(dir);
    }

    /// 通知のパスにあるシンボリックリンクはたどらず、新しいファイルに置き換える。
    #[cfg(unix)]
    #[test]
    fn the_notice_does_not_follow_a_symlink() {
        let (output, dir, _) = link_with("build-notice-link", WRITES_OUTPUT, |dir| {
            fs::write(dir.join("victim"), "mine\n").unwrap();
            std::os::unix::fs::symlink("victim", dir.join("app-THIRD-PARTY-LICENSES.md")).unwrap();
        });
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        assert_eq!(fs::read_to_string(dir.join("victim")).unwrap(), "mine\n");
        let notice = dir.join("app-THIRD-PARTY-LICENSES.md");
        assert!(
            !fs::symlink_metadata(&notice)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(notice).unwrap(), NOTICE);
        let _ = fs::remove_dir_all(dir);
    }

    /// 通知を書けなければ、リンクした実行ファイルを消す。
    #[cfg(unix)]
    #[test]
    fn without_the_notice_the_executable_is_removed() {
        let (output, dir, _) = link_with("build-no-notice", WRITES_OUTPUT, |dir| {
            fs::create_dir(dir.join("app-THIRD-PARTY-LICENSES.md")).unwrap();
        });
        assert_eq!(output.status.code(), Some(2));
        let prefix = format!(
            "error: cannot write `{}`: ",
            Path::new("app-THIRD-PARTY-LICENSES.md").display()
        );
        assert!(stderr(&output).starts_with(&prefix), "{}", stderr(&output));
        assert!(!dir.join("app").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_failing_linker_is_reported_after_its_output() {
        let (output, dir, linker) =
            link_with("build-fails", "echo from the linker >&2\nexit 1", |_| {});
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(
            stderr(&output),
            format!(
                "from the linker\nlink error: the linker `{}` failed (exit code 1)\n",
                linker.display()
            )
        );
        assert!(!dir.join("app").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_abi_symbol_adds_the_note() {
        let body = "echo \"undefined reference to \\`eml_abi_0123456789abcdef'\"\nexit 1";
        let (output, dir, linker) = link_with("build-abi-note", body, |_| {});
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(
            stderr(&output),
            format!(
                "undefined reference to `eml_abi_0123456789abcdef'\nlink error: the linker `{}` failed (exit code 1)\nnote: the runtime library and this eml disagree on the ABI (rebuild the runtime library)\n",
                linker.display()
            )
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_killed_linker_is_reported() {
        let (output, dir, linker) = link_with("build-killed", "kill -9 $$", |_| {});
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(
            stderr(&output),
            format!(
                "link error: the linker `{}` failed (killed)\n",
                linker.display()
            )
        );
        let _ = fs::remove_dir_all(dir);
    }

    /// パスで渡したリンカは、実行できなくてもそのファイルに決まり、起動するところで失敗する。
    #[cfg(unix)]
    #[test]
    fn a_linker_that_cannot_run_is_reported() {
        let dir = temp_project("build-cannot-run", &[("main.em", HELLO), ("linker", "")]);
        let runtime = fake_runtime(&dir, |text| text);
        let output = build_in(
            &dir,
            &runtime,
            &["--linker", "./linker", "-o", "app", "main.em"],
        );
        assert_eq!(output.status.code(), Some(2));
        assert!(
            stderr(&output).starts_with("link error: cannot run the linker `./linker`: "),
            "{}",
            stderr(&output)
        );
        let _ = fs::remove_dir_all(dir);
    }

    /// 出力のパスのディレクトリを指すシンボリックリンクは消さない。リンカがそこに書けずに失敗する。
    #[cfg(unix)]
    #[test]
    fn an_output_linked_to_a_directory_is_kept() {
        let (output, dir, linker) = link_with("build-dir-link", WRITES_OUTPUT, |dir| {
            fs::create_dir(dir.join("somedir")).unwrap();
            std::os::unix::fs::symlink("somedir", dir.join("app")).unwrap();
        });
        assert_eq!(output.status.code(), Some(2));
        assert!(
            stderr(&output).ends_with(&format!(
                "link error: the linker `{}` failed (exit code 4)\n",
                linker.display()
            )),
            "{}",
            stderr(&output)
        );
        assert!(
            fs::symlink_metadata(dir.join("app"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_dir(dir.join("somedir")).unwrap().count(), 0);
        let _ = fs::remove_dir_all(dir);
    }
}

/// `eml debug`の4つのコマンド(docs/implementation/testing.mdの「dumpの形」)。
fn debug_in(name: &str, text: &str, args: &[&str]) -> Output {
    let dir = temp_project(name, &[("main.em", text)]);
    let mut all = vec!["debug"];
    all.extend_from_slice(args);
    all.push("main.em");
    let output = eml_in(&dir, &all);
    let _ = std::fs::remove_dir_all(dir);
    output
}

#[test]
fn debug_cst_prints_the_tree_and_parse_errors() {
    // 結合文字U+0301は逃がさずにそのまま書く(docs/spec/lir.mdの「字句」の`quote`)
    let output = debug_in("debug-cst", "x = (\"\u{301}\"\n", &["cst"]);
    let out = String::from_utf8(output.stdout).unwrap();
    insta::assert_snapshot!(out, @r#"
    SOURCE_FILE@0..10
      EQUATION@0..9
        NAME@0..1
          LIDENT@0..1 "x"
        WHITESPACE@1..2 " "
        EQ@2..3 "="
        WHITESPACE@3..4 " "
        PAREN_EXPR@4..9
          L_PAREN@4..5 "("
          STRING_LIT@5..9
            STRING_START@5..6 "\""
            STRING_TEXT@6..8 "́"
            STRING_END@8..9 "\""
      WHITESPACE@9..10 "\n"
    "#);
    assert!(String::from_utf8_lossy(&output.stderr).contains("error[E0"));
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn debug_types_prints_with_errors() {
    let text = "f : Int -> Int\nf x = \"a\"\n";
    let output = debug_in("debug-types", text, &["types", "--manifest", "none"]);
    let out = String::from_utf8(output.stdout).unwrap();
    assert!(out.starts_with("-- core.Prelude\n"), "{out}");
    let main = &out[out.find("-- Main\n").expect("the entry's block")..];
    insta::assert_snapshot!(main, @"
    -- Main
    f : Int -> Int
      x@2:3 : Int
    ");
    assert!(String::from_utf8_lossy(&output.stderr).contains("error[E2001]"));
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn debug_core_with_errors_prints_only_diagnostics() {
    let text = "main : Unit -> <IO> Unit\nmain () = println 1\n";
    let output = debug_in("debug-core", text, &["core", "--after", "translate"]);
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("error[E2001]"));
    assert_eq!(output.status.code(), Some(1));
    let fine = "main : Unit -> <IO> Unit\nmain () = println \"hi\"\n";
    for after in ["translate", "optimize", "ep"] {
        let output = debug_in("debug-core-fine", fine, &["core", "--after", after]);
        assert_eq!(output.status.code(), Some(0), "{after}");
        assert!(output.stderr.is_empty(), "{after}");
        let out = String::from_utf8(output.stdout).unwrap();
        assert!(out.contains("\nentry entry$main\n"), "{after}: {out}");
    }
}

#[test]
fn debug_lir_needs_after() {
    let fine = "main : Unit -> <IO> Unit\nmain () = println \"hi\"\n";
    for args in [
        &["lir"][..],
        &["core"],
        &["lir", "--after", "lower"],
        &["core", "--after", "reuse"],
    ] {
        let output = debug_in("debug-lir-usage", fine, args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
    for after in [
        "boxing", "flatten", "contract", "borrow", "dispatch", "perceus", "reuse",
    ] {
        let output = debug_in("debug-lir", fine, &["lir", "--after", after]);
        assert_eq!(output.status.code(), Some(0), "{after}");
        assert!(output.stderr.is_empty(), "{after}");
        let out = String::from_utf8(output.stdout).unwrap();
        assert!(out.contains("\nentry entry$main\n"), "{after}: {out}");
    }
}

/// `eml lir`は引数を取らない。引数があれば使い方の誤りで2で終え、なければ標準入力を要求として読む
/// (docs/spec/seam.mdの「`eml lir`」)。
#[test]
fn eml_lir_takes_no_arguments() {
    for args in [&["lir", "x.em"][..], &["lir", "--manifest", "none"]] {
        let output = eml(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
    let output = eml_with_stdin(Path::new("."), &["lir"], b"");
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "error: the input does not start with an `eml-lir <digest>` line\n"
    );
}

/// `--front`は`check`、`run`、`build`だけの旗で、`eml repl`と`eml debug`は使い方の誤りとして2で断る
/// (docs/spec/seam.mdの「`--front`」)。
#[test]
fn front_is_refused_by_repl_and_debug() {
    let eml_path = env!("CARGO_BIN_EXE_eml");
    for args in [
        &["repl", "--front", eml_path][..],
        &["debug", "cst", "--front", eml_path, "run/basics/hello.em"],
        &["debug", "types", "--front", eml_path, "run/basics/hello.em"],
        &[
            "debug",
            "lir",
            "--after",
            "reuse",
            "--front",
            eml_path,
            "run/basics/hello.em",
        ],
        &["prof", "report", "--front", eml_path, "x.prof"],
    ] {
        let output = eml(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("--front"),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// `input`を標準入力に渡して`eml`を走らせる。
fn eml_with_stdin(dir: &Path, args: &[&str], input: &[u8]) -> Output {
    use std::io::Write as _;
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_eml"))
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // 子が出力を書き終える前に入力を書き切る。`eml lir`は標準入力を読み終えてから書く
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

/// `lir`の要求が成功したときの`eml lir`の標準出力は、見出しと`eml debug lir --after reuse`の標準出力である
/// (docs/spec/seam.mdの「応答」)。
#[test]
fn debug_lir_after_reuse_is_the_seam_body() {
    // 到達しない等式の警告を持つので、標準エラーも比べられる
    let text = "classify : Int -> String\nclassify _ = \"any\"\nclassify 0 = \"zero\"\n\nmain : Unit -> <IO> Unit\nmain () = println (classify 0)\n";
    let dir = temp_project("debug-lir-seam", &[("main.em", text)]);
    let debug = eml_in(
        &dir,
        &[
            "debug",
            "lir",
            "--after",
            "reuse",
            "--manifest",
            "none",
            "main.em",
        ],
    );
    let (packages, place) = eml_hir::single_file("main.em");
    let request = eml_cli::Request {
        packages: std::borrow::Cow::Owned(packages),
        target: eml_cli::Target::Entry {
            path: "main.em",
            text,
            place,
        },
    };
    let mut bytes = eml_cli::seam::header().into_bytes();
    bytes.extend_from_slice(
        eml_cli::seam::write_request(
            eml_cli::seam::Kind::Lir,
            &request,
            &eml_cli::seam::Answers::new(),
        )
        .as_bytes(),
    );
    let lir = eml_with_stdin(&dir, &["lir"], &bytes);
    let _ = std::fs::remove_dir_all(dir);
    assert_eq!(debug.status.code(), Some(0));
    assert_eq!(lir.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&debug.stderr).contains("warning[E4005]"));
    assert_eq!(
        String::from_utf8_lossy(&lir.stderr),
        String::from_utf8_lossy(&debug.stderr)
    );
    let expected = [eml_cli::seam::header().as_bytes(), &debug.stdout].concat();
    assert!(
        lir.stdout == expected,
        "{}",
        String::from_utf8_lossy(&lir.stdout)
    );
}
