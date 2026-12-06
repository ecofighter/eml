//! `eml_vm`の`seat`のテストのうち、ネイティブの形を持つものを、元と同じ名前、プログラム、期待する値でネイティブの
//! コードで流す (docs/implementation/testing.mdの「`eml_native` の検証」)。`NativeMachine::new`のマシンは分かれた席で
//! 流れ、`main`はrunが作るworker 0で動く (docs/spec/native.mdの「メインのworker」)。どのテストも本体を
//! `on_native_caller`のスレッドで動かす。JITしたコードを動かすので、Miriでは流さない。
#![cfg(not(miri))]

use std::sync::Arc;

use eml_native::NativeMachine;
use eml_nrt::RunConfig;
use eml_sched::driver::Clock;
use eml_sched::{Control, Limits};
use eml_test_support::{RecordingHost, capture, link, native_options, on_native_caller};

const HELLO: &str = "\
main : Unit -> <IO, Panic> Unit
main () = println \"main\"
";

fn control() -> Arc<Control> {
    Arc::new(Control::new(Limits::default()))
}

/// `Async.sleep_ms 10`の後に書くプログラム。
const SLEEP: &str = "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.sleep_ms 10
  println \"slept\"
";

/// 分かれた`Machine`は続けてrunできる。どちらのrunもworker 0を作り直し、driverをそのスレッドで作って落とす。
/// 本物の時計では両方のrunが終わることを確かめる。VMの同じ名前のテストは、2つ目のマシンで時間の基準がrunをまたいで
/// 続くことも見るが、ネイティブのrunは仮想の時計をrunごとに0から始めるので、その半分は書き直さない。ネイティブの規則は
/// `each_run_of_a_machine_starts_its_virtual_clock_at_zero`が確かめる (docs/spec/scheduler.mdの「時計」)。
#[test]
fn a_separate_machine_runs_twice() {
    on_native_caller(|| {
        let program = eml_test_support::lir(SLEEP);
        let host = capture();
        let out = host.output();
        let config = RunConfig::default()
            .with_control(control())
            .with_clock(Clock::Real);
        let mut machine = NativeMachine::new(&config, host.into_ref());
        let entry = machine.load(&program, &link(&program)).unwrap();
        for _ in 0..2 {
            machine
                .run(entry, native_options())
                .unwrap_or_else(|error| panic!("{error}"));
        }
        machine.close();
        assert_eq!(out.contents(), "slept\nslept\n");
    })
}

/// `NativeMachine`のrunはどれも自分の時間の基準を持つ。仮想の時計はrunごとに0から始まり、予定のシグナルの期限もその
/// runの始まりから数える。だから期限15の割り込みは、どちらのrunの`sleep_ms 10`にも届かず、2つのrunはどちらも終わる
/// (docs/spec/scheduler.mdの「時計」)。
#[test]
fn each_run_of_a_machine_starts_its_virtual_clock_at_zero() {
    on_native_caller(|| {
        let program = eml_test_support::lir(SLEEP);
        let host = capture();
        let out = host.output();
        let config = RunConfig::default()
            .with_control(control())
            .with_signals(vec![eml_sched::driver::VirtualSignal {
                at_ms: 15,
                signal: eml_sched::driver::Signal::Interrupt,
            }]);
        let mut machine = NativeMachine::new(&config, host.into_ref());
        let entry = machine.load(&program, &link(&program)).unwrap();
        for _ in 0..2 {
            machine
                .run(entry, native_options())
                .unwrap_or_else(|error| panic!("{error}"));
        }
        machine.close();
        assert_eq!(out.contents(), "slept\nslept\n");
    })
}

/// `execute`の`main`は、呼んだスレッドでなく、runが作るworker 0のスレッドで動く。
#[test]
fn worker_0_is_a_spawned_thread_in_a_separate_run() {
    on_native_caller(|| {
        let (host, _) = RecordingHost::new(None);
        let program = eml_test_support::lir(HELLO);
        eml_native::execute(
            &program,
            &link(&program),
            &RunConfig::default(),
            host.host_ref(),
            native_options(),
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let lines = host.lines();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].0, "main");
        assert_ne!(lines[0].1, std::thread::current().id());
    })
}
