//! 時計の選び方 `Clock` と、時刻のミリ秒への丸め (docs/spec/io.md の「時計と driver」)。driver そのものは `eml_io` にある。

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use std::thread::{Builder, Scope, ScopedJoinHandle};

use eml_io::{RealDriver, TestDriver};
use eml_rt::{Control, IoDriver};

use crate::error::RunFault;
use crate::park::PollSource;

/// 静止が `Op::Job` の仕事を待つ予算の既定の値。run のすべての静止が分け合い、過ぎたら残る仕事を見捨てる
/// (docs/spec/io.md の「時計と driver」)。
pub const JOB_QUIESCE_LIMIT: Duration = Duration::from_secs(1);

/// タイマーが使う時計の選び方。`RunConfig::with_clock` と `Machine::with_clock` で選ぶ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Clock {
    /// 単調な本物の時計で眠る本物の driver。
    Real,
    /// すべてのタスクが待つときにだけ進むテストの driver。
    #[default]
    Virtual,
}

impl Clock {
    /// この時計で始める run の時間の基準。本物の時計は今から数え、仮想の時計は 0 から数える。`Machine` が driver を
    /// 作るときに1回だけ作り、その driver と同じ基準で run が時刻を読む (docs/spec/io.md の「時計と driver」)。
    pub fn start(self) -> RunClock {
        match self {
            Clock::Real => RunClock::Real {
                epoch: Instant::now(),
            },
            Clock::Virtual => RunClock::Virtual(Arc::new(AtomicU64::new(0))),
        }
    }
}

/// 作ったdriverと、それが待つOSの源。
pub type MadeDriver = (Box<dyn IoDriver>, Option<PollSource>);

/// run の時間の基準。run の driver はどれもこの基準で作り、VM はここからだけ時刻を読む
/// (docs/spec/io.md の「時計と driver」)。
#[derive(Debug, Clone)]
pub enum RunClock {
    /// `epoch` から数える本物の時計。
    Real { epoch: Instant },
    /// run の driver が共有する仮想の時計。ミリ秒の整数である。
    Virtual(Arc<AtomicU64>),
    /// `Machine::with_driver` で渡した driver の時計。基準を知らないので、時刻は driver に聞く。
    Injected,
}

impl RunClock {
    /// この基準のdriverの出どころ。runのどのworkerの`Scheduler`もここから読むので、出どころとそれで決まるTLSの根は
    /// どのworkerでも同じである (docs/spec/io.mdの「時計と driver」)。
    pub fn kind(&self) -> DriverKind {
        match self {
            RunClock::Real { .. } => DriverKind::Real,
            RunClock::Virtual(_) => DriverKind::Virtual,
            RunClock::Injected => DriverKind::Injected,
        }
    }

    /// この基準の新しいdriverと、それが待つOSの源。`seed`は`Sched::seed`で、テストのdriverが決着の組を混ぜるのに
    /// 使う。driverは作ったスレッドの上でだけ使うので、runを行うスレッドで作る。渡されたdriverの基準`Injected`からは
    /// 作れない。源を持つのはunixの本物のdriverだけである (docs/spec/scheduler.mdの「メインのworkerの待ち」)。
    pub fn driver(&self, seed: Option<u64>) -> io::Result<MadeDriver> {
        Ok(match self {
            RunClock::Real { epoch } => {
                let driver = RealDriver::new_at(*epoch)?;
                #[cfg(unix)]
                let poll = Some(PollSource::Fd(driver.poll_fd()));
                #[cfg(not(unix))]
                let poll = None;
                (Box::new(driver), poll)
            }
            RunClock::Virtual(clock) => (
                Box::new(TestDriver::new_shared(seed, Arc::clone(clock))),
                None,
            ),
            RunClock::Injected => unreachable!("an injected driver is not made from a clock"),
        })
    }

