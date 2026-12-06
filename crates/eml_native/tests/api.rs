//! `eml_vm`の`api`のテストのうちプログラムを流すものを、ネイティブのコードで流す。`exit`が書く終わりの欄と、眠る間の
//! 割り込みで止まるrunと、本物のdriverの`Std.Net`と、渡したdriverのrunと、通常のファイルでないものを開く
//! `Std.Stream`である。テストは元と同じ名前と期待する値を持ち、補助は`common::native`の同じ名前のものである
//! (docs/implementation/testing.mdの「`eml_native`の検証」)。VMの`eml_vm::execute`には、同じ引数を取る
//! `execute_native`が当たり、`with_driver`の`Machine`には`common::native::run_driven`が当たる。VMの`Machine::close`の
//! 漏れの検査には、成功した検査モードのrunの終わりの検査が当たる。止まりか`exit`で終わるネイティブのrunは、その検査を
//! せずにヒープを落とし、そうしたrunの後のVMの検査は、回復が作ったヒープだけを見る。そのため、割り込みで止まる
//! 2つのテストと`io::an_op_record_left_at_an_exit_does_not_leak`は、元の閉じたときの検査を持たない
//! (docs/spec/native.mdの「実行の始めと終わり」)。JITしたコードを動かすので、Miriでは流さない。
#![cfg(not(miri))]
use std::sync::Arc;
use std::time::Duration;

use eml_cabi::Linked;
use eml_nrt::{Finished, RunConfig, RuntimeError};
use eml_sched::config::Sched;
use eml_sched::driver::Clock;
use eml_sched::{Control, Limits};
use eml_test_support::{capture, execute_native};

use crate::common::native::{Shared, program as trusted, run_driven};

const EXIT: &str = "\
fn main() -> unit {
  let z.0: unit = extern Prelude.exit(3)
  return z.0
}
";

/// `main`の底は`exit`の終了コードを`Control`の終わりの欄に書き、`Finished.exit`はそこから来る
/// (docs/spec/vm.mdの「`exit`」)。
#[test]
fn an_exit_is_written_to_the_end_field() {
    for debug_heap in [true, false] {
        let control = Arc::new(Control::new(Limits::default()));
        let config = RunConfig::default()
            .with_debug_heap(debug_heap)
            .with_control(Arc::clone(&control));
        let host = capture().into_ref();
        let finished = execute_native(&trusted(EXIT), &Linked::default(), &config, host).unwrap();
        assert_eq!(finished.exit, Some(3));
        assert_eq!(control.exit_code(), Some(3));
    }
}

/// すべてのタスクが本物の時計で眠るrunは、空きのループが毎回割り込みを読むので、別のスレッドの割り込みで止まる
/// (docs/spec/io.mdの「時計とdriver」)。10秒は止まりの見張りで、本物の眠り (100秒) よりずっと短く、TSanの下で
/// JITのコンパイルを含む経過にも余裕がある。
#[test]
fn an_interrupt_wakes_a_sleeping_worker() {
    use std::time::{Duration, Instant};

    let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () = Async.sleep_ms 100000
";
    let program = eml_test_support::lir(src);
    let control = Arc::new(Control::new(Limits::default()));
    let config = RunConfig::default()
        .with_clock(Clock::Real)
        .with_sched(Sched::Sequential)
        .with_control(Arc::clone(&control));
    let interrupter = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        control.interrupt();
    });
    let host = capture().into_ref();
    let start = Instant::now();
    let result = execute_native(&program, &Linked::default(), &config, host);
    let elapsed = start.elapsed();
    interrupter.join().unwrap();
    let error = result.unwrap_err();
    assert!(error.interrupted(), "{error:?}");
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

