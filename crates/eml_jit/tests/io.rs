//! `std.Net`と`std.Stream`のテストと、`std.Exec`のテストとその子である。2つ以上のworkerのテストは、出力と置いた
//! タスクの数だけを確かめる。テストが書いたdriverを渡すテストは、`with_driver`のマシンの合わせた席で流す。`Exec`のテストはテストのバイナリを`--exact io::child_main`で起こし直すので、このファイルの
//! 名前と`child_main`のパスを変えるときは、起こし直す引数も直す (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
//! JITしたコードを動かすので、Miriでは流さない。
#![cfg(not(miri))]
use eml_runtime::CompileMode;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use eml_cabi::Linked;
use eml_heap::{
    Completion, Done, HandleBin, IoDriver, IoHandle, IoWaker, Op, OpKey, RawBuf, Submit,
};
use eml_io::Clock;
use eml_runtime::{Finished, RunConfig};
use eml_sched::config::Sched;
use eml_sched::{Control, Limits};
use eml_test_support::capture;

use crate::common::native::{self, Shared, execute, run, run_stats};

/// `program`を`driver`の`with_driver`のマシンで、`checked`なら検査モードで流して閉じる。標準出力とrunの結果を返し、
/// runが誤りで終わればpanicする。
///
/// # Safety
/// `driver`はR-3の全体を守る (`NativeMachine::with_driver`の約束)。
unsafe fn run_driven<D: IoDriver + Send + 'static>(
    program: &eml_lir::Trusted,
    mode: CompileMode,
    driver: Box<D>,
) -> (String, Finished) {
    let config = RunConfig::new(Clock::virtual_time()).with_mode(mode);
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
    let config = RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
    let finished = eml_test_support::execute(program, &Linked::default(), &config, host.into_ref())
        .unwrap_or_else(|error| panic!("{error}"));
    (out.contents(), finished)
}

