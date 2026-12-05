//! `eml_vm`の`io`のテストのうち、ネイティブのコードで書き直したもの。`Std.Exec`のテストの子と、子のpipeを別のworkerの
//! タスクが使うテストと、1つのworkerの`Std.Net`と`Std.Stream`のテストである。渡したdriverのテスト (`HoldingDriver`、
//! `Recorder`、`FileWatch`) は、`with_driver`のマシンの合わせた席で流す。`Exec`のテストはテストのバイナリを
//! `--exact io::child_main`で起こし直すので、このファイルの名前とテストのパスは元と同じである。テストは元と同じ名前と
//! 期待する値を持つ (docs/implementation/testing.mdの「`eml_native`の検証」)。JITしたコードを動かすので、Miriでは
//! 流さない。
#![cfg(not(miri))]
use std::io;
use std::sync::Arc;
use std::time::Duration;

use eml_cabi::Linked;
use eml_nrt::{Finished, RunConfig};
use eml_rt::{Completion, Done, HandleBin, IoDriver, IoHandle, IoWaker, Op, OpKey, RawBuf, Submit};
use eml_sched::config::Sched;
use eml_sched::driver::Clock;
use eml_sched::{Control, Limits};
use eml_test_support::{capture, execute_native};

use crate::common::native::{self, Shared};
use crate::common::vm_names::{execute, run, run_stats};

/// `program`を`driver`の`with_driver`のマシンで、`checked`なら検査モードで流して閉じる。標準出力とrunの結果を返し、
/// runが誤りで終わればpanicする。
///
/// # Safety
/// `driver`はR-3の全体を守る (`NativeMachine::with_driver`の約束)。
unsafe fn run_driven<D: IoDriver + Send + 'static>(
    program: &eml_lir::Trusted,
    checked: bool,
    driver: Box<D>,
) -> (String, Finished) {
    let config = RunConfig::default().with_debug_heap(checked);
    let host = capture();
    let out = host.output();
    // SAFETY: 呼ぶ側の約束
    let result = unsafe {
        native::run_driven(
            program,
            &config,
            host.into_ref(),
            move || -> Box<dyn IoDriver> { driver },
        )
    };
    (
        out.contents(),
        result.unwrap_or_else(|error| panic!("{error}")),
    )
}

/// `program`を検査モードのネイティブのコードで、runが作るテストのdriverの上で流す。標準出力とrunの結果を返し、runが
/// 誤りで終わればpanicする。
fn run_plain(program: &eml_lir::Trusted) -> (String, Finished) {
    let host = capture();
    let out = host.output();
    let config = RunConfig::default().with_debug_heap(true);
    let finished = execute_native(program, &Linked::default(), &config, host.into_ref())
        .unwrap_or_else(|error| panic!("{error}"));
    (out.contents(), finished)
}

/// `Net`のつながった2つのストリーム`a` (接続した側) と`b` (受けた側) を作る本体の頭。待ち受け、受け、接続の完了を
/// 1つずつ受け、待ちは3つの操作と`await`の4回である。
const CONNECTED: &str = "\
import Async
import Byte
import Bytes
import Net
import String
main : Unit -> <IO, Panic, Async.Async> Unit
main () = Async.scope (fn _ ->
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let t = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    s)
  let a = Net.connect \"127.0.0.1\" port
  let b = Async.await t
";

/// `CONNECTED`の後ろに`rest`を足したプログラムの検査モードの`RunStats`。
fn connected_stats(rest: &str) -> (String, eml_sched::config::RunStats) {
    let src = format!("{CONNECTED}{rest}");
    let (out, stats) = run_stats(src.as_str());
    (out, stats.unwrap_or_else(|error| panic!("{error}")))
}

/// 書きはdriverの操作を1つ出し、完了を1つ受けて、待っていたタスクを再開する。待ちは継続を1つ渡す。つなぐまでの
/// 完了3つと待ち4回を合わせて数える。
#[test]
fn a_write_counts_one_completion() {
    let (out, s) = connected_stats(
        "  let a = Net.write \"hello\" a
  Net.close a
  Net.close b
  println \"wrote\")
",
    );
    assert_eq!(out, "wrote\n");
    assert_eq!((s.completions, s.parks, s.cancels), (4, 6, 0));
}

/// 相手が閉じたストリームの読みは、読めるようになった後の読みが0バイトで終わり、bufferの中身を変えずに返す。足した
/// 空きは中身に出ない (docs/spec/stdlib.mdの「`Std.Net`」)。
#[test]
fn a_read_at_the_peer_eof_returns_the_buffer_unchanged() {
    let (out, s) = connected_stats(
        "  Net.close a
  let (buf, b) = Net.read_chunk (Bytes.of_string \"keep\") b
  Net.close b
  println \"\\{String.decode buf} \\{show (Bytes.length buf)}\")
",
    );
    assert_eq!(out, "keep 4\n");
    assert_eq!((s.completions, s.parks), (5, 6));
}

/// `Net.listen`はdriverの操作を1つ出し、完了を1つ受けて、待っていたタスクを再開する。リスナーは完了の中身から
/// 集める地点で作る (docs/spec/vm.mdの「操作の記録」)。
#[test]
fn a_listen_counts_one_completion() {
    let src = "\
import Async
import Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  Net.close_listener l
  println (show port)
";
    let (out, result) = run(src);
    result.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "49152\n");
    let (_, stats) = run_stats(src);
    let s = stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!((s.completions, s.parks, s.cancels), (1, 1, 0));
}

/// 待ち受け、受け、接続はどれも1つの操作で、完了を1つずつ受ける。継続を渡す待ちは、3つの操作と`await`の4回である
/// (docs/spec/vm.mdの「操作の記録」)。
#[test]
fn an_accept_and_a_connect_count_three_completions() {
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
  println \"\\{a} \\{b}\"
";
    let (out, result) = run(src);
    result.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "127.0.0.1:49153 127.0.0.1:49152\n");
    let (_, stats) = run_stats(src);
    let s = stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!((s.completions, s.parks, s.cancels), (3, 4, 0));
}

