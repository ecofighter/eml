//! シグナルを届ける道 (docs/spec/vm.md の「タスクとスケジュール」とdocs/spec/scheduler.md の「上限と割り込み」)。本物の driver の上で流し、
//! テストのスレッドがハンドラの代わりに `Control` を書く。

use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use eml_rt::Checked;
use eml_sched::config::Sched;
use eml_sched::doorbell::Doorbell;
use eml_sched::driver::{Clock, Signal, VirtualSignal};
use eml_sched::error::RunFault;
use eml_sched::{Control, Limits, Stop};
use eml_vm::{Machine, RunConfig};

/// 保留のシグナルは監視のスレッドが中継し、待つタスクがいなければ集める地点で run を止める。自己パイプがないので、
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
    // `begin_run` はシグナルの語に触れないので、run の前の保留が残る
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
    let (host, _) = eml_vm::capture_host(Default::default());
    let result = eml_vm::execute(&program, &eml_vm::Linked::default(), &config, host);
    drop(done);
    watchdog.join().unwrap();
    let error = result.unwrap_err();
    assert!(error.terminated(), "{error:?}");
}

/// 番犬の締め切り。失敗の条件にだけ使い、時間の上限は確かめない。
const WATCHDOG: Duration = Duration::from_secs(3);

/// `cond` が真になるまで回る。締め切りまでに真にならなければ偽を返す。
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

/// 本物の driver で流した run の結果。
struct Real {
    result: Result<eml_vm::Finished, eml_vm::RuntimeError>,
    stdout: String,
    /// `run` の直前から測った時間。
    elapsed: Duration,
    /// `poke` が最後まで進んだか。
    poked: bool,
    closed: Result<(), eml_vm::RuntimeError>,
}

/// `src` を本物の driver と新しい自己パイプの新しい `Machine` で流す。テストのスレッドとは別のスレッドで、ハンドラの代わりに
/// `poke` が `Control` と自己パイプを書く。`poke` が偽を返すか、run が締め切りまでに終わらなければ、割り込みで run を
/// 止める。そのときは下の検査が落ちる。
fn run_real(
    src: &str,
    sched: Sched,
    signals: Vec<VirtualSignal>,
    poke: fn(&Control, &Doorbell) -> bool,
) -> Real {
    run_real_on(1, src, sched, signals, poke)
}

/// `run_real` を、worker を `workers` 個まで持てる `Control` で流す。
fn run_real_on(
    workers: usize,
    src: &str,
    sched: Sched,
    signals: Vec<VirtualSignal>,
    poke: fn(&Control, &Doorbell) -> bool,
) -> Real {
    let limits = Limits {
        workers,
        ..Limits::default()
    };
    run_real_with(limits, src, sched, signals, poke)
}

/// `run_real` を、`limits` の `Control` で流す。
fn run_real_with(
    limits: Limits,
    src: &str,
    sched: Sched,
    signals: Vec<VirtualSignal>,
    poke: fn(&Control, &Doorbell) -> bool,
) -> Real {
    let program = eml_test_support::lir(src);
    let control = Arc::new(Control::new(limits));
    let doorbell = Doorbell::new().unwrap();
    let (host, out) = eml_vm::capture_host(Default::default());
    let mut machine = Machine::<Checked>::new(Arc::clone(&control), host)
        .with_clock(Clock::Real)
        .with_sched(sched)
        .with_doorbell(Arc::clone(&doorbell))
        .with_signals(signals);
    let loaded = machine.load(&program, &eml_vm::Linked::default()).unwrap();
    let (done, finished) = mpsc::channel::<()>();
    let poker = thread::spawn(move || {
        let poked = poke(&control, &doorbell);
        // 自己パイプのある run では、止める語を立てた後に鳴らさないと眠る worker に届かない
        // (docs/spec/vm.md の「タスクとスケジュール」)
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
    let result = machine.run(loaded);
    let elapsed = start.elapsed();
    drop(done);
    let poked = poker.join().unwrap();
    let closed = machine.close();
    Real {
        result,
        stdout: out.contents(),
        elapsed,
        poked,
        closed,
    }
}

/// `TERMINATE` を待つタスクが現れたら、ハンドラと同じく保留にして自己パイプを鳴らす。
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
        assert!(run.closed.is_ok(), "{sched:?}: {:?}", run.closed);
    }
}

