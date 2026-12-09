//! 核のテストの偽の backend。鍵ごとの台本で `start` に答え、呼ばれた順を記録する。`RawBuf` への読み書きはカーネルと
//! ファイルの仕事の代わりに貸された記憶に触れるので、このファイルは `unsafe` を持つ。ファイルの仕事は本物のプールの
//! スレッドで走り、偽のファイルの中身に読み書きする (docs/implementation/testing.md の「核の Miri」)。
//! slice は作らず、生のポインタの写しだけで触れる。

#![allow(unsafe_code)]

use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, Condvar, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use eml_heap::{IoWaker, OpKey, PipePair, RawBuf, RawPipe, RawResource, RawSocket};

use crate::driver::backend::{Backend, Cancel, Event, FileJob, Hold, Outcome, Start, Step};

/// テストが`bytes`を貸す。`unsafe`をこのファイルに置くため、核のテストの共通の手助けをここに置く。
pub(super) fn buf(bytes: &mut [u8]) -> RawBuf {
    // SAFETY: 核のテストは、出した操作が終わるか取り消しが届くまで`bytes`を生かし、ほかから読み書きしない
    unsafe { RawBuf::new(bytes.as_mut_ptr(), bytes.len()) }
}

/// 行番号だけを持つ。`Clone` も `Copy` もしないので、核がソケットを写せないことを型で守る。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct FakeSock(pub u32);

/// `start` の1回分の台本。台本が空なら `Pending(Hold::None)` で答える。
pub(super) enum Reply {
    Pending(Hold),
    Done(io::Result<Outcome>),
    /// `Recv` の buffer の先頭へ写して `Size(len)` で終わる。
    Fill(Vec<u8>),
    /// `Send` の buffer の先頭 n バイトを `sent` へ写して `Size(n)` で終わる。
    Take(usize),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum StepKind {
    Peek,
    Recv,
    Send,
    Accept,
    Connect(SocketAddr),
    Wait,
}

/// 呼ばれた順の記録。
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Call {
    Listen(SocketAddr),
    Socket(SocketAddr),
    Close(u32),
    /// 受けたソケットを取り込み、この番号の行にした。
    Adopt(u32),
    /// パイプを作った。中身は `parent_reads` である。
    Pipe(bool),
    ShutdownWrite(u32),
    SetNodelay(u32, bool),
    Start(OpKey, StepKind),
    Cancel(OpKey, StepKind),
    Wait(Option<Duration>),
}

/// 偽の起こし。鳴らした印は次の `wait` が下ろすまで残る。
#[derive(Default)]
pub(super) struct Bell {
    rung: Mutex<bool>,
    cv: Condvar,
}

impl IoWaker for Bell {
    fn wake(&self) {
        *self.rung.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.cv.notify_all();
    }
}

impl Bell {
    /// 鳴るまで待って印を下ろす。鳴らなければ止まったテストとして落ちる。
    pub(super) fn wait(&self) {
        let rung = self.rung.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut rung, waited) = self
            .cv
            .wait_timeout_while(rung, Duration::from_secs(10), |rung| !*rung)
            .unwrap_or_else(PoisonError::into_inner);
        assert!(!waited.timed_out(), "the fake wait was never woken");
        *rung = false;
    }

    pub(super) fn clear(&self) {
        *self.rung.lock().unwrap_or_else(PoisonError::into_inner) = false;
    }
}

/// 終わった数とその知らせ。
#[derive(Default)]
pub(super) struct Counter {
    count: Mutex<usize>,
    cv: Condvar,
}

impl Counter {
    fn bump(&self) {
        *self.count.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.cv.notify_all();
    }