/// `Net.write`はdriverの操作を1つ出して完了を1つ受け、`Net.read_chunk`は、ストリームが読めるようになるのを待つ
/// 操作と、bufferを貸して読む操作の2つの完了を受ける。待ちはどちらも1回である (docs/spec/vm.mdの「`RunStats`」)。
#[test]
fn a_net_write_and_read_count_three_more_completions_than_setup() {
    let (_, setup) = connected_stats(
        "  Net.close a
  Net.close b)
",
    );
    let (out, s) = connected_stats(
        "  let a = Net.write \"hello\" a
  let (buf, b) = Net.read_chunk (Bytes.of_string \"> \") b
  Net.close a
  Net.close b
  println (String.decode buf))
",
    );
    assert_eq!(out, "> hello\n");
    assert_eq!(
        (
            s.completions - setup.completions,
            s.parks - setup.parks,
            s.cancels
        ),
        (3, 2, 0)
    );
}

/// 書き手のない`Net`のストリームの期限付きの読みは、期限が、読めるようになるのを待つ操作に当たり、その取り消しの
/// 完了1つで終わる。bufferを貸す操作は出さない。期限は時間の輪に1つ載り、再開は取り消しでなく`None`である
/// (docs/spec/vm.mdの「`RunStats`」)。
#[test]
fn a_timed_out_net_read_counts_one_completion_and_one_timer() {
    let (_, setup) = connected_stats(
        "  Net.close a
  Net.close b)
",
    );
    let (out, s) = connected_stats(
        "  let (r, b) = Net.read_chunk_within 50 (Bytes.of_string \"keep\") b
  Net.close a
  Net.close b
  match r with
    | Some _ -> println \"Some\"
    | None -> println \"None\")
",
    );
    assert_eq!(out, "None\n");
    assert_eq!(
        (
            s.completions - setup.completions,
            s.timers,
            s.parks - setup.parks,
            s.cancels
        ),
        (1, 1, 1, 0)
    );
}

/// ストリームのbufferにもう1行ある`Net.read_line`は、driverの操作を出さずに受け付けの時点で終わるので、完了を
/// 受けない。待ちは、すぐ再開する待ちとして1回数える (docs/spec/vm.mdの「`RunStats`」)。
#[test]
fn a_buffered_read_line_counts_no_completion() {
    let (_, one) = connected_stats(
        "  let a = Net.write \"x\\ny\\n\" a
  let (r, b) = Net.read_line b
  Net.close a
  Net.close b
  println (show r))
",
    );
    let (out, two) = connected_stats(
        "  let a = Net.write \"x\\ny\\n\" a
  let (r, b) = Net.read_line b
  let (q, b) = Net.read_line b
  Net.close a
  Net.close b
  println (show r)
  println (show q))
",
    );
    assert_eq!(out, "Some \"x\"\nSome \"y\"\n");
    assert_eq!(
        (
            two.completions - one.completions,
            two.parks - one.parks,
            two.cancels
        ),
        (0, 1, 0)
    );
}

/// UTF-8でない行の`Net.read_line`は、種類`NotUtf8`のIOの失敗`cannot read the stream: the line is not valid UTF-8`
/// を投げる。投げるのは`take_line`で、包みのストリームは巻き戻しが落とすので、検査モードの漏れの検査も通る
/// (docs/spec/stdlib.mdの「`Std.Net`」)。
#[test]
fn a_read_line_that_is_not_utf8_raises_not_utf8() {
    let (out, _) = connected_stats(
        "  let (_, a) = Net.write_bytes (Bytes.append (Bytes.make 1 (Byte.wrap 255)) (Bytes.of_string \"\\n\")) a
  Net.close a
  match try_io (fn () -> Net.read_line b) with
    | Ok (_, b) ->
      Net.close b
      println \"read\"
    | Err e -> println \"\\{show e.kind}: \\{e}\")
",
    );
    assert_eq!(
        out,
        "NotUtf8: cannot read the stream: the line is not valid UTF-8\n"
    );
}

/// 書きと読みを取り消されるまで終わらせないdriver。ストリームが読めるようになるのを待つ操作と、待ち受け、受け、
/// 接続はすぐ終わる。取り消した書きは、次の`completions`で誤りとして終わる。取り消した読みは、取り消しが
/// 間に合わなかったものとして、貸された記憶に`xy`を書いて2バイトで終わる。

#[derive(Default)]
struct HoldingDriver {
    held: Vec<(OpKey, Option<RawBuf>)>,
    done: Vec<Completion>,
}

struct NoWaker;

impl IoWaker for NoWaker {
    fn wake(&self) {}
}

impl IoDriver for HoldingDriver {
    fn now(&self) -> Duration {
        Duration::ZERO
    }

    fn wait(&mut self, _deadline_ms: Option<u64>) -> io::Result<bool> {
        Ok(!self.done.is_empty())
    }

    fn submit(&mut self, key: OpKey, op: Op) -> Submit {
        match op {
            Op::Readable { .. } => self.done.push(Completion {
                key,
                result: Ok(Done::Size(0)),
                cancelled: false,
            }),
            Op::Read { buf, .. } => self.held.push((key, Some(buf))),
            Op::Listen { .. } => self.done.push(Completion {
                key,
                result: Ok(Done::Listener {
                    handle: key,
                    port: 1,
                }),
                cancelled: false,
            }),
            Op::Accept { .. } | Op::Connect { .. } => self.done.push(Completion {
                key,
                result: Ok(Done::Stream {
                    handle: key,
                    peer: ([127, 0, 0, 1], 1).into(),
                }),
                cancelled: false,
            }),
            _ => self.held.push((key, None)),
        }
        Submit::Pending
    }

    fn cancel(&mut self, key: OpKey) {
        if let Some(at) = self.held.iter().position(|&(k, _)| k == key) {
            let (result, cancelled) = match self.held.remove(at).1 {
                Some(buf) => {
                    assert!(buf.cap() >= 2);
                    // 記録が完了を受け取るまで、貸された記憶に書いてよい
                    unsafe { std::ptr::copy_nonoverlapping(b"xy".as_ptr(), buf.ptr(), 2) };
                    (Ok(Done::Size(2)), false)
                }
                None => (Err(io::Error::other("cancelled")), true),
            };
            self.done.push(Completion {
                key,
                result,
                cancelled,
            });
        }
    }

