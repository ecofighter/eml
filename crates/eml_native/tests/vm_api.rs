//! `eml_vm`の`api`のテストのうちプログラムを流すものを、ネイティブのコードで流す。`exit`が書く終わりの欄と、眠る間の
//! 割り込みで止まるrunである。テストは元と同じ名前と期待する値を持ち、補助は`common::vm_names`の同じ名前のものである
//! (docs/implementation/testing.mdの「`eml_native` の検証」)。VMの`eml_vm::execute`には、同じ引数を取る
//! `execute_native`が当たる。JITしたコードを動かすので、Miriでは流さない。
#![cfg(not(miri))]
use std::sync::Arc;

use eml_cabi::Linked;
use eml_nrt::RunConfig;
use eml_sched::config::Sched;
use eml_sched::driver::Clock;
use eml_sched::{Control, Limits};
use eml_test_support::{capture, execute_native};

use crate::common::vm_names::trusted;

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
/// (docs/spec/vm.mdの「時計と driver」)。2秒は止まりの見張りで、本物の眠り (100秒) よりずっと短い。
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
    assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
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
    // 3秒は見つからなかったときの番犬で、そのときも割り込んでrunを終わらせてから落ちる
    let start = Instant::now();
    let found = loop {
        if has_monitor() {
            break true;
        }
        if start.elapsed() >= Duration::from_secs(3) {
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
