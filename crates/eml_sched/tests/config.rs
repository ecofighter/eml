//! runの設定`RunConfig`、方針の`Sched`、結果の`Finished`と`RunStats`、実行時エラーの`RuntimeError`の性質。どれも
//! プログラムを流さずに確かめる。

use std::sync::Arc;

use eml_heap::Fault;
use eml_io::Clock;
use eml_sched::config::{CompileMode, Finished, RunConfig, RunStats, Sched};
use eml_sched::error::{RunFault, RuntimeError};
use eml_sched::park::ParkFactory;
use eml_sched::{Control, Limits, Stop};

fn sync<T: Sync>() {}

fn send<T: Send>() {}

fn copy<T: Copy>() {}

/// runの結果は、runを流したスレッドから呼んだ側へ渡る。
#[test]
fn a_finished_moves() {
    send::<Finished>();
}

/// 方針の値はスレッドをまたいで読む。
#[test]
fn a_sched_is_shared() {
    send::<Sched>();
    sync::<Sched>();
    copy::<Sched>();
}

/// `Park`を作るものは`RunConfig`とともにスレッドをまたぐ (docs/spec/scheduler.mdの「メインのworkerの待ち」)。
#[test]
fn a_park_factory_moves() {
    send::<ParkFactory>();
    sync::<ParkFactory>();
}

#[test]
fn the_default_config_is_fast_with_a_fresh_unbounded_control() {
    let config = RunConfig::new(Clock::virtual_time());
    assert_eq!(config.mode, CompileMode::Release);
    assert_eq!(config.control.limits(), Limits::default());
    assert_eq!(config.control.stop_bits(), 0);
    assert_eq!(config.control.bytes(), 0);
    assert!(!Arc::ptr_eq(
        &config.control,
        &RunConfig::new(Clock::virtual_time()).control
    ));
}

#[test]
fn with_mode_sets_the_mode() {
    let debug = RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
    assert_eq!(debug.mode, CompileMode::Debug);
    assert_eq!(
        debug.with_mode(CompileMode::Release).mode,
        CompileMode::Release
    );
}

#[test]
fn builds_origins_follows_the_mode_and_the_request() {
    for origins in [false, true] {
        let config = RunConfig::new(Clock::virtual_time()).with_origins(origins);
        assert!(
            config
                .clone()
                .with_mode(CompileMode::Debug)
                .builds_origins()
        );
        assert_eq!(
            config.with_mode(CompileMode::Release).builds_origins(),
            origins
        );
    }
}

#[test]
fn the_default_sched_is_in_order() {
    assert_eq!(RunConfig::new(Clock::virtual_time()).sched, Sched::InOrder);
    assert_eq!(Sched::default(), Sched::InOrder);
    let config = RunConfig::new(Clock::virtual_time()).with_sched(Sched::Seeded(3));
    assert_eq!(config.sched, Sched::Seeded(3));
    assert_eq!(config.with_sched(Sched::InOrder).sched, Sched::InOrder);
}

/// 設定は`new`に渡した時計を持ち、`with_clock`で替えられる (docs/spec/io.mdの「時計とdriver」)。
#[test]
fn the_config_keeps_the_clock_it_was_given() {
    assert!(RunConfig::new(Clock::virtual_time()).clock.is_virtual());
    assert!(!RunConfig::new(Clock::real()).clock.is_virtual());
    let config = RunConfig::new(Clock::virtual_time()).with_clock(Clock::real());
    assert!(!config.clock.is_virtual());
    assert!(config.with_clock(Clock::virtual_time()).clock.is_virtual());
}

#[test]
fn with_control_replaces_the_control() {
    let limits = Limits {
        max_evv: 1000,
        ..Limits::default()
    };
    let control = Arc::new(Control::new(limits));
    let config = RunConfig::new(Clock::virtual_time()).with_control(Arc::clone(&control));
    assert!(Arc::ptr_eq(&config.control, &control));
    assert_eq!(config.control.limits(), limits);
}