/// シグナルを待つタスクだけが残る run は、本物の driver ではデッドロックにならず、シグナルが来るまで眠る
/// (docs/spec/io.md の「時計と driver」)。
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
        // 見張りの語は `park_signal` の中で立つので、worker が空きのループで眠るまで少し待ってから送る
        thread::sleep(Duration::from_millis(20));
        terminate_when_watched(control, doorbell)
    }
    let run = run_real(src, Sched::Sequential, Vec::new(), poke);
    assert!(run.poked, "no task waited");
    assert!(run.result.is_ok(), "{:?}", run.result);
    assert_eq!(run.stdout, "got\n");
    assert!(run.closed.is_ok(), "{:?}", run.closed);
}

/// 待つタスクのいない予定の`Terminate`は、本物のdriverでも時間の輪から満ちてrunを止める。経過時間は下限だけを
/// 確かめる (docs/spec/tasks.mdの「時間の待ち」)。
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

/// yieldせずに回るworkerも、`NOTICE`で次の安全点にシグナルを集めて届ける。届けた後は待つタスクが
/// いないので、次のシグナルはハンドラが止める語に立て、runが止まる (docs/spec/scheduler.mdの「上限と割り込み」)。
#[test]
fn a_busy_worker_collects_a_signal_and_a_second_one_stops_it() {
    let src = "\
import Async
import Signal

spin : Int -> <Panic> Unit
spin n = spin (n + 1)

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.spawn (fn () ->
    Signal.wait Signal.Terminate
    println \"got\")
  Async.yield_now ()
  spin 0
";
    fn poke(control: &Control, doorbell: &Doorbell) -> bool {
        if !terminate_when_watched(control, doorbell) {
            return false;
        }
        // main が忙しい間に、集める地点が届けて待ち手の列を空にした
        if !until(|| control.watched() == 0) {
            return false;
        }
        // 見張りの語が空のときのハンドラと同じである
        control.terminate();
        true
    }
    let run = run_real(src, Sched::Sequential, Vec::new(), poke);
    assert!(run.poked, "the signal was not collected");
    let error = run.result.unwrap_err();
    assert!(error.terminated(), "{error:?}");
}

/// `with_driver` で渡した driver の run は、時計の欄が `Clock::Real` でも OS のシグナルを中継しない。そのため、
/// シグナルだけを待つ run は待ち続けずにデッドロックで止まる (docs/spec/io.md の「時計と driver」)。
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
    let (host, _) = eml_vm::capture_host(Default::default());
    // SAFETY: R-3: `TestDriver`は読みに書いたバイト数だけを報告し、鍵ごとに完了を高々1つ返し、
    // 完了の後に貸された記憶に書かない
    let mut machine = unsafe {
        Machine::<Checked>::new(Arc::clone(&control), host)
            .with_clock(Clock::Real)
            .with_driver(Box::new(eml_io::TestDriver::new(None)))
    };
    let loaded = machine.load(&program, &eml_vm::Linked::default()).unwrap();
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
    let result = machine.run(loaded);
    drop(done);
    watchdog.join().unwrap();
    let error = result.unwrap_err();
    assert!(matches!(error, eml_vm::RuntimeError::Deadlock), "{error:?}");
}

/// worker が2つの run でも、保留のシグナルは待つタスクに届く。先に `par` で worker を作り、右の子は worker 1 で動く。
/// 待つタスクは、置く最初のタスクなので worker 1 に置く。
#[test]
fn a_pending_signal_reaches_a_waiter_on_two_workers() {
    let src = "\
import Async
import Signal
import Std.Par

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let (a, b) = Par.par (fn () -> 1) (fn () -> 2)
  Async.scope (fn _ ->
    let t = Async.start (fn () ->
      Signal.wait Signal.Terminate
      println (show (a + b)))
    Async.await t)
";
    for sched in [Sched::Sequential, Sched::Normal, Sched::Seeded(1)] {
        let run = run_real_on(2, src, sched, Vec::new(), terminate_when_watched);
        assert!(run.poked, "{sched:?}: no task waited");
        assert!(run.result.is_ok(), "{sched:?}: {:?}", run.result);
        assert_eq!(run.stdout, "3\n", "{sched:?}");
        assert!(run.closed.is_ok(), "{sched:?}: {:?}", run.closed);
    }
}

