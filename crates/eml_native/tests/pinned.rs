//! `eml_vm`の`pinned`のテストを、元と同じ名前、プログラム、期待する値でネイティブのコードで流す。ネイティブのコードは
//! `placed`と`placed_jobs`を数えないので、それを読む行は外す (docs/implementation/testing.mdの「`eml_native` の検証」)。
//! 固定したタスクは、分かれたrunでrunを呼んだスレッドで動く (docs/spec/native.mdの「メインのworker」)。どのテストも本体を`on_native_caller`のスレッドで動かすので、
//! 本体の`std::thread::current()`はrunを呼んだスレッドで、そのスタックは固定したタスクに足りる。JITしたコードを動かすので、
//! Miriでは流さない。
#![cfg(not(miri))]

use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::ThreadId;
use std::time::Duration;

use eml_nrt::image::Options;
use eml_nrt::{Finished, RunConfig, RuntimeError};
use eml_rt::{HostRef, IoWaker};
use eml_sched::driver::Clock;
use eml_sched::error::RunFault;
use eml_sched::park::{DefaultPark, Park, ParkFactory, Pending, Progress};
use eml_sched::{Control, Limits};
use eml_test_support::{RecordingHost, link, native_options, on_native_caller};

fn limits(workers: usize) -> Arc<Control> {
    Arc::new(Control::new(Limits {
        workers,
        ..Limits::default()
    }))
}

/// `program`を`config`のネイティブのコードで1回流す。VMの`eml_vm::execute`に当たり、呼ぶスレッドで動く。
fn execute(
    program: &eml_lir::Trusted,
    config: &RunConfig,
    host: HostRef,
) -> Result<Finished, RuntimeError> {
    eml_native::execute(program, &link(program), config, host, native_options())
}

/// 検査モードで`config`のrunを`execute`で1回行う。書いた行と、行ごとに書いたスレッドを返す。
fn run_with(
    src: &str,
    config: RunConfig,
) -> (Vec<(String, ThreadId)>, Result<Finished, RuntimeError>) {
    let (host, _) = RecordingHost::new(None);
    let result = execute(
        &eml_test_support::lir(src),
        &config.with_debug_heap(true),
        host.host_ref(),
    );
    (host.lines(), result)
}

/// 仮想の時計で、workerを`workers`個持てるrunを1回行う。
fn run(src: &str, workers: usize) -> (Vec<(String, ThreadId)>, Result<Finished, RuntimeError>) {
    run_with(src, RunConfig::default().with_control(limits(workers)))
}

/// 本物の時計で、workerを1つ持てるrunを1回行う。
fn run_real(src: &str) -> (Vec<(String, ThreadId)>, Result<Finished, RuntimeError>) {
    run_with(
        src,
        RunConfig::default()
            .with_clock(Clock::Real)
            .with_control(limits(1)),
    )
}

fn texts(lines: &[(String, ThreadId)]) -> Vec<&str> {
    lines.iter().map(|(line, _)| line.as_str()).collect()
}

/// 行`text`を書いたスレッド。
fn thread_of(lines: &[(String, ThreadId)], text: &str) -> ThreadId {
    lines
        .iter()
        .find(|(line, _)| line == text)
        .unwrap_or_else(|| panic!("no line {text:?} in {lines:?}"))
        .1
}

fn finished(result: Result<Finished, RuntimeError>) -> Finished {
    result.unwrap_or_else(|error| panic!("{error}"))
}

/// 固定したタスクは`execute`を呼んだスレッドで動き、`main`はworker 0のスレッドで動く。
#[test]
fn run_on_main_runs_on_the_caller_thread() {
    on_native_caller(|| {
        let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () -> println \"pinned\")
  println \"main\"
";
        let (lines, result) = run(src, 1);
        let finished = finished(result);
        assert_eq!(texts(&lines), ["pinned", "main"]);
        let me = std::thread::current().id();
        assert_eq!(thread_of(&lines, "pinned"), me);
        assert_ne!(thread_of(&lines, "main"), me);
        assert_eq!(finished.pinned_tasks, 1);
    })
}

