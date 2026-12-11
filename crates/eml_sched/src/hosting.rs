//! workerが自分で持つdriver (docs/spec/scheduler.mdの「I/Oの受け持ち」)。driverは自分のworkerのスレッドで作り、使い、
//! 落とすので、ほかのスレッドへ渡らない。

use std::sync::Arc;
use std::time::Duration;

use eml_heap::{Completion, IoDriver};

use crate::cells::HostBin;
use crate::error::RunFault;
use crate::park::PollSource;
use crate::rank;
use crate::run::Run;

/// driverを持つメインのworkerの`Pending::run`が答える待ちの上限。driverがOSの源を持たないとき、自分で`run`を呼ぶ
/// `Park`が保留の操作の完了を拾うためにある (docs/spec/scheduler.mdの「メインのworkerの待ち」)。
pub(crate) const MAIN_POLL_CAP: Duration = Duration::from_millis(10);

/// workerのdriverと、それが待つOSの源。
pub(crate) struct Hosting {
    driver: Option<Box<dyn IoDriver>>,
    poll: Option<PollSource>,
    /// driverのwakerとbinを欄と登録表に置いた。
    published: bool,
    /// `cells::complete`が使い回す完了の列。
    completed: Vec<Completion>,
    /// `retire`の後である。driverはもう作らず、貸さない。
    retired: bool,
}

impl Hosting {
    /// 渡されたdriver `injected`を持つか、まだdriverを持たない。
    pub(crate) fn new(injected: Option<Box<dyn IoDriver>>) -> Hosting {
        Hosting {
            driver: injected,
            poll: None,
            published: false,
            completed: Vec::new(),
            retired: false,
        }
    }

    /// worker `k`のdriver。`make`なら、自分のhostであるworkerはまだ持たないdriverを、runの時間の基準からこのスレッドで
    /// 作る。最初に返す前に、そのwakerとbinを欄と登録表に置くので、そのworkerがdriverで待つより前に、起こしがその
    /// wakerを鳴らし、ほかのworkerが落としたハンドルがそのbinに積まれる (docs/spec/scheduler.mdの「I/Oの受け持ち」)。
    pub(crate) fn driver(
        &mut self,
        run: &Run,
        k: u32,
        make: bool,
    ) -> Result<Option<&mut (dyn IoDriver + 'static)>, RunFault> {
        // 落とした後に作ったdriverは、貸す元のヒープより長く生きうるので、`make`によらず断る
        // (docs/spec/scheduler.mdの「runの終わり」)
        if self.retired {
            return Err(RunFault::Internal("the worker's driver is retired"));
        }
        if self.driver.is_none() && make && run.io_worker(k) == k && run.makes_drivers() {
            let (driver, poll) = run
                .clock()
                .driver(run.seed())
                .map_err(|e| RunFault::Driver(e.to_string()))?;
            self.driver = Some(driver);
            self.poll = poll;
        }
        let Some(driver) = self.driver.as_deref_mut() else {
            return Ok(None);
        };
        if !self.published {
            self.published = true;
            // binはhostのスレッドで作る。積むスレッドがhostかどうかを、それで見分けるためである
            let bin = Arc::new(HostBin::new(driver.bin(), run.hosts_apart()));
            run.publish(k, driver.waker(), Arc::clone(&bin));
            rank::registry(run.shared()).set_bin(k as usize, bin);
        }
        Ok(Some(driver))
    }

    /// worker `k`がhostで、driverに出してまだ結果を受け取っていない操作の数。
    pub(crate) fn hosted(&self, run: &Run, k: u32) -> usize {
        rank::registry(run.shared()).in_flight(k as usize)
    }

    /// driverに集めるものがあるか、つまり出してまだ結果を受け取っていない操作があるか。ほかのworkerがbinに落とした
    /// ハンドルは数えない。落とした側は`Run::ring_hosts`でこのworkerを起こすので、`woken`がそれを運ぶ。
    pub(crate) fn to_collect(&self, run: &Run, k: u32) -> bool {
        self.driver.is_some() && self.hosted(run, k) > 0
    }

    /// 持っているdriver。
    pub(crate) fn existing(&self) -> Option<&dyn IoDriver> {
        self.driver.as_deref().map(|driver| driver as &dyn IoDriver)
    }