    fn completions(&mut self, out: &mut Vec<Completion>) {
        out.append(&mut self.done);
    }

    fn pending(&self) -> usize {
        self.held.len() + self.done.len()
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        Arc::new(NoWaker)
    }

    fn bin(&self) -> Arc<HandleBin> {
        Arc::default()
    }

    fn close(&mut self, _handle: IoHandle) {}

    fn adopt(&mut self, _res: eml_rt::RawResource) -> std::io::Result<IoHandle> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn pipe(&mut self, _parent_reads: bool) -> std::io::Result<eml_rt::PipePair> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn quiesce(&mut self, _jobs: Duration) {
        self.held.clear();
        self.done.clear();
    }
}

/// `Net.write`を待つタスクを取り消すと、待ちはdriverの取り消しの完了まで続き、`Cancelled`で再開して種類
/// `Cancelled`の失敗を投げる。`finish`は取り消した操作の誤りを投げず、記録のbufferを落とし、
/// ストリームは包みが落とすので、検査モードの漏れの検査も通る (docs/spec/stdlib.mdの「`Std.Net`」)。
#[test]
fn a_cancelled_net_write_wait_raises_cancelled() {
    let src = "\
import Async (Async)
import Async
import Net
writer : Net.TcpStream -> <IO, Async> Unit
writer a =
  match try_io (fn () -> Net.write \"x\" a) with
    | Ok a ->
      Net.close a
      println \"wrote\"
    | Err e -> println \"\\{show e.kind}: \\{e}\"
main : Unit -> <IO, Panic, Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let u = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    s)
  let a = Net.connect \"127.0.0.1\" 1
  let b = Async.await u
  let t = Async.start (fn () -> writer a)
  Async.yield_now ()
  Async.cancel t
  Net.close b
";
    // SAFETY: R-3: `HoldingDriver`が貸された記憶に書くのは取り消した読みの先頭2バイトだけで、`cap`が2以上で
    // あることを確かめ、`Done::Size(2)`の完了を1つ返す。`quiesce`で捨てた操作にはもう触れない
    let (out, finished) = unsafe {
        run_driven(
            &eml_test_support::lir(src),
            true,
            Box::new(HoldingDriver::default()),
        )
    };
    assert_eq!(out, "Cancelled: task was cancelled\n");
    let s = finished.stats;
    // 待ち受け、受け、接続の完了と、取り消した書きの完了
    assert_eq!((s.completions, s.cancels), (4, 1));
}