/// 自己パイプのある本物のdriverのrunは、タスクが1つでもrunの始めから監視のスレッドを持ち、割り込みは自己パイプ
/// から監視のスレッドのwakerを通って眠るworkerに届く (docs/spec/vm.mdの「タスクとスケジュール」)。`cargo test`
/// は1つのプロセスでテストを並べるので、ほかのテストの監視のスレッドを見つけて偽に通りうる。nextestの結果で確かめる。
#[cfg(target_os = "linux")]
#[test]
fn a_real_run_with_a_doorbell_has_a_monitor_from_its_start() {
    use std::time::{Duration, Instant};

    let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () = Async.sleep_ms 100000
";
    let program = eml_test_support::lir(src);
    let control = Arc::new(Control::new(Limits::default()));
    let doorbell = eml_sched::doorbell::Doorbell::new().unwrap();
    let runner = {
        let config = RunConfig::default()
            .with_debug_heap(true)
            .with_control(Arc::clone(&control))
            .with_clock(Clock::Real)
            .with_sched(Sched::Sequential)
            .with_doorbell(Arc::clone(&doorbell));
        std::thread::spawn(move || {
            let host = capture().into_ref();
            execute_native(&program, &Linked::default(), &config, host)
        })
    };
    let has_monitor = || {
        std::fs::read_dir("/proc/self/task").unwrap().any(|task| {
            std::fs::read_to_string(task.unwrap().path().join("comm"))
                .is_ok_and(|comm| comm.trim_end() == "eml-monitor")
        })
    };
    // `WATCHDOG`は見つからなかったときの番犬で、そのときも割り込んでrunを終わらせてから落ちる
    let start = Instant::now();
    let found = loop {
        if has_monitor() {
            break true;
        }
        if start.elapsed() >= WATCHDOG {
            break false;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    // シグナルのハンドラと同じ手順で、止める語を立ててから自己パイプを鳴らす
    control.interrupt();
    doorbell.ring();
    let result = runner.join().unwrap();
    assert!(found, "no eml-monitor thread appeared");
    let error = result.unwrap_err();
    assert!(error.interrupted(), "{error:?}");
}

/// `wait`の1回の呼び出しの、期限と呼んだときの時刻。
type WaitCall = (Option<u64>, u64);

/// `wait`の呼び出しを`calls`に書き、期限まで自分の時計を進めるdriver。操作は受け付けない。
#[derive(Default)]
struct DeadlineRecorder {
    now_ms: u64,
    calls: Arc<std::sync::Mutex<Vec<WaitCall>>>,
}

struct NoWaker;

impl eml_rt::IoWaker for NoWaker {
    fn wake(&self) {}
}

impl eml_rt::IoDriver for DeadlineRecorder {
    fn now(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.now_ms)
    }

    fn wait(&mut self, deadline_ms: Option<u64>) -> std::io::Result<bool> {
        self.calls.lock().unwrap().push((deadline_ms, self.now_ms));
        match deadline_ms {
            Some(deadline) => {
                self.now_ms = self.now_ms.max(deadline);
                Ok(true)
            }
            None => Ok(false),
        }
    }

    fn submit(&mut self, _key: eml_rt::OpKey, _op: eml_rt::Op) -> eml_rt::Submit {
        unreachable!("the program submits no ops")
    }

    fn cancel(&mut self, _key: eml_rt::OpKey) {}

    fn completions(&mut self, _out: &mut Vec<eml_rt::Completion>) {}

    fn pending(&self) -> usize {
        0
    }

    fn waker(&self) -> Arc<dyn eml_rt::IoWaker> {
        Arc::new(NoWaker)
    }

    fn bin(&self) -> Arc<eml_rt::HandleBin> {
        Arc::new(eml_rt::HandleBin::default())
    }

    fn close(&mut self, _handle: eml_rt::IoHandle) {}

    fn adopt(&mut self, _res: eml_rt::RawResource) -> std::io::Result<eml_rt::IoHandle> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn pipe(&mut self, _parent_reads: bool) -> std::io::Result<eml_rt::PipePair> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn quiesce(&mut self, _jobs: Duration) {}
}

/// `with_driver`で渡したdriverのrunも監視のスレッドを持つので、空きのループは1回の待ちを切らず、タイマーの期限まで
/// 待つ (docs/spec/io.mdの「時計とdriver」)。driverの時計で確かめ、実時間は測らない。
#[test]
fn an_injected_driver_waits_until_its_deadline() {
    let src = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () = Async.sleep_ms 50
";
    let driver = DeadlineRecorder::default();
    let calls = Arc::clone(&driver.calls);
    // SAFETY: R-3: `DeadlineRecorder`は操作を受け付けないので、完了も貸された記憶への書き込みもない
    let result = unsafe {
        run_driven(
            &eml_test_support::lir(src),
            &RunConfig::default().with_debug_heap(true),
            capture().into_ref(),
            move || Box::new(driver),
        )
    };
    result.unwrap_or_else(|error| panic!("{error}"));
    let calls = calls.lock().unwrap();
    assert_eq!(calls[..], [(Some(50), 0)]);
}

/// runのスレッドでdriverを作る関数。本物のdriverは、macOSとWindowsでは`Send`でない。
type MakeDriver = Box<dyn FnOnce() -> Box<dyn eml_rt::IoDriver> + Send>;

/// 名前の解決が`block_10_s`で待つ`RealDriver`を作る関数。
fn slow_lookups() -> MakeDriver {
    Box::new(|| Box::new(eml_io::RealDriver::with_lookup(block_10_s).unwrap()))
}

/// 本物の時計のrunが止まったと見なすまでの時間。TSanの下でほかのテストと並ぶと、JITのコンパイルを含む1つのrunが
/// 数秒かかるので、止まったrunだけを捕まえる長さにする。
const WATCHDOG: Duration = Duration::from_secs(30);

/// `run_real_on`の結果。出力、runの結果、経過である。VMの閉じたときの漏れの検査には、成功した検査モードの
/// runの終わりの検査が当たる。
type RealRun = (String, Result<Finished, RuntimeError>, std::time::Duration);

/// 本物の時計の検査モードのネイティブのコードで`src`を流し、終わるまでの経過を測る。`interrupt_on`があれば、出力に
/// その文字列が出たときに別のスレッドが割り込む。どのrunも、`WATCHDOG`がたっても終わらなければ見張りのスレッドが
/// 割り込むので、止まったテストも待ち続けない。
fn run_real(src: &str, interrupt_on: Option<&'static str>) -> RealRun {
    // SAFETY: R-3: driverを渡さないので、runが自分で作る
    unsafe { run_real_on(src, interrupt_on, None) }
}

/// `run_real`を、`driver`があればそれが作るdriverの`with_driver`のマシンで流す。
///
/// # Safety
///
/// R-3: `driver`が作るdriverは`NativeMachine::with_driver`の約束を守る (docs/spec/lir.mdの「エンジンの約束」)。
unsafe fn run_real_on(
    src: &str,
    interrupt_on: Option<&'static str>,
    driver: Option<MakeDriver>,
) -> RealRun {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let program = eml_test_support::lir(src);
    let control = Arc::new(Control::new(Limits::default()));
    let config = RunConfig::default()
        .with_debug_heap(true)
        .with_control(Arc::clone(&control))
        .with_clock(Clock::Real);
    let host = capture();
    let out = host.output();
    let (done, finished) = mpsc::channel::<()>();
    let seen = out.clone();
    let start = Instant::now();
    let watchdog = std::thread::spawn(move || {
        while finished.recv_timeout(Duration::from_millis(1))
            == Err(mpsc::RecvTimeoutError::Timeout)
        {
            let marked = interrupt_on.is_some_and(|marker| seen.contents().contains(marker));
            if marked || start.elapsed() >= WATCHDOG {
                control.interrupt();
                return;
            }
        }
    });
    let result = match driver {
        // SAFETY: R-3: 呼ぶ側が`driver`について約束する
        Some(driver) => unsafe { run_driven(&program, &config, host.into_ref(), driver) },
        None => execute_native(&program, &Linked::default(), &config, host.into_ref()),
    };
    let elapsed = start.elapsed();
    drop(done);
    watchdog.join().unwrap();
    (out.contents(), result, elapsed)
}

/// 本物のdriverで、`listen`のポート0が選んだポートへの`connect`を、別のタスクの`accept`が受ける。2つの
/// ストリームの相手の番地は、互いのポートを持つ (docs/spec/stdlib.mdの「`Std.Net`」)。
#[test]
fn a_real_connection_is_accepted() {
    let src = "\
import Async
import Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let t = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    s)
  let c = Net.connect \"127.0.0.1\" port
  let s = Async.await t
  let (a, s) = Net.peer_addr s
  let (b, c) = Net.peer_addr c
  Net.close s
  Net.close c
  println (show port)
  println a
  println b
";
    let (out, result, _) = run_real(src, None);
    result.unwrap_or_else(|error| panic!("{error}"));
    let lines: Vec<&str> = out.lines().collect();
    let [port, accepted, connected] = lines[..] else {
        panic!("{out}");
    };
    assert!(accepted.starts_with("127.0.0.1:"), "{out}");
    assert_eq!(connected, format!("127.0.0.1:{port}"), "{out}");
}