/// `Net`のつながった2つのストリーム`a` (接続した側) と`b` (受けた側) を作る本体の頭。待ち受け、受け、接続の完了を
/// 1つずつ受け、待ちは3つの操作と`await`の4回である。
const CONNECTED: &str = "\
import std.Async
import std.Byte
import std.Bytes
import std.Net
import std.String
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
/// 空きは中身に出ない (docs/spec/stdlib.mdの「`std.Net`」)。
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
/// 集める地点で作る (docs/spec/tasks.mdの「操作の記録」)。
#[test]
fn a_listen_counts_one_completion() {
    let src = "\
import std.Async
import std.Net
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
/// (docs/spec/tasks.mdの「操作の記録」)。
#[test]
fn an_accept_and_a_connect_count_three_completions() {
    let src = "\
import std.Async
import std.Net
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
/// 操作と、bufferを貸して読む操作の2つの完了を受ける。待ちはどちらも1回である (docs/spec/scheduler.mdの「`RunStats`」)。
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
/// (docs/spec/scheduler.mdの「`RunStats`」)。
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
/// 受けない。待ちは、すぐ再開する待ちとして1回数える (docs/spec/scheduler.mdの「`RunStats`」)。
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
/// (docs/spec/stdlib.mdの「`std.Net`」)。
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

    fn adopt(&mut self, _res: eml_heap::RawResource) -> std::io::Result<IoHandle> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn pipe(&mut self, _parent_reads: bool) -> std::io::Result<eml_heap::PipePair> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn quiesce(&mut self, _jobs: Duration) {
        self.held.clear();
        self.done.clear();
    }
}

/// `Net.write`を待つタスクを取り消すと、待ちはdriverの取り消しの完了まで続き、`Cancelled`で再開して種類
/// `Cancelled`の失敗を投げる。`finish`は取り消した操作の誤りを投げず、記録のbufferを落とし、
/// ストリームは包みが落とすので、検査モードの漏れの検査も通る (docs/spec/stdlib.mdの「`std.Net`」)。
#[test]
fn a_cancelled_net_write_wait_raises_cancelled() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Net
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
            CompileMode::Debug,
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
/// 検査モードの漏れの検査も通る (docs/spec/stdlib.mdの「`std.Net`」)。
#[test]
fn a_read_cancelled_during_its_transfer_raises_cancelled() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Bytes
import std.Net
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
            CompileMode::Debug,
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
import std.Async
import std.Net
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
/// マシンがdriverを持つ間も、テストが記録を読めるようにする。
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

    fn adopt(&mut self, res: eml_heap::RawResource) -> std::io::Result<IoHandle> {
        self.inner.adopt(res)
    }

    fn pipe(&mut self, parent_reads: bool) -> std::io::Result<eml_heap::PipePair> {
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
/// (docs/spec/scheduler.mdの「`RunStats`」)。
#[test]
fn one_task_of_finished_ops_never_waits_on_the_driver() {
    let src = "\
import std.Async
import std.Bytes
import std.Net
import std.String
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
    let (out, finished) = unsafe {
        run_driven(
            &eml_test_support::lir(src),
            CompileMode::Debug,
            Box::new(driver),
        )
    };
    assert_eq!(out, "hi\n");
    let log = log.lock().unwrap();
    assert_eq!(log.ops, ["listen", "connect", "accept", "write", "read"]);
    assert_eq!((log.immediate, log.waits, log.completions), (5, 0, 0));
    let s = finished.stats;
    assert_eq!((s.parks, s.completions, s.cancels), (5, 5, 0));
}

/// `shutdown_write`と`set_nodelay`は、ほかの操作と同じく`submit`でdriverに出す操作で、受け付けで終わる。持ち主が
/// hostなら待たずに取り出すので、`io_wait`を通らず、待ちも予算も数えず、取り消しの地点にもならない。取り消した
/// スコープの中でも投げずに終わり、相手はEOFを読む (docs/spec/stdlib.mdの「`std.Net`」)。
#[test]
fn a_shutdown_and_nodelay_are_ops_that_end_at_submit() {
    let src = "\
import std.Async
import std.Bytes
import std.Net
import std.String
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
    let (out, finished) = unsafe {
        run_driven(
            &eml_test_support::lir(src),
            CompileMode::Debug,
            Box::new(driver),
        )
    };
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
import std.Async (Async)
import std.Async
import std.Net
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
/// 4バイトの返事を1回の読みで受ける (docs/spec/stdlib.mdの「`std.Net`」、docs/spec/tasks.mdの「操作の記録」)。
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
import std.Async (Async)
import std.Async
import std.Bytes
import std.Net
import std.String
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
/// `completions`は終わった操作の数なので、どのseedでも同じである (docs/spec/scheduler.mdの「`RunStats`」)。
#[test]
fn echo_counts_do_not_depend_on_the_seed() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Bytes
import std.Net
import std.String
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
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(CompileMode::Debug)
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
import std.Async (Async)
import std.Async
import std.Atomic
import std.Bytes
import std.Net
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

/// `InOrder`で、終わった操作だけを300回待つループも、操作の予算を使い切るとほかのタスクにworkerを渡す。先に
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
/// 取り消しの後に終える操作は高々1つである (docs/spec/tasks.mdの「取り消しの届け方」)。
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
/// 本体が速い道だけで`n`周回る。64周のrunは、63周のrunよりdriverの待ちが1回、yieldが1回多い。`parks`は
/// 1周につき2つずつ増える (docs/spec/native.mdの「タスク」、docs/spec/stdlib.mdの「操作の予算」)。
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
        let (_, finished) = unsafe {
            run_driven(
                &eml_test_support::lir(src.as_str()),
                CompileMode::Debug,
                Box::new(driver),
            )
        };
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

/// `read_into`を、`fast`なら速いモードの、そうでなければ検査モードのマシンで流す。
fn read_into_in(buf: &str, fast: bool) -> (String, Log) {
    let src = format!(
        "\
import std.Async
import std.Bytes
import std.Net
import std.String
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
    let (out, _) = unsafe {
        run_driven(
            &program,
            if fast {
                CompileMode::Release
            } else {
                CompileMode::Debug
            },
            Box::new(driver),
        )
    };
    let log = std::mem::take(&mut *log.lock().unwrap());
    (out, log)
}

/// 一意で空きが8バイト以上あるbufferの読みは、読めるようになるのを待つ操作を出さず、空きを貸す読みだけを出す。
/// 速いモードでは貸す道が検査の誤りでなく前提に頼るので、両方のモードで流す (docs/spec/tasks.mdの「操作の記録」)。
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
/// 読めるようになるのを待ってから、広げたbufferの65 536バイトを貸す (docs/spec/tasks.mdの「操作の記録」)。
#[test]
fn a_read_into_word_slack_probes_first() {
    let (out, log) = read_into("Bytes.of_string \"> \"");
    assert_eq!(out, "> hi\n");
    assert_eq!(log.ops[3..], ["write", "readable", "read"]);
    assert_eq!(log.lent, [65_536]);
}

/// 空の`Bytes`の読みは、読めるようになるのを待ってから読む (docs/spec/tasks.mdの「操作の記録」)。
#[test]
fn a_read_into_empty_bytes_probes_first() {
    let (out, log) = read_into("Bytes.empty ()");
    assert_eq!(out, "hi\n");
    assert_eq!(log.ops[3..], ["write", "readable", "read"]);
}

/// 相手が書いた後の読みでは、読めるようになるのを待つ操作が受け付けで終わり、その場で続けて出した読みも受け付けで
/// 終わる。driverを待たずにバイトが返る (docs/spec/tasks.mdの「操作の記録」)。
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

    fn adopt(&mut self, res: eml_heap::RawResource) -> std::io::Result<IoHandle> {
        self.inner.adopt(res)
    }

    fn pipe(&mut self, parent_reads: bool) -> std::io::Result<eml_heap::PipePair> {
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
    let (out, _) = unsafe {
        run_driven(
            &eml_test_support::lir(src),
            CompileMode::Debug,
            Box::new(driver),
        )
    };
    out
}

/// `Stream.create`の`io_wait`で待つ間に取り消されたタスクの記録も、取り込みの完了からストリームを作る。包みの
/// `finish`がそれを落とし、ファイルはbinを通して閉じるので、`quiesce`の後のテストのdriverにファイルは残らない
/// (docs/spec/tasks.mdの「操作の記録」、docs/spec/stdlib.mdの「`std.Stream`」)。
#[test]
fn an_open_cancelled_while_it_waits_closes_its_file() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Stream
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
/// テストのdriverにファイルを残さない (docs/spec/stdlib.mdの「`std.Stream`」)。
#[test]
fn a_cancelled_reopening_task_leaves_no_file_open() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Stream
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

/// これがあればテストのバイナリは`std.Exec`のテストの子として`child_main`の動きをする。中身はその動きの名前である。
const EXEC_CHILD: &str = "EML_VM_EXEC_CHILD";

/// 本物の時計で別のスレッドに流すrunが止まったと見なすまでの時間。普通のrunでは0.2秒もかからないが、TSanの下で
/// ほかのテストと並ぶと1つのrunが数秒かかるので、止まったrunだけを捕まえる長さにする。
const WATCHDOG: Duration = Duration::from_secs(30);

/// `std.Exec`のテストの子。テストのバイナリをこのテストだけで起こし直して使う。変数がなければすぐ戻る。libtestは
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

/// `src`の後ろに、`std.Exec`のテストの子を動き`mode`で起動する`Cmd`を返す関数`child`を置く。`src`は`Proc`を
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
    let host = eml_heap::StdHost::new(
        Box::new(out.clone()),
        Box::new(std::io::sink()),
        std::env::temp_dir(),
        eml_heap::Buffering::Block,
    );
    let config = RunConfig::new(Clock::real())
        .with_mode(CompileMode::Debug)
        .with_sched(sched)
        .with_control(control);
    let finished = eml_test_support::execute(
        &eml_test_support::lir(&with_exec_child(src)),
        &Linked::default(),
        &config,
        eml_heap::HostRef::new(Arc::new(host)),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    (out.contents(), finished)
}

/// worker 0が起動した子のpipeの端を、ほかのworkerに置いたタスクが使う。端は縛らずに子が持ち、最初に操作を出した
/// workerのdriverが取り込む (docs/spec/io.mdの「時計とdriver」)。
#[test]
fn a_child_pipe_is_adopted_by_another_worker() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Exec
import std.Proc
import std.Stream
import std.String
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
    let (out, finished) = run_exec(src, 4, Sched::InOrder);
    assert_eq!(out, "read 6: True\nexit 0\n");
    assert!(finished.placed_tasks >= 2, "{finished:?}");
}

// workerをまたぐ`std.Net`

/// 検査モードで、workerを`workers`個まで持てるrunを1回行う。`config`は時計と方針を決める。
fn run_on(src: &str, workers: usize, config: RunConfig) -> (String, Finished) {
    let control = Arc::new(Control::new(Limits {
        workers,
        ..Limits::default()
    }));
    let config = config.with_mode(CompileMode::Debug).with_control(control);
    let host = capture();
    let out = host.output();
    let finished = eml_test_support::execute(
        &eml_test_support::lir(src),
        &Linked::default(),
        &config,
        host.into_ref(),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    (out.contents(), finished)
}

/// worker 1に置いたタスクの受けと読みは、driverを持つworker 0が受け付けて結果を置き、持ち主のworker 1が当てる。
/// 仮想の時計のrunのdriverはworker 0だけが持つので、読めたことが転送の道を通ったことを示す
/// (docs/spec/io.mdの「時計と driver」)。
#[test]
fn a_forwarded_submit_is_settled_by_its_host() {
    let src = "\
import std.Async
import std.Bytes
import std.Net
import std.String
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let t = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    let (buf, s) = Net.read_chunk (Bytes.with_capacity 16) s
    Net.close s
    String.decode buf)
  let a = Net.connect \"127.0.0.1\" port
  let a = Net.write \"hello\" a
  let got = Async.await t
  Net.close a
  println got
";
    let (alone, _) = run_on(src, 1, RunConfig::new(Clock::virtual_time()));
    assert_eq!(alone, "hello\n");
    let (out, finished) = run_on(src, 2, RunConfig::new(Clock::virtual_time()));
    assert_eq!(out, alone);
    assert!(finished.placed_tasks >= 1, "{finished:?}");
}

/// worker 1に置いたタスクの`set_nodelay`と`shutdown_write`も、ほかの操作と同じくhostのworker 0がdriverに出す。
/// 書いたバイトの後に、worker 0の相手がEOFを読む (docs/spec/stdlib.mdの「`std.Net`」)。
#[test]
fn a_shutdown_on_worker_1_is_done_by_its_host() {
    let src = "\
import std.Async
import std.Bytes
import std.Net
import std.String
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let t = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    let s = Net.set_nodelay True s
    let s = Net.write \"bye\" s
    Net.shutdown_write s)
  let a = Net.connect \"127.0.0.1\" port
  let (buf, a) = Net.read_chunk (Bytes.with_capacity 16) a
  let (rest, a) = Net.read_chunk (Bytes.with_capacity 16) a
  Net.close a
  Net.close (Async.await t)
  println \"\\{String.decode buf} \\{show (Bytes.length rest)}\"
";
    let (alone, _) = run_on(src, 1, RunConfig::new(Clock::virtual_time()));
    assert_eq!(alone, "bye 0\n");
    let (out, finished) = run_on(src, 2, RunConfig::new(Clock::virtual_time()));
    assert_eq!(out, alone);
    assert!(finished.placed_tasks >= 1, "{finished:?}");
}

/// 別のworkerのdriverに回した設定の操作は、hostが受け付けるまで取り消しを見ずに待つ。取り消したスコープの中でも
/// 投げずに終わり、相手はEOFを読む (docs/spec/stdlib.mdの「`std.Net`」)。
#[test]
fn a_forwarded_control_in_a_cancelled_scope_completes() {
    let src = "\
import std.Async
import std.Bytes
import std.Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let t = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    Async.scope (fn sc ->
      Async.cancel_scope sc
      Net.shutdown_write (Net.set_nodelay True s)))
  let a = Net.connect \"127.0.0.1\" port
  let (buf, a) = Net.read_chunk (Bytes.with_capacity 16) a
  Net.close a
  Net.close (Async.await t)
  println (show (Bytes.length buf))
";
    let (alone, _) = run_on(src, 1, RunConfig::new(Clock::virtual_time()));
    assert_eq!(alone, "0\n");
    let (out, finished) = run_on(src, 2, RunConfig::new(Clock::virtual_time()));
    assert_eq!(out, alone);
    assert!(finished.placed_tasks >= 1, "{finished:?}");
}

/// 本物の時計で、worker 1に置いたクライアントが自分のdriverで接続し、書いて閉じたストリームを、worker 0のサーバーが
/// EOFまで読む。落としたworker 1はそのストリームのhostなので、空きで自分のdriverに眠るときに閉じる
/// (docs/spec/io.mdの「時計と driver」)。`WATCHDOG`は止まりの見張りで、時間は確かめない。
#[test]
fn a_stream_closed_on_worker_1_reaches_its_peer() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Bytes
import std.Net
drain : Net.TcpStream -> Int -> <IO, Panic, Async> Int
drain s n =
  let (buf, s) = Net.read_chunk (Bytes.with_capacity 16) s
  let k = Bytes.length buf
  if k == 0 then
    Net.close s
    n
  else drain s (n + k)
main : Unit -> <IO, Panic, Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let c = Async.start (fn () ->
    let a = Net.connect \"127.0.0.1\" port
    let a = Net.write \"abc\" a
    Net.close a)
  let s = Async.start (fn () ->
    let (b, l) = Net.accept l
    Net.close_listener l
    drain b 0)
  Async.await c
  println (show (Async.await s))
";
    let (done, ran) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let config = RunConfig::new(eml_io::Clock::real()).with_sched(Sched::InOrder);
        let _ = done.send(run_on(src, 2, config));
    });
    let (out, finished) = ran
        .recv_timeout(WATCHDOG)
        .expect("the peer did not read to the end");
    assert_eq!(out, "3\n");
    assert!(finished.placed_tasks >= 1, "{finished:?}");
}