/// 固定したタスクのタイマーも仮想の時計を進める。期限の順に満ちるので、`main`の期限10が先で、固定したタスクの
/// 期限20が後である (docs/spec/io.mdの「時計とdriver」)。
#[test]
fn a_pinned_timer_advances_the_virtual_clock() {
    on_native_caller(|| {
        let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let p = Async.start_on_main (fn () ->
    Async.sleep_ms 20
    println \"pinned\")
  Async.sleep_ms 10
  println \"main\"
  Async.await p
";
        let (lines, result) = run(src, 1);
        finished(result);
        assert_eq!(texts(&lines), ["main", "pinned"]);
        assert_eq!(thread_of(&lines, "pinned"), std::thread::current().id());
    })
}

/// 本物の時計でも固定したタスクのタイマーは満ちる。メインのworkerは自分のdriverで期限まで待つ。時間は確かめない。
#[test]
fn a_pinned_timer_fires_on_the_real_clock() {
    on_native_caller(|| {
        let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () ->
    Async.sleep_ms 5
    println \"timer\")
  println \"done\"
";
        let (lines, result) = run_real(src);
        finished(result);
        assert_eq!(texts(&lines), ["timer", "done"]);
    })
}

/// 固定したタスクが作ったリスナーはメインのworkerのdriverにあり、固定したタスクがworker 0のクライアントを受ける。
#[test]
fn a_pinned_listener_serves_a_worker_0_client() {
    on_native_caller(|| {
        let src = "\
import Async
import Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let (port, l) = Async.run_on_main (fn () -> Net.local_port (Net.listen \"127.0.0.1\" 0))
  let server = Async.start_on_main (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    let (line, s) = Net.read_line s
    Net.close s
    match line with
      | Some text -> println \"server: \\{text}\"
      | None -> println \"eof\")
  let c = Net.connect \"127.0.0.1\" port
  let c = Net.write_line \"hello\" c
  Net.close c
  Async.await server
";
        let (lines, result) = run_real(src);
        finished(result);
        assert_eq!(texts(&lines), ["server: hello"]);
        assert_eq!(
            thread_of(&lines, "server: hello"),
            std::thread::current().id()
        );
    })
}

/// 固定したタスクが接続したストリームは、worker 0に渡っても作ったメインのworkerのdriverに残り、worker 0の書き込みは
/// メインのworkerが出す (docs/spec/io.mdの「時計とdriver」)。
#[test]
fn a_socket_moves_from_a_pinned_task_to_worker_0() {
    on_native_caller(|| {
        let src = "\
import Async
import Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let server = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    let (line, s) = Net.read_line s
    Net.close s
    match line with
      | Some text -> println \"server: \\{text}\"
      | None -> println \"eof\")
  let c = Async.run_on_main (fn () -> Net.connect \"127.0.0.1\" port)
  let c = Net.write_line \"moved\" c
  Net.close c
  Async.await server
";
        let (lines, result) = run_real(src);
        finished(result);
        assert_eq!(texts(&lines), ["server: moved"]);
    })
}

/// 固定したタスクが落としたストリームは、メインのworkerが自分のdriverの待ちで閉じる。worker 0のタスクの読みは
/// EOFで戻り、眠っていたworker 0は起きる (docs/spec/io.mdの「時計とdriver」)。
#[test]
fn a_pinned_task_closing_a_socket_wakes_a_sleeping_worker_0() {
    on_native_caller(|| {
        let src = "\
import Async
import Bytes
import Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let reader = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    let (rest, s) = Net.read_chunk (Bytes.empty ()) s
    Net.close s
    if Bytes.length rest == 0 then println \"eof\" else println \"data\")
  Async.run_on_main (fn () ->
    let c = Net.connect \"127.0.0.1\" port
    Async.sleep_ms 5
    Net.close c)
  Async.await reader
";
        let (lines, result) = run_real(src);
        finished(result);
        assert_eq!(texts(&lines), ["eof"]);
    })
}

/// 鳴ったかを持つwaker。
#[derive(Default)]
struct Bell {
    rung: Mutex<bool>,
    cv: Condvar,
}

impl IoWaker for Bell {
    fn wake(&self) {
        *self.rung.lock().unwrap() = true;
        self.cv.notify_all();
    }
}

impl Bell {
    /// 鳴るか`timeout`が過ぎるまで待ち、鳴った印を下ろす。
    fn wait(&self, timeout: Option<Duration>) {
        let rung = self.rung.lock().unwrap();
        let mut rung = match timeout {
            None => self.cv.wait_while(rung, |rung| !*rung).unwrap(),
            Some(timeout) => {
                self.cv
                    .wait_timeout_while(rung, timeout, |rung| !*rung)
                    .unwrap()
                    .0
            }
        };
        *rung = false;
    }
}

/// テストの`Park`のふるまい。
#[derive(Debug, Clone, Copy)]
enum Mode {
    /// 鳴るか期限まで待ち、`Pending::run`を1回呼ぶ。
    Runs,
    /// `run`を呼ばずにすぐ戻る。
    AtOnce,
    /// 鳴るか期限まで待ち、`run`を呼ばない。
    Never,
    /// 最初の`n`回の待ちの間はrunの外の待ちを抱える。どの待ちも5 msで終わる。
    Holds(usize),
}

/// テストの`Park`が書くもの。作ったスレッドと待ったスレッド、待ちの数、期限のある待ちがあったか。
#[derive(Default)]
struct Log {
    threads: Mutex<Vec<ThreadId>>,
    waits: AtomicUsize,
    timed: AtomicBool,
}

/// テストのためのメインのworkerの`Park`。
struct TestPark {
    mode: Mode,
    bell: Arc<Bell>,
    log: Arc<Log>,
}

impl Park for TestPark {
    fn wait(&mut self, timeout: Option<Duration>, pending: &mut dyn Pending) -> io::Result<()> {
        self.log
            .threads
            .lock()
            .unwrap()
            .push(std::thread::current().id());
        let waits = self.log.waits.fetch_add(1, Ordering::SeqCst) + 1;
        if timeout.is_some() {
            self.log.timed.store(true, Ordering::SeqCst);
        }
        match self.mode {
            Mode::Runs => {
                self.bell.wait(timeout);
                pending.run();
            }
            Mode::AtOnce => {}
            Mode::Never => self.bell.wait(timeout),
            Mode::Holds(n) => {
                pending.set_holds(waits < n);
                self.bell.wait(Some(Duration::from_millis(5)));
            }
        }
        Ok(())
    }

    fn waker(&self) -> Option<Arc<dyn IoWaker>> {
        match self.mode {
            Mode::AtOnce => None,
            _ => Some(Arc::clone(&self.bell) as Arc<dyn IoWaker>),
        }
    }
}

/// `mode`の`Park`を作り、作ったスレッドを`log`に書くもの。
fn park(mode: Mode, log: &Arc<Log>) -> ParkFactory {
    let log = Arc::clone(log);
    Arc::new(move || {
        log.threads
            .lock()
            .unwrap()
            .push(std::thread::current().id());
        Box::new(TestPark {
            mode,
            bell: Arc::default(),
            log: Arc::clone(&log),
        })
    })
}

/// 替えた`Park`も`execute`を呼んだスレッドで作って待ち、`Pending::run`で動かす固定したタスクもそこで動く。どちらの
/// 時計でも同じである。
#[test]
fn a_main_park_runs_on_the_caller_thread() {
    on_native_caller(|| {
        let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () ->
    Async.sleep_ms 5
    println \"pinned\")
  println \"main\"
";
        for clock in [Clock::Virtual, Clock::Real] {
            let log = Arc::new(Log::default());
            let config = RunConfig::default()
                .with_clock(clock)
                .with_control(limits(1))
                .with_main_park(park(Mode::Runs, &log));
            let (lines, result) = run_with(src, config);
            finished(result);
            assert_eq!(texts(&lines), ["pinned", "main"], "{clock:?}");
            let me = std::thread::current().id();
            assert_eq!(thread_of(&lines, "pinned"), me, "{clock:?}");
            let threads = log.threads.lock().unwrap();
            assert!(threads.len() >= 2, "{clock:?}: {threads:?}");
            assert!(threads.iter().all(|&thread| thread == me), "{clock:?}");
        }
    })
}

/// 何も動かさずにすぐ戻る`Park`の後では、メインのworkerは積まれた仕事を`Park`の代わりに動かし、なければ眠った形の
/// ままでいる。出力もrunの数も既定の`Park`と同じである。
#[test]
fn a_park_that_returns_at_once_changes_nothing() {
    on_native_caller(|| {
        let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let p = Async.start_on_main (fn () ->
    Async.sleep_ms 10
    let xs = [1, 2, 3]
    println \"pinned \\{show xs}\")
  Async.sleep_ms 5
  println \"main\"
  Async.await p
";
        let (default_lines, default) = run(src, 1);
        let log = Arc::new(Log::default());
        let (lines, result) = run_with(
            src,
            RunConfig::default()
                .with_control(limits(1))
                .with_main_park(park(Mode::AtOnce, &log)),
        );
        assert_eq!(texts(&lines), texts(&default_lines));
        assert_eq!(texts(&lines), ["main", "pinned [1, 2, 3]"]);
        assert_eq!(finished(result).stats, finished(default).stats);
        assert!(log.waits.load(Ordering::SeqCst) >= 1);
    })
}

const CHAN_DEADLOCK: &str = "\
import Async
import Chan
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () -> Async.sleep_ms 1)
  let c : Chan.Chan Int = Chan.new 0
  println (show (Chan.recv c))
";

const ACCEPT_DEADLOCK: &str = "\
import Async
import Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () -> Async.sleep_ms 1)
  let l = Net.listen \"127.0.0.1\" 0
  let (s, l) = Net.accept l
  Net.close_listener l
  Net.close s
";

/// `Park`が最初の待ちで`set_holds(true)`を書き、5回目の待ちで下ろす`clock`のrunで、`src`はデッドロックで終わる。
/// 固定したタスクはメインのworkerが`Park`に入った後にだけ動くので、最初の待ちはデッドロックになりうるより前に来る。
/// 判定は抱えるのをやめた後なので、`Park`は少なくとも5回待っている。
/// `Park`が最初の待ちで`set_holds(true)`を書き、5回目の待ちで下ろす`clock`のrunで、`src`はデッドロックで終わる。
/// 固定したタスクはメインのworkerが`Park`に入った後にだけ動くので、最初の待ちはデッドロックになりうるより前に来る。
/// 判定は抱えるのをやめた後なので、`Park`は少なくとも5回待っている。
fn defers_the_verdict(src: &str, clock: Clock) {
    let log = Arc::new(Log::default());
    let config = RunConfig::default()
        .with_clock(clock)
        .with_control(limits(1))
        .with_main_park(park(Mode::Holds(5), &log));
    let (lines, result) = run_with(src, config);
    assert_eq!(texts(&lines), Vec::<&str>::new());
    let error = result.unwrap_err();
    assert!(matches!(error, RuntimeError::Deadlock), "{error:?}");
    let waits = log.waits.load(Ordering::SeqCst);
    assert!(waits >= 5, "{waits}");
}

/// `Park`がrunの外の待ちを抱えている間、worker 0はデッドロックと決めず、抱えるのをやめた後にrunはデッドロックで
/// 終わる。本物の時計の判定は保留の操作のない場合である。
#[test]
fn a_holding_park_defers_the_deadlock_verdict() {
    on_native_caller(|| {
        defers_the_verdict(CHAN_DEADLOCK, Clock::Real);
    })
}

/// 仮想の時計でも同じである。channelの待ちは保留の操作のない判定で、`accept`は終わりえない操作が残る判定である。
#[test]
fn a_holding_park_defers_the_deadlock_verdict_on_the_virtual_clock() {
    on_native_caller(|| {
        defers_the_verdict(CHAN_DEADLOCK, Clock::Virtual);
        defers_the_verdict(ACCEPT_DEADLOCK, Clock::Virtual);
    })
}

/// 窓を開いたかをHostの行で見て、開いていればrunの外の待ちを抱える`Park`。`lower_after`回抱えて待った後に下ろす。
struct WindowPark {
    host: Arc<RecordingHost>,
    bell: Arc<Bell>,
    held: usize,
    lower_after: usize,
    lowered: Arc<AtomicBool>,
}

impl WindowPark {
    fn open(&self) -> bool {
        self.host.lines().iter().any(|(line, _)| line == "open")
    }
}

impl Park for WindowPark {
    fn wait(&mut self, timeout: Option<Duration>, pending: &mut dyn Pending) -> io::Result<()> {
        let open = self.open();
        if open && self.held < self.lower_after {
            // 次の`run`がメインのworkerを眠らせる前に書く
            pending.set_holds(true);
            self.held += 1;
            self.bell.wait(Some(Duration::from_millis(5)));
        } else {
            if open {
                pending.set_holds(false);
                self.lowered.store(true, Ordering::SeqCst);
            }
            self.bell.wait(timeout);
        }
        pending.run();
        // 窓は`run`の中で開きうる。戻ることもタスクを動かさせるので、開いていれば戻る前に抱える
        if !open && self.open() {
            pending.set_holds(true);
        }
        Ok(())
    }

    fn waker(&self) -> Option<Arc<dyn IoWaker>> {
        Some(Arc::clone(&self.bell) as Arc<dyn IoWaker>)
    }
}

/// 固定したタスクが「窓」を開いたのを見ると、`Park`はタスクを動かさせる前か戻る前に`set_holds(true)`を書き、後で
/// 下ろす。窓は`run`の中で開くので、`Park`は`run`の後にも見て、戻る前に抱える。戻った後にメインのworkerが、起こされた
/// タスクを代わりに動かしうるためである。固定したタスクは窓を開いた後に仮想の時計で眠り、それから届かないchannelを
/// 待つ。runはデッドロックで終わるが、判定は`Park`が下ろした後である。
#[test]
fn a_park_that_raises_holds_once_a_window_is_open_defers_the_verdict() {
    on_native_caller(|| {
        let src = "\
import Async
import Chan
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () ->
    println \"open\"
    Async.sleep_ms 10
    let c : Chan.Chan Int = Chan.new 0
    println (show (Chan.recv c)))
";
        let (host, _) = RecordingHost::new(None);
        let lowered = Arc::new(AtomicBool::new(false));
        let factory: ParkFactory = {
            let (host, lowered) = (Arc::clone(&host), Arc::clone(&lowered));
            Arc::new(move || {
                Box::new(WindowPark {
                    host: Arc::clone(&host),
                    bell: Arc::default(),
                    held: 0,
                    lower_after: 5,
                    lowered: Arc::clone(&lowered),
                })
            })
        };
        let config = RunConfig::default()
            .with_debug_heap(true)
            .with_control(limits(1))
            .with_main_park(factory);
        let result = execute(&eml_test_support::lir(src), &config, host.host_ref());
        assert_eq!(texts(&host.lines()), ["open"]);
        let error = result.unwrap_err();
        assert!(matches!(error, RuntimeError::Deadlock), "{error:?}");
        assert!(
            lowered.load(Ordering::SeqCst),
            "the verdict came before the park lowered holds"
        );
    })
}

/// `run`の前にいつも`set_holds(true)`を立て、`run`の後に窓が開いていなければ下ろす`Park`。`wait`から戻らずに`run`を
/// 呼び続け、窓が開いた後は`lower_after`回抱えて待ってから下ろす。`raise_before_run`が偽なら、窓を見てから立てる。
struct ProtocolPark {
    host: Arc<RecordingHost>,
    bell: Arc<Bell>,
    raise_before_run: bool,
    held: usize,
    lower_after: usize,
    lowered: Arc<AtomicBool>,
}

impl ProtocolPark {
    fn open(&self) -> bool {
        self.host.lines().iter().any(|(line, _)| line == "open")
    }
}

impl Park for ProtocolPark {
    fn wait(&mut self, timeout: Option<Duration>, pending: &mut dyn Pending) -> io::Result<()> {
        let mut timeout = timeout;
        loop {
            self.bell.wait(timeout);
            let lowered = self.lowered.load(Ordering::SeqCst);
            if !lowered && self.held >= self.lower_after {
                pending.set_holds(false);
                self.lowered.store(true, Ordering::SeqCst);
            } else if !lowered && self.raise_before_run {
                pending.set_holds(true);
            }
            let Progress::Wait(next) = pending.run() else {
                return Ok(());
            };
            if self.lowered.load(Ordering::SeqCst) {
                timeout = next;
            } else if self.open() {
                if !self.raise_before_run {
                    pending.set_holds(true);
                }
                self.held += 1;
                timeout = Some(Duration::from_millis(5));
            } else {
                pending.set_holds(false);
                timeout = next;
            }
        }
    }

    fn waker(&self) -> Option<Arc<dyn IoWaker>> {
        Some(Arc::clone(&self.bell) as Arc<dyn IoWaker>)
    }
}

/// `run`がrunの外の待ちを始めうる`Park`は、`run`の前に`set_holds(true)`を立て、何も始まらなければ後で下ろす。固定した
/// タスクは窓を開くとすぐに届かないchannelを待ち、そのときタイマーは残っていない。`run`が最後に眠らせたメインの
/// workerがworker 0を起こしても、判定は`run`の前に立てた真を読むので、runは`Park`が下ろした後にデッドロックで終わる。
/// 先頭の`sleep_ms 1`で、窓は最初の`run`でなく後の`run`で開く。最初の`run`で開く形は
/// `a_window_opened_by_the_first_pinned_task_is_held`が確かめる。
#[test]
fn a_park_that_raises_holds_before_run_defers_the_verdict() {
    on_native_caller(|| {
        let src = "\
import Async
import Chan
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () ->
    Async.sleep_ms 1
    println \"open\"
    let c : Chan.Chan Int = Chan.new 0
    println (show (Chan.recv c)))
";
        let (host, _) = RecordingHost::new(None);
        let lowered = Arc::new(AtomicBool::new(false));
        let factory: ParkFactory = {
            let (host, lowered) = (Arc::clone(&host), Arc::clone(&lowered));
            Arc::new(move || {
                Box::new(ProtocolPark {
                    host: Arc::clone(&host),
                    bell: Arc::default(),
                    raise_before_run: true,
                    held: 0,
                    lower_after: 5,
                    lowered: Arc::clone(&lowered),
                })
            })
        };
        let config = RunConfig::default()
            .with_debug_heap(true)
            .with_control(limits(1))
            .with_main_park(factory);
        let result = execute(&eml_test_support::lir(src), &config, host.host_ref());
        assert_eq!(texts(&host.lines()), ["open"]);
        let error = result.unwrap_err();
        assert!(matches!(error, RuntimeError::Deadlock), "{error:?}");
        assert!(
            lowered.load(Ordering::SeqCst),
            "the verdict came before the park lowered holds"
        );
    })
}

/// `run`を呼ばずに`wait`から戻る`Park`で、規則のとおりに抱える。待ちに入るときに窓が開いていなければ下ろし、
/// 眠ってから、戻ってタスクを動かさせる前に立てる。窓が開いた後は`lower_after`回抱えて待ってから下ろす。
struct ReturningPark {
    host: Arc<RecordingHost>,
    bell: Arc<Bell>,
    held: usize,
    lower_after: usize,
    lowered: Arc<AtomicBool>,
}

impl Park for ReturningPark {
    fn wait(&mut self, timeout: Option<Duration>, pending: &mut dyn Pending) -> io::Result<()> {
        if self.lowered.load(Ordering::SeqCst) {
            self.bell.wait(timeout);
        } else if self.host.lines().iter().any(|(line, _)| line == "open") {
            self.held += 1;
            if self.held >= self.lower_after {
                pending.set_holds(false);
                self.lowered.store(true, Ordering::SeqCst);
                self.bell.wait(timeout);
            } else {
                self.bell.wait(Some(Duration::from_millis(5)));
            }
        } else {
            pending.set_holds(false);
            self.bell.wait(timeout);
            pending.set_holds(true);
        }
        Ok(())
    }

    fn waker(&self) -> Option<Arc<dyn IoWaker>> {
        Some(Arc::clone(&self.bell) as Arc<dyn IoWaker>)
    }
}

/// 最初の固定したタスクがすぐに窓を開き、そのまま届かないchannelを待つ。固定したタスクは`Park`が制御を受け取った
/// 後にだけ動くので、`run`を呼ぶ`Park`も戻る`Park`も、タスクを動かす前に立てた真で判定を止め、下ろした後にだけ
/// runはデッドロックで終わる。この試験は約束を記すものである。最初の待ちの前の`drive`を戻しても、その`drive`は
/// たいていタスクが置かれる前に動くので、タイミングの差し込みなしには落ちない。
#[test]
fn a_window_opened_by_the_first_pinned_task_is_held() {
    on_native_caller(|| {
        let src = "\
import Async
import Chan
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () ->
    println \"open\"
    let c : Chan.Chan Int = Chan.new 0
    println (show (Chan.recv c)))
";
        for returns in [false, true] {
            let (host, _) = RecordingHost::new(None);
            let lowered = Arc::new(AtomicBool::new(false));
            let factory: ParkFactory = {
                let (host, lowered) = (Arc::clone(&host), Arc::clone(&lowered));
                Arc::new(move || -> Box<dyn Park> {
                    let (host, bell, lowered) =
                        (Arc::clone(&host), Arc::default(), Arc::clone(&lowered));
                    if returns {
                        Box::new(ReturningPark {
                            host,
                            bell,
                            held: 0,
                            lower_after: 5,
                            lowered,
                        })
                    } else {
                        Box::new(ProtocolPark {
                            host,
                            bell,
                            raise_before_run: true,
                            held: 0,
                            lower_after: 5,
                            lowered,
                        })
                    }
                })
            };
            let config = RunConfig::default()
                .with_debug_heap(true)
                .with_control(limits(1))
                .with_main_park(factory);
            let result = execute(&eml_test_support::lir(src), &config, host.host_ref());
            assert_eq!(texts(&host.lines()), ["open"], "returns {returns}");
            let error = result.unwrap_err();
            assert!(
                matches!(error, RuntimeError::Deadlock),
                "returns {returns}: {error:?}"
            );
            assert!(
                lowered.load(Ordering::SeqCst),
                "returns {returns}: the verdict came before the park lowered holds"
            );
        }
    })
}

/// 本物の時計で、`run`を呼ばずに`timeout`が過ぎたら戻る`Park`の下でも、固定したタスクのタイマーは満ちる。期限を
/// 過ぎるとメインのworkerは待ちを抜け、`drive`がタイマーを拾う。
#[test]
fn a_park_that_returns_at_its_timeout_collects_a_pinned_timer() {
    on_native_caller(|| {
        let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () ->
    Async.sleep_ms 5
    println \"pinned\")
  println \"main\"
";
        let log = Arc::new(Log::default());
        let config = RunConfig::default()
            .with_clock(Clock::Real)
            .with_control(limits(1))
            .with_main_park(park(Mode::Never, &log));
        let (lines, result) = run_with(src, config);
        finished(result);
        assert_eq!(texts(&lines), ["pinned", "main"]);
        assert!(log.timed.load(Ordering::SeqCst));
    })
}

/// 既定の`Park`では、メインのworkerは自分のdriverで待つので、固定したタスクのソケットの読みが終わる。
#[test]
fn a_pinned_socket_read_completes_under_the_default_park() {
    on_native_caller(|| {
        let src = "\
import Async
import Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let reader = Async.start_on_main (fn () ->
    let c = Net.connect \"127.0.0.1\" port
    let (line, c) = Net.read_line c
    Net.close c
    match line with
      | Some text -> println \"pinned: \\{text}\"
      | None -> println \"eof\")
  let (s, l) = Net.accept l
  Net.close_listener l
  let s = Net.write_line \"hello\" s
  Net.close s
  Async.await reader
";
        let config = RunConfig::default()
            .with_clock(Clock::Real)
            .with_control(limits(1))
            .with_main_park(Arc::new(|| Box::new(DefaultPark)));
        let (lines, result) = run_with(src, config);
        finished(result);
        assert_eq!(texts(&lines), ["pinned: hello"]);
        assert_eq!(
            thread_of(&lines, "pinned: hello"),
            std::thread::current().id()
        );
    })
}

/// メインのworkerのdriverのOSの源 (`Pending::io`) を自分のループで待つ`Park` (docs/spec/scheduler.mdの「メインのworkerの待ち」)。
#[cfg(unix)]
mod io_source {
    use std::io::{Read, Write};
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixStream;
    use std::time::Instant;

    use eml_sched::park::PollSource;

    use super::*;

    /// ソケットの対の片方に1バイト書くwaker。
    struct SocketBell(UnixStream);

    impl IoWaker for SocketBell {
        fn wake(&self) {
            let _ = (&self.0).write(&[1]);
        }
    }

    /// GUIのツールキットのループの形の`Park`。`default_wait`を呼ばず、wakerの端と`pending.io()`のfdを`poll(2)`で
    /// 待っては`run`を呼び、`Stopping`で戻る。
    struct FdPark {
        bell: Arc<SocketBell>,
        rx: UnixStream,
        sourced: Arc<AtomicBool>,
        runs: Arc<AtomicUsize>,
    }

    impl Park for FdPark {
        fn wait(
            &mut self,
            mut timeout: Option<Duration>,
            pending: &mut dyn Pending,
        ) -> io::Result<()> {
            let start = Instant::now();
            loop {
                assert!(
                    start.elapsed() < Duration::from_secs(2),
                    "the park never ended"
                );
                let mut fds = vec![libc::pollfd {
                    fd: self.rx.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                }];
                if let Some(PollSource::Fd(fd)) = pending.io() {
                    self.sourced.store(true, Ordering::SeqCst);
                    fds.push(libc::pollfd {
                        fd,
                        events: libc::POLLIN,
                        revents: 0,
                    });
                }
                // 期限のない待ちも1 sで切り、壊れた源の道がテストを止めずに上の確かめで落ちるようにする
                let ms = timeout.map_or(1000, |t| t.as_micros().div_ceil(1000).min(1000) as i32);
                // SAFETY: `fds`は局所の配列で、カーネルは`revents`だけを書く
                let n = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, ms) };
                assert!(n >= 0, "{}", io::Error::last_os_error());
                let mut drained = [0u8; 64];
                while (&self.rx).read(&mut drained).is_ok_and(|n| n > 0) {}
                self.runs.fetch_add(1, Ordering::SeqCst);
                match pending.run() {
                    Progress::Wait(next) => timeout = next,
                    Progress::Stopping | Progress::Busy => return Ok(()),
                }
            }
        }

        fn waker(&self) -> Option<Arc<dyn IoWaker>> {
            Some(Arc::clone(&self.bell) as Arc<dyn IoWaker>)
        }
    }

    fn fd_park(sourced: &Arc<AtomicBool>, runs: &Arc<AtomicUsize>) -> ParkFactory {
        let (sourced, runs) = (Arc::clone(sourced), Arc::clone(runs));
        Arc::new(move || {
            let (tx, rx) = UnixStream::pair().unwrap();
            tx.set_nonblocking(true).unwrap();
            rx.set_nonblocking(true).unwrap();
            Box::new(FdPark {
                bell: Arc::new(SocketBell(tx)),
                rx,
                sourced: Arc::clone(&sourced),
                runs: Arc::clone(&runs),
            })
        })
    }

    /// `pending.io()`のfdを待って`run`を呼ぶ`Park`の下で、固定したタスクのソケットの読みが本物のdriverで終わる。
    /// 完了を知らせるのはOSの源だけで、`Park`のwakerは鳴らない。`Park`が呼ぶ`run`は始めに1回、待たずにdriverに問い、
    /// 続く集める地点がその完了を渡す。
    #[test]
    fn a_park_waiting_on_the_io_source_finishes_a_pinned_exchange() {
        on_native_caller(|| {
            let src = "\
import Async
import Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let reader = Async.start_on_main (fn () ->
    let c = Net.connect \"127.0.0.1\" port
    let (line, c) = Net.read_line c
    let c = Net.write_line \"back\" c
    Net.close c
    match line with
      | Some text -> println \"pinned: \\{text}\"
      | None -> println \"eof\")
  let (s, l) = Net.accept l
  Net.close_listener l
  let s = Net.write_line \"hello\" s
  let (line, s) = Net.read_line s
  Net.close s
  Async.await reader
  match line with
    | Some text -> println \"main: \\{text}\"
    | None -> println \"eof\"
";
            let sourced = Arc::new(AtomicBool::new(false));
            let runs = Arc::new(AtomicUsize::new(0));
            let config = RunConfig::default()
                .with_clock(Clock::Real)
                .with_control(limits(1))
                .with_main_park(fd_park(&sourced, &runs));
            let (lines, result) = run_with(src, config);
            finished(result);
            assert_eq!(texts(&lines), ["pinned: hello", "main: back"]);
            assert_eq!(
                thread_of(&lines, "pinned: hello"),
                std::thread::current().id()
            );
            assert!(sourced.load(Ordering::SeqCst));
        })
    }

    /// メインのworkerのdriverができ、保留の操作がなくなった後に、メインのworkerを起こしても源は読めるままにならない。
    /// 固定したタスクが眠る間、`Park`は回り続けず、`run`を数回だけ呼ぶ。
    #[test]
    fn a_wake_with_nothing_in_flight_does_not_leave_the_source_ready() {
        on_native_caller(|| {
            let src = "\
import Async
import Net
import Chan
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let ch : Chan.Chan Int = Chan.new 0
  let reader = Async.start_on_main (fn () ->
    let c = Net.connect \"127.0.0.1\" port
    Net.close c
    let _ = Chan.recv ch
    Async.sleep_ms 100
    println \"pinned 1\")
  let (s, l) = Net.accept l
  Net.close_listener l
  Net.close s
  Async.sleep_ms 20
  let _ = Chan.send 1 ch
  Async.await reader
";
            let sourced = Arc::new(AtomicBool::new(false));
            let runs = Arc::new(AtomicUsize::new(0));
            let config = RunConfig::default()
                .with_clock(Clock::Real)
                .with_control(limits(1))
                .with_main_park(fd_park(&sourced, &runs));
            let (lines, result) = run_with(src, config);
            finished(result);
            assert_eq!(texts(&lines), ["pinned 1"]);
            assert!(sourced.load(Ordering::SeqCst));
            let runs = runs.load(Ordering::SeqCst);
            assert!(runs < 100, "the park called run {runs} times");
        })
    }
}

/// 待ちで誤りを返す`Park`。
struct FailingPark;

impl Park for FailingPark {
    fn wait(&mut self, _: Option<Duration>, _: &mut dyn Pending) -> io::Result<()> {
        Err(io::Error::other("boom"))
    }

    fn waker(&self) -> Option<Arc<dyn IoWaker>> {
        None
    }
}

/// 固定したタスクが始めるタスクも、その中の`Async.scope`が始めるタスクも固定する。どれもメインのworkerで動く。
#[test]
fn children_of_a_pinned_task_stay_on_the_main_worker() {
    on_native_caller(|| {
        let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () ->
    let a = Async.start (fn () -> println \"child\")
    Async.await a
    let n = Async.scope (fn _ ->
      let b = Async.start (fn () -> println \"grandchild\")
      Async.await b
      1)
    println \"nested \\{show n}\")
  println \"main\"
";
        let (lines, result) = run(src, 2);
        let finished = finished(result);
        assert_eq!(texts(&lines), ["child", "grandchild", "nested 1", "main"]);
        let me = std::thread::current().id();
        for text in ["child", "grandchild", "nested 1"] {
            assert_eq!(thread_of(&lines, text), me, "{text}");
        }
        assert_ne!(thread_of(&lines, "main"), me);
        assert_eq!(finished.pinned_tasks, 3);
    })
}

/// 固定したタスクの`par`の右の子は、空いたworkerが取りうる。worker 1は始めから空いているが、取るかはスケジュールで
/// 決まる。ネイティブのコードは`placed`を数えないので、置いたことは確かめない (docs/spec/native.mdの「実行の始めと終わり」)。
#[test]
fn par_in_a_pinned_task_is_placed_on_a_worker() {
    on_native_caller(|| {
        let src = "\
import Std.Par
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let n = Async.run_on_main (fn () ->
    let (a, b) = Par.par (fn () -> 1) (fn () -> 2)
    a + b)
  println (show n)
";
        let (lines, result) = run(src, 2);
        finished(result);
        assert_eq!(texts(&lines), ["3"]);
    })
}

/// 固定したタスクの`compute`の仕事も、空いたworkerが取りうる。`main`は待っていて、worker 1は始めから空いているが、
/// どのworkerで動くかはスケジュールで決まる。ネイティブのコードは`placed_jobs`を数えないので、置いたことは確かめない
/// (docs/spec/native.mdの「実行の始めと終わり」)。
#[test]
fn compute_in_a_pinned_task_is_placed_on_a_worker() {
    on_native_caller(|| {
        let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let n = Async.run_on_main (fn () -> Async.compute (fn () -> 20 + 1))
  println (show n)
";
        let (lines, result) = run(src, 2);
        finished(result);
        assert_eq!(texts(&lines), ["21"]);
    })
}

/// `Finished.pinned_tasks`は固定して始めたタスクを数える。固定したタスクが始めたタスクも数え、ほかのタスクは数えない。
/// workerの数によらない。
#[test]
fn pinned_tasks_are_counted() {
    on_native_caller(|| {
        let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let a = Async.start_on_main (fn () ->
    let c = Async.start (fn () -> 1)
    Async.await c)
  let b = Async.start (fn () -> 2)
  let x = Async.await a + Async.await b
  println (show x)
";
        for workers in [1, 2] {
            let (lines, result) = run(src, workers);
            let finished = finished(result);
            assert_eq!(texts(&lines), ["3"], "workers {workers}");
            assert_eq!(finished.pinned_tasks, 2, "workers {workers}");
        }
    })
}

/// `start_off_main`は固定したタスクからでも、新しいタスクをworkerの輪に置く。別のworkerのスレッドで動き、
/// `Finished.pinned_tasks`は固定した親の1つだけを数える (docs/spec/stdlib.mdの「メインのworker」)。
#[test]
fn spawn_off_main_from_a_pinned_task_runs_on_a_worker() {
    on_native_caller(|| {
        let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () ->
    println \"pinned\"
    let t = Async.start_off_main (fn () -> println \"off\")
    Async.await t
    Async.spawn_off_main (fn () -> println \"spawned\")
    Async.sleep_ms 1)
  println \"main\"
";
        let (lines, result) = run(src, 2);
        let finished = finished(result);
        assert_eq!(texts(&lines), ["pinned", "off", "spawned", "main"]);
        let me = std::thread::current().id();
        assert_eq!(thread_of(&lines, "pinned"), me);
        assert_ne!(thread_of(&lines, "off"), me);
        assert_ne!(thread_of(&lines, "spawned"), me);
        assert_eq!(finished.pinned_tasks, 1);
    })
}

/// 固定したスコープを閉じるときは、輪に置いた固定しない子の終わりも待つ。
#[test]
fn closing_a_pinned_scope_waits_for_an_unpinned_child() {
    on_native_caller(|| {
        let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () ->
    Async.scope (fn _ ->
      Async.spawn_off_main (fn () ->
        Async.sleep_ms 5
        println \"child\")
      println \"body\"))
  println \"main\"
";
        let (lines, result) = run(src, 2);
        let finished = finished(result);
        assert_eq!(texts(&lines), ["body", "child", "main"]);
        assert_ne!(thread_of(&lines, "child"), std::thread::current().id());
        assert_eq!(finished.pinned_tasks, 1);
    })
}

/// 固定したスコープを取り消すと、輪に置いた固定しない子にも届き、スコープはその終わりを待って閉じる。
#[test]
fn cancelling_a_pinned_scope_reaches_an_unpinned_child() {
    on_native_caller(|| {
        let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () ->
    Async.scope (fn s ->
      Async.spawn_off_main (fn () ->
        println \"started\"
        Async.sleep_ms 100000
        println \"late\")
      Async.sleep_ms 5
      Async.cancel_scope s
      println \"body\"))
  println \"main\"
";
        let (lines, result) = run(src, 2);
        let finished = finished(result);
        assert_eq!(texts(&lines), ["started", "body", "main"]);
        assert_ne!(thread_of(&lines, "started"), std::thread::current().id());
        assert_eq!(finished.pinned_tasks, 1);
    })
}

/// `run`を一度も呼ばない`Park`でも`main`は止まらない。時計、判定、`END`はworker 0にあり、runはどちらの時計でも
/// いつもの出力で終わる。メインのworkerの繰り返しはいつも`Park`の待ちから始まるので、`Park`は必ず呼ばれる。固定した
/// タスクは、`Park`が戻った後にメインのworkerが代わりに動かす。`Park`を抜けるのは、起こされたときか期限を過ぎた
/// ときだけである。
#[test]
fn a_park_that_never_runs_pending_still_ends_main() {
    on_native_caller(|| {
        let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let p = Async.start_on_main (fn () -> Async.sleep_ms 3)
  let t = Async.start (fn () ->
    Async.sleep_ms 10
    1)
  Async.sleep_ms 5
  Async.await p
  println \"main \\{show (Async.await t)}\"
";
        for clock in [Clock::Virtual, Clock::Real] {
            let log = Arc::new(Log::default());
            let config = RunConfig::default()
                .with_clock(clock)
                .with_control(limits(2))
                .with_main_park(park(Mode::Never, &log));
            let (lines, result) = run_with(src, config);
            finished(result);
            assert_eq!(texts(&lines), ["main 1"], "{clock:?}");
            assert!(log.waits.load(Ordering::SeqCst) >= 1, "{clock:?}");
        }
    })
}

/// `Drop`でpanicする`Park`。待ちは既定の`Park`と同じである。
struct DropPanicPark;

impl Park for DropPanicPark {
    fn wait(&mut self, _timeout: Option<Duration>, pending: &mut dyn Pending) -> io::Result<()> {
        pending.default_wait()
    }

    fn waker(&self) -> Option<Arc<dyn IoWaker>> {
        None
    }
}

impl Drop for DropPanicPark {
    fn drop(&mut self) {
        panic!("park drop");
    }
}

/// `Drop`でpanicする`Park`は、runを`Park`の失敗で終える。どのpanicもrunの外に出ないので、呼び出しは戻り、プログラムの
/// 出力は残る (docs/spec/scheduler.mdの「メインのworkerの待ち」、docs/spec/native.mdの「実行の始めと終わり」)。VMの
/// `execute`はそのpanicを起こし直す (docs/spec/native.mdの「VMとの違い」の4)。次のrunはいつもどおり動く。runの終わり方は
/// faultだけで比べる。
#[test]
fn a_park_whose_drop_panics_fails_the_run_as_a_park_failure() {
    on_native_caller(|| {
        let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () -> println \"pinned\")
  println \"main\"
";
        let config = RunConfig::default()
            .with_control(limits(2))
            .with_main_park(Arc::new(|| Box::new(DropPanicPark)));
        let (lines, result) = run_with(src, config);
        assert_eq!(texts(&lines), ["pinned", "main"]);
        let error = result.unwrap_err();
        let RuntimeError::Fault { fault, .. } = &error else {
            panic!("{error}")
        };
        assert_eq!(
            *fault,
            RunFault::Park("the park panicked when dropped".to_string())
        );

        let (lines, result) = run(src, 2);
        finished(result);
        assert_eq!(texts(&lines), ["pinned", "main"]);
    })
}

/// `eml_fatal`を通って終わるrun。致命的な誤りの道のテストはmodule `fatal`に置く
/// (docs/implementation/testing.mdの「`eml_native` の検証」)。
mod fatal {
    use super::*;

    /// 固定したタスクの`exit`は、ほかのworkerのタスクと同じくrunを捨て、runはその終了コードで終わる。
    #[test]
    fn exit_in_a_pinned_task_ends_the_run() {
        on_native_caller(|| {
            let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let p = Async.start_on_main (fn () -> (exit 5 : Unit))
  Async.await p
  println \"unreachable\"
";
            let (lines, result) = run(src, 1);
            assert_eq!(texts(&lines), Vec::<&str>::new());
            assert_eq!(finished(result).exit, Some(5));
        })
    }

    /// 固定したタスクが眠っている間の`main`の`exit`も、runを終わらせる。メインのworkerは`END`で起きて抜ける。
    #[test]
    fn exit_in_main_ends_a_run_with_a_sleeping_pinned_task() {
        on_native_caller(|| {
            let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let p = Async.start_on_main (fn () ->
    Async.sleep_ms 1000
    println \"late\")
  Async.sleep_ms 1
  (exit 4 : Unit)
  Async.await p
";
            let (lines, result) = run(src, 1);
            assert_eq!(texts(&lines), Vec::<&str>::new());
            assert_eq!(finished(result).exit, Some(4));
        })
    }

    /// 固定したタスクの読みがdriverに出ている間に`main`のタスクが誤りで止まっても、runはその誤りで終わる。メインの
    /// workerは`END`で起き、自分のスレッドでdriverを静止させてから戻り、呼んだスレッドはその後にworker 0をjoinして
    /// 畳み込む。ネイティブのコードは`max_depth`を読まず、深さの上限はworkerのスタックなので、ここではスタックを`real`
    /// の256 KiB上までにして`main`を深さの上限で止める (docs/spec/native.mdの「VMとの違い」の1)。
    #[test]
    fn an_error_in_main_ends_a_run_with_a_pinned_read_in_flight() {
        on_native_caller(|| {
            let src = "\
import Async
import Bytes
import Net
deep : Int -> <Panic> Int
deep n = if n == 0 then 0 else 1 + deep (n - 1)
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let reader = Async.start_on_main (fn () ->
    let c = Net.connect \"127.0.0.1\" port
    let c = Net.write_line \"ready\" c
    let (buf, c) = Net.read_chunk (Bytes.empty ()) c
    Net.close c
    println \"read \\{show (Bytes.length buf)}\")
  let (s, l) = Net.accept l
  Net.close_listener l
  let (_, s) = Net.read_line s
  Async.sleep_ms 5
  println (show (deep 100000))
  Net.close s
  Async.await reader
";
            let config = RunConfig::default()
                .with_clock(Clock::Real)
                .with_control(limits(1))
                .with_debug_heap(true);
            let options = Options {
                stack: (4 << 20) + (256 << 10),
                ..native_options()
            };
            let (host, _) = RecordingHost::new(None);
            let program = eml_test_support::lir(src);
            let result =
                eml_native::execute(&program, &link(&program), &config, host.host_ref(), options);
            assert_eq!(texts(&host.lines()), Vec::<&str>::new());
            let error = result.unwrap_err();
            assert!(
                error
                    .to_string()
                    .starts_with("the call depth limit is exceeded"),
                "{error}"
            );
        })
    }

    /// 固定したタスクの読みがdriverに出ている間に`main`が確保量の上限で止まっても、runはその誤りで終わる。メインの
    /// workerは`END`で起き、自分のスレッドでdriverを静止させてから戻り、呼んだスレッドはその後にworker 0をjoinして
    /// 畳み込む (docs/spec/native.mdの「安全点」、docs/spec/scheduler.mdの「runの終わり」)。
    #[test]
    fn a_memory_limit_in_main_ends_a_run_with_a_pinned_read_in_flight() {
        on_native_caller(|| {
            let src = "\
import Async
import Bytes
import Net
data L =
  | E
  | C Int L
grow : Int -> L -> <Panic> Int
grow n xs = if n == 0 then 0 else grow (n - 1) (C n xs)
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let reader = Async.start_on_main (fn () ->
    let c = Net.connect \"127.0.0.1\" port
    let c = Net.write_line \"ready\" c
    let (buf, c) = Net.read_chunk (Bytes.empty ()) c
    Net.close c
    println \"read \\{show (Bytes.length buf)}\")
  let (s, l) = Net.accept l
  Net.close_listener l
  let (_, s) = Net.read_line s
  Async.sleep_ms 5
  println (show (grow 1000000 E))
  Net.close s
  Async.await reader
";
            let control = Arc::new(Control::new(Limits {
                workers: 1,
                max_bytes: 4 << 20,
                ..Limits::default()
            }));
            let (lines, result) = run_with(
                src,
                RunConfig::default()
                    .with_clock(Clock::Real)
                    .with_control(control),
            );
            assert_eq!(texts(&lines), Vec::<&str>::new());
            let error = result.unwrap_err();
            assert_eq!(error.to_string(), "the memory limit is exceeded in `grow`");
        })
    }

    /// `Pending::default_wait`のものでない`Park::wait`の誤りは、`Park`の誤りとしてrunを止め、`Machine`は壊れない
    /// (docs/spec/scheduler.mdの「メインのworkerの待ち」)。
    #[test]
    fn an_error_of_the_park_stops_the_run_as_a_park_failure() {
        on_native_caller(|| {
            let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () -> println \"pinned\")
";
            let config = RunConfig::default()
                .with_control(limits(1))
                .with_main_park(Arc::new(|| Box::new(FailingPark)));
            let (lines, result) = run_with(src, config);
            let error = result.unwrap_err();
            // 関数の名前は比べない。ネイティブのコードでは、runの終わりに駆動が作る誤りは`<native code>`を名指す
            // (docs/spec/native.mdの「VMとの違い」の4)
            let RuntimeError::Fault { fault, .. } = &error else {
                panic!("{error}")
            };
            assert_eq!(fault.to_string(), "the main worker's park failed: boom");
            assert!(!error.is_broken());
            assert!(lines.is_empty(), "{lines:?}");
        })
    }

    /// 固定したタスクのタイマーを待つメインのworkerの`Park`のwakerを、割り込みが鳴らし、runは割り込みで終わる。割り込みを
    /// 送るのは、`Park`がそのタイマーの期限で待った後である。
    #[test]
    fn an_interrupt_reaches_a_main_worker_in_a_custom_park() {
        on_native_caller(|| {
            let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () -> Async.sleep_ms 100000)
";
            let log = Arc::new(Log::default());
            let control = limits(2);
            let config = RunConfig::default()
                .with_clock(Clock::Real)
                .with_control(Arc::clone(&control))
                .with_main_park(park(Mode::Runs, &log));
            let interrupter = {
                let log = Arc::clone(&log);
                std::thread::spawn(move || {
                    while !log.timed.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    control.interrupt();
                })
            };
            let (_, result) = run_with(src, config);
            interrupter.join().unwrap();
            let error = result.unwrap_err();
            assert!(error.interrupted(), "{error:?}");
        })
    }
}