/// 本物のdriverの`Net`の頭。`listen`が選んだポートへ`connect`し、別のタスクの`accept`が受けたストリームを`b`、
/// 接続した側を`a`にする。
const REAL_CONNECTED: &str = "\
import Async (Async)
import Async
import Bytes
import Byte
import Net
import String
main : Unit -> <IO, Panic, Async> Unit
main () = Async.scope (fn _ ->
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let u = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    s)
  let a = Net.connect \"127.0.0.1\" port
  let b = Async.await u
";

/// 本物のdriverの接続で、片方のストリームに書いたバイトを別のタスクが読む (docs/spec/stdlib.mdの「`Std.Net`」)。
#[test]
fn a_real_connection_carries_bytes_between_tasks() {
    let src = format!(
        "{REAL_CONNECTED}  let t = Async.start (fn () ->
    let (buf, b) = Net.read_chunk (Bytes.of_string \"> \") b
    Net.close b
    String.decode buf)
  let a = Net.write \"hello\" a
  Net.close a
  println (Async.await t))
"
    );
    let (out, result, _) = run_real(&src, None);
    result.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "> hello\n");
}

/// `ProbeRecorder`が記録する、driverの呼び出し。
#[derive(Debug, Clone, Copy, PartialEq)]
enum DriverCall {
    /// 受け付けた操作の鍵、`Readable`か (偽なら`Read`)、`Submit::Done`を返したか。ほかの操作は記録しない。
    Submit(eml_rt::OpKey, bool, bool),
    Wait,
    /// `completions`が返した完了の鍵。
    Completed(eml_rt::OpKey),
}

