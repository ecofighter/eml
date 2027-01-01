//! 複数のworkerのrunのテスト。workerはrunの始め、最初の項の前に作り、runの終わりにjoinする
//! (docs/spec/native.mdの「実行の始めと終わり」、「止める手順」)。スケジュールによらない事実だけを確かめる。2つと8つの
//! workerのrunの`RunStats`を1つのworkerのrunと比べるのは、`the_counts_at_two_and_eight_workers_equal_one_worker`と
//! `a_taken_childs_result_is_counted_as_at_one_worker`である。漏れは、成功した検査モードのrunの終わりの検査が確かめる
//! (docs/implementation/testing.mdの「ネイティブのコードの検証」)。`fatal::`は、子の誤りの規則
//! (docs/spec/stdlib.mdの「`std.Par`」) をネイティブのコードの値で確かめる。JITしたコードを動かすので、Miriでは流さない。
#![cfg(not(miri))]
use eml_runtime::CompileMode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use eml_cabi::Linked;
use eml_heap::{Fault, HeapError, Host, HostRef, Opened, Stream};
use eml_io::Clock;
use eml_lir::Program;
use eml_runtime::image::Options;
use eml_runtime::{Finished, RunConfig, RunFault, RuntimeError};
use eml_sched::config::Sched;
use eml_sched::{Control, Limits};
use eml_test_support::{capture, execute, on_run_thread, options};

use crate::common::c::{calls, dtors, linked};
use crate::common::native::{SHALLOW_STACK, run_shallow};

fn limits(workers: usize) -> Arc<Control> {
    Arc::new(Control::new(Limits {
        workers,
        ..Limits::default()
    }))
}

/// `par`の両方の子が値を返し、親が和を表示する。
const PAR: &str = "\
import std.Par
main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> 1) (fn () -> 2)
  println (show (a + b))
";

/// 検査モードで、workerを`workers`個まで持てるrunを1回行う。
fn run(src: &str, workers: usize) -> (String, Result<Finished, RuntimeError>) {
    run_program(&eml_test_support::lir(src), limits(workers))
}

/// 検査モードで、`control`の上限のrunを1回行う。
fn run_program(
    program: &eml_lir::Trusted,
    control: Arc<Control>,
) -> (String, Result<Finished, RuntimeError>) {
    let host = capture();
    let out = host.output();
    let config = RunConfig::new(Clock::virtual_time())
        .with_mode(CompileMode::Debug)
        .with_control(control);
    let result = execute(program, &Linked::default(), &config, host.into_ref());
    (out.contents(), result)
}

/// 止まらないrunを、別のスレッドから50 ms後に割り込んで止める。10秒は止まりの見張りで、TSanの下でJITのコンパイルを
/// 含む経過にも余裕がある。
fn interrupted(src: &str, config: impl FnOnce(RunConfig) -> RunConfig) {
    let program = eml_test_support::lir(src);
    let control = limits(2);
    let config = config(
        RunConfig::new(Clock::virtual_time())
            .with_mode(CompileMode::Debug)
            .with_control(Arc::clone(&control)),
    );
    let interrupter = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        control.interrupt();
    });
    let host = capture();
    let start = Instant::now();
    let result = execute(&program, &Linked::default(), &config, host.into_ref());
    let elapsed = start.elapsed();
    interrupter.join().unwrap();
    let error = result.unwrap_err();
    assert!(error.interrupted(), "{error:?}");
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

/// 止まらない関数。
const SPIN: &str = "\
spin : Int -> <Panic> Int
spin n = spin (n + 1)
";

/// ほかのworkerがヒープの上限を超えると、確保も呼び出しもしないループも次の周の頭で止まる。左の子は拍で右の子を昇格させて
/// 回り続け、右の子はworker 1が取る (docs/spec/native.mdの「安全点」、docs/spec/scheduler.mdの「上限と割り込み」)。
#[test]
fn the_memory_limit_of_another_worker_stops_a_loop_without_calls() {
    let src = format!(
        "import std.Par\n{SPIN}\
grow : Int -> List Int -> <Panic> Int
grow n xs = grow (n + 1) (n :: xs)
main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> spin 0) (fn () -> grow 0 [])
  println (show (a + b))
"
    );
    let program = eml_test_support::lir(&src);
    for mode in [CompileMode::Debug, CompileMode::Release] {
        let control = Arc::new(Control::new(Limits {
            workers: 2,
            max_bytes: 1 << 20,
            ..Limits::default()
        }));
        let config = RunConfig::new(Clock::virtual_time())
            .with_mode(mode)
            .with_control(control);
        let host = capture();
        let error = execute(&program, &Linked::default(), &config, host.into_ref())
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with("the memory limit is exceeded in `"),
            "{mode:?}: {error}"
        );
    }
}

#[test]
fn a_run_with_workers_starts_them_at_the_start() {
    let src = "\
main : Unit -> <IO> Unit
main () = println \"no par\"
";
    let (out, result) = run(src, 4);
    assert_eq!(out, "no par\n");
    assert_eq!(result.unwrap().workers, 3);
}

/// worker 1..N-1は最初のforkの前にすべてある。出力はworkerが1つのrunと同じである。
#[test]
fn the_workers_exist_before_the_first_fork() {
    let (out, result) = run(PAR, 4);
    assert_eq!(out, "3\n");
    assert_eq!(result.unwrap().workers, 3);
    let (alone, result) = run(PAR, 1);
    assert_eq!(alone, out);
    assert_eq!(result.unwrap().workers, 0);
}

/// 右の子がリストを作り、親がjoinの後にたどって和を表示する。workerが2つのrunでは右の子をほかのworkerが
/// 取りうる。そのときは、その子が確保した物体を親が別のスレッドから手放す。出力はworkerが1つのrunと同じである。
/// `RunStats`の比較は`the_counts_at_two_and_eight_workers_equal_one_worker`が持つ。
#[test]
fn a_child_runs_on_another_worker() {
    let src = "\
import std.Par
build : Int -> <Panic> List Int
build n = if n == 0 then [] else n :: build (n - 1)
total : List Int -> <Panic> Int
total xs = match xs with
  | [] -> 0
  | y :: ys -> y + total ys
main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> 1) (fn () -> build 100)
  println (show (a + total b))