/// 本物の時計で、worker 1に置いたタスクがworker 0のリスナーで受けたストリームは、最初に書いたworker 1のdriverに
/// 縛られ、worker 1が書いて閉じると、worker 0の相手がEOFまで読む (docs/spec/tasks.mdの「操作の記録」)。落とした
/// workerがhostでないときの起こしは`a_stream_bound_on_worker_0_and_closed_on_worker_1_wakes_its_host`が確かめる。
/// `WATCHDOG`は止まりの見張りで、時間は確かめない。
#[test]
fn a_stream_accepted_and_closed_on_worker_1_reaches_its_peer() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Bytes
import std.Net
drain : Net.TcpStream -> Int -> <IO, Panic, Async> Int
drain s n =
  let (buf, s) = Net.read_chunk (Bytes.with_capacity 16) s
  let k = Bytes.length buf
  if k == 0 then
    Net.close s
    n
  else drain s (n + k)
main : Unit -> <IO, Panic, Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let c = Async.start (fn () ->
    let (b, l) = Net.accept l
    Net.close_listener l
    let b = Net.write \"abc\" b
    Net.close b)
  let a = Net.connect \"127.0.0.1\" port
  let n = drain a 0
  Async.await c
  println (show n)
";
    let (done, ran) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let config = RunConfig::new(eml_io::Clock::real()).with_sched(Sched::InOrder);
        let _ = done.send(run_on(src, 2, config));
    });
    let (out, finished) = ran
        .recv_timeout(WATCHDOG)
        .expect("the peer did not read to the end");
    assert_eq!(out, "3\n");
    assert!(finished.placed_tasks >= 1, "{finished:?}");
}