/// 本物のdriverを包み、読みの受け付けとその結果、`wait`の呼び出し、`completions`が返した鍵を順に記録するdriver。
struct ProbeRecorder {
    inner: eml_io::RealDriver,
    calls: Arc<std::sync::Mutex<Vec<DriverCall>>>,
}

impl eml_rt::IoDriver for ProbeRecorder {
    fn now(&self) -> std::time::Duration {
        self.inner.now()
    }

    fn wait(&mut self, deadline_ms: Option<u64>) -> std::io::Result<bool> {
        self.calls.lock().unwrap().push(DriverCall::Wait);
        self.inner.wait(deadline_ms)
    }

    fn submit(&mut self, key: eml_rt::OpKey, op: eml_rt::Op) -> eml_rt::Submit {
        let probe = match op {
            eml_rt::Op::Readable { .. } => Some(true),
            eml_rt::Op::Read { .. } => Some(false),
            _ => None,
        };
        let submit = self.inner.submit(key, op);
        if let Some(probe) = probe {
            let done = matches!(submit, eml_rt::Submit::Done(_));
            let call = DriverCall::Submit(key, probe, done);
            self.calls.lock().unwrap().push(call);
        }
        submit
    }

    fn cancel(&mut self, key: eml_rt::OpKey) {
        self.inner.cancel(key);
    }

    fn completions(&mut self, out: &mut Vec<eml_rt::Completion>) {
        let from = out.len();
        self.inner.completions(out);
        let mut calls = self.calls.lock().unwrap();
        calls.extend(out[from..].iter().map(|c| DriverCall::Completed(c.key)));
    }

    fn pending(&self) -> usize {
        self.inner.pending()
    }

    fn waker(&self) -> Arc<dyn eml_rt::IoWaker> {
        self.inner.waker()
    }

    fn bin(&self) -> Arc<eml_rt::HandleBin> {
        self.inner.bin()
    }

    fn close(&mut self, handle: eml_rt::IoHandle) {
        self.inner.close(handle);
    }