";
    let (alone, result) = run(src, 1);
    assert_eq!(alone, "5051\n");
    result.unwrap();
    let (out, result) = run(src, 2);
    assert_eq!(out, alone);
    let finished = result.unwrap();
    assert_eq!(finished.workers, 1);
}

/// `workers::stats_at_two_workers_equal_one_worker`のプログラムを、2つと8つのworkerで流す。`RunStats`の数は
/// すべてのworkerの和なので、どのworkerの仕事を足し漏らしても数が減る。同時に生きている物体の数と取り消しを除いた数は、
/// 1つのworkerのrunと同じである (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
#[test]
fn the_counts_at_two_and_eight_workers_equal_one_worker() {
    let src = "\
import std.Par
tree : Int -> <Panic> Int
tree d = if d == 0 then 1 else
  let (a, b) = Par.par (fn () -> tree (d - 1)) (fn () -> tree (d - 1))
  a + b
main : Unit -> <IO, Panic> Unit
main () = println (show (tree 3))
";
    let (alone, result) = run(src, 1);
    let one = result.unwrap();
    assert_ne!(one.stats, Default::default());
    for workers in [2, 8] {
        let (out, result) = run(src, workers);
        assert_eq!(out, alone);
        let finished = result.unwrap();
        assert_eq!(
            eml_test_support::schedule_independent(finished.stats),
            eml_test_support::schedule_independent(one.stats),
            "workers {workers}"
        );
    }
}

/// `run/par/fresh_result.em`の形で、右の子が捕まえたリストを包んで返し、親がそれを作り直すことを何回か繰り返す。左の子
/// は少し回るので、2つ以上のworkerではほかのworkerが右の子を取りうる。取られた子の終わりは印を付けずに親へ移るので、
/// 子をその場で動かしたrunと同じく、その下のリストは共有のままで、親の`double`はそれをreuseしない。だから同時に生きて
/// いる物体の数と取り消しのほかの数は、子を取ったかによらず、1つのworkerのrunと同じである (docs/spec/scheduler.mdの
/// 「`par`のforkとjoin」、docs/spec/object-model.mdの「`transfer_back`」)。
#[test]
fn a_taken_childs_result_is_counted_as_at_one_worker() {
    let src = "\
import std.Par
spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)
upto : Int -> List Int -> <Panic> List Int
upto n acc = if n == 0 then acc else upto (n - 1) (n :: acc)
double : List Int -> <Panic> List Int
double xs = match xs with
  | [] -> []
  | x :: rest -> x * 2 :: double rest
total : List Int -> <Panic> Int
total xs = match xs with
  | [] -> 0
  | y :: ys -> y + total ys
rounds : Int -> Int -> <Panic> Int
rounds k acc = if k == 0 then acc else
  let xs = upto 5 []
  let (m, ys) = Par.par (fn () -> spin 20000) (fn () -> xs)
  rounds (k - 1) (acc + m + total (double ys))
main : Unit -> <IO, Panic> Unit
main () = println (show (rounds 8 0))
";
    let (alone, result) = run(src, 1);
    assert_eq!(alone, "240\n");
    let one = result.unwrap();
    assert_ne!(one.stats, Default::default());
    for workers in [2, 8] {
        let (out, result) = run(src, workers);
        assert_eq!(out, alone);
        let finished = result.unwrap();
        assert_eq!(
            eml_test_support::schedule_independent(finished.stats),
            eml_test_support::schedule_independent(one.stats),
            "workers {workers}"
        );
    }
}

/// worker 1のタスクが返したヒープの値を、worker 0の`main`が`await`で受け取ってたどる。値はworker 1のヒープにあり、
/// 預けるときに共有の印が付き、タスクのセルに置かれた後で、worker 0が取って自分の局所へ移し戻す。移し戻さなければ
/// 物体は共有のままで、`inc`はreuseしない。検査モードは持ち主の取り違えと漏れを見つける (docs/spec/native.mdの
/// 「タスク」、docs/spec/object-model.mdの「`transfer_back`」)。最初に置くタスクはworker 1に置くので、取るのはいつも
/// 別のworkerである。
#[test]
fn a_value_a_task_returns_on_worker_1_is_taken_on_worker_0() {
    let src = "\
import std.Async
build : Int -> <Panic> List Int
build n = if n == 0 then [] else n :: build (n - 1)
total : List Int -> <Panic> Int
total xs = match xs with
  | [] -> 0
  | y :: ys -> y + total ys
inc : List Int -> <Panic> List Int
inc xs = match xs with
  | [] -> []
  | y :: ys -> (y + 1) :: inc ys
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () -> build 100)
  let xs = Async.await t
  println (show (total (inc xs)))
";
    let (alone, result) = run(src, 1);
    assert_eq!(alone, "5150\n");
    result.unwrap();
    let (out, result) = run(src, 2);
    assert_eq!(out, alone);
    let finished = result.unwrap();
    assert_eq!((finished.workers, finished.placed_tasks), (1, 1));
    // 預けた100個のcons cellはどれも共有の印を持ち、取ったworkerの局所へ戻るので、`inc`はどれもreuseする
    let stats = finished.stats;
    assert_eq!(
        (stats.shared_objects, stats.reuses),
        (100, 100),
        "{finished:?}"
    );
}