/// 貸した記憶へ読んでいる間に取り消された読みは、取り消しが間に合わずにバイトを読んでいても、タスクを`Cancelled`で
/// 再開して種類`Cancelled`の失敗を投げる。取り出しの行は読んだバイトを確定したbufferを返し、包みが落とすので、
/// 検査モードの漏れの検査も通る (docs/spec/stdlib.mdの「`Std.Net`」)。
#[test]
fn a_read_cancelled_during_its_transfer_raises_cancelled() {
    let src = "\
import Async (Async)
import Async
import Bytes
import Net
reader : Net.TcpStream -> <IO, Async> Unit
reader b =
  match try_io (fn () -> Net.read_chunk (Bytes.of_string \"ab\") b) with
    | Ok (buf, b) ->
      Net.close b
      println \"read \\{show (Bytes.length buf)}\"
    | Err e -> println \"\\{show e.kind}: \\{e}\"
main : Unit -> <IO, Panic, Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let u = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    s)
  let a = Net.connect \"127.0.0.1\" 1
  let b = Async.await u
  let t = Async.start (fn () -> reader b)
  Async.yield_now ()
  Async.yield_now ()
  Async.cancel t
  Net.close a
";
    // SAFETY: R-3: `HoldingDriver`が貸された記憶に書くのは取り消した読みの先頭2バイトだけで、`cap`が2以上で
    // あることを確かめ、`Done::Size(2)`の完了を1つ返す。`quiesce`で捨てた操作にはもう触れない
    let (out, finished) = unsafe {
        run_driven(
            &eml_test_support::lir(src),
            true,
            Box::new(HoldingDriver::default()),
        )
    };
    assert_eq!(out, "Cancelled: task was cancelled\n");
    let s = finished.stats;
    // 待ち受け、受け、接続の完了と、ストリームが読めるようになった完了と、取り消した読みの完了
    assert_eq!((s.completions, s.cancels), (5, 1));
}

/// 受けの記録がリスナーを持ったまま、本体の`exit`でrunが終わる。runは片付けをせず、登録表は記録の語に触れずに落ち、
/// リスナーの物体はrunのヒープと一緒に落ちる。runは終了コードで終わる。接続する者はいないので、`took`は出ない
/// (docs/spec/native.mdの「実行の始めと終わり」)。
#[test]
fn an_op_record_left_at_an_exit_does_not_leak() {
    let src = "\
import Async
import Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let t = Async.start (fn () ->
    let (s, l) = Net.accept l
    println \"took\"
    Net.close_listener l
    s)
  Async.yield_now ()
  println \"waiting\"
  (exit 3 : Unit)
  Net.close (Async.await t)
";
    let (out, finished) = run_plain(&eml_test_support::lir(src));
    assert_eq!(finished.exit, Some(3));
    assert_eq!(out, "waiting\n");
    // 待ち受けの完了だけが届き、受けは終わらないまま残った
    assert_eq!(finished.stats.completions, 1);
}

/// テストのdriverを包み、`wait`と`completions`の呼び出しの数と、受け付けた操作の種類、操作ごとに受け付けで
/// 終わったか、読みに貸された大きさを記録するdriver。`quiesce`で、`submit`がその場で終えた操作の数を写す。
/// `Machine`がdriverを持つ間も、テストが記録を読めるようにする。
struct Recorder {
    inner: eml_io::TestDriver,
    log: Arc<std::sync::Mutex<Log>>,
}

#[derive(Default, Debug)]
struct Log {
    waits: usize,
    completions: usize,
    ops: Vec<&'static str>,
    /// `ops`の操作ごとに、`submit`が`Submit::Done`を返したか。
    at_submit: Vec<bool>,
    /// `Op::Read`ごとの、貸された記憶のバイト数。
    lent: Vec<usize>,
    immediate: u64,
}

impl IoDriver for Recorder {
    fn now(&self) -> Duration {
        self.inner.now()
    }

    fn wait(&mut self, deadline_ms: Option<u64>) -> io::Result<bool> {
        self.log.lock().unwrap().waits += 1;
        self.inner.wait(deadline_ms)
    }

    fn submit(&mut self, key: OpKey, op: Op) -> Submit {
        let mut log = self.log.lock().unwrap();
        let kind = match op {
            Op::Readable { .. } => "readable",
            Op::Read { buf, .. } => {
                log.lent.push(buf.cap());
                "read"
            }
            Op::Write { .. } => "write",
            Op::Listen { .. } => "listen",
            Op::Accept { .. } => "accept",
            Op::Connect { .. } => "connect",
            Op::ShutdownWrite { .. } => "shutdown_write",
            Op::SetNodelay { .. } => "set_nodelay",
            _ => "other",
        };
        log.ops.push(kind);
        let submit = self.inner.submit(key, op);
        log.at_submit.push(matches!(submit, Submit::Done(_)));
        submit
    }

    fn cancel(&mut self, key: OpKey) {
        self.inner.cancel(key);
    }

    fn completions(&mut self, out: &mut Vec<Completion>) {
        self.log.lock().unwrap().completions += 1;
        self.inner.completions(out);
    }

    fn pending(&self) -> usize {
        self.inner.pending()
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        self.inner.waker()
    }

    fn bin(&self) -> Arc<HandleBin> {
        self.inner.bin()
    }

    fn close(&mut self, handle: IoHandle) {
        self.inner.close(handle);
    }

    fn adopt(&mut self, res: eml_rt::RawResource) -> std::io::Result<IoHandle> {
        self.inner.adopt(res)
    }

    fn pipe(&mut self, parent_reads: bool) -> std::io::Result<eml_rt::PipePair> {
        self.inner.pipe(parent_reads)
    }

    fn quiesce(&mut self, jobs: Duration) {
        self.inner.quiesce(jobs);
        self.log.lock().unwrap().immediate = self.inner.immediate();
    }
}

/// 1つのタスクが自分で待ち受け、接続し、受け、書いて読む。テストのdriverはどれも受け付けの時点で終えるので、
/// 待ちはどれも速い道で続け、driverの`wait`も`completions`も呼ばない。`parks`は`io_wait`の呼び出しの数で、
/// `completions`は終わった操作の数である。読みはbufferに空きがあるので、その空きを貸す読みを1つだけ出す
/// (docs/spec/vm.mdの「`RunStats`」)。
#[test]
fn one_task_of_finished_ops_never_waits_on_the_driver() {
    let src = "\
import Async
import Bytes
import Net
import String
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let a = Net.connect \"127.0.0.1\" port
  let (b, l) = Net.accept l
  Net.close_listener l
  let (_, a) = Net.write_bytes (Bytes.of_string \"hi\") a
  let (buf, b) = Net.read_chunk (Bytes.with_capacity 16) b
  Net.close a
  Net.close b
  println (String.decode buf)
";
    let log = Arc::new(std::sync::Mutex::new(Log::default()));
    let driver = Recorder {
        inner: eml_io::TestDriver::new(None),
        log: Arc::clone(&log),
    };
    // SAFETY: R-3: `Recorder`は操作と完了を`TestDriver`にそのまま渡すので、`TestDriver`と同じく約束を守る
    let (out, finished) =
        unsafe { run_driven(&eml_test_support::lir(src), true, Box::new(driver)) };
    assert_eq!(out, "hi\n");
    let log = log.lock().unwrap();
    assert_eq!(log.ops, ["listen", "connect", "accept", "write", "read"]);
    assert_eq!((log.immediate, log.waits, log.completions), (5, 0, 0));
    let s = finished.stats;
    assert_eq!((s.parks, s.completions, s.cancels), (5, 5, 0));
}

/// `shutdown_write`と`set_nodelay`は、ほかの操作と同じく`submit`でdriverに出す操作で、受け付けで終わる。持ち主が
/// hostなら待たずに取り出すので、`io_wait`を通らず、待ちも予算も数えず、取り消しの地点にもならない。取り消した
/// スコープの中でも投げずに終わり、相手はEOFを読む (docs/spec/stdlib.mdの「`Std.Net`」)。
#[test]
fn a_shutdown_and_nodelay_are_ops_that_end_at_submit() {
    let src = "\
import Async
import Bytes
import Net
import String
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let a = Net.connect \"127.0.0.1\" port
  let (b, l) = Net.accept l
  Net.close_listener l
  let a = Async.scope (fn sc ->
    Async.cancel_scope sc
    Net.shutdown_write (Net.set_nodelay True a))
  let (buf, b) = Net.read_chunk (Bytes.with_capacity 16) b
  Net.close a
  Net.close b
  println \"\\{show (Bytes.length buf)}\"
";
    let log = Arc::new(std::sync::Mutex::new(Log::default()));
    let driver = Recorder {
        inner: eml_io::TestDriver::new(None),
        log: Arc::clone(&log),
    };
    // SAFETY: R-3: `Recorder`は操作と完了を`TestDriver`にそのまま渡すので、`TestDriver`と同じく約束を守る
    let (out, finished) =
        unsafe { run_driven(&eml_test_support::lir(src), true, Box::new(driver)) };
    assert_eq!(out, "0\n");
    let log = log.lock().unwrap();
    assert_eq!(
        log.ops,
        [
            "listen",
            "connect",
            "accept",
            "set_nodelay",
            "shutdown_write",
            "read"
        ]
    );
    assert!(log.at_submit.iter().all(|&done| done));
    assert_eq!((log.immediate, log.waits, log.completions), (6, 0, 0));
    let s = finished.stats;
    // 待ちは4つの`io_wait`とスコープの閉じる待ちで、2つの設定は数えない
    assert_eq!((s.parks, s.completions, s.cancels), (5, 6, 0));
}

/// 持ち主がhostの`set_nodelay`は、予算を使わず、`parks`も数えず、譲らない。予算 (128) を超える数を続けても、
/// 呼ばないプログラムと`parks`と`yields`が同じで、`completions`だけが呼んだ数だけ増える
/// (docs/spec/stdlib.mdの「操作の予算」)。
#[test]
fn many_controls_spend_no_budget() {
    let stats = |n: u32| {
        let src = format!(
            "\
import Async (Async)
import Async
import Net
loop : Int -> Net.TcpStream -> <IO, Panic, Async> Net.TcpStream
loop n s = if n == 0 then s else loop (n - 1) (Net.set_nodelay True s)
main : Unit -> <IO, Panic, Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let t = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    s)
  let a = loop {n} (Net.connect \"127.0.0.1\" port)
  Net.close a
  Net.close (Async.await t)
"
        );
        let (_, finished) = run_plain(&eml_test_support::lir(&src));
        finished.stats
    };
    let (none, many) = (stats(0), stats(300));
    assert_eq!((many.parks, many.yields), (none.parks, none.yields));
    assert_eq!(many.completions, none.completions + 300);
}

/// `write_bytes`は渡したbufferを写さずにそのまま返す。echoを2つの形で流す。一意の形は、返ったbufferを次の往復の
/// 書きに渡す。共有の形は、返ったbufferを捨て、引数で持ち続ける同じbufferを毎回書くので、書くbufferにはいつも
/// もう1つの参照がある。書きは一意を求めないので、往復ごとの確保の数と写したバイトの数は2つの形で同じになる。書きが
/// 一意でないbufferを写すと、共有の形だけ往復ごとに確保と写しが増える。読みのbufferは`Bytes.with_capacity`で作り、
/// 4バイトの返事を1回の読みで受ける (docs/spec/stdlib.mdの「`Std.Net`」、docs/spec/vm.mdの「操作の記録」)。
#[test]
fn write_bytes_returns_the_same_buffer() {
    let counts = |rounds: u64, shared: bool| {
        let write = if shared {
            "let (_, a) = Net.write_bytes msg a"
        } else {
            "let (msg, a) = Net.write_bytes msg a"
        };
        let src = format!(
            "\
import Async (Async)
import Async
import Bytes
import Net
import String
echo : Int -> Bytes -> Bytes -> Bytes -> Net.TcpStream -> Net.TcpStream -> <IO, Panic, Async> Bytes
echo n msg r q a b =
  if n == 0 then
    Net.close a
    Net.close b
    q
  else
    {write}
    let (r, b) = Net.read_chunk (Bytes.truncate 0 r) b
    let (r, b) = Net.write_bytes r b
    let (q, a) = Net.read_chunk (Bytes.truncate 0 q) a
    echo (n - 1) msg r q a b
main : Unit -> <IO, Panic, Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let a = Net.connect \"127.0.0.1\" port
  let (b, l) = Net.accept l
  Net.close_listener l
  let q = echo {rounds} (Bytes.of_string \"ping\") (Bytes.with_capacity 16) (Bytes.with_capacity 16) a b
  println (String.decode q)
"
        );
        let (out, stats) = run_stats(src.as_str());
        let s = stats.unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(out, "ping\n");
        (s.allocations, s.string_bytes_copied)
    };
    let per_round = |shared: bool| {
        let (one, two, three) = (counts(1, shared), counts(2, shared), counts(3, shared));
        assert_eq!(three.0 - one.0, 2 * (two.0 - one.0));
        assert_eq!(three.1 - one.1, 2 * (two.1 - one.1));
        (two.0 - one.0, two.1 - one.1)
    };
    assert_eq!(per_round(true), per_round(false));
}

/// 2つのタスクが20往復のechoをする。操作が受け付けで終わるかは順で変わるが、`parks`は`io_wait`の呼び出しの数、
/// `completions`は終わった操作の数なので、どのseedでも同じである (docs/spec/vm.mdの「`RunStats`」)。
#[test]
fn echo_counts_do_not_depend_on_the_seed() {
    let src = "\
import Async (Async)
import Async
import Bytes
import Net
import String
serve : Int -> Net.TcpStream -> <IO, Panic, Async> Unit
serve n s =
  if n == 0 then Net.close s
  else
    let (buf, s) = Net.read_chunk (Bytes.empty ()) s
    let (_, s) = Net.write_bytes buf s
    serve (n - 1) s
ask : Int -> Int -> Net.TcpStream -> <IO, Panic, Async> Int
ask n got c =
  if n == 0 then
    Net.close c
    got
  else
    let c = Net.write \"ping\" c
    let (buf, c) = Net.read_chunk (Bytes.empty ()) c
    ask (n - 1) (got + Bytes.length buf) c
main : Unit -> <IO, Panic, Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let t = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    serve 20 s)
  let c = Net.connect \"127.0.0.1\" port
  let got = ask 20 0 c
  Async.await t
  println (show got)
";
    let program = eml_test_support::lir(src);
    let counts: Vec<_> = [1, 2, 3]
        .into_iter()
        .map(|seed| {
            let config = RunConfig::default()
                .with_debug_heap(true)
                .with_sched(Sched::Seeded(seed));
            let (out, stats) = execute(&program, &config);
            let s = stats.unwrap_or_else(|error| panic!("seed {seed}: {error}"));
            assert_eq!(out, "80\n", "seed {seed}");
            (s.parks, s.completions)
        })
        .collect();
    // 待ちは待ち受け、受け、接続、`await`と、往復ごとに両側の書きと読み。完了は読みが2つずつ
    assert_eq!(counts, [(84, 123); 3]);
}

/// 自分の2つの端`a`と`b`で、書きと読みを`n`回繰り返す関数`spin_io`と、それを呼ぶ前の本体の頭。テストのdriver
/// では、どの操作も受け付けの時点で終わる。回るたびに`counter`に1を足す。
const SPIN_IO: &str = "\
import Async (Async)
import Async
import Atomic
import Bytes
import Net
spin_io : Int -> Atomic.Counter -> Bytes -> Net.TcpStream -> Net.TcpStream -> <IO, Panic, Async> Unit
spin_io n counter buf a b =
  if n == 0 then
    Net.close a
    Net.close b
  else
    let a = Net.write \"x\" a
    let (buf, b) = Net.read_chunk (Bytes.truncate 0 buf) b
    let _ = Atomic.add 1 counter
    spin_io (n - 1) counter buf a b
main : Unit -> <IO, Panic, Async> Unit
main () = Async.scope (fn _ ->
  let counter = Atomic.new 0
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let a = Net.connect \"127.0.0.1\" port
  let (b, l) = Net.accept l
  Net.close_listener l
";

/// `Sequential`で、終わった操作だけを300回待つループも、操作の予算を使い切るとほかのタスクにworkerを渡す。先に
/// 始めたタスクは、ループの終わりより前に動く (docs/spec/stdlib.mdの「操作の予算」)。
#[test]
fn a_fast_path_loop_yields_to_another_task_under_sequential() {
    let src = format!(
        "{SPIN_IO}  let t = Async.start (fn () -> println \"other\")
  spin_io 300 counter (Bytes.empty ()) a b
  println \"loop done\"
  Async.await t)
"
    );
    let (out, stats) = run_stats(src.as_str());
    let s = stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "other\nloop done\n");
    assert_eq!(s.cancels, 0);
}

/// 速い道だけで回るタスクも、取り消すと次の`io_wait`で止まる。タスクは予算の128回の`io_wait` (64周) で譲り、
/// その間に取り消される。譲った後は待っていた読みの結果を受け取って周を終え、次の書きの前の取り消しの地点で投げる。
/// 取り消しの後に終える操作は高々1つである (docs/spec/vm.mdの「取り消しの届け方」)。
#[test]
fn a_cancelled_fast_path_loop_stops_at_its_next_wait() {
    let src = format!(
        "{SPIN_IO}  let r = try_io (fn () ->
    Async.scope (fn s ->
      let t = Async.start_in s (fn () -> spin_io 1000 counter (Bytes.empty ()) a b)
      Async.yield_now ()
      Async.cancel_scope s
      Async.await t))
  match r with
    | Ok () -> println \"finished\"
    | Err e -> println \"\\{{show e.kind}}\"
  println (show (Atomic.load counter)))
"
    );
    let (out, stats) = run_stats(src.as_str());
    stats.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "Cancelled\n64\n");
}