    fn adopt(&mut self, res: eml_rt::RawResource) -> std::io::Result<eml_rt::IoHandle> {
        self.inner.adopt(res)
    }

    fn pipe(&mut self, parent_reads: bool) -> std::io::Result<eml_rt::PipePair> {
        self.inner.pipe(parent_reads)
    }

    fn quiesce(&mut self, jobs: Duration) {
        self.inner.quiesce(jobs);
    }
}

/// 本物のdriverで、読めるようになるのを待つ操作が終わった後 (受け付けか、その鍵の完了で) に同じ鍵で出す読みは、
/// 受け付けで終わり、その後にdriverを待たない。OSが約束しない「書いた直後の読みがその場で終わる」ことは確かめない
/// (docs/spec/io.mdの「時計とdriver」)。`with_driver`のdriverには中継がないが、このrunは空きのループに入る前に
/// 終わる。
#[test]
fn a_real_read_after_a_finished_probe_does_not_wait() {
    let src = format!(
        "{REAL_CONNECTED}  let a = Net.write \"hello\" a
  let (buf, b) = Net.read_chunk (Bytes.empty ()) b
  Net.close a
  Net.close b
  println (String.decode buf))
"
    );
    let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
    let made = Arc::clone(&calls);
    let driver: MakeDriver = Box::new(move || {
        Box::new(ProbeRecorder {
            inner: eml_io::RealDriver::new().unwrap(),
            calls: made,
        })
    });
    // SAFETY: R-3: `ProbeRecorder`は操作と完了を`RealDriver`にそのまま渡す
    let (out, result, _) = unsafe { run_real_on(&src, None, Some(driver)) };
    result.unwrap_or_else(|error| panic!("{error}"));
    assert!(out.ends_with("hello\n"), "{out}");
    let calls = calls.lock().unwrap();
    let probe = calls
        .iter()
        .position(|c| matches!(c, DriverCall::Submit(_, true, _)))
        .unwrap_or_else(|| panic!("{calls:?}"));
    let DriverCall::Submit(key, _, done) = calls[probe] else {
        unreachable!("found above");
    };
    // 待つ操作が受け付けで終わらなければ、その鍵の完了が読みより前に届いている
    let read = calls
        .iter()
        .position(|&c| matches!(c, DriverCall::Submit(k, false, _) if k == key))
        .unwrap_or_else(|| panic!("{calls:?}"));
    let completed = calls[probe..read].contains(&DriverCall::Completed(key));
    assert!(done || completed, "{calls:?}");
    assert_eq!(
        calls[read],
        DriverCall::Submit(key, false, true),
        "{calls:?}"
    );
    assert!(!calls[read..].contains(&DriverCall::Wait), "{calls:?}");
}

/// 本物のdriverで、データのないストリームの`read_chunk_within`は期限で`None`を返し、ストリームは続けて使える。後で
/// 相手のタスクが書いたバイトは、次の`read_chunk`が返す (docs/spec/stdlib.mdの「`Std.Net`」)。
#[test]
fn a_real_read_chunk_within_keeps_the_stream() {
    let src = format!(
        "{REAL_CONNECTED}  let (r, b) = Net.read_chunk_within 20 (Bytes.empty ()) b
  match r with
    | Some _ -> println \"Some\"
    | None -> println \"None\"
  let t = Async.start (fn () -> Net.close (Net.write \"later\" a))
  let (buf, b) = Net.read_chunk (Bytes.empty ()) b
  Net.close b
  Async.await t
  println (String.decode buf))
"
    );
    let (out, result, elapsed) = run_real(&src, None);
    result.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "None\nlater\n");
    assert!(
        elapsed >= std::time::Duration::from_millis(20),
        "{elapsed:?}"
    );
}