    /// 基準が示す今の時刻。`Injected` だけは `driver` に聞く。
    pub fn now(&self, driver: Option<&dyn IoDriver>) -> Result<Duration, RunFault> {
        match self {
            RunClock::Real { epoch } => Ok(epoch.elapsed()),
            RunClock::Virtual(clock) => Ok(Duration::from_millis(clock.load(Ordering::SeqCst))),
            RunClock::Injected => driver.map(|d| d.now()).ok_or(NO_DRIVER),
        }
    }
}

/// runが使うdriverの出どころ。OSのシグナルを中継するか、空きの待ちに上限を掛けるか、TLSの接続が信頼する根を
/// 決める (docs/spec/io.mdの「時計と driver」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverKind {
    /// `Machine` が `Clock::Real` から作った本物の driver。
    Real,
    /// `Machine` が `Clock::Virtual` から作ったテストの driver。空きのループで時計を進める。
    Virtual,
    /// `Machine::with_driver` で渡した driver。眠る driver として扱い、OS のシグナルは中継しない。
    Injected,
}

/// 予定できるシグナルの種類。`Std.Signal.Signal` に対応する。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Interrupt,
    Terminate,
}

impl Signal {
    /// 止める語と同じ `Control` のビット。
    pub fn bit(self) -> u32 {
        match self {
            Signal::Interrupt => Control::INTERRUPT,
            Signal::Terminate => Control::TERMINATE,
        }
    }
}

/// 仮想のシグナルの予定の1項。`at_ms` は run の時間の基準の始まりからのミリ秒で、run の時計で数える。テストの
/// ハーネスが `RunConfig::with_signals` と `Machine::with_signals` で渡す (docs/spec/tasks.md の「時間の待ち」)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualSignal {
    pub at_ms: u64,
    pub signal: Signal,
}

/// 満期の判定で読む今の時刻。切り捨てるので、期限より早くは満ちない (docs/spec/io.md の「時計と driver」)。
pub fn floor_ms(d: Duration) -> u64 {
    d.as_millis() as u64
}

/// 登録で読む今の時刻。切り上げるので、本物の時計で期限が `ms` より早く来ない (docs/spec/io.md の「時計と driver」)。
pub fn ceil_ms(d: Duration) -> u64 {
    d.as_millis() as u64 + u64::from(!d.subsec_nanos().is_multiple_of(1_000_000))
}

/// `body`が動く前にSIGINTとSIGTERMを塞いだrunのスレッドを始める。2つのシグナルが呼ぶスレッドに届くようにするためである
/// (docs/spec/scheduler.mdの「runの手順」)。
pub(crate) fn spawn_masked<'scope, 'env, F, T>(
    scope: &'scope Scope<'scope, 'env>,
    builder: Builder,
    body: F,
) -> io::Result<ScopedJoinHandle<'scope, T>>
where
    F: FnOnce() -> T + Send + 'scope,
    T: Send + 'scope,
{
    eml_io::spawn_scoped_masked(scope, builder, body)
}

/// runのスレッドを始めるscopeと、それが始めたスレッド。大きさを指定したスタックは、Linuxではコミットに数えない予約
/// になる (docs/spec/scheduler.mdの「runの手順」)。
pub(crate) use eml_io::{Thread, Threads, thread_scope};

/// 分かれた席のrunで、呼ぶスレッドがSIGINTとSIGTERMを塞ぐguard。落とすと、スレッドは前の塞ぎに戻る。
pub(crate) type MaskGuard = eml_io::Masked;

/// 分かれた席のrunで、worker 0のスレッドが始まった後に、呼ぶスレッドでSIGINTとSIGTERMを塞ぐ。そのため2つのシグナルは
/// worker 0に届く (docs/spec/scheduler.mdの「runの手順」)。
pub(crate) fn mask_calling_thread() -> MaskGuard {
    eml_io::Masked::new()
}

/// driver を持たない worker が driver に触れようとした。
pub const NO_DRIVER: RunFault = RunFault::Internal("a worker without a driver");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_reads_whole_milliseconds() {
        assert_eq!(ceil_ms(Duration::from_micros(900)), 1);
        assert_eq!(floor_ms(Duration::from_micros(900)), 0);
        assert_eq!(ceil_ms(Duration::from_millis(7)), 7);
    }
}