/// 操作の予算を使い切る、終わった操作の待ちは、ほかに走れるタスクがなくても譲る。`AsyncOpReady`はOSを見ずに
/// `FAST_YIELD`を答え、stdの包みが譲り、workerのループが譲りの後でOSを1回見る。受けを待つタスクが保留の操作を持つ間に、
/// 本体が速い道だけで`n`周回る。64周のrunは、63周のrunよりdriverの待ちが1回、yieldが1回多い。`parks`はVMと同じく
/// 1周につき2つずつ増える。VMでは、タスクは譲らずに続ける (docs/spec/native.mdの「タスク」と「VMとの違い」の5、
/// docs/spec/stdlib.mdの「操作の予算」)。
#[test]
fn a_spent_budget_yields_and_the_loop_looks_at_the_os() {
    let run = |n: u32| {
        let src = format!(
            "{SPIN_IO}  let l2 = Net.listen \"127.0.0.1\" 0
  let (port2, l2) = Net.local_port l2
  let t = Async.start (fn () ->
    let (s, l2) = Net.accept l2
    Net.close_listener l2
    Net.close s)
  Async.yield_now ()
  spin_io {n} counter (Bytes.empty ()) a b
  let c = Net.connect \"127.0.0.1\" port2
  Async.await t
  Net.close c)
"
        );
        let log = Arc::new(std::sync::Mutex::new(Log::default()));
        let driver = Recorder {
            inner: eml_io::TestDriver::new(None),
            log: Arc::clone(&log),
        };
        // SAFETY: R-3: `Recorder`は操作と完了を`TestDriver`にそのまま渡すので、`TestDriver`と同じく約束を守る
        let (_, finished) =
            unsafe { run_driven(&eml_test_support::lir(src.as_str()), true, Box::new(driver)) };
        let waits = log.lock().unwrap().waits;
        (waits, finished.stats.parks, finished.stats.yields)
    };
    let (w62, p62, y62) = run(62);
    let (w63, p63, y63) = run(63);
    let (w64, p64, y64) = run(64);
    assert_eq!((w63 - w62, w64 - w63), (0, 1));
    assert_eq!((p63 - p62, p64 - p63), (2, 2));
    assert_eq!((y63 - y62, y64 - y63), (0, 1));
}