/// 本物のdriverの`read_line`は、間を置いた2回の書きにまたがる行を1行にし、1回の書きに入った2行を分け、改行のない
/// 最後の行とEOFの`None`を返す。2本目の接続では、`read_line`が読みすぎたバイトを次の`read_chunk`が返す
/// (docs/spec/stdlib.mdの「`Std.Net`」)。
#[test]
fn a_real_read_line_reads_lines_split_across_writes() {
    let src = format!(
        "{REAL_CONNECTED}  let t = Async.start (fn () ->
    let a = Net.write \"ab\" a
    Async.sleep_ms 20
    let a = Net.write \"c\\nd\\n\" a
    Net.close (Net.write \"tail\" a))
  let b = lines b
  Async.await t
  let (port, l) = Net.local_port (Net.listen \"127.0.0.1\" 0)
  let u = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    s)
  let c = Net.connect \"127.0.0.1\" port
  let d = Async.await u
  let c = Net.write \"x\\nyz\" c
  let (r, d) = Net.read_line d
  println (show r)
  let (buf, d) = Net.read_chunk (Bytes.empty ()) d
  println (String.decode buf)
  Net.close b
  Net.close c
  Net.close d)

lines : Net.TcpStream -> <IO, Panic, Async> Net.TcpStream
lines s =
  let (r, s) = Net.read_line s
  println (show r)
  match r with
    | Some _ -> lines s
    | None -> s
"
    );
    let (out, result, _) = run_real(&src, None);
    result.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        out,
        "Some \"abc\"\nSome \"d\"\nSome \"tail\"\nNone\nSome \"x\"\nyz\n"
    );
}

/// 本物のdriverの8 MiBの`write_bytes`は、送りのbufferを超えて短く終わる送りをdriverが出し直し、1つの完了で
/// 終わる。相手のタスクがEOFまで読んだバイトの数は、書いた数と同じである (docs/spec/io.mdの「時計とdriver」)。
#[test]
fn a_real_write_of_8_mib_arrives_whole() {
    let src = format!(
        "{REAL_CONNECTED}  let t = Async.start (fn () -> count 0 b)
  let (_, a) = Net.write_bytes (Bytes.make 8388608 (Byte.wrap 7)) a
  Net.close a
  println (show (Async.await t)))

count : Int -> Net.TcpStream -> <IO, Panic, Async> Int
count n s =
  let (buf, s) = Net.read_chunk (Bytes.empty ()) s
  let k = Bytes.length buf
  if k == 0 then
    Net.close s
    n
  else count (n + k) s
"
    );
    let (out, result, _) = run_real(&src, None);
    result.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "8388608\n");
}

/// 接続の来ないリスナーで受けを待つrunは、空きのループが割り込みを読むので、別のスレッドの割り込みで止まる
/// (docs/spec/io.mdの「時計とdriver」)。止まったネイティブのrunは検査モードの終わりの検査を通らないので、VMの
/// テストが閉じたときに確かめる受けの操作の後始末は、ここでは確かめない。
/// 割り込みは`waiting`が出てから送るので、受けの待ちの間に届く。
#[test]
fn an_interrupt_stops_a_run_blocked_in_a_real_accept() {
    let src = "\
import Async
import Net
import Stdout
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let t = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    s)
  Async.yield_now ()
  println \"waiting\"
  Stdout.close (Stdout.flush (Stdout.open ()))
  Net.close (Async.await t)
";
    let (out, result, _) = run_real(src, Some("waiting"));
    let error = result.unwrap_err();
    assert!(error.interrupted(), "{error:?}");
    assert_eq!(out, "waiting\n");
}

/// 10秒戻らない名前の解決。名前の解決を待たずに手放す道を確かめるので、戻る前にテストが終わる。
fn block_10_s(_host: &str, port: u16) -> std::io::Result<Vec<std::net::SocketAddr>> {
    std::thread::sleep(std::time::Duration::from_secs(10));
    Ok(vec![std::net::SocketAddr::from(([127, 0, 0, 1], port))])
}

/// 名前の解決を待つrunも、割り込みで止まる。止めるときの`quiesce`は解決を手放し、終わりを待たない
/// (docs/spec/io.mdの「時計とdriver」)。止まったrunなので、閉じたときの検査は持たない。
#[test]
fn an_interrupt_stops_a_run_waiting_on_a_lookup() {
    let src = "\
import Async
import Net
import Stdout
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () -> Net.connect \"slow.test\" 80)
  Async.yield_now ()
  println \"waiting\"
  Stdout.close (Stdout.flush (Stdout.open ()))
  Net.close (Async.await t)
";
    // SAFETY: R-3: 名前の解決だけを差し替えた`RealDriver`である
    let (out, result, _) = unsafe { run_real_on(src, Some("waiting"), Some(slow_lookups())) };
    let error = result.unwrap_err();
    assert!(error.interrupted(), "{error:?}");
    assert_eq!(out, "waiting\n");
}