/// `compute`の仕事は、出したタスクのworkerの一覧に積む。何もしないタスクをworker 1に置いて待ち、続く`sleep_ms`は
/// どのworkerも眠ったときにだけ戻る。仕事はリストを作って返し、出したタスクがworker 0でたどってから手放す。検査モードは、
/// 仕事の結果を受け取ったときの持ち主の取り違えと漏れを見つける (docs/spec/stdlib.mdの「`compute`」)。
#[test]
fn a_job_is_placed_on_an_idle_worker() {
    let src = "\
import std.Async
build : Int -> <Panic> List Int
build n = if n == 0 then [] else n :: build (n - 1)
total : List Int -> <Panic> Int
total xs = match xs with
  | [] -> 0
  | y :: ys -> y + total ys
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let d = Async.start (fn () -> ())
  Async.await d
  Async.sleep_ms 1
  println (show (total (Async.compute (fn () -> build 200))))
";
    let (alone, result) = run(src, 1);
    assert_eq!(alone, "20100\n");
    result.unwrap();
    let (out, result) = run(src, 2);
    assert_eq!(out, alone);
    let finished = result.unwrap();
    assert_eq!((finished.workers, finished.placed_tasks), (1, 1));
}

/// ほかのworkerに置いたタスクの仕事でも、取り消しは仕事が終わってから出したタスクに1回だけ届く。3つのworkerでは、置く
/// 順により何もしないタスクをworker 1に、出したタスクをworker 2に置く (docs/spec/stdlib.mdの「`compute`」)。
#[test]
fn a_cancelled_job_on_another_worker_counts_one_cancel() {
    let src = "\
import std.Async (Async)
import std.Async
import std.MutArray
spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)
main : Unit -> <IO, Panic, Async> Unit
main () =
  let d = Async.start (fn () -> ())
  Async.await d
  Async.sleep_ms 1
  let t = Async.start (fn () ->
    Async.scope (fn s ->
      Async.cancel_scope s
      match try_io (fn () -> Async.compute (fn () -> MutArray.make 2 (spin 40))) with
        | Ok a ->
          drop a
          println \"done\"
        | Err e -> println \"job: \\{show e.kind}\"))
  Async.await t
";
    let (out, result) = run(src, 3);
    assert_eq!(out, "job: Cancelled\n");
    let finished = result.unwrap();
    assert_eq!(finished.stats.cancels, 1);
}

/// worker 1..N-1のタスクのタイマーと右の子。仮想の時計は、どのworkerも動かないときだけ進むので、子が終わるまで
/// タイマーは満ちない。出力はworkerが1つのrunと同じである。何もしないタスクはworker 1に、タイマーのタスクはworker 2に
/// 置く。
#[test]
fn a_timer_task_and_a_child_on_other_workers_agree() {
    let src = "\
import std.Par
import std.Async
count : Int -> Int -> <Panic> Int
count n acc = if n == 0 then acc else count (n - 1) (acc + 1)
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let d = Async.start (fn () -> ())
  Async.await d
  Async.sleep_ms 1
  let t = Async.start (fn () ->
    Async.sleep_ms 5
    println \"timer\")
  let (a, b) = Par.par (fn () -> 1) (fn () -> count 20000 0)
  println (show (a + b))
  Async.await t
";
    let (alone, result) = run(src, 1);
    assert_eq!(alone, "20001\ntimer\n");
    result.unwrap();
    let (out, result) = run(src, 3);
    assert_eq!(out, alone);
    let finished = result.unwrap();
    assert_eq!(finished.placed_tasks, 2);
}

/// workerは最初の`start`の前にあり、最初に置くタスクはworker 1に置くので、タスクを1つしか始めないプログラムでも
/// ほかのworkerで動く。出力はworkerが1つのrunと同じである。
#[test]
fn the_first_start_places_on_worker_1() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () -> 20 + 1)
  println (show (Async.await t))
";
    let (alone, result) = run(src, 1);
    assert_eq!(alone, "21\n");
    let one = result.unwrap();
    assert_eq!((one.workers, one.placed_tasks), (0, 0));
    let (out, result) = run(src, 4);
    assert_eq!(out, alone);
    let finished = result.unwrap();
    assert_eq!((finished.workers, finished.placed_tasks), (3, 1));
}

/// worker 1のタスクのタイマーも仮想の時計を進める。時計を進めるのはすべてのworkerが眠ったときで、すべての区画の
/// いちばん早い期限まで進めて、期限の来た区画の持ち主を起こす (docs/spec/scheduler.mdの「時計」)。
#[test]
fn a_timer_on_worker_1_advances_the_virtual_clock() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () ->
    Async.sleep_ms 5
    println \"timer\")
  Async.await t
  println \"done\"
";
    let (alone, _) = run(src, 1);
    assert_eq!(alone, "timer\ndone\n");
    let (out, result) = run(src, 2);
    assert_eq!(out, alone);
    assert_eq!(result.unwrap().placed_tasks, 1);
}

/// 本物の時計でも、worker 1のタスクのタイマーは満ちる。worker 1は自分の区画のいちばん早い期限に自分で起き、
/// worker 0は自分の区画の期限でしか起きない (docs/spec/scheduler.mdの「時計」)。時間は確かめない。
#[test]
fn a_timer_on_worker_1_fires_on_the_real_clock() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () ->
    Async.sleep_ms 5
    println \"timer\")
  Async.await t
  println \"done\"
";
    let host = capture();
    let out = host.output();
    let config = RunConfig::new(Clock::real())
        .with_mode(CompileMode::Debug)
        .with_sched(Sched::InOrder)
        .with_control(limits(2));
    let result = execute(
        &eml_test_support::lir(src),
        &Linked::default(),
        &config,
        host.into_ref(),
    );
    assert_eq!(out.contents(), "timer\ndone\n");
    assert_eq!(result.unwrap().placed_tasks, 1);
}

/// 4つのworkerに置いた親のタスクが、子のハンドルを1つはすぐに、1つは譲った後に落とす。落としたハンドルはmailに
/// 積まれ、最初に集めたworkerが処理するので、どのworkerが処理しても子のセルを1回だけ放す。子の`Lin`の結果も
/// 落とすので、検査モードの漏れの検査が通る。
#[test]
fn handles_dropped_on_every_worker_are_freed_once() {
    let src = "\
import std.Async (Async)
import std.Async
import std.MutArray
spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)
child : Unit -> <IO, Panic, Async> MutArray Int
child () =
  let _ = spin 200
  Async.yield_now ()
  MutArray.make 2 0