    pub(super) fn get(&self) -> usize {
        *self.count.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 数が `n` 以上になるまで待つ。
    pub(super) fn reach(&self, n: usize) {
        let count = self.count.lock().unwrap_or_else(PoisonError::into_inner);
        let (_guard, waited) = self
            .cv
            .wait_timeout_while(count, Duration::from_secs(10), |count| *count < n)
            .unwrap_or_else(PoisonError::into_inner);
        assert!(!waited.timed_out(), "the threads did not finish");
    }
}

pub(super) struct Fake {
    /// 偽の時計。`wait(Some(d))` でだけ進む。
    pub now: Duration,
    pub bell: Arc<Bell>,
    /// `spawn` した本体が終わった数。
    pub finished: Arc<Counter>,
    pub spawned: Cell<usize>,
    pub starts: HashMap<OpKey, VecDeque<Reply>>,
    /// 空なら `Ok(Cancel::Done)` で答える。
    pub cancels: VecDeque<io::Result<Cancel>>,
    /// 次の `wait` で全部を渡す。
    pub events: Vec<Event>,
    pub wait_error: Option<io::Error>,
    pub spawn_error: bool,
    pub listen_port: u16,
    pub next_sock: u32,
    pub sent: Vec<u8>,
    pub calls: Vec<Call>,
    /// `close` されたソケット。driver を落とした後も読めるように分けて持つ。
    pub closed: Arc<Mutex<Vec<u32>>>,
    /// `cancel` された鍵。`closed` と同じく、driver を落とした後も読める。
    pub cancelled_keys: Arc<Mutex<Vec<OpKey>>>,
    /// ファイルの仕事が読み書きする偽のファイルの中身。読みは先頭から取り去り、書きは後ろに足す。仕事はプールの
    /// スレッドで走るので、mutex の下に置く。
    pub file: Arc<Mutex<Vec<u8>>>,
    /// 次に作るファイルの仕事が、走り始めてから中身に触れる前に待つ門。
    pub file_gate: Mutex<Option<mpsc::Receiver<()>>>,
    /// 真なら、作ったスレッドが走る間の期限つきの待ちは、時計を進めずに起こしが鳴るまで待つ。偽なら panic する。
    /// driver を落とすときと、`quiesce` が `Op::Job` を待ちきるときの期限つきの待ちを、プールのスレッドと並べて
    /// 通すためにだけ立てる
    pub ring_while_threads_run: bool,
    /// 真なら、作ったスレッドが走る間の期限つきの待ちは、時計をその長さだけ進めてすぐ戻る。`quiesce` が `Op::Job` を
    /// 待つ上限を、門で止めた仕事と並べて過ぎさせるためにだけ立てる。テストは `quiesce` が戻るまで門を開けないので、
    /// その間に起きるのは時計が進むことだけで、合否はスケジュールに依らない
    pub advance_while_threads_run: bool,
}

impl Fake {
    pub(super) fn new() -> Self {
        Fake {
            now: Duration::ZERO,
            bell: Arc::default(),
            finished: Arc::default(),
            spawned: Cell::new(0),
            starts: HashMap::new(),
            cancels: VecDeque::new(),
            events: Vec::new(),
            wait_error: None,
            spawn_error: false,
            listen_port: 4000,
            next_sock: 0,
            sent: Vec::new(),
            calls: Vec::new(),
            closed: Arc::default(),
            cancelled_keys: Arc::default(),
            file: Arc::default(),
            file_gate: Mutex::new(None),
            ring_while_threads_run: false,
            advance_while_threads_run: false,
        }
    }

    /// `key` の台本の後ろに積む。
    pub(super) fn script(&mut self, key: OpKey, replies: impl IntoIterator<Item = Reply>) {
        self.starts.entry(key).or_default().extend(replies);
    }

    fn sock(&mut self) -> FakeSock {
        let sock = FakeSock(self.next_sock);
        self.next_sock += 1;
        sock
    }
}

/// OSのパイプ。同じバイナリのテストは子を起こすので、`SPAWN_LOCK`の中で作る。Appleのstdは`pipe`の後で
/// close-on-execを立てるので、その間に起動した子が端を受け継ぐと、閉じたはずの端が開いたまま見えるためである
/// (docs/spec/object-model.mdの「子のプロセス」)。閉じたかを確かめる`Probe::closed`の書きも`SPAWN_LOCK`の中で
/// 行い、子を起こすテストは子が終わるまで`SPAWN_LOCK`を持つ。起動した子は、受け継いだ記述子をexecが閉じるまで
/// 読む端の写しを持ち、その間の書きは端を閉じた後でも通ってしまう。Linuxの`spawn`はexecがそれを閉じる前に
/// 戻るので、戻ったところでは手放さない。
pub(super) fn os_pipe() -> (std::io::PipeReader, std::io::PipeWriter) {
    let _spawning = eml_heap::SPAWN_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    std::io::pipe().expect("a pipe")
}

/// 受けたソケットの代わりの OS の記述子と、それが閉じたかを確かめる相手の端。偽の backend は OS のソケットを
/// 作らないので、unix ではパイプの読む端を使う。Miri もパイプを扱える。
#[cfg(unix)]
pub(super) fn accepted() -> (RawSocket, Probe) {
    let (read, write) = os_pipe();
    (RawSocket::new(read.into()), Probe(write))
}

/// Windows では、ループバックの接続の受けた側を使う。
#[cfg(windows)]
pub(super) fn accepted() -> (RawSocket, Probe) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a listener");
    let near =
        std::net::TcpStream::connect(listener.local_addr().expect("a port")).expect("a connect");
    let (far, _) = listener.accept().expect("an accept");
    (RawSocket::new(far.into()), Probe(near))
}