/// 本物の時計で、worker 0の根のタスク(`main`)が接続して書き、自分で閉じたストリームを、worker 1に置いたサーバーが
/// EOFまで読む。閉じた後の根は待たずに計算し、回るたびに`Async.yield_now`を呼ぶので、worker 0はdriverで眠らない。
/// 閉じたことはhostの次の切り替えの集める地点で相手に届く (docs/spec/io.mdの「時計と driver」)。計算を終わらせる旗は
/// サーバーが立てる。`WATCHDOG`は止まりの見張りで、時間は確かめない。
#[test]
fn a_stream_closed_by_its_busy_host_reaches_its_peer_on_worker_1() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Atomic
import std.Bytes
import std.Net
echo : Net.TcpStream -> Int -> <IO, Panic, Async> Int
echo s n =
  let (buf, s) = Net.read_chunk (Bytes.with_capacity 16) s
  let k = Bytes.length buf
  if k == 0 then
    Net.close s
    n
  else
    let (_, s) = Net.write_bytes buf s
    echo s (n + k)
read_back : Bytes -> Net.TcpStream -> <IO, Panic, Async> (Bytes, Net.TcpStream)
read_back buf s =
  if Bytes.length buf >= 3 then (buf, s)
  else
    let (buf, s) = Net.read_chunk buf s
    read_back buf s
fib : Int -> <Panic> Int
fib k = if k < 2 then k else fib (k - 1) + fib (k - 2)
spin : Atomic.Counter -> <IO, Panic, Async> Unit
spin flag =
  if Atomic.load flag != 0 then ()
  else
    let _ = fib 15
    Async.yield_now ()
    spin flag
main : Unit -> <IO, Panic, Async> Unit
main () =
  let flag = Atomic.new 0
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let server = Async.start (fn () ->
    let (s, l) = Net.accept l
    Net.close_listener l
    let n = echo s 0
    Atomic.store 1 flag
    n)
  let c = Net.write \"abc\" (Net.connect \"127.0.0.1\" port)
  let (_, c) = read_back (Bytes.empty ()) c
  Net.close c
  spin flag
  let n = Async.await server
  println (show n)
";
    let (done, ran) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let config = RunConfig::new(eml_io::Clock::real()).with_sched(Sched::InOrder);
        let _ = done.send(run_on(src, 2, config));
    });
    let (out, finished) = ran
        .recv_timeout(WATCHDOG)
        .expect("the peer did not read to the end");
    assert_eq!(out, "3\n");
    assert!(finished.placed_tasks >= 1, "{finished:?}");
}

/// 本物の時計で、worker 1に置いたクライアントが自分のdriverで接続し、worker 0の`main`が受けて返したバイトを読む。
/// 各workerが自分のdriverを持つので、クライアントの接続と読み書きはworker 1が、受けと読み書きはworker 0がdriverに
/// 出す (docs/spec/io.mdの「時計と driver」)。`WATCHDOG`は止まりの見張りで、時間は確かめない。
#[test]
fn an_echo_between_two_workers_completes() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Bytes
import std.Net
import std.String
drain : Bytes -> Net.TcpStream -> <IO, Panic, Async> (Bytes, Net.TcpStream)
drain buf s =
  let n = Bytes.length buf
  let (buf, s) = Net.read_chunk buf s
  if Bytes.length buf == n then (buf, s) else drain buf s
main : Unit -> <IO, Panic, Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let c = Async.start (fn () ->
    let a = Net.connect \"127.0.0.1\" port
    let a = Net.shutdown_write (Net.write \"ping\" a)
    let (buf, a) = drain (Bytes.empty ()) a
    Net.close a
    String.decode buf)
  let (s, l) = Net.accept l
  Net.close_listener l
  let (buf, s) = drain (Bytes.of_string \"echo: \") s
  let (_, s) = Net.write_bytes buf s
  Net.close s
  println (Async.await c)
";
    let (done, ran) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let real = || RunConfig::new(eml_io::Clock::real()).with_sched(Sched::InOrder);
        let _ = done.send((run_on(src, 1, real()), run_on(src, 2, real())));
    });
    let ((alone, _), (out, finished)) = ran
        .recv_timeout(WATCHDOG)
        .expect("the echo did not complete");
    assert_eq!(alone, "echo: ping\n");
    assert_eq!(out, alone);
    assert_eq!(finished.workers, 1, "{finished:?}");
    assert!(finished.placed_tasks >= 1, "{finished:?}");
}

/// 本物の時計で、worker 0のリスナーで受けたストリームをworker 1に置いたタスクが読んで返す。受けたストリームは縛らずに
/// 渡り、最初に読んだworker 1のdriverに取り込まれるので、読み書きはworker 1が自分のdriverに出す
/// (docs/spec/tasks.mdの「操作の記録」)。どのworkerがhostかは`cells`の単体テストが確かめる。`WATCHDOG`は止まりの見張りで、
/// 時間は確かめない。
#[test]
fn an_accepted_stream_is_used_on_the_worker_of_its_first_task() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Bytes
import std.Net
import std.String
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
  let a = Net.connect \"127.0.0.1\" port
  let a = Net.shutdown_write (Net.write \"ping\" a)
  let (buf, a) = drain (Bytes.empty ()) a
  Net.close a
  Async.await server
  println (String.decode buf)
";
    let (done, ran) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let real = || RunConfig::new(eml_io::Clock::real()).with_sched(Sched::InOrder);
        let _ = done.send((run_on(src, 1, real()), run_on(src, 2, real())));
    });
    let ((alone, _), (out, finished)) = ran
        .recv_timeout(WATCHDOG)
        .expect("the echo did not complete");
    assert_eq!(alone, "echo: ping\n");
    assert_eq!(out, alone);
    assert_eq!(finished.workers, 1, "{finished:?}");
    assert!(finished.placed_tasks >= 1, "{finished:?}");
}