    /// driverと、`cells::complete`に渡す完了の列。driverがなければ`None`である。
    pub(crate) fn completing(
        &mut self,
    ) -> Option<(&mut (dyn IoDriver + 'static), &mut Vec<Completion>)> {
        let driver = self.driver.as_deref_mut()?;
        Some((driver, &mut self.completed))
    }

    /// driverが待つOSの源。driverを作る前、仮想の時計、Windowsでは`None`である。
    pub(crate) fn poll(&self) -> Option<PollSource> {
        self.poll
    }

    /// メインのworkerの`Pending::run`が答える待ちの上限。OSの源のないdriverが保留の操作を持つときだけある。
    pub(crate) fn poll_cap(&self) -> Option<Duration> {
        match &self.driver {
            Some(driver) if self.poll.is_none() && driver.pending() > 0 => Some(MAIN_POLL_CAP),
            _ => None,
        }
    }

    /// runの終わりの静止。driverを静止させ、返した完了をhostの記録に置き (記録の欄だけで、誰も起こさない)、静止の後も
    /// 保留が残れば`run`にそれを書く (docs/spec/scheduler.mdの「runの終わり」)。
    pub(crate) fn quiesce(&mut self, run: &Run, k: u32) {
        let Some(driver) = self.driver.as_deref_mut() else {
            return;
        };
        driver.quiesce(run.job_wait(driver.now()));
        if rank::registry(run.shared()).in_flight(k as usize) > 0 {
            driver.completions(&mut self.completed);
            rank::registry(run.shared()).quiesced(k as usize, &mut self.completed);
        }
        if driver.pending() > 0 {
            run.keep(k);
        }
    }

    /// driverをこのスレッドで落とす。落とすときのpanicで残ったものは、もう落とさない。
    pub(crate) fn retire(&mut self) {
        self.retired = true;
        self.poll = None;
        drop(self.driver.take());
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use eml_heap::{Control, Limits};
    use eml_io::Clock;

    use super::Hosting;
    use crate::driver::RunClock;
    use crate::error::RunFault;
    use crate::run::Run;

    /// 落としたhostingはdriverを作らない。`retire`の後、`make`の`driver`は内部の誤りで、driverはない。
    #[test]
    fn a_retired_hosting_makes_no_driver() {
        let control = Arc::new(Control::new(Limits::default()));
        let run = Run::new(control, 1, RunClock::start(Clock::virtual_time()));
        let mut hosting = Hosting::new(None);
        assert!(hosting.driver(&run, 0, true).unwrap().is_some());
        hosting.retire();
        assert!(matches!(
            hosting.driver(&run, 0, true),
            Err(RunFault::Internal("the worker's driver is retired"))
        ));
        assert!(hosting.existing().is_none());
    }

    /// driverに保留の操作があり、OSの源がなければ、メインのworkerの`Pending::run`の待ちは10 msまでである。保留が
    /// ないか源があれば切らない (docs/spec/scheduler.mdの「メインのworkerの待ち」)。
    #[test]
    fn the_main_workers_wait_is_capped_only_without_an_os_source() {
        use eml_heap::{Done, Op, Submit};

        use super::MAIN_POLL_CAP;

        assert_eq!(MAIN_POLL_CAP, std::time::Duration::from_millis(10));
        let (driver, poll) = RunClock::start(Clock::virtual_time()).driver(None).unwrap();
        assert!(poll.is_none());
        let mut hosting = Hosting::new(Some(driver));
        assert_eq!(hosting.poll_cap(), None);
        let driver = hosting.driver.as_deref_mut().unwrap();
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], 0));
        let Submit::Done(Ok(Done::Listener { handle, .. })) = driver.submit(1, Op::Listen { addr })
        else {
            panic!("the virtual listen ends at submit");
        };
        assert!(matches!(
            driver.submit(2, Op::Accept { listener: handle }),
            Submit::Pending
        ));
        assert_eq!(hosting.poll_cap(), Some(MAIN_POLL_CAP));
        #[cfg(unix)]
        {
            hosting.poll = Some(crate::park::PollSource::Fd(0));
            assert_eq!(hosting.poll_cap(), None);
        }
    }
}