/// 止める理由のビットは`Control::clear`でしか下りないので、`clone`した設定で続けて流すと前のrunの割り込みで止まる。
/// runごとに新しい設定を作るのはこのためである。
#[test]
fn a_cloned_config_shares_its_control() {
    let config = RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
    let copy = config.clone();
    assert!(Arc::ptr_eq(&config.control, &copy.control));
    assert_eq!(copy.mode, CompileMode::Debug);
    config.control.interrupt();
    assert_eq!(
        copy.control.stop_bits() & Control::INTERRUPT,
        Control::INTERRUPT
    );
}

fn fault(fault: RunFault) -> RuntimeError {
    RuntimeError::Fault {
        fault,
        function: "f".to_string(),
        at: None,
        trace: None,
    }
}

/// 割り込みだけが真になる。上限で止めたことも、終了の求めも、ほかの誤りも、リークも割り込みではない。
#[test]
fn only_an_interrupt_is_interrupted() {
    assert!(fault(RunFault::Stopped(Stop::Interrupted)).interrupted());
    assert!(fault(RunFault::Extern(Fault::Stopped(Stop::Interrupted))).interrupted());
    for stop in [Stop::DepthLimit, Stop::MemoryLimit, Stop::Terminated] {
        assert!(!fault(RunFault::Stopped(stop)).interrupted());
        assert!(!fault(RunFault::Extern(Fault::Stopped(stop))).interrupted());
    }
    assert!(
        !fault(RunFault::Extern(
            eml_heap::ArithFault::DivisionByZero.into()
        ))
        .interrupted()
    );
    assert!(!fault(RunFault::Internal("x")).interrupted());
    assert!(!RuntimeError::Leak(vec![("String".to_string(), 1)]).interrupted());
}

/// 終了の求めだけが真になる。安全点で止めたときも、ハンドルの読みの中で止めたときも真で、割り込みや上限では偽である
/// (docs/spec/scheduler.mdの「上限と割り込み」)。
#[test]
fn only_a_terminate_is_terminated() {
    assert!(fault(RunFault::Stopped(Stop::Terminated)).terminated());
    assert!(fault(RunFault::Extern(Fault::Stopped(Stop::Terminated))).terminated());
    for stop in [Stop::DepthLimit, Stop::MemoryLimit, Stop::Interrupted] {
        assert!(!fault(RunFault::Stopped(stop)).terminated());
        assert!(!fault(RunFault::Extern(Fault::Stopped(stop))).terminated());
    }
    assert!(!fault(RunFault::Internal("x")).terminated());
    assert!(!RuntimeError::Leak(vec![("String".to_string(), 1)]).terminated());
}

#[test]
fn the_stats_fields_follow_the_declaration() {
    let stats = RunStats::default();
    // Debug の `RunStats { a: 0, b: 0, ... }` から欄の名前を宣言の順に取る
    let debug = format!("{stats:?}");
    let inner = debug
        .strip_prefix("RunStats { ")
        .unwrap()
        .strip_suffix(" }")
        .unwrap();
    let declared: Vec<&str> = inner
        .split(", ")
        .map(|field| field.split(':').next().unwrap())
        .collect();
    let named: Vec<&str> = stats.fields().iter().map(|(name, _)| *name).collect();
    assert_eq!(named, declared);
}

/// 種類が2つ以上のリークは、種類ごとの数を`, `でつないで表示する。
#[test]
fn leaks_are_displayed_with_the_object_counts() {
    let leak = RuntimeError::Leak(vec![("Closure".to_string(), 2), ("String".to_string(), 1)]);
    assert_eq!(
        leak.to_string(),
        "memory leak: objects were not freed: 2 Closure, 1 String"
    );
}

// 設定の記録の欄は、プロファイル用のビルドにだけある
#[cfg(eml_prof)]
mod prof {
    use eml_io::Clock;
    use eml_sched::config::RunConfig;

    /// 既定の設定のrunは、どのworkerも登録しない (docs/spec/native.mdの「プロファイルの登録」)。
    #[test]
    fn the_default_has_no_sampler() {
        assert!(RunConfig::new(Clock::virtual_time()).prof.is_none());
    }
}