#[cfg(unix)]
pub(super) struct Probe(std::io::PipeWriter);
#[cfg(windows)]
pub(super) struct Probe(std::net::TcpStream);

impl Probe {
    /// 相手の記述子が閉じたか。
    #[cfg(unix)]
    pub(super) fn closed(&mut self) -> bool {
        use std::io::Write;
        // 起動した子が読む端の写しを持つ間に書かないよう、`SPAWN_LOCK`の中で書く (`os_pipe`)
        let _spawning = eml_heap::SPAWN_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // 読む端が閉じたパイプへの書きは `BrokenPipe` になる。Rust のプロセスは SIGPIPE を無視する
        match self.0.write_all(b"x") {
            Ok(_) => false,
            Err(e) => {
                assert_eq!(e.kind(), io::ErrorKind::BrokenPipe, "{e}");
                true
            }
        }
    }

    /// 相手のソケットが閉じたか。閉じていれば読みは EOF で、開いていれば塞がれる。
    #[cfg(windows)]
    pub(super) fn closed(&mut self) -> bool {
        use std::io::Read;
        self.0.set_nonblocking(true).expect("a non-blocking socket");
        let mut byte = [0u8; 1];
        match self.0.read(&mut byte) {
            Ok(0) => true,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => false,
            other => panic!("{other:?}"),
        }
    }
}

fn kind_of(step: &Step<'_, FakeSock>) -> StepKind {
    match step {
        Step::Peek { .. } => StepKind::Peek,
        Step::Recv { .. } => StepKind::Recv,
        Step::Send { .. } => StepKind::Send,
        Step::Accept { .. } => StepKind::Accept,
        Step::Connect { peer, .. } => StepKind::Connect(*peer),
        Step::Wait { .. } => StepKind::Wait,
    }
}

impl Backend for Fake {
    type Sock = FakeSock;

    fn now(&self) -> Duration {
        self.now
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        Arc::clone(&self.bell) as Arc<dyn IoWaker>
    }

    fn spawn(
        &self,
        builder: thread::Builder,
        body: Box<dyn FnOnce() + Send + 'static>,
    ) -> io::Result<thread::JoinHandle<()>> {
        if self.spawn_error {
            return Err(io::Error::other("no threads"));
        }
        self.spawned.set(self.spawned.get() + 1);
        let finished = Arc::clone(&self.finished);
        builder.spawn(move || {
            body();
            finished.bump();
        })
    }

    fn listen(&mut self, addr: SocketAddr) -> io::Result<(FakeSock, u16)> {
        self.calls.push(Call::Listen(addr));
        Ok((self.sock(), self.listen_port))
    }

    fn socket(&mut self, peer: SocketAddr) -> io::Result<FakeSock> {
        self.calls.push(Call::Socket(peer));
        Ok(self.sock())
    }

    fn shutdown_write(&mut self, sock: &mut FakeSock) -> io::Result<()> {
        self.calls.push(Call::ShutdownWrite(sock.0));
        Ok(())
    }

    fn set_nodelay(&mut self, sock: &mut FakeSock, on: bool) -> io::Result<()> {
        self.calls.push(Call::SetNodelay(sock.0, on));
        Ok(())
    }

    fn close(&mut self, sock: FakeSock) {
        self.calls.push(Call::Close(sock.0));
        self.closed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(sock.0);
    }

    fn adopt(&mut self, res: RawResource) -> io::Result<FakeSock> {
        // 偽のソケットの行だけを作り、OS の資源はここで閉じる
        drop(res);
        let sock = self.sock();
        self.calls.push(Call::Adopt(sock.0));
        Ok(sock)
    }

    fn pipe(&mut self, parent_reads: bool) -> io::Result<PipePair> {
        self.calls.push(Call::Pipe(parent_reads));
        let (read, write) = os_pipe();
        let (parent, child) = if parent_reads {
            (read.into(), write.into())
        } else {
            (write.into(), read.into())
        };
        Ok(PipePair {
            parent: RawPipe::new(parent),
            child,
        })
    }