/// 本物の時計で、worker 0が受けて設定したストリームはworker 0のdriverに縛られる。それを持たせてworker 1に置いた
/// タスクが書いて閉じると、worker 0の相手がEOFまで読む。ハンドルを落としたworker 1が、driverの待ちで眠るhostの
/// worker 0を起こすためである (docs/spec/tasks.mdの「操作の記録」)。逐次の方針で流す。閉じるのは、
/// 落としたworkerの次の集める地点まで遅れうる。`WATCHDOG`は止まりの見張りで、時間は確かめない。
#[test]
fn a_stream_bound_on_worker_0_and_closed_on_worker_1_wakes_its_host() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Bytes
import std.Net
drain : Net.TcpStream -> Int -> <IO, Panic, Async> Int
drain s n =
  let (buf, s) = Net.read_chunk (Bytes.with_capacity 16) s
  let k = Bytes.length buf
  if k == 0 then
    Net.close s
    n
  else drain s (n + k)
main : Unit -> <IO, Panic, Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let a = Net.connect \"127.0.0.1\" port
  let (b, l) = Net.accept l
  Net.close_listener l
  let b = Net.set_nodelay True b
  let c = Async.start (fn () ->
    let b = Net.write \"abc\" b
    Net.close b)
  let n = drain a 0
  Async.await c
  println (show n)
";
    let (done, ran) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let config = RunConfig::new(eml_io::Clock::real()).with_sched(Sched::InOrder);
        let _ = done.send(run_on(src, 2, config));
    });
    let (out, finished) = ran
        .recv_timeout(WATCHDOG)
        .expect("the peer did not read to the end");
    assert_eq!(out, "3\n");
    assert!(finished.placed_tasks >= 1, "{finished:?}");
}

/// 本物の時計で、受けたストリームを操作を出さずに閉じると、まだどのdriverにも取り込んでいないソケットをその場で閉じ、
/// 相手がEOFを読む。worker 1に置いたタスクが受けて閉じる (docs/spec/tasks.mdの「操作の記録」)。`WATCHDOG`は止まりの
/// 見張りで、時間は確かめない。
#[test]
fn an_accepted_stream_closed_before_any_op_reaches_its_peer() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Bytes
import std.Net
drain : Net.TcpStream -> Int -> <IO, Panic, Async> Int
drain s n =
  let (buf, s) = Net.read_chunk (Bytes.with_capacity 16) s
  let k = Bytes.length buf
  if k == 0 then
    Net.close s
    n
  else drain s (n + k)
main : Unit -> <IO, Panic, Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  let c = Async.start (fn () ->
    let (b, l) = Net.accept l
    Net.close_listener l
    Net.close b)
  let a = Net.connect \"127.0.0.1\" port
  let n = drain a 0
  Async.await c
  println (show n)
";
    let (done, ran) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let real = || RunConfig::new(eml_io::Clock::real()).with_sched(Sched::InOrder);
        let _ = done.send((run_on(src, 1, real()), run_on(src, 2, real())));
    });
    let ((alone, _), (out, finished)) = ran
        .recv_timeout(WATCHDOG)
        .expect("the peer did not read to the end");
    assert_eq!(alone, "0\n");
    assert_eq!(out, alone);
    assert!(finished.placed_tasks >= 1, "{finished:?}");
}

/// worker 2に置いたタスクが子を待つ。タスクは自分のworkerから動かないので、`Wait`の記録の持ち主はhostのままである
/// (docs/spec/tasks.mdの「`Async`のタスク」)。
#[test]
fn a_wait_from_a_task_placed_on_worker_2_ends() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Exec
import std.Proc
spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)
main : Unit -> <IO, Panic, Async> Unit
main () =
  let t = Async.start (fn () -> spin 40)
  let u = Async.start (fn () -> Exec.run (child \"exit7\"))
  let _ = Async.await t
  println \"exit \\{show (Async.await u)}\"
";
    let (out, finished) = run_exec(src, 4, Sched::InOrder);
    assert_eq!(out, "exit 7\n");
    assert_eq!(finished.placed_tasks, 2, "{finished:?}");
}

/// 子を待つタスクを取り消すと、driverの待ちを取り消し、巻き戻しが落とす子をkillして待つ。子は10秒眠るので、
/// killしなければrunは10秒かかる (docs/spec/stdlib.mdの「`std.Exec`」)。
#[test]
fn a_cancelled_exec_wait_kills_the_child() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Chan
import std.Exec
import std.Proc
holder : Chan.Chan Unit -> Unit -> <IO, Panic, Async> Unit
holder ready () =
  let c = Exec.spawn (child \"hold\")
  match Chan.send () ready with
    | Chan.Sent -> ()
    | Chan.Rejected _ -> println \"unreachable\"
  println \"unreachable \\{show (Exec.wait c)}\"
main : Unit -> <IO, Panic, Async> Unit
main () =
  let ready = Chan.new 1
  let t = Async.start (holder ready)
  match Chan.recv ready with
    | Some () -> ()
    | None -> println \"unreachable\"
  Async.cancel t
";
    for workers in [1, 4] {
        let start = std::time::Instant::now();
        let (out, _) = run_exec(src, workers, Sched::InOrder);
        assert_eq!(out, "", "{workers} workers");
        assert!(
            start.elapsed() < std::time::Duration::from_secs(5),
            "{workers} workers: the child was not killed"
        );
    }
}

/// 完了を返さないdriver。`wait`はいつも壊れたdriverの誤りを返す。`quiesce`は呼ばれた回数を数え、`drains`のときだけ
/// 保留の操作を空にする。落とされると`dropped`を立てる。
struct FakeDriver {
    drains: bool,
    pending: usize,
    quiesces: Arc<AtomicUsize>,
    dropped: Arc<AtomicBool>,
}

impl FakeDriver {
    fn new(drains: bool) -> (FakeDriver, Arc<AtomicUsize>) {
        let quiesces = Arc::new(AtomicUsize::new(0));
        let driver = FakeDriver {
            drains,
            pending: 0,
            quiesces: Arc::clone(&quiesces),
            dropped: Arc::default(),
        };
        (driver, quiesces)
    }
}

impl Drop for FakeDriver {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::SeqCst);
    }
}

