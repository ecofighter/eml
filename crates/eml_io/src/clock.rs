//! runの時間の基準と、そのdriverを作るもの (docs/spec/io.mdの「時計とdriver」)。
//!
//! `Timebase`は封じてあり、実装するのはこのファイルの2つの非公開の型だけである。`Clock`の欄も非公開なので、`eml_io`の
//! 外の安全なコードは、`eml_io`が作っていないdriverを`Timebase`の形で実行系に渡せず、テストのdriverを本物と偽れない
//! (docs/spec/lir.mdのR-3)。

use std::fmt;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use eml_heap::IoDriver;

use crate::real::RealDriver;
use crate::test::TestDriver;

mod sealed {
    /// `Timebase`を`eml_io`の外で実装させないための印。モジュールが非公開なので、外からは名指せない。
    pub trait Sealed {}
}

/// 1つのrunかセッションの時間の基準で、そのdriverを作るもの。`Clock::start`だけが作る。
pub trait Timebase: sealed::Sealed + Send + Sync + fmt::Debug {
    /// この基準が作るdriverがテストのdriverか。runの種類を決めるのはこの答えだけである。
    fn is_virtual(&self) -> bool;
    /// 基準の始まりからの今の時刻。
    fn now(&self) -> Duration;
    /// この基準で数える新しいdriver。`seed`はテストのdriverが決着の組を混ぜるのに使う。driverは作ったスレッドの上で
    /// だけ使う。
    fn driver(&self, seed: Option<u64>) -> io::Result<Made>;
}

/// `Timebase::driver`が作ったdriverと、それが待つOSの源。源を持つのはunixの本物のdriverだけである。
pub struct Made {
    pub driver: Box<dyn IoDriver>,
    #[cfg(unix)]
    pub poll: Option<std::os::fd::RawFd>,
}

/// runが作るdriverの選び方。欄は非公開で、作るのは`Clock::real`と`Clock::virtual_time`だけである。
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    virtual_time: bool,
    start: fn() -> Arc<dyn Timebase>,
}

impl Clock {
    /// 単調な本物の時計で眠る本物のdriver。
    pub fn real() -> Clock {
        Clock {
            virtual_time: false,
            start: || {
                Arc::new(Real {
                    epoch: Instant::now(),
                })
            },
        }
    }

    /// すべてのタスクが待つときにだけ進むテストのdriver。
    pub fn virtual_time() -> Clock {
        Clock {
            virtual_time: true,
            start: || {
                Arc::new(Virtual {
                    now_ms: Arc::new(AtomicU64::new(0)),
                })
            },
        }
    }

    /// 仮想の時計か。基準を始める前に答えるためにある。`self.start().is_virtual()`と等しい。
    pub fn is_virtual(self) -> bool {
        self.virtual_time
    }

    /// 新しい時間の基準。本物の時計は今から数え、仮想の時計は0から数える。
    pub fn start(self) -> Arc<dyn Timebase> {
        (self.start)()
    }
}

/// 本物の時計の基準。runのどのdriverも同じ`epoch`から数える。
#[derive(Debug)]
struct Real {
    epoch: Instant,
}

impl sealed::Sealed for Real {}

impl Timebase for Real {
    fn is_virtual(&self) -> bool {
        false
    }

    fn now(&self) -> Duration {
        self.epoch.elapsed()
    }

    fn driver(&self, _seed: Option<u64>) -> io::Result<Made> {
        let driver = RealDriver::new_at(self.epoch)?;
        Ok(Made {
            #[cfg(unix)]
            poll: Some(driver.poll_fd()),
            driver: Box::new(driver),
        })
    }
}

/// 仮想の時計の基準。runのテストのdriverは、ミリ秒の整数`now_ms`を分け合う。
#[derive(Debug)]
struct Virtual {
    now_ms: Arc<AtomicU64>,
}

impl sealed::Sealed for Virtual {}

impl Timebase for Virtual {
    fn is_virtual(&self) -> bool {
        true
    }

    fn now(&self) -> Duration {
        Duration::from_millis(self.now_ms.load(Ordering::SeqCst))
    }

    fn driver(&self, seed: Option<u64>) -> io::Result<Made> {
        Ok(Made {
            driver: Box::new(TestDriver::new_shared(seed, Arc::clone(&self.now_ms))),
            #[cfg(unix)]
            poll: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 時計の旗と、それが始めた基準は、同じ種類を答える。基準が作るdriverもその種類で、仮想の基準は0から数える。
    #[test]
    fn a_clock_and_its_base_agree_on_the_kind() {
        for clock in [Clock::real(), Clock::virtual_time()] {
            let base = clock.start();
            assert_eq!(clock.is_virtual(), base.is_virtual());
            let made = base.driver(None).unwrap();
            #[cfg(unix)]
            assert_eq!(made.poll.is_some(), !base.is_virtual());
            drop(made);
        }
        assert!(!Clock::real().is_virtual());
        assert!(Clock::virtual_time().is_virtual());
        assert_eq!(Clock::virtual_time().start().now(), Duration::ZERO);
    }
}
