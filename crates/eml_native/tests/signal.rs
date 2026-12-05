//! `eml_vm`の`signal`のテストのうち、1つのworkerのものをネイティブのコードで書き直したもの。シグナルを届ける道
//! (docs/spec/vm.mdの「タスクとスケジュール」と「上限と割り込み」) を本物のdriverの上で流し、テストのスレッドが
//! ハンドラの代わりに`Control`を書く。テストは元と同じ名前と期待する値を持つ。VMの`Machine::close`の漏れの検査には、
//! 成功した検査モードのrunの終わりの検査が当たる。シグナルで止まるrunはその検査を通らない
//! (docs/implementation/testing.mdの「`eml_native`の検証」)。JITしたコードを
//! 動かすので、Miriでは流さない。
#![cfg(not(miri))]
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use eml_cabi::Linked;
use eml_nrt::{Finished, RunConfig, RuntimeError};
use eml_sched::config::Sched;
use eml_sched::doorbell::Doorbell;
use eml_sched::driver::{Clock, Signal, VirtualSignal};
use eml_sched::{Control, Limits};
use eml_test_support::{capture, execute_native};

use crate::common::native::run_driven;

/// 保留のシグナルは監視のスレッドが中継し、待つタスクがいなければ集める地点でrunを止める。自己パイプがないので、
/// 監視のスレッドは刻みで保留を見に行く。
#[test]
fn a_relayed_signal_without_a_waiter_stops_the_run() {
    let program = eml_test_support::lir(
        "\
import Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () = Async.sleep_ms 2000
",
    );
    let control = Arc::new(Control::new(Limits::default()));
    // `begin_run`はシグナルの語に触れないので、runの前の保留が残る
    control.defer(Control::TERMINATE);
    let config = RunConfig::default()
        .with_clock(Clock::Real)
        .with_sched(Sched::Normal)
        .with_control(Arc::clone(&control));
    // 番犬は失敗の条件にだけ使う。割り込みで止まれば、下の検査が落ちる
    let (done, finished) = mpsc::channel::<()>();
    let watchdog = {
        let control = Arc::clone(&control);
        thread::spawn(move || {
            let start = Instant::now();
            while finished.recv_timeout(Duration::from_millis(1))
                == Err(mpsc::RecvTimeoutError::Timeout)
            {
                if start.elapsed() >= Duration::from_secs(3) {
                    control.interrupt();
                    return;
                }
            }
        })
    };
    let host = capture().into_ref();
    let result = execute_native(&program, &Linked::default(), &config, host);
    drop(done);
    watchdog.join().unwrap();
    let error = result.unwrap_err();
    assert!(error.terminated(), "{error:?}");
}

/// 番犬の締め切り。失敗の条件にだけ使い、時間の上限は確かめない。
const WATCHDOG: Duration = Duration::from_secs(3);

/// `cond`が真になるまで回る。締め切りまでに真にならなければ偽を返す。
fn until(cond: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while !cond() {
        if start.elapsed() >= WATCHDOG {
            return false;
        }
        thread::sleep(Duration::from_millis(1));
    }
    true
}

/// 本物のdriverで流したrunの結果。
struct Real {
    result: Result<Finished, RuntimeError>,
    stdout: String,
    /// `run`の直前から測った時間。
    elapsed: Duration,
    /// `poke`が最後まで進んだか。
    poked: bool,
}

/// `src`を本物のdriverと新しい自己パイプで、検査モードのネイティブのコードで流す。テストのスレッドとは別のスレッドで、
/// ハンドラの代わりに`poke`が`Control`と自己パイプを書く。`poke`が偽を返すか、runが締め切りまでに終わらなければ、
/// 割り込みでrunを止める。そのときは下の検査が落ちる。
fn run_real(
    src: &str,
    sched: Sched,
    signals: Vec<VirtualSignal>,
    poke: fn(&Control, &Doorbell) -> bool,
) -> Real {
    let program = eml_test_support::lir(src);
    let control = Arc::new(Control::new(Limits::default()));
    let doorbell = Doorbell::new().unwrap();
    let host = capture();
    let out = host.output();
    let config = RunConfig::default()
        .with_debug_heap(true)
        .with_control(Arc::clone(&control))
        .with_clock(Clock::Real)
        .with_sched(sched)
        .with_doorbell(Arc::clone(&doorbell))
        .with_signals(signals);
    let (done, finished) = mpsc::channel::<()>();
    let poker = thread::spawn(move || {
        let poked = poke(&control, &doorbell);
        // 自己パイプのあるrunでは、止める語を立てた後に鳴らさないと眠るworkerに届かない
        // (docs/spec/vm.mdの「タスクとスケジュール」)
        if !poked {
            control.interrupt();
            doorbell.ring();
            return false;
        }
        let start = Instant::now();
        while finished.recv_timeout(Duration::from_millis(1))
            == Err(mpsc::RecvTimeoutError::Timeout)
        {
            if start.elapsed() >= WATCHDOG {
                control.interrupt();
                doorbell.ring();
                return true;
            }
        }
        true
    });
    let start = Instant::now();
    let result = execute_native(&program, &Linked::default(), &config, host.into_ref());
    let elapsed = start.elapsed();
    drop(done);
    let poked = poker.join().unwrap();
    Real {
        result,
        stdout: out.contents(),
        elapsed,
        poked,
    }
}