/// 1つのタスクが自分で待ち受け、接続し、受け、`hi`を書いてから、`buf`をbufferにして読む。返すのは出力と、
/// `Recorder`の記録である。検査モードで流す。
fn read_into(buf: &str) -> (String, Log) {
    read_into_in(buf, false)
}

/// `read_into`を、`fast`なら速いモードの、そうでなければ検査モードの`Machine`で流す。
fn read_into_in(buf: &str, fast: bool) -> (String, Log) {
    let src = format!(
        "\
import Async
import Bytes
import Net
import String
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let a = Net.connect \"127.0.0.1\" port
  let (b, l) = Net.accept l
  Net.close_listener l
  let a = Net.write \"hi\" a
  let (buf, b) = Net.read_chunk ({buf}) b
  Net.close a
  Net.close b
  println (String.decode buf)
"
    );
    let log = Arc::new(std::sync::Mutex::new(Log::default()));
    let driver = Recorder {
        inner: eml_io::TestDriver::new(None),
        log: Arc::clone(&log),
    };
    let program = eml_test_support::lir(src.as_str());
    // SAFETY: R-3: `Recorder`は操作と完了を`TestDriver`にそのまま渡すので、`TestDriver`と同じく約束を守る
    let (out, _) = unsafe { run_driven(&program, !fast, Box::new(driver)) };
    let log = std::mem::take(&mut *log.lock().unwrap());
    (out, log)
}

/// 一意で空きが8バイト以上あるbufferの読みは、読めるようになるのを待つ操作を出さず、空きを貸す読みだけを出す。
/// 速いモードでは貸す道が検査の誤りでなく前提に頼るので、両方のモードで流す (docs/spec/vm.mdの「操作の記録」)。
#[test]
fn a_read_into_room_does_not_probe() {
    for (out, log) in [
        read_into_in("Bytes.with_capacity 16", false),
        read_into_in("Bytes.with_capacity 16", true),
    ] {
        assert_eq!(out, "hi\n");
        assert_eq!(log.ops, ["listen", "connect", "accept", "write", "read"]);
        assert!(log.lent[0] >= 16, "{log:?}");
    }
}