parent : Unit -> <IO, Panic, Async> Unit
parent () =
  let a = Async.start child
  let b = Async.start child
  drop a
  Async.yield_now ()
  drop b
start_all : Int -> <IO, Panic, Async> List (Async.Task Unit)
start_all n = if n == 0 then [] else Async.start parent :: start_all (n - 1)
await_all : List (Async.Task Unit) -> <IO, Panic, Async> Unit
await_all ts = match ts with
  | [] -> ()
  | t :: rest ->
    Async.await t
    await_all rest
main : Unit -> <IO, Panic, Async> Unit
main () =
  await_all (start_all 16)
  println \"done\"
";
    let (out, result) = run(src, 4);
    assert_eq!(out, "done\n");
    let finished = result.unwrap();
    assert!(finished.placed_tasks >= 1, "{finished:?}");
}

/// 速いモードの逐次の方針で、4つのworkerにタスクを置く。どのプログラムも、検査モードのworkerが1つの逐次のrunと
/// 同じ出力で終わり、少なくとも1つのタスクをほかのworkerに置く。速いモードはUIテストをN = 2以上で流さないので、
/// ここで確かめる。
#[test]
fn the_fast_mode_runs_tasks_on_four_workers() {
    let fib = "\
import std.Async (Async)
import std.Async
fib : Int -> <Panic> Int
fib n = if n < 2 then n else fib (n - 1) + fib (n - 2)
start_all : Int -> <IO, Panic, Async> List (Async.Task Int)
start_all n = if n == 0 then [] else Async.start (fn () -> fib (n + 4)) :: start_all (n - 1)
sum_all : List (Async.Task Int) -> Int -> <IO, Panic, Async> Int
sum_all ts acc = match ts with
  | [] -> acc
  | t :: rest -> sum_all rest (acc + Async.await t)
main : Unit -> <IO, Panic, Async> Unit
main () = println (show (sum_all (start_all 16) 0))
";
    let cancel = include_str!("../../../tests/ui/run/async/cancel.em");
    let echo = include_str!("../../../tests/ui/run/async/net_echo.em");
    for src in [fib, cancel, echo] {
        let program = eml_test_support::lir(src);
        let (alone, result) = run_program(&program, limits(1));
        result.unwrap_or_else(|error| panic!("{error}"));
        let host = capture();
        let out = host.output();
        let config = RunConfig::new(Clock::virtual_time())
            .with_sched(Sched::InOrder)
            .with_control(limits(4));
        let finished = execute(&program, &Linked::default(), &config, host.into_ref())
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(out.contents(), alone);
        assert!(finished.placed_tasks >= 1, "{finished:?}");
    }
}

/// 解放を取り込まないループが使い切る量より小さい上限。取り込まなければループは約16 MiBを使う。
const BOUND: usize = 4 << 20;

/// 速いモードで`src`を2つのworkerで、ヒープのページの上限を`BOUND`にして走らせ、runが成功して`stdout`を書くことを
/// 確かめる。runは戻る前にどのworkerの
/// ヒープも捨てるので、ページの数は残らない。だから、ページの増え方は上限で確かめる。上限を超えたrunはメモリの上限の
/// 誤りで終わる (docs/spec/object-model.mdの「確保と解放」、docs/spec/scheduler.mdの「上限と割り込み」)。
fn run_within_the_bound(src: &str, stdout: &str) {
    let program = eml_test_support::lir(src);
    let control = Arc::new(Control::new(Limits {
        workers: 2,
        max_bytes: BOUND,
        ..Limits::default()
    }));
    let host = capture();
    let out = host.output();
    let config = RunConfig::new(Clock::virtual_time()).with_control(control);
    execute(&program, &Linked::default(), &config, host.into_ref())
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out.contents(), stdout);
}

/// `Chan.try_send`で要素を渡すタスクは切り替わらない。もう一方のworkerの受け手は要素を捨ててから数え、送り手は次の要素の前に
/// その数を待つので、次の受け渡しの時点でどの解放も届いている。送り手は次の要素に印を付ける前にそれらを取り込むので、ページは
/// 要素の数に応じて増えない (docs/spec/object-model.mdの「別のスレッドからの解放」)。
#[test]
fn a_try_send_loop_takes_in_the_frees_of_its_receiver() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Chan
import std.Atomic
import std.Array
consume : Chan.Chan (Array Int) -> Atomic.Counter -> <IO, Panic, Async> Unit
consume c k =
  match Chan.recv c with
    | Some a ->
      drop a
      let _ = Atomic.add 1 k
      consume c k
    | None -> ()
push : Array Int -> Chan.Chan (Array Int) -> <IO, Panic> Unit
push a c =
  match Chan.try_send a c with
    | Chan.Accepted -> ()
    | Chan.Full a -> push a c
    | Chan.Refused a -> ()
wait : Int -> Atomic.Counter -> <IO> Unit
wait i k = if Atomic.load k >= i then () else wait i k
produce : Int -> Int -> Chan.Chan (Array Int) -> Atomic.Counter -> <IO, Panic> Unit
produce i n c k =
  if i == n then ()
  else
    push (Array.make 100 i) c
    wait (i + 1) k
    produce (i + 1) n c k
main : Unit -> <IO, Panic, Async> Unit
main () =
  let c = Chan.new 4
  let k = Atomic.new 0
  let t = Async.start (fn () -> consume c k)
  produce 0 20000 c k
  Chan.close c
  Async.await t
  println (show (Atomic.load k))
";
    run_within_the_bound(src, "20000\n");
    // 同じループを短くして検査モードで走らせると、きれいに終わる。runの終わりの検査は、受け渡しのたびに取り込んだ後のヒープを見る。
    let (out, result) = run(&src.replace("20000", "600"), 2);
    result.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "600\n");
}