/// `TERMINATE`を待つタスクが現れたら、ハンドラと同じく保留にして自己パイプを鳴らす。
fn terminate_when_watched(control: &Control, doorbell: &Doorbell) -> bool {
    if !until(|| control.watched() & Control::TERMINATE != 0) {
        return false;
    }
    control.defer(Control::TERMINATE);
    doorbell.ring();
    true
}

/// 何もしない。
fn no_poke(_: &Control, _: &Doorbell) -> bool {
    true
}

/// 保留のシグナルは、監視のスレッドの中継を通って待つタスクに届く。本物の時計のrunでは、監視のスレッドは方針に
/// よらずrunの始めに始まる (docs/spec/vm.mdの「タスクとスケジュール」)。
#[test]
fn a_pending_signal_reaches_a_waiter_through_the_monitor() {
    let src = "\
import Async
import Signal

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () ->
    Signal.wait Signal.Terminate
    println \"got\")
  Async.await t
";
    for sched in [Sched::Sequential, Sched::Normal, Sched::Seeded(1)] {
        let run = run_real(src, sched, Vec::new(), terminate_when_watched);
        assert!(run.poked, "{sched:?}: no task waited");
        assert!(run.result.is_ok(), "{sched:?}: {:?}", run.result);
        assert_eq!(run.stdout, "got\n", "{sched:?}");
    }
}

/// シグナルを待つタスクだけが残るrunは、本物のdriverではデッドロックにならず、シグナルが来るまで眠る
/// (docs/spec/vm.mdの「時計とdriver」)。
#[test]
fn a_waiter_keeps_an_otherwise_idle_run_alive() {
    let src = "\
import Async
import Signal

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Signal.wait Signal.Terminate
  println \"got\"
";
    fn poke(control: &Control, doorbell: &Doorbell) -> bool {
        if !until(|| control.watched() & Control::TERMINATE != 0) {
            return false;
        }
        // 見張りの語は`park_signal`の中で立つので、workerが空きのループで眠るまで少し待ってから送る
        thread::sleep(Duration::from_millis(20));
        terminate_when_watched(control, doorbell)
    }
    let run = run_real(src, Sched::Sequential, Vec::new(), poke);
    assert!(run.poked, "no task waited");
    assert!(run.result.is_ok(), "{:?}", run.result);
    assert_eq!(run.stdout, "got\n");
}

/// 待つタスクのいない予定の`Terminate`は、本物のdriverでも時間の輪から満ちてrunを止める。経過時間は下限だけを
/// 確かめる (docs/spec/vm.mdの「時間の待ち」)。
#[test]
fn an_unheard_scheduled_terminate_stops_the_run() {
    let src = "\
import Async

main : Unit -> <IO, Panic, Async.Async> Unit
main () = Async.sleep_ms 2000
";
    let signals = vec![VirtualSignal {
        at_ms: 5,
        signal: Signal::Terminate,
    }];
    let run = run_real(src, Sched::Sequential, signals, no_poke);
    let error = run.result.unwrap_err();
    assert!(error.terminated(), "{error:?}");
    assert!(run.elapsed >= Duration::from_millis(5), "{:?}", run.elapsed);
}

/// `with_driver`で渡したdriverのrunは、時計の欄が`Clock::Real`でもOSのシグナルを中継しない。そのため、
/// シグナルだけを待つrunは待ち続けずにデッドロックで止まる (docs/spec/vm.mdの「時計とdriver」)。
#[test]
fn an_injected_driver_does_not_listen_for_os_signals() {
    let program = eml_test_support::lir(
        "\
import Async
import Signal

main : Unit -> <IO, Panic, Async.Async> Unit
main () = Signal.wait Signal.Terminate
",
    );
    let control = Arc::new(Control::new(Limits::default()));
    let config = RunConfig::default()
        .with_debug_heap(true)
        .with_control(Arc::clone(&control))
        .with_clock(Clock::Real);
    // 番犬は失敗の条件にだけ使う。回り続ければ割り込みで止まり、下の検査が落ちる
    let (done, finished) = mpsc::channel::<()>();
    let watchdog = thread::spawn(move || {
        let start = Instant::now();
        while finished.recv_timeout(Duration::from_millis(1))
            == Err(mpsc::RecvTimeoutError::Timeout)
        {
            if start.elapsed() >= WATCHDOG {
                control.interrupt();
                return;
            }
        }
    });
    // SAFETY: R-3: `TestDriver`は読みに書いたバイト数だけを報告し、鍵ごとに完了を高々1つ返し、完了の後に貸された
    // 記憶に書かない
    let result = unsafe {
        run_driven(&program, &config, capture().into_ref(), || {
            Box::new(eml_io::TestDriver::new(None))
        })
    };
    drop(done);
    watchdog.join().unwrap();
    let error = result.unwrap_err();
    assert!(matches!(error, RuntimeError::Deadlock), "{error:?}");
}