/// `Bytes.of_string "> "`の空きは、確保器が長さを語に切り上げた8バイトより少ない余りだけである。そのため読みは、
/// 読めるようになるのを待ってから、広げたbufferの65 536バイトを貸す (docs/spec/vm.mdの「操作の記録」)。
#[test]
fn a_read_into_word_slack_probes_first() {
    let (out, log) = read_into("Bytes.of_string \"> \"");
    assert_eq!(out, "> hi\n");
    assert_eq!(log.ops[3..], ["write", "readable", "read"]);
    assert_eq!(log.lent, [65_536]);
}

/// 空の`Bytes`の読みは、読めるようになるのを待ってから読む (docs/spec/vm.mdの「操作の記録」)。
#[test]
fn a_read_into_empty_bytes_probes_first() {
    let (out, log) = read_into("Bytes.empty ()");
    assert_eq!(out, "hi\n");
    assert_eq!(log.ops[3..], ["write", "readable", "read"]);
}

/// 相手が書いた後の読みでは、読めるようになるのを待つ操作が受け付けで終わり、その場で続けて出した読みも受け付けで
/// 終わる。driverを待たずにバイトが返る (docs/spec/vm.mdの「操作の記録」)。
#[test]
fn a_probe_done_at_submit_reads_at_once() {
    let (out, log) = read_into("Bytes.empty ()");
    assert_eq!(out, "hi\n");
    assert_eq!(log.ops[4..], ["readable", "read"]);
    assert_eq!(log.at_submit[4..], [true, true]);
    assert_eq!((log.waits, log.completions), (0, 0));
}

/// テストのdriverに操作を渡し、`hold`なら`Op::Adopt`だけはテストのdriverに取り込ませた後、その完了を操作の
/// 取り消しを頼まれるまで返さない。開くタスクを`open`の`io_wait`で待たせたまま取り消すためである。静止させた
/// 後のテストのdriverの開いたファイルの数を`log`に残す。
struct FileWatch {
    inner: eml_io::TestDriver,
    hold: bool,
    /// 返していない取り込みの完了と、その取り消しを頼まれたか。
    held: Vec<(Completion, bool)>,
    log: Arc<std::sync::Mutex<FileLog>>,
}

#[derive(Default, Debug)]
struct FileLog {
    adopts: usize,
    /// 完了を返す前に取り消しを頼まれた取り込みの数。
    cancelled_while_held: usize,
    open_at_quiesce: Option<usize>,
}

impl FileWatch {
    fn new(hold: bool) -> (FileWatch, Arc<std::sync::Mutex<FileLog>>) {
        let log = Arc::new(std::sync::Mutex::new(FileLog::default()));
        let driver = FileWatch {
            inner: eml_io::TestDriver::new(None),
            hold,
            held: Vec::new(),
            log: Arc::clone(&log),
        };
        (driver, log)
    }
}

impl IoDriver for FileWatch {
    fn now(&self) -> Duration {
        self.inner.now()
    }

    fn wait(&mut self, deadline_ms: Option<u64>) -> io::Result<bool> {
        if self.held.iter().any(|(_, asked)| *asked) {
            return Ok(true);
        }
        self.inner.wait(deadline_ms)
    }

    fn submit(&mut self, key: OpKey, op: Op) -> Submit {
        match op {
            Op::Adopt { res } => {
                self.log.lock().unwrap().adopts += 1;
                if !self.hold {
                    return self.inner.submit(key, Op::Adopt { res });
                }
                let result = self.inner.adopt(res).map(Done::Handle);
                let completion = Completion {
                    key,
                    result,
                    cancelled: false,
                };
                self.held.push((completion, false));
                Submit::Pending
            }
            op => self.inner.submit(key, op),
        }
    }

    fn cancel(&mut self, key: OpKey) {
        match self.held.iter_mut().find(|(c, _)| c.key == key) {
            Some((_, asked)) => {
                *asked = true;
                self.log.lock().unwrap().cancelled_while_held += 1;
            }
            None => self.inner.cancel(key),
        }
    }

    fn completions(&mut self, out: &mut Vec<Completion>) {
        let (asked, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.held)
            .into_iter()
            .partition(|(_, asked)| *asked);
        self.held = kept;
        out.extend(asked.into_iter().map(|(c, _)| c));
        self.inner.completions(out);
    }

    fn pending(&self) -> usize {
        self.held.len() + self.inner.pending()
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        self.inner.waker()
    }

    fn bin(&self) -> Arc<HandleBin> {
        self.inner.bin()
    }

    fn close(&mut self, handle: IoHandle) {
        self.inner.close(handle);
    }

    fn adopt(&mut self, res: eml_rt::RawResource) -> std::io::Result<IoHandle> {
        self.inner.adopt(res)
    }

    fn pipe(&mut self, parent_reads: bool) -> std::io::Result<eml_rt::PipePair> {
        self.inner.pipe(parent_reads)
    }

    fn quiesce(&mut self, jobs: Duration) {
        self.inner.quiesce(jobs);
        self.log.lock().unwrap().open_at_quiesce = Some(self.inner.open_files());
    }
}

/// `driver`の上で`src`を検査モードで流し、出力を返す。
fn run_on_watch(src: &str, driver: FileWatch) -> String {
    // SAFETY: R-3: `FileWatch`が預かるのは取り込みの完了だけで、ほかの操作と完了は`TestDriver`にそのまま渡す
    let (out, _) = unsafe { run_driven(&eml_test_support::lir(src), true, Box::new(driver)) };
    out
}