/// `Async.spawn`でも同じである。各タスクは、クロージャが持つ配列を捨ててから数える。
#[test]
fn a_spawn_loop_takes_in_the_frees_of_its_tasks() {
    let src = "\
import std.Async (Async)
import std.Async
import std.Atomic
import std.Array
wait : Int -> Atomic.Counter -> <IO> Unit
wait i k = if Atomic.load k >= i then () else wait i k
work : Array Int -> Atomic.Counter -> <IO> Unit
work a k =
  drop a
  let _ = Atomic.add 1 k
  ()
produce : Int -> Int -> Atomic.Counter -> <IO, Panic, Async> Unit
produce i n k =
  if i == n then ()
  else
    let a = Array.make 100 i
    Async.spawn (fn () -> work a k)
    wait (i + 1) k
    produce (i + 1) n k
main : Unit -> <IO, Panic, Async> Unit
main () =
  let k = Atomic.new 0
  produce 0 20000 k
  println (show (Atomic.load k))
";
    run_within_the_bound(src, "20000\n");
    // 同じループを短くして検査モードで走らせると、きれいに終わる。runの終わりの検査は、受け渡しのたびに取り込んだ後のヒープを見る。
    let (out, result) = run(&src.replace("20000", "600"), 2);
    result.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out, "600\n");
}

/// 速いモードで、大きな物体を作る子を4つのworkerで動かす。`std.Par`の関数は子で配列を作るので、ほかのworkerが
/// 子を取れば、持ち主が、そのworkerの空けた大きな物体のページを取り戻す (docs/spec/object-model.mdの「別のスレッドからの
/// 解放」)。出力は検査モードのworkerが1つのrunと同じである。
#[test]
fn the_fast_mode_runs_the_data_parallel_functions_on_four_workers() {
    let collections = include_str!("../../../tests/ui/run/par/collections.em");
    let boxed = include_str!("../../../tests/ui/run/par/map_boxed_input.em");
    for src in [collections, boxed] {
        let program = eml_test_support::lir(src);
        let (alone, result) = run_program(&program, limits(1));
        result.unwrap_or_else(|error| panic!("{error}"));
        let host = capture();
        let out = host.output();
        let config = RunConfig::new(Clock::virtual_time())
            .with_sched(Sched::InOrder)
            .with_control(limits(4));
        execute(&program, &Linked::default(), &config, host.into_ref())
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(out.contents(), alone);
    }
}

/// 行 "a" の書き込みを、別のスレッドが "b" を書くまで止めるHost。lockは持たずに条件変数で待ち、10秒で自分から抜ける。
/// ほかは中の`capture()`のHostに任せる。
struct BlockingHost {
    inner: Box<dyn eml_heap::Host>,
    /// "a" が`write_line`に入った時刻と、"b" を書いた時刻。
    times: Mutex<(Option<Instant>, Option<Instant>)>,
    wrote_b: Condvar,
}

impl BlockingHost {
    fn times(&self) -> MutexGuard<'_, (Option<Instant>, Option<Instant>)> {
        self.times.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl eml_heap::Host for BlockingHost {
    fn write_line(&self, stream: eml_heap::Stream, line: &str) -> std::io::Result<()> {
        if line == "a" {
            let mut times = self.times();
            times.0 = Some(Instant::now());
            let (times, _) = self
                .wrote_b
                .wait_timeout_while(times, Duration::from_secs(10), |times| times.1.is_none())
                .unwrap_or_else(PoisonError::into_inner);
            drop(times);
            self.inner.write_line(stream, line)
        } else {
            let written = self.inner.write_line(stream, line);
            self.times().1 = Some(Instant::now());
            self.wrote_b.notify_all();
            written
        }
    }
    fn write(&self, stream: eml_heap::Stream, bytes: &[u8]) -> std::io::Result<()> {
        self.inner.write(stream, bytes)
    }
    fn flush(&self) -> std::io::Result<()> {
        self.inner.flush()
    }
    fn open(&self, path: &str) -> std::io::Result<eml_heap::Opened> {
        self.inner.open(path)
    }
}

/// worker 1に置いたタスクは、`main`がworker 0をexternの中で止めている間も動く。根のタスクの`println "a"`はタスクが
/// "b"を書くまで止まるので、"b"が先に出る (docs/spec/native.mdの「タスク」)。
#[test]
fn tasks_on_other_workers_run_while_main_blocks_in_an_extern() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () -> println \"b\")
  println \"a\"
  Async.await t
";
    let inner = capture();
    let out = inner.output();
    let host = Arc::new(BlockingHost {
        inner: Box::new(inner),
        times: Default::default(),
        wrote_b: Default::default(),
    });
    let config = RunConfig::new(Clock::virtual_time())
        .with_sched(Sched::InOrder)
        .with_control(limits(2));
    let finished = execute(
        &eml_test_support::lir(src),
        &Linked::default(),
        &config,
        eml_heap::HostRef::new(Arc::clone(&host) as Arc<dyn eml_heap::Host>),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out.contents(), "b\na\n");
    assert_eq!(finished.placed_tasks, 1, "{finished:?}");
}

/// 2つ以上のworkerで、止まりか`exit`がほかのworkerを`eml_fatal`で切るrun。致命的な誤りの道のテストはmodule
/// `fatal`に置く (docs/spec/native.mdの「止める手順」、docs/implementation/testing.mdの「ネイティブのコードの検証」)。
mod fatal {
    use super::*;

