//! 本物の driver。OS を呼ばない核を、OS ごとの backend (Linux は epoll、Apple は kqueue、Windows は IOCP) の上で
//! 動かす (docs/spec/io.md の「時計と driver」、docs/implementation/architecture.md の「`eml_io` の内部」)。
//!
//! 貸された記憶の番地を読むのは backend の OS を呼ぶ関数だけで、driver は slice を作らない。

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use eml_heap::{
    Completion, HandleBin, IoDriver, IoHandle, IoWaker, Op, OpKey, PipePair, RawResource, Submit,
};

use crate::driver::Driver;
use crate::sys;

pub struct RealDriver(Driver<sys::Os>);

impl RealDriver {
    pub fn new() -> io::Result<RealDriver> {
        RealDriver::new_at(sys::now())
    }

    /// 時計が `epoch` から数える driver。1つの run の driver は同じ `epoch` で作り、どの driver も同じ時刻を読む
    /// (docs/spec/io.md の「時計と driver」)。
    pub fn new_at(epoch: sys::Epoch) -> io::Result<RealDriver> {
        RealDriver::with_lookup_at(epoch, sys::lookup)
    }

    /// 名前の解決に OS の解決器の代わりに `lookup` を使う driver。テストが解決を止めたり番地を選んだりするのに使う。
    pub fn with_lookup(
        lookup: fn(&str, u16) -> io::Result<Vec<SocketAddr>>,
    ) -> io::Result<RealDriver> {
        RealDriver::with_lookup_at(sys::now(), lookup)
    }

    fn with_lookup_at(
        epoch: sys::Epoch,
        lookup: fn(&str, u16) -> io::Result<Vec<SocketAddr>>,
    ) -> io::Result<RealDriver> {
        Ok(RealDriver(Driver::new(sys::Os::new(epoch)?, lookup)))
    }

    /// OSのpoller (epollかkqueue) のfd。`wait`が取る完了か起こしが残っている間は読めるので、driverの外の待ちは
    /// このfdを自分の源の1つとして待ち、それから期限が今以前の`wait`を呼べる。driverが生きている間だけ使える
    /// (docs/spec/io.mdの「時計と driver」)。
    #[cfg(unix)]
    pub fn poll_fd(&self) -> std::os::fd::RawFd {
        self.0.backend().raw_fd()
    }
}

impl IoDriver for RealDriver {
    fn now(&self) -> Duration {
        self.0.now()
    }

    fn wait(&mut self, deadline_ms: Option<u64>) -> io::Result<bool> {
        self.0.wait(deadline_ms)
    }

    fn submit(&mut self, key: OpKey, op: Op) -> Submit {
        self.0.submit(key, op)
    }

    fn cancel(&mut self, key: OpKey) {
        self.0.cancel(key);
    }

    fn completions(&mut self, out: &mut Vec<Completion>) {
        self.0.completions(out);
    }

    fn pending(&self) -> usize {
        self.0.pending()
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        self.0.waker()
    }

    fn bin(&self) -> Arc<HandleBin> {
        self.0.bin()
    }

    fn close(&mut self, handle: IoHandle) {
        self.0.close(handle);
    }

    fn adopt(&mut self, res: RawResource) -> io::Result<IoHandle> {
        self.0.adopt(res)
    }

    fn pipe(&mut self, parent_reads: bool) -> io::Result<PipePair> {
        self.0.pipe(parent_reads)
    }

    fn quiesce(&mut self, jobs: Duration) {
        self.0.quiesce(jobs);
    }
}