/// runの始めに作ったworkerでも、保留のシグナルはworker 1に置いた待つタスクに届く。集めたworkerがmailの
/// シグナルを届け、待ち手の持ち主のworker 1が再開する (docs/spec/scheduler.mdの「上限と割り込み」)。
#[test]
fn a_pending_signal_reaches_a_waiter_on_worker_1() {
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
        let run = run_real_on(2, src, sched, Vec::new(), terminate_when_watched);
        assert!(run.poked, "{sched:?}: no task waited");
        let finished = run
            .result
            .unwrap_or_else(|error| panic!("{sched:?}: {error:?}"));
        assert_eq!(
            (finished.workers, finished.placed_tasks),
            (1, 1),
            "{sched:?}"
        );
        assert_eq!(run.stdout, "got\n", "{sched:?}");
        assert!(run.closed.is_ok(), "{sched:?}: {:?}", run.closed);
    }
}

/// worker が2つの run で、届けた後の2つ目の `Terminate` が run を止める。`a_busy_worker_collects_a_signal_and_a_second_one_stops_it`
/// の前に `par` を置いて worker を作る。
#[test]
fn a_second_terminate_stops_a_run_on_two_workers() {
    let src = "\
import Async
import Signal
import Std.Par

spin : Int -> <Panic> Unit
spin n = spin (n + 1)

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let (a, b) = Par.par (fn () -> 1) (fn () -> 2)
  Async.scope (fn _ ->
    Async.spawn (fn () ->
      Signal.wait Signal.Terminate
      println (show (a + b)))
    Async.yield_now ()
    spin 0)
";
    fn poke(control: &Control, doorbell: &Doorbell) -> bool {
        if !terminate_when_watched(control, doorbell) {
            return false;
        }
        if !until(|| control.watched() == 0) {
            return false;
        }
        control.terminate();
        doorbell.ring();
        true
    }
    let run = run_real_on(2, src, Sched::Sequential, Vec::new(), poke);
    assert!(run.poked, "the signal was not collected");
    let error = run.result.unwrap_err();
    assert!(error.terminated(), "{error:?}");
}

/// worker が2つの run で、右の子が worker 1 で回り続け、worker 0 は join で眠る。割り込みは worker 1 が自分の語で
/// 読んで抜け、worker 0 も止まる。worker 0 を起こすのは、止めるビットを見た監視のスレッドか、抜ける worker 1 である。
#[test]
fn an_interrupt_stops_a_run_on_two_workers() {
    let src = "\
import Std.Par

spin : Int -> <Panic> Int
spin n = spin (n + 1)

main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> 1) (fn () -> spin 0)
  println (show (a + b))
";
    fn poke(control: &Control, doorbell: &Doorbell) -> bool {
        thread::sleep(Duration::from_millis(20));
        control.interrupt();
        doorbell.ring();
        true
    }
    let run = run_real_on(2, src, Sched::Sequential, Vec::new(), poke);
    let error = run.result.unwrap_err();
    assert!(error.interrupted(), "{error:?}");
}

/// 1つのworkerが立てたメモリの上限は、長い期限で眠るworkerにも届く。自己パイプのある監視のスレッドは鳴るまで眠るので、
/// 眠るworkerを起こすのは、立てたworkerが抜けるときの`wake_all`だけで、runは期限よりずっと前に終わる
/// (docs/spec/vm.mdの「タスクとスケジュール」)。タスクはworker 1に置き、`main`はworker 0で眠る。
#[test]
fn the_memory_limit_wakes_a_worker_sleeping_on_a_long_deadline() {
    let src = "\
import Async

build : Int -> List Int -> <Panic> List Int
build n acc = if n == 0 then acc else build (n - 1) (n :: acc)

grow : List Int -> <Panic> Int
grow acc = grow (build 1000 acc)

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.scope (fn _ ->
    Async.spawn (fn () -> println (show (grow [])))
    Async.sleep_ms 5000)
";
    for sched in [Sched::Sequential, Sched::Normal] {
        let limits = Limits {
            workers: 2,
            max_bytes: 0x10_0000,
            ..Limits::default()
        };
        let run = run_real_with(limits, src, sched, Vec::new(), no_poke);
        // 止めるビットを読んだworkerが自分の位置で誤りを作るので、関数の名前は確かめない
        let error = run.result.unwrap_err();
        assert!(
            matches!(
                error,
                eml_vm::RuntimeError::Fault {
                    fault: RunFault::Stopped(Stop::MemoryLimit),
                    ..
                }
            ),
            "{sched:?}: {error:?}"
        );
        assert!(
            run.elapsed < Duration::from_secs(1),
            "{sched:?}: {:?}",
            run.elapsed
        );
    }
}