    /// workerを作った後でworker 0が回り続けるrunを、別のスレッドの割り込みが止める。眠っているworkerも
    /// 起こされて抜けるので、runは終わる。同じ上限で`forever`の前までを流したrunがworkerを作るので、止めたrun
    /// もworkerを作っている。
    #[test]
    fn an_interrupt_ends_a_run_with_idle_workers() {
        let (_, result) = run(PAR, 2);
        assert_eq!(result.unwrap().workers, 1);
        let src = "\
import std.Par
forever : Int -> <Panic> Int
forever n = forever (n + 1)
main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> 1) (fn () -> 2)
  println (show (forever (a + b)))
";
        interrupted(src, |config| config);
    }

    /// 両方の子が回り続ける。ほかのworkerが取った右の子も自分の語で割り込みを読んで抜ける。
    #[test]
    fn an_interrupt_stops_a_child_on_another_worker() {
        let src = format!(
            "import std.Par\n{SPIN}\
main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> spin 0) (fn () -> spin 0)
  println (show (a + b))
"
        );
        interrupted(&src, |config| config);
    }

    /// 左の子はすぐに終わり、worker 0は右の子を待つ。右の子をほかのworkerが取っていれば、worker 0はjoinで
    /// 眠る。割り込みで回り続ける子が抜け、runは止まる。
    #[test]
    fn an_interrupt_reaches_worker_0_parked_in_join_wait() {
        let src = format!(
            "import std.Par\n{SPIN}\
main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> 1) (fn () -> spin 0)
  println (show (a + b))
"
        );
        interrupted(&src, |config| config);
    }

    /// 本物の時計で自己パイプのないrun。worker 0はdriverの待ちで、worker 1は空きの待ちで眠る。割り込みを立てた
    /// 者は誰も起こさないので、刻みごとに起きる監視のスレッドがすべてのworkerを起こす。
    #[test]
    fn an_interrupt_reaches_a_parked_worker_without_a_doorbell() {
        let src = "\
import std.Par
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let (a, b) = Par.par (fn () -> 1) (fn () -> 2)
  println (show (a + b))
  Async.scope (fn _ -> Async.sleep_ms 30000)
";
        interrupted(src, |config| config.with_clock(Clock::real()));
    }

    /// worker 1に置いたタスクとその`par`の子が動く間に、別のタスクの`exit`がrunを捨てる。runは`exit`の
    /// 終了コードで終わり、置いたタスクも、それがforkした子も捨てる (docs/spec/native.mdの「止める手順」)。
    #[test]
    fn exit_abandons_a_child_on_another_worker() {
        let src = format!(
            "import std.Par\nimport std.Async (Async)\n{SPIN}\
body : Unit -> <IO, Panic, Async> Unit
body () =
  Async.spawn (fn () ->
    let (a, b) = Par.par (fn () -> 1) (fn () -> spin 0)
    println (show (a + b)))
  Async.yield_now ()
  (exit 3 : Unit)
main : Unit -> <IO, Panic, Async> Unit
main () = body ()
"
        );
        let (out, result) = run(&src, 2);
        assert_eq!(out, "");
        let finished = result.unwrap();
        assert_eq!(finished.exit, Some(3));
        assert_eq!((finished.workers, finished.placed_tasks), (1, 1));
    }

    /// worker 1に置いたタスクの`exit`は、runを捨ててすべてのworkerを止める。`await`で眠るworker 0も
    /// 止まり、runは`exit`の終了コードで終わる (docs/spec/native.mdの「止める手順」)。
    #[test]
    fn exit_in_a_task_on_another_worker() {
        let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () -> (exit 7 : Unit))
  Async.await t
  println \"unreachable\"