/// 名前の解決を待つ`connect`を`timeout`で囲むと、期限の取り消しが解決を手放し、`timeout`は`None`を返す
/// (docs/spec/stdlib.mdの「`Std.Net`」)。
#[test]
fn a_timeout_around_a_slow_lookup_returns_none() {
    let src = "\
import Async
import Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  match Async.timeout 20 (fn () -> Net.connect \"slow.test\" 80) with
    | Some s ->
      Net.close s
      println \"Some\"
    | None -> println \"None\"
";
    // SAFETY: R-3: 名前の解決だけを差し替えた`RealDriver`である
    let (out, result, _) = unsafe { run_real_on(src, None, Some(slow_lookups())) };
    result.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "None\n");
}

/// `root`の下のファイルを開く`StdHost`の上で、本物の時計の検査モードのrunを、workerを`workers`個まで持って行う。
/// 標準出力を返す。
fn run_on_files(src: &str, root: &std::path::Path, workers: usize) -> String {
    let control = Arc::new(Control::new(Limits {
        workers,
        ..Limits::default()
    }));
    let out = Shared::default();
    let host = eml_rt::StdHost::new(
        Box::new(out.clone()),
        Box::new(std::io::sink()),
        root.to_path_buf(),
        eml_rt::Buffering::Block,
    );
    let config = RunConfig::default()
        .with_clock(Clock::Real)
        .with_debug_heap(true)
        .with_control(control);
    execute_native(
        &eml_test_support::lir(src),
        &Linked::default(),
        &config,
        eml_rt::HostRef::new(Arc::new(host)),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    out.contents()
}

/// テストごとの空の一時ディレクトリ。
fn fresh_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("eml_native-api-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 本物のdriverで、ほかのworkerに置いたタスクが`Std.Stream`で本物のファイルを書き、読み直す。読みと書きは
/// 開いたタスクのI/Oのhostのdriverのプールの仕事で、貸した記憶にプールのスレッドが読み書きする
/// (docs/spec/io.mdの「時計と driver」)。
#[test]
fn a_real_file_is_written_and_read_back() {
    let src = "\
import Async (Async)
import Async
import Stream
writer : Unit -> <IO, Panic, Async> String
writer () =
  let w = Stream.create \"out.txt\"
  let w = Stream.write_line \"alpha\" w
  Stream.close_writer w
  let w = Stream.append \"out.txt\"
  let w = Stream.write_line \"beta\" w
  Stream.close_writer w
  let r = Stream.open \"out.txt\"
  let (text, r) = Stream.read_all r
  Stream.close r
  text
main : Unit -> <IO, Panic, Async> Unit
main () =
  let t = Async.start writer
  println (Async.await t)
";
    for workers in [1, 4] {
        let root = fresh_dir(&format!("file-{workers}"));
        let out = run_on_files(src, &root, workers);
        assert_eq!(out, "alpha\nbeta\n\n", "{workers} workers");
        assert_eq!(
            std::fs::read_to_string(root.join("out.txt")).unwrap(),
            "alpha\nbeta\n"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}

/// FIFOは読むために開いても止まらず (`O_NONBLOCK`)、書くために開けば読み手がないので開く前に断られる。ソケットの
/// ファイルは開けない。どれも通常のファイルでないので、どの向きでもプールの仕事を出す前に同じ失敗になる
/// (docs/spec/stdlib.mdの「`Std.Stream`」)。
#[cfg(unix)]
#[test]
fn a_stream_open_of_a_fifo_or_a_socket_fails_at_once() {
    let root = fresh_dir("fifo");
    let fifo =
        std::ffi::CString::new(root.join("pipe").into_os_string().into_encoded_bytes()).unwrap();
    // SAFETY: `fifo`はNULで終わるパスで、呼び出しの間生きている
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let _socket = std::os::unix::net::UnixListener::bind(root.join("sock")).unwrap();
    let src = "\
import Async (Async)
import Stream
main : Unit -> <IO, Panic, Async> Unit
main () =
  show_open (fn () -> Stream.close (Stream.open \"pipe\"))
  show_open (fn () -> Stream.close_writer (Stream.create \"pipe\"))
  show_open (fn () -> Stream.close_writer (Stream.append \"pipe\"))
  show_open (fn () -> Stream.close (Stream.open \"sock\"))
  show_open (fn () -> Stream.close_writer (Stream.create \"sock\"))
  show_open (fn () -> Stream.close_writer (Stream.append \"sock\"))
show_open : (Unit -> <IO, Async> Unit) -> <IO, Async> Unit
show_open f =
  match try_io f with
    | Ok _ -> println \"opened\"
    | Err e -> println \"\\{show e.kind}: \\{e.message}\"
";
    let out = run_on_files(src, &root, 1);
    let refused = |p: &str| format!("NotAvailable: cannot open `{p}`: not a regular file\n");
    assert_eq!(
        out,
        [refused("pipe").repeat(3), refused("sock").repeat(3)].concat()
    );
    std::fs::remove_dir_all(root).unwrap();
}

/// Windowsのデバイスは、stdのmetadataが通常のファイルと見ても見なくても、プールの仕事を出す前に同じ失敗になる
/// (docs/spec/stdlib.mdの「`Std.Stream`」)。
#[cfg(windows)]
#[test]
fn a_stream_open_of_a_device_fails_at_once() {
    let root = fresh_dir("device");
    let src = "\
import Async (Async)
import Stream
main : Unit -> <IO, Panic, Async> Unit
main () =
  match try_io (fn () -> Stream.close (Stream.open \"\\\\\\\\.\\\\NUL\")) with
    | Ok _ -> println \"opened\"
    | Err e -> println \"\\{show e.kind}: \\{e.message}\"
";
    assert_eq!(
        run_on_files(src, &root, 1),
        "NotAvailable: cannot open `\\\\.\\NUL`: not a regular file\n"
    );
    std::fs::remove_dir_all(root).unwrap();
}

/// `with_driver`で渡したdriverのrunは、仮想の時計のrunでないので、workerが1つでもrunの始めから監視のスレッドを持つ
/// (docs/spec/scheduler.mdの「シグナルと監視のスレッド」)。プログラムは回り続けるので、runは割り込みで終わる。
/// `cargo test`は1つのプロセスでテストを並べるので、ほかのテストの監視のスレッドを見つけて偽に通りうる。nextestの
/// 結果で確かめる。
#[cfg(target_os = "linux")]
#[test]
fn an_injected_driver_run_has_a_monitor_from_its_start() {
    use std::time::Instant;

    let src = "\
spin : Int -> <Panic> Unit
spin n = spin (n + 1)

main : Unit -> <IO, Panic> Unit
main () = spin 0
";
    let program = eml_test_support::lir(src);
    let control = Arc::new(Control::new(Limits::default()));
    let runner = {
        let config = RunConfig::default()
            .with_debug_heap(true)
            .with_control(Arc::clone(&control));
        std::thread::spawn(move || {
            // SAFETY: R-3: `TestDriver`は自分がしたことだけを報告し、貸されたbufferにはその操作の間だけ触れる
            unsafe {
                run_driven(&program, &config, capture().into_ref(), || {
                    Box::new(eml_io::TestDriver::new(None))
                })
            }
        })
    };
    let has_monitor = || {
        std::fs::read_dir("/proc/self/task").unwrap().any(|task| {
            std::fs::read_to_string(task.unwrap().path().join("comm"))
                .is_ok_and(|comm| comm.trim_end() == "eml-monitor")
        })
    };
    // `WATCHDOG`は見つからなかったときの番犬で、そのときも割り込んでrunを終わらせてから落ちる
    let start = Instant::now();
    let found = loop {
        if has_monitor() {
            break true;
        }
        if start.elapsed() >= WATCHDOG {
            break false;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    // 回っているworkerは次の安全点で止める語を読む
    control.interrupt();
    let result = runner.join().unwrap();
    assert!(found, "no eml-monitor thread appeared");
    let error = result.unwrap_err();
    assert!(error.interrupted(), "{error:?}");
}