impl IoDriver for FakeDriver {
    fn now(&self) -> Duration {
        Duration::ZERO
    }

    fn wait(&mut self, _deadline_ms: Option<u64>) -> io::Result<bool> {
        Err(io::Error::other("broken"))
    }

    fn submit(&mut self, _key: OpKey, _op: Op) -> Submit {
        self.pending += 1;
        Submit::Pending
    }

    fn cancel(&mut self, _key: OpKey) {}

    fn completions(&mut self, _out: &mut Vec<Completion>) {}

    fn pending(&self) -> usize {
        self.pending
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        Arc::new(NoWaker)
    }

    fn bin(&self) -> Arc<HandleBin> {
        Arc::default()
    }

    fn close(&mut self, _handle: IoHandle) {}

    fn adopt(&mut self, _res: eml_heap::RawResource) -> std::io::Result<IoHandle> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn pipe(&mut self, _parent_reads: bool) -> std::io::Result<eml_heap::PipePair> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn quiesce(&mut self, _jobs: Duration) {
        self.quiesces.fetch_add(1, Ordering::SeqCst);
        if self.drains {
            self.pending = 0;
        }
    }
}

/// `program`を`driver`の`with_driver`のマシンで、`config`のとおりに流して閉じ、標準出力とrunの結果を返す。
///
/// # Safety
/// `driver`はR-3の全体を守る (`NativeMachine::with_driver`の約束)。
unsafe fn run_driven_with<D: IoDriver + Send + 'static>(
    program: &eml_lir::Trusted,
    config: &RunConfig,
    driver: D,
) -> (String, Result<Finished, eml_runtime::RuntimeError>) {
    let host = capture();
    let out = host.output();
    // SAFETY: 呼ぶ側の約束
    let result = unsafe {
        native::run_driven(
            program,
            config,
            host.into_ref(),
            move || -> Box<dyn IoDriver> { Box::new(driver) },
        )
    };
    (out.contents(), result)
}

const SAY: &str = "\
fn say(s.0: obj) -> unit {
  let u.1: unit = extern std.Prelude.println(s.0)
  return u.1
}
";

/// `ran`を書いて終わるプログラム。
fn says_ran() -> eml_lir::Trusted {
    native::program(&format!(
        "\
entry main
fn main() -> unit {{
  let s.0: obj = const \"ran\"
  tail call say(s.0)
}}
{SAY}"
    ))
}

/// 0で割って終わるプログラム。
fn divides_by_zero() -> eml_lir::Trusted {
    native::program(
        "\
entry main
fn main() -> unit {
  let n.0: int = extern \"core.Prelude.Div Int.%\"(1, 0)
  return ()
}
",
    )
}

/// 誤りで終わるrunでも、workerはrunの終わりにdriverを1回静止させる (docs/spec/io.mdの「時計とdriver」)。
#[test]
fn a_failed_run_quiesces_its_driver() {
    let (driver, quiesces) = FakeDriver::new(true);
    let config = RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
    // SAFETY: R-3: `FakeDriver`は完了を返さず、貸された記憶に書かない
    let (_, result) = unsafe { run_driven_with(&divides_by_zero(), &config, driver) };
    assert_eq!(
        result.unwrap_err().to_string(),
        "division by zero in `main`"
    );
    assert_eq!(quiesces.load(Ordering::SeqCst), 1);
}