";
        let (out, result) = run(src, 2);
        assert_eq!(out, "");
        let finished = result.unwrap();
        assert_eq!(finished.exit, Some(7));
        assert_eq!((finished.workers, finished.placed_tasks), (1, 1));
    }

    fn linked_all(program: &Program) -> Linked {
        linked(program, &calls(), &dtors())
    }

    /// `control`のrunを、30秒たっても終わらなければ割り込んで止める見張りの下で`body`で流す。見張りが割り込んだrunは
    /// 割り込みの誤りで終わり、テストの確かめがそれを報告する。30秒は、TSanの下でJITのコンパイルを含むrunが数秒
    /// かかっても、止まったrunだけを捕まえる長さである。
    fn watched<R>(control: &Arc<Control>, body: impl FnOnce() -> R) -> R {
        let (done, wait) = std::sync::mpsc::channel::<()>();
        let watched = Arc::clone(control);
        let watchdog = std::thread::spawn(move || {
            if wait.recv_timeout(Duration::from_secs(30)).is_err() {
                watched.interrupt();
            }
        });
        let result = body();
        done.send(()).unwrap();
        watchdog.join().unwrap();
        result
    }

    /// 根のタスクが文字列を持つフレームの上でpanicし、根の結果の項がそれを起こし直して、その項の底まで巻き戻る。worker 1に
    /// 置いたタスクは確保量の上限で失敗する。上限の失敗はタスクの包みも捕まえない。どちらの失敗を先に記録するかは
    /// 時間で決まる。runは終わり、報告する誤りは2つのどちらかである (docs/spec/scheduler.mdの「誤り、止めること、
    /// 終わり」)。根のpanicの文は、タスクが失敗しない同じ形のプログラムで確かめる。文字列を持つフレームは根のタスクの
    /// 包みの`try_panic`が巻き戻すので、底まで巻き戻るのは何も持たない根の結果の項だけである。値を持つフレームが
    /// 巻き戻る間にほかのworkerが誤りを記録することは、タスクの包みのない項では起こせない。`par`の子は`try_panic`の
    /// 下で動き、親は子が終わるまでjoinで待つからである。先に記録した誤りが勝つことは、`eml_runtime`の単体テスト
    /// `exec::tasks::a_root_panic_after_another_workers_error_does_not_replace_it`が決まった順で確かめる。
    #[test]
    fn a_root_result_panic_and_a_task_failure_end_the_run_with_one_of_the_two() {
        let source = |task: &str| {
            format!(
                "\
import std.Array
import std.Async
boom : Int -> <Panic> Int
boom n = if n > 0 then panic \"boom\" else n
hold : Int -> <IO, Panic> Int
hold n =
  let s = show n
  let m = boom n
  println s
  m
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () -> {task})
  let n = hold 1
  println (show (n + Async.await t))
"
            )
        };
        let panicked = "panicked: boom in `main`";
        let (out, result) = run(&source("0"), 2);
        assert_eq!(out, "");
        assert_eq!(
            result.map(|_| ()).map_err(|error| error.to_string()),
            Err(panicked.to_string())
        );
        let program =
            eml_test_support::lir(&source("Array.length (Array.make 9223372036854775807 0)"));
        for mode in [CompileMode::Debug, CompileMode::Release] {
            let control = limits(2);
            let host = capture();
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(mode)
                .with_control(Arc::clone(&control));
            let result = watched(&control, || {
                execute(&program, &Linked::default(), &config, host.into_ref())
            });
            let error = result.map(|_| ()).expect_err("the run fails").to_string();
            assert!(
                error == panicked || error.starts_with("the memory limit is exceeded\n"),
                "{mode:?}: {error}"
            );
        }
    }

    fn depth_limit(function: &str) -> String {
        format!("the call depth limit is exceeded in `{function}`")
    }

    /// 右の子が同じ物体を2回手放す。左の子は回り続けるので、右の子はworker 1が取るときだけ動く。検査モードの監査の
    /// ヒープの誤りはworker 1の上で起き、左の子が走り続けていてもrunを終わらせる (docs/spec/stdlib.mdの「`std.Par`」)。
    /// 監査が報告するfaultなので、`<native code>`を名指す (docs/spec/scheduler.mdの「誤り、止めること、終わり」)。verifierはこの
    /// IRを断るので、検査モードだけで流す。
    #[test]
    fn a_heap_fault_in_a_taken_child_ends_the_run() {
        let text = "\
layout (,) { (,)(tobj, tobj) }
effect core.Prelude.Panic { never panicked(obj) -> never }
entry main
fn main() -> unit {
  let t.0: obj = par (,) #0(&forever, &twice)
  decref t.0
  return ()
}
fn forever(p.0: unit) -> tobj {
  tail call forever(())
}
fn twice(p.0: unit) -> tobj {
  let n.1: obj = con (,) #0(#5, #6)
  decref n.1
  decref n.1
  let m.2: tobj = box 3
  return m.2
}
";
        let program = crate::common::native::unverified(text);
        let control = limits(2);
        let (out, result) = watched(&control, || run_program(&program, Arc::clone(&control)));
        assert_eq!(out, "");
        assert_eq!(
            result.map(|_| ()),
            Err(RuntimeError::Fault {
                fault: RunFault::Extern(Fault::Heap(HeapError::UseAfterFree)),
                function: "<native code>".to_string(),
                at: None,
                trace: None,
            })
        );
    }

    /// `compute`の仕事の深さの上限は、`Panic`でない実行時エラーなので、その場でrunを止める。文言はworkerの数によらない
    /// (docs/spec/stdlib.mdの「`compute`」)。
    #[test]
    fn a_job_past_the_stack_limit_stops_the_run() {
        let src = "\
import std.Async
deep : Int -> <Panic> Int
deep n = if n == 0 then 0 else 1 + deep (n - 1)
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let d = Async.start (fn () -> ())
  Async.await d
  Async.sleep_ms 1
  println \"before\"
  println (show (Async.compute (fn () -> deep 100000)))
";
        let program = eml_test_support::lir(src);
        for workers in [1, 2] {
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(CompileMode::Debug)
                .with_control(limits(workers));
            let (out, result) = run_shallow(&program, &config);
            assert_eq!(out, "before\n", "{workers}");
            assert_eq!(
                result.map(|_| ()).map_err(|error| error.to_string()),
                Err(depth_limit("deep")),
                "{workers}"
            );
        }
    }

    /// 一方の子の深さの上限は、もう一方の子が走り続けていてもrunを終わらせる。回り続ける子がworker 0の左の子なら、
    /// 右の子はworker 1が取って動かす (docs/spec/stdlib.mdの「`std.Par`」)。
    #[test]
    fn a_depth_error_ends_the_run_while_the_other_child_spins() {
        for (left, right) in [("spin 0", "deep 100000"), ("deep 100000", "spin 0")] {
            let src = format!(
                "import std.Par\n{SPIN}\
deep : Int -> <Panic> Int
deep n = if n == 0 then 0 else 1 + deep (n - 1)
main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> {left}) (fn () -> {right})
  println (show (a + b))
"
            );
            let program = eml_test_support::lir(&src);
            for mode in [CompileMode::Debug, CompileMode::Release] {
                let control = limits(2);
                let config = RunConfig::new(Clock::virtual_time())
                    .with_mode(mode)
                    .with_control(Arc::clone(&control));
                let (out, result) = watched(&control, || run_shallow(&program, &config));
                assert_eq!(out, "", "{left}, {right}, {mode:?}");
                assert_eq!(
                    result.map(|_| ()).map_err(|error| error.to_string()),
                    Err(depth_limit("deep")),
                    "{left}, {right}, {mode:?}"
                );
            }
        }
    }

    /// worker `worker`の止める語に`END`が立つまで、つまりどれかのworkerが失敗してrunが止まりつつあるときまで、行
    /// `gate`を持つhost。行`wait`は`gate`が来るまで持つので、早い子は遅い子がgateに入るまで失敗しない。10秒は止まりの
    /// 見張りである。出力は捨てる。
    struct EndGate {
        control: Arc<Control>,
        worker: usize,
        entered: AtomicBool,
    }

    impl Host for EndGate {
        fn write_line(&self, _stream: Stream, line: &str) -> std::io::Result<()> {
            let start = Instant::now();
            if line == "wait" {
                while !self.entered.load(Ordering::Acquire)
                    && start.elapsed() < Duration::from_secs(10)
                {
                    std::thread::sleep(Duration::from_micros(200));
                }
            }
            if line == "gate" {
                self.entered.store(true, Ordering::Release);
                let word = self.control.word(self.worker);
                while word.load(Ordering::Relaxed) & Control::END == 0
                    && start.elapsed() < Duration::from_secs(10)
                {
                    std::thread::sleep(Duration::from_micros(200));
                }
            }
            Ok(())
        }

        fn write(&self, _stream: Stream, _bytes: &[u8]) -> std::io::Result<()> {
            Ok(())
        }

        fn flush(&self) -> std::io::Result<()> {
            Ok(())
        }

        fn open(&self, _path: &str) -> std::io::Result<Opened> {
            Err(std::io::ErrorKind::Unsupported.into())
        }
    }

    /// 両方の子が失敗する。一方の子は、もう一方がgateに入ってから深さで失敗し、もう一方はrunが止まりつつあるときまで
    /// gateで待ち、その後で割り算で失敗する。runは最初に書かれた誤りで終わり、それはどのworkerが書いたかによらない
    /// (docs/spec/stdlib.mdの「`std.Par`」)。左の子が早い方ならworker 0の誤り、右の子が早い方ならworker 1の誤りで
    /// ある。早い子は遅い子がgateに入るまで待つので、遅い子はworker 1が取った右の子か、worker 0の左の子で、どちらの
    /// 行もタイミングに頼らない。左の子はhostの呼び出しの中で待つ間、入口を数えず、`println`はCの関数でないので、
    /// どちらの子も行を出す前に`spin_tail`で自分を`2 × BEAT`回末尾で呼ぶ。左の子のその間に拍が右の子を昇格させ、
    /// worker 1が取れるようになる (docs/spec/native.mdの「時計」)。
    #[test]
    fn the_first_error_written_wins_at_two_workers() {
        for (left, right, gated) in [("early", "late", 1), ("late", "early", 0)] {
            let text = format!(
                "\
layout (,) {{ (,)(tobj, tobj) }}
effect core.Prelude.Panic {{ never panicked(obj) -> never }}
entry main
fn main() -> unit {{
  let t.0: obj = par (,) #0(&{left}, &{right})
  decref t.0
  return ()
}}
fn early(p.0: unit) -> tobj {{
  let u.5: unit = call spin_tail(8192)
  let s.1: obj = const \"wait\"
  let u.2: unit = extern std.Prelude.println(s.1)
  let t.3: tobj = call deep(())
  return t.3
}}
fn deep(p.0: unit) -> tobj {{
  let t.1: tobj = call deep(())
  return t.1
}}
fn late(p.0: unit) -> tobj {{
  let u.5: unit = call spin_tail(8192)
  let s.1: obj = const \"gate\"
  let u.2: unit = extern std.Prelude.println(s.1)
  let n.3: int = extern \"core.Prelude.Div Int.%\"(1, 0)
  let m.4: tobj = box n.3
  return m.4
}}
fn spin_tail(n.0: int) -> unit {{
  switch n.0 {{ 0 -> b1, _ -> b2 }}
b1:
  return ()
b2:
  let m.1: int = extern \"core.Prelude.Num Int.-\"(n.0, 1)
  tail call spin_tail(m.1)
}}
"
            );
            let program = crate::common::native::program(&text);
            let control = limits(2);
            let host = Arc::new(EndGate {
                control: Arc::clone(&control),
                worker: gated,
                entered: AtomicBool::new(false),
            });
            let config = RunConfig::new(Clock::virtual_time())
                .with_mode(CompileMode::Debug)
                .with_control(control);
            let options = Options {
                stack: SHALLOW_STACK,
                ..options()
            };
            let result = on_run_thread(|| {
                eml_jit::execute(
                    &program,
                    &Linked::default(),
                    &config,
                    HostRef::new(host as Arc<dyn Host>),
                    options,
                )
            });
            assert_eq!(
                result.map(|_| ()).map_err(|error| error.to_string()),
                Err(depth_limit("deep")),
                "{left}, {right}"
            );
        }
    }

    /// 1つのworkerの`exit`は、ほかのworkerが終わらない仕事の中にいても、runを終わらせる。仕事は捨て、終了コードは
    /// 残る (docs/spec/native.mdの「実行の始めと終わり」の`Cause::Halt`の行、「止める手順」)。最初に置くタスクは
    /// worker 1に置き、その`compute`の仕事はworker 1の一覧に積む。仕事はハンドルを作って落とし、dtorの回数で始まった
    /// ことを知らせてから回り続ける。`main`は譲りながらその回数を待つので、worker 0の準備のできた列はどの手順でも
    /// 空でなく、worker 0は仕事を取らない (docs/spec/scheduler.mdの「workerのループ」)。だから仕事はworker 1で動き、
    /// どの`exit`も仕事の始まりの後に来る。
    #[test]
    fn exit_ends_a_run_while_a_job_that_never_ends_runs_on_another_worker() {
        let src = "\
import std.Async (Async)
import std.Async
extern \"C\" data Handle drop \"rs_handle_free\"
extern \"C\" pure symbol \"rs_handle_new\" handle_new : Int -> Int -> <Panic> Handle
extern \"C\" symbol \"rs_frees\" frees : Int -> <IO> Int
spin : Int -> <Panic> Int
spin n = spin (n + 1)
started : Unit -> <Panic> Int
started () =
  let h = handle_new 100200 0
  drop h
  spin 0
wait : Unit -> <IO, Panic, Async> Unit
wait () =
  if frees 100200 >= 1 then ()
  else
    Async.yield_now ()
    wait ()
main : Unit -> <IO, Panic, Async> Unit
main () =
  let t = Async.start (fn () -> Async.compute started)
  wait ()
  (exit 3 : Unit)
  println (show (Async.await t))
";
        let program = eml_test_support::lir(src);
        let host = capture();
        let out = host.output();
        let config = RunConfig::new(Clock::virtual_time())
            .with_mode(CompileMode::Debug)
            .with_control(limits(2));
        let finished = execute(&program, &linked_all(&program), &config, host.into_ref())
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(out.contents(), "");
        assert_eq!(finished.exit, Some(3));
    }
}