/// `Stream.create`の`io_wait`で待つ間に取り消されたタスクの記録も、取り込みの完了からストリームを作る。包みの
/// `finish`がそれを落とし、ファイルはbinを通して閉じるので、`quiesce`の後のテストのdriverにファイルは残らない
/// (docs/spec/vm.mdの「操作の記録」、docs/spec/stdlib.mdの「`Std.Stream`」)。
#[test]
fn an_open_cancelled_while_it_waits_closes_its_file() {
    let src = "\
import Async (Async)
import Async
import Stream
opener : Unit -> <IO, Async> Unit
opener () =
  match try_io (fn () -> Stream.close_writer (Stream.create \"out.txt\")) with
    | Ok _ -> println \"opened\"
    | Err e -> println \"\\{show e.kind}: \\{e.message}\"
main : Unit -> <IO, Panic, Async> Unit
main () =
  let t = Async.start opener
  Async.yield_now ()
  Async.cancel t
";
    let (driver, log) = FileWatch::new(true);
    let out = run_on_watch(src, driver);
    assert_eq!(out, "Cancelled: task was cancelled\n");
    let log = log.lock().unwrap();
    assert_eq!(
        (log.adopts, log.cancelled_while_held, log.open_at_quiesce),
        (1, 1, Some(0))
    );
}

/// 取り込みが受け付けで終わるdriverでも、開いては閉じるのを続けるタスクを取り消したrunは、`quiesce`の後の
/// テストのdriverにファイルを残さない (docs/spec/stdlib.mdの「`Std.Stream`」)。
#[test]
fn a_cancelled_reopening_task_leaves_no_file_open() {
    let src = "\
import Async (Async)
import Async
import Stream
reopen : Unit -> <IO, Async> Unit
reopen () =
  Stream.close_writer (Stream.create \"out.txt\")
  reopen ()
main : Unit -> <IO, Panic, Async> Unit
main () =
  Async.scope (fn _ ->
    let t = Async.start reopen
    Async.yield_now ()
    Async.yield_now ()
    Async.cancel t)
  println \"after run\"
";
    let (driver, log) = FileWatch::new(false);
    let out = run_on_watch(src, driver);
    assert_eq!(out, "after run\n");
    let log = log.lock().unwrap();
    assert!(log.adopts > 0, "{log:?}");
    assert_eq!(log.open_at_quiesce, Some(0));
}

/// これがあればテストのバイナリは`Std.Exec`のテストの子として`child_main`の動きをする。中身はその動きの名前である。
const EXEC_CHILD: &str = "EML_VM_EXEC_CHILD";

/// `Std.Exec`のテストの子。テストのバイナリをこのテストだけで起こし直して使う。変数がなければすぐ戻る。libtestは
/// 子の標準出力に自分の行も書くので、親は子の書いた行だけを探す。
#[test]
fn child_main() {
    use std::io::{Read, Write};

    let Some(mode) = std::env::var_os(EXEC_CHILD) else {
        return;
    };
    match mode.to_str() {
        Some("count") => {
            let mut input = Vec::new();
            std::io::stdin().read_to_end(&mut input).unwrap();
            println!("child read {}", input.len());
            std::io::stdout().flush().unwrap();
            std::process::exit(0);
        }
        Some("exit7") => std::process::exit(7),
        // 親がkillするまで眠る。親がkillしそこねても、いつかは終わる
        Some("hold") => {
            std::thread::sleep(std::time::Duration::from_secs(10));
            std::process::exit(0);
        }
        _ => panic!("unknown child mode {mode:?}"),
    }
}

/// `src`の後ろに、`Std.Exec`のテストの子を動き`mode`で起動する`Cmd`を返す関数`child`を置く。`src`は`Proc`を
/// importする。
fn with_exec_child(src: &str) -> String {
    let exe = std::env::current_exe().unwrap();
    let exe = exe.to_str().unwrap();
    format!(
        "{src}\
child : String -> Cmd
child mode = Proc.env \"{EXEC_CHILD}\" mode `\\{{exe ()}} --exact io::child_main --nocapture --test-threads=1`
exe : Unit -> String
exe () = r#\"{exe}\"#
"
    )
}

/// 子を起こす`src`を、本物の時計の検査モードで、workerを`workers`個まで持ち、方針`sched`で流す。Hostは本物の環境を
/// 受け継ぐ`StdHost`である。標準出力とrunの結果を返す。
fn run_exec(src: &str, workers: usize, sched: Sched) -> (String, Finished) {
    let control = Arc::new(Control::new(Limits {
        workers,
        ..Limits::default()
    }));
    let out = Shared::default();
    let host = eml_rt::StdHost::new(
        Box::new(out.clone()),
        Box::new(std::io::sink()),
        std::env::temp_dir(),
        eml_rt::Buffering::Block,
    );
    let config = RunConfig::default()
        .with_clock(Clock::Real)
        .with_debug_heap(true)
        .with_sched(sched)
        .with_control(control);
    let finished = execute_native(
        &eml_test_support::lir(&with_exec_child(src)),
        &Linked::default(),
        &config,
        eml_rt::HostRef::new(Arc::new(host)),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    (out.contents(), finished)
}

/// worker 0が起動した子のpipeの端を、ほかのworkerに置いたタスクが使う。端は縛らずに子が持ち、最初に操作を出した
/// workerのdriverが取り込む (docs/spec/vm.mdの「時計とdriver」)。
#[test]
fn a_child_pipe_is_adopted_by_another_worker() {
    let src = "\
import Async (Async)
import Async
import Exec
import Proc
import Stream
import String
writer : Stream.Writer -> Unit -> <IO, Async> Unit
writer w () =
  let w = Stream.write \"hello\\n\" w
  Stream.close_writer w
reader : Stream.Reader -> Unit -> <IO, Async> String
reader r () =
  let (text, r) = Stream.read_all r
  Stream.close r
  text
main : Unit -> <IO, Panic, Async> Unit
main () =
  let c = Exec.spawn (child \"count\")
  let (w, c) = Exec.stdin c
  let (r, c) = Exec.stdout c
  let t = Async.start (writer w)
  let u = Async.start (reader r)
  Async.await t
  let text = Async.await u
  println \"read 6: \\{show (String.contains \"child read 6\" text)}\"
  println \"exit \\{show (Exec.wait c)}\"
";
    let (out, finished) = run_exec(src, 4, Sched::Sequential);
    assert_eq!(out, "read 6: True\nexit 0\n");
    assert!(finished.placed_tasks >= 2, "{finished:?}");
}