/// `Net.listen`で待つプログラム。待つ操作のほかに走れるタスクも期限もないので、空きのループがdriverを待つ。
const WAITS_ON_A_LISTEN: &str = "\
import std.Async
import std.Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () = Net.close_listener (Net.listen \"127.0.0.1\" 0)
";

/// 待ちの中でdriverの`wait`が誤りを返すと、runは壊れたrunとしてdriverの誤りで終わる
/// (docs/spec/io.mdの「時計とdriver」)。
#[test]
fn a_failing_driver_breaks_the_run() {
    let (driver, _) = FakeDriver::new(true);
    let config = RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
    // SAFETY: R-3: `FakeDriver`は完了を返さず、貸された記憶に書かない
    let (_, result) =
        unsafe { run_driven_with(&eml_test_support::lir(WAITS_ON_A_LISTEN), &config, driver) };
    let error = result.unwrap_err();
    assert!(error.is_broken(), "{error}");
    assert!(
        error
            .to_string()
            .starts_with("the I/O driver failed: broken"),
        "{error}"
    );
}

/// 操作を持ったまま終わらせないdriver。`cancel`は記録するだけで操作を終わらせず、取り消しを頼まれた操作は次の
/// `wait`で成功として終わる。`wait`は期限まで時計を進める。`quiesce`は保留の操作をすべて終わらせて捨てる。
/// 受け付け、取り消し、完了の受け渡し、`quiesce`を順に`log`に書く。
#[derive(Default)]
struct StubDriver {
    now_ms: u64,
    held: Vec<OpKey>,
    cancelled: Vec<OpKey>,
    done: Vec<Completion>,
    log: Arc<std::sync::Mutex<Vec<String>>>,
}

impl StubDriver {
    fn note(&self, event: String) {
        self.log.lock().unwrap().push(event);
    }
}

impl IoDriver for StubDriver {
    fn now(&self) -> Duration {
        Duration::from_millis(self.now_ms)
    }

    fn wait(&mut self, deadline_ms: Option<u64>) -> io::Result<bool> {
        if let Some(deadline) = deadline_ms {
            self.now_ms = self.now_ms.max(deadline);
        }
        let cancelled = std::mem::take(&mut self.cancelled);
        for key in cancelled {
            self.held.retain(|&k| k != key);
            self.done.push(Completion {
                key,
                result: Ok(Done::Listener {
                    handle: key,
                    port: 1,
                }),
                cancelled: false,
            });
        }
        Ok(deadline_ms.is_some() || !self.done.is_empty())
    }

    fn submit(&mut self, key: OpKey, _op: Op) -> Submit {
        self.note("submit".to_string());
        self.held.push(key);
        Submit::Pending
    }

    fn cancel(&mut self, key: OpKey) {
        self.note("cancel".to_string());
        self.cancelled.push(key);
    }

    fn completions(&mut self, out: &mut Vec<Completion>) {
        if !self.done.is_empty() {
            self.note("completed".to_string());
        }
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

    fn adopt(&mut self, _res: eml_heap::RawResource) -> std::io::Result<IoHandle> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn pipe(&mut self, _parent_reads: bool) -> std::io::Result<eml_heap::PipePair> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn quiesce(&mut self, _jobs: Duration) {
        self.note(format!("quiesce {}", self.pending()));
        self.held.clear();
        self.cancelled.clear();
        self.done.clear();
    }
}

/// `StubDriver`の上で`src`を検査モードで流して閉じ、出力、結果、`log`を返す。
fn run_on_stub(src: &str) -> (String, Finished, Vec<String>) {
    let driver = StubDriver::default();
    let log = Arc::clone(&driver.log);
    // SAFETY: R-3: `StubDriver`は貸された記憶に書かず、受け付けた鍵ごとに完了を高々1つ返す
    let (out, finished) = unsafe {
        run_driven(
            &eml_test_support::lir(src),
            CompileMode::Debug,
            Box::new(driver),
        )
    };
    let log = log.lock().unwrap().clone();
    (out, finished, log)
}

/// 期限で取り消されたタスクの待ちは、driverが取り消しを無視しても、操作の完了が届くまで続き、それから`Cancelled`で
/// 再開する。driverが書き終えるまで記録の記憶を放さないためである。完了は成功でも、`timeout`は`None`を返し、
/// 作られたリスナーは落とす (docs/spec/tasks.mdの「取り消しの届け方」)。
#[test]
fn a_cancelled_wait_resumes_only_after_the_driver_completes() {
    let src = "\
import std.Async
import std.Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  match Async.timeout 20 (fn () -> Net.close_listener (Net.listen \"127.0.0.1\" 0)) with
    | Some _ -> println \"Some\"
    | None -> println \"None\"
";
    let (out, finished, log) = run_on_stub(src);
    assert_eq!(out, "None\n");
    assert_eq!((finished.stats.completions, finished.stats.cancels), (1, 1));
    assert_eq!(log[..3], ["submit", "cancel", "completed"]);
    assert!(log[3..].iter().all(|event| event == "quiesce 0"), "{log:?}");
}

/// 操作を待つタスクを残して`exit`で終わるrunは、ヒープを落とす前にdriverの`quiesce`で保留の操作を終わらせる。
/// 終了コードはそのまま報告する (docs/spec/io.mdの「時計とdriver」)。
#[test]
fn an_exit_quiesces_pending_driver_work() {
    let src = "\
import std.Async
import std.Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () -> Net.listen \"127.0.0.1\" 0)
  Async.yield_now ()
  println \"exiting\"
  (exit 3 : Unit)
  Net.close_listener (Async.await t)
";
    let (out, finished, log) = run_on_stub(src);
    assert_eq!(finished.exit, Some(3));
    assert_eq!(out, "exiting\n");
    assert_eq!(log[..2], ["submit", "quiesce 1"]);
    assert!(log[2..].iter().all(|event| event == "quiesce 0"), "{log:?}");
}

/// 時計の止まったdriver。`wait`はすぐ戻り、受け付けた操作は終わらせない。`quiesce`は受け取った待ちの長さを
/// `jobs`に書き、`drains`のときだけ保留の操作を空にする。
struct BudgetDriver {
    drains: bool,
    pending: usize,
    jobs: Arc<std::sync::Mutex<Vec<Duration>>>,
}

impl BudgetDriver {
    fn new(drains: bool) -> (BudgetDriver, Arc<std::sync::Mutex<Vec<Duration>>>) {
        let jobs = Arc::new(std::sync::Mutex::new(Vec::new()));
        let driver = BudgetDriver {
            drains,
            pending: 0,
            jobs: Arc::clone(&jobs),
        };
        (driver, jobs)
    }
}

impl IoDriver for BudgetDriver {
    fn now(&self) -> Duration {
        Duration::from_millis(7)
    }

    fn wait(&mut self, _deadline_ms: Option<u64>) -> io::Result<bool> {
        Ok(true)
    }

    fn submit(&mut self, _key: OpKey, _op: Op) -> Submit {
        self.pending += 1;
        Submit::Pending
    }

    fn cancel(&mut self, _key: OpKey) {}

    fn completions(&mut self, _out: &mut Vec<Completion>) {}

    fn pending(&self) -> usize {
        self.pending
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        Arc::new(NoWaker)
    }

    fn bin(&self) -> Arc<HandleBin> {
        Arc::default()
    }

    fn close(&mut self, _handle: IoHandle) {}

    fn adopt(&mut self, _res: eml_heap::RawResource) -> std::io::Result<IoHandle> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn pipe(&mut self, _parent_reads: bool) -> std::io::Result<eml_heap::PipePair> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn quiesce(&mut self, jobs: Duration) {
        self.jobs.lock().unwrap().push(jobs);
        if self.drains {
            self.pending = 0;
        }
    }
}

/// runの静止は予算をまるごと受け取る。既定の予算は1秒で、`with_job_budget`で変わる。誤りで終わるrunの静止も
/// 予算をまるごと受け取る (docs/spec/io.mdの「時計とdriver」)。
#[test]
fn every_quiesce_gets_the_job_budget() {
    let quiesced = |budget: Option<Duration>, program: &eml_lir::Trusted| {
        let (driver, jobs) = BudgetDriver::new(true);
        let config = RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
        let config = match budget {
            Some(budget) => config.with_job_budget(budget),
            None => config,
        };
        // SAFETY: R-3: `BudgetDriver`は完了を返さず、貸された記憶に書かない
        let (_, result) = unsafe { run_driven_with(program, &config, driver) };
        let jobs = jobs.lock().unwrap().clone();
        (result.map(|_| ()).map_err(|error| error.to_string()), jobs)
    };
    let ms = Duration::from_millis;
    assert_eq!(quiesced(None, &says_ran()), (Ok(()), vec![ms(1000)]));
    assert_eq!(quiesced(Some(ms(5)), &says_ran()), (Ok(()), vec![ms(5)]));
    let (ran, jobs) = quiesced(Some(ms(5)), &divides_by_zero());
    assert_eq!(ran.unwrap_err(), "division by zero in `main`");
    assert_eq!(jobs, [ms(5)]);
}

/// 静止の後も操作を残すdriverのrun。そのrunはどのヒープもわざと漏らすので (docs/spec/scheduler.mdの「runの終わり」)、
/// AddressSanitizerのジョブはこのmoduleをleakの検出を切ったstepで流す (docs/implementation/testing.mdの「AddressSanitizer」)。
mod kept {
    use super::*;

    /// `quiesce`の後も保留の操作が残ると、runはどのヒープにも触れる前にそのdriverを落とす。runは壊れたrunとして
    /// driverの誤りで終わる。driverを落とすのはrunで、マシンを閉じる前に落ちている (docs/spec/io.mdの「時計とdriver」)。
    #[test]
    fn a_driver_left_pending_is_dropped_with_the_run() {
        let (driver, _) = FakeDriver::new(false);
        let dropped = Arc::clone(&driver.dropped);
        let program = eml_test_support::lir(WAITS_ON_A_LISTEN);
        eml_test_support::on_run_thread(|| {
            let config = RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
            // SAFETY: R-3: `FakeDriver`は完了を返さず、貸された記憶に書かない
            let mut machine = unsafe {
                eml_jit::NativeMachine::with_driver(&config, native::host(), Box::new(driver))
            };
            let loaded = machine
                .load(&program, &Linked::default())
                .unwrap_or_else(|error| panic!("{error:?}"));
            let error = machine
                .run(loaded, eml_test_support::options())
                .unwrap_err();
            assert!(error.is_broken(), "{error}");
            assert!(
                error
                    .to_string()
                    .starts_with("the I/O driver failed: broken"),
                "{error}"
            );
            assert!(dropped.load(Ordering::SeqCst), "the run dropped the driver");
            machine.close();
        });
    }

    /// `exit`で終わったrunは、静止の後に操作が残っても終了コードを返す (docs/spec/io.mdの「時計とdriver」)。
    fn exit_keeps_its_code(src: &str) {
        let (driver, _) = BudgetDriver::new(false);
        let config = RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
        // SAFETY: R-3: `BudgetDriver`は完了を返さず、貸された記憶に書かない
        let (_, result) = unsafe { run_driven_with(&eml_test_support::lir(src), &config, driver) };
        let finished = result.unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(finished.exit, Some(3));
    }

    /// 待つタスクとは別のタスクの`exit`がrunを捨てる。
    #[test]
    fn an_exit_with_an_op_left_pending_keeps_its_code() {
        exit_keeps_its_code(
            "\
import std.Async (Async)
import std.Async
import std.Net
body : Unit -> <IO, Panic, Async> Unit
body () =
  let x = Async.start (fn () -> Net.close_listener (Net.listen \"127.0.0.1\" 0))
  let y = Async.start (fn () -> (exit 3 : Unit))
  Async.await x
  Async.await y
main : Unit -> <IO, Panic, Async> Unit
main () = body ()
",
        );
    }

    /// 待つタスクを始めた後に、`body`が`exit`する。
    #[test]
    fn a_main_exit_with_an_op_left_pending_keeps_its_code() {
        exit_keeps_its_code(
            "\
import std.Async (Async)
import std.Async
import std.Net
body : Unit -> <IO, Panic, Async> Unit
body () =
  let x = Async.start (fn () -> Net.close_listener (Net.listen \"127.0.0.1\" 0))
  Async.yield_now ()
  (exit 3 : Unit)
  Async.await x
main : Unit -> <IO, Panic, Async> Unit
main () = body ()
",
        );
    }
}

/// `exit`で終わる2つのworkerのrun。致命的な誤りの道を通るので、module `fatal`に置く
/// (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
mod fatal {
    use super::*;

    /// 本物の時計で、受けたまま操作を出していないストリームを持ったまま`exit`でrunが終わっても、ヒープを落とすときに
    /// ソケットを閉じ、外の相手がEOFを読む (docs/spec/tasks.mdの「操作の記録」)。相手はテストのスレッドのstdのストリーム
    /// で、待ち受けはポート0で行い、プログラムが標準エラーに書いたポートへ繋ぐ。`WATCHDOG`は止まりの見張りで、時間は確かめない。
    #[test]
    fn an_accepted_stream_left_at_an_exit_is_closed() {
        use std::io::Read;

        let src = "\
import std.Async
import std.Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let l = Net.listen \"127.0.0.1\" 0
  let (port, l) = Net.local_port l
  eprintln (show port)
  let (b, l) = Net.accept l
  (exit 3 : Unit)
  Net.close b
  Net.close_listener l
";
        let host = capture();
        let (out, errors) = (host.output(), host.errors());
        let host = host.into_ref();
        let (done, ran) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let control = Arc::new(eml_sched::Control::new(eml_sched::Limits {
                workers: 2,
                ..eml_sched::Limits::default()
            }));
            let config = RunConfig::new(eml_io::Clock::real())
                .with_sched(Sched::InOrder)
                .with_mode(CompileMode::Debug)
                .with_control(control);
            let finished = eml_test_support::execute(
                &eml_test_support::lir(src),
                &Linked::default(),
                &config,
                host,
            )
            .unwrap_or_else(|error| panic!("{error}"));
            let _ = done.send(finished);
        });
        // プログラムがポートを書くまで待つ
        let start = std::time::Instant::now();
        let port: u16 = loop {
            if let Ok(port) = errors.contents().trim().parse() {
                break port;
            }
            assert!(start.elapsed() < WATCHDOG, "no port written");
            std::thread::sleep(Duration::from_millis(1));
        };
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let mut peer = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(500))
            .expect("the listener is already open");
        let finished = ran.recv_timeout(WATCHDOG).expect("the run did not end");
        assert_eq!(
            (out.contents(), errors.contents()),
            (String::new(), format!("{port}\n"))
        );
        assert_eq!(finished.exit, Some(3));
        peer.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut rest = Vec::new();
        assert_eq!(peer.read_to_end(&mut rest).unwrap(), 0);
    }
}