    fn file_job(&self, _sock: &FakeSock, write: bool, buf: RawBuf) -> FileJob {
        let file = Arc::clone(&self.file);
        let gate = self
            .file_gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        Box::new(move || {
            // 欄ごとに捕まえると生のポインタだけが移り、閉包が `Send` でなくなるので、`RawBuf` ごと移す
            let buf = buf;
            if let Some(gate) = gate {
                gate.recv().expect("the test opens the gate");
            }
            let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
            if write {
                let len = file.len();
                file.reserve(buf.cap());
                // SAFETY: 貸した側は完了まで `buf.ptr[0..cap]` を生かし、書き換えない (`RawBuf`)。仕事はプールの列の
                // mutex を通ってこのスレッドに来た。`file` は `reserve` で `len + cap` まで空きがあり、貸した記憶とは
                // 別の確保なので重ならない。写した後で長さを確定する
                unsafe {
                    std::ptr::copy_nonoverlapping(buf.ptr(), file.as_mut_ptr().add(len), buf.cap());
                    file.set_len(len + buf.cap());
                }
                Ok(buf.cap())
            } else {
                let n = buf.cap().min(file.len());
                // SAFETY: 貸した側は完了まで `buf.ptr[0..cap]` を生かし、一意に保つ (`RawBuf`)。写すのは cap 以下で、
                // `file` は別の確保なので重ならない。答えは受け箱の mutex を通って driver のスレッドへ戻る
                unsafe { std::ptr::copy_nonoverlapping(file.as_ptr(), buf.ptr(), n) };
                file.drain(..n);
                Ok(n)
            }
        })
    }

    fn start(&mut self, key: OpKey, step: Step<'_, FakeSock>) -> Start {
        self.calls.push(Call::Start(key, kind_of(&step)));
        let reply = self.starts.get_mut(&key).and_then(VecDeque::pop_front);
        match reply {
            None => Start::Pending(Hold::None),
            Some(Reply::Pending(hold)) => Start::Pending(hold),
            Some(Reply::Done(result)) => Start::Done(result),
            Some(Reply::Fill(bytes)) => {
                let Step::Recv { buf, .. } = step else {
                    panic!("Fill answers only a Recv");
                };
                assert!(bytes.len() <= buf.cap(), "Fill is longer than the buffer");
                // SAFETY: 貸した側は完了まで `buf.ptr[0..cap]` を生かし、一意に保つ (`RawBuf`)。写すのは cap 以下で、
                // `bytes` は別の確保なので重ならない
                unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf.ptr(), bytes.len()) };
                Start::Done(Ok(Outcome::Size(bytes.len())))
            }
            Some(Reply::Take(n)) => {
                let Step::Send { buf, .. } = step else {
                    panic!("Take answers only a Send");
                };
                assert!(n <= buf.cap(), "Take is longer than the buffer");
                let len = self.sent.len();
                self.sent.reserve(n);
                // SAFETY: 貸した側は完了まで `buf.ptr[0..cap]` を生かし、書き換えない (`RawBuf`)。`sent` は
                // `reserve` で `len + n` まで空きがあり、貸した記憶とは別の確保なので重ならない。写した後で長さを確定する
                unsafe {
                    std::ptr::copy_nonoverlapping(buf.ptr(), self.sent.as_mut_ptr().add(len), n);
                    self.sent.set_len(len + n);
                }
                Start::Done(Ok(Outcome::Size(n)))
            }
        }
    }

    fn cancel(&mut self, key: OpKey, step: Step<'_, FakeSock>) -> io::Result<Cancel> {
        self.calls.push(Call::Cancel(key, kind_of(&step)));
        self.cancelled_keys
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(key);
        self.cancels.pop_front().unwrap_or(Ok(Cancel::Done))
    }

    fn wait(&mut self, timeout: Option<Duration>, events: &mut Vec<Event>) -> io::Result<()> {
        self.calls.push(Call::Wait(timeout));
        if let Some(e) = self.wait_error.take() {
            return Err(e);
        }
        if !self.events.is_empty() {
            events.append(&mut self.events);
            return Ok(());
        }
        match timeout {
            None => self.bell.wait(),
            Some(d) => {
                // 本物のスレッドが走る間に偽の時計を進めると、合否がスケジュールに依る
                let running = self.spawned.get() - self.finished.get();
                if self.ring_while_threads_run && running > 0 && !d.is_zero() {
                    // 時計を進めず、スレッドの答えの起こしを待つ。止まらなかった起こしは 10 秒で落ちる
                    self.bell.wait();
                    return Ok(());
                }
                if self.advance_while_threads_run && running > 0 && !d.is_zero() {
                    self.now += d;
                    return Ok(());
                }
                assert!(
                    d.is_zero() || running == 0,
                    "a timed fake wait while a thread runs"
                );
                self.bell.clear();
                self.now += d;
            }
        }
        Ok(())
    }
}
