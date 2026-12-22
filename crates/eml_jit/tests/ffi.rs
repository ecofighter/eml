//! 同期のCの関数の呼び出しと、`blocking`のCの関数の受け付けと取り出しのテスト (docs/spec/native.mdの
//! 「Cの関数の呼び出し」、docs/spec/native.mdの「`blocking`の呼び出し」)。漏れは、成功した検査モードのrunの終わりの検査が
//! 確かめる。`Panic`で終わるrunはその検査をせずにヒープを落とすので、
//! `fatal::a_failing_scope_waits_for_its_cancelled_blocking_call`は漏れを確かめない
//! (docs/spec/native.mdの「実行の始めと終わり」)。Cの関数は`common::c`のRustの呼ばれる関数で、`Linked`は手で作る。
//! JITしたコードを動かすので、Miriでは流さない。
#![cfg(not(miri))]
use eml_runtime::CompileMode;
use std::io;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eml_cabi::Linked;
use eml_heap::{Completion, Done, HandleBin, IoDriver, IoHandle, IoWaker, Op, OpKey, Submit};
use eml_io::Clock;
use eml_lir::{Program, Trusted};
use eml_runtime::{Finished, RunConfig, RuntimeError};
use eml_sched::{Control, Limits};
use eml_test_support::{capture, execute};

use crate::common::c::{ADD_I32_CALLS, calls, dtors, linked, published, rs_gate_wait};
use crate::common::native::run_driven_linked;

fn linked_all(program: &Program) -> Linked {
    linked(program, &calls(), &dtors())
}

/// 1つのモードで1回流し、出力と結果を返す。
fn run_mode(
    program: &Trusted,
    mode: CompileMode,
    control: Arc<Control>,
) -> (String, Result<Finished, RuntimeError>) {
    let host = capture();
    let out = host.output();
    let config = RunConfig::new(Clock::virtual_time())
        .with_mode(mode)
        .with_control(control);
    let result = execute(program, &linked_all(program), &config, host.into_ref());
    (out.contents(), result)
}

/// 検査モード、次に速いモードで流し、どちらも通って同じ出力になることを確かめる。出力と、2つのrunの`Finished`
/// を返す。
fn run_both_on(program: &Trusted, workers: usize) -> (String, Vec<Finished>) {
    let (outputs, finished): (Vec<String>, Vec<Finished>) =
        [CompileMode::Debug, CompileMode::Release]
            .into_iter()
            .map(|mode| {
                let control = Arc::new(Control::new(Limits {
                    workers,
                    ..Limits::default()
                }));
                let (out, result) = run_mode(program, mode, control);
                let finished = result.unwrap_or_else(|error| panic!("{mode:?}: {error}"));
                (out, finished)
            })
            .unzip();
    assert_eq!(
        outputs[0], outputs[1],
        "the fast mode printed something else"
    );
    (outputs[0].clone(), finished)
}

fn run_both(src: &str) -> String {
    run_both_on(&eml_test_support::lir(src), Limits::default().workers).0
}

const ADD: &str = "\
extern \"C\" pure symbol \"rs_add_i32\" add : Int as int32_t -> Int as int32_t -> <Panic> Int as int32_t
";

const HANDLE: &str = "\
extern \"C\" data Handle drop \"rs_handle_free\"
extern \"C\" symbol \"rs_handle_new\" handle_new : Int -> Int -> <IO, Panic> Handle
extern \"C\" symbol \"rs_handle_get\" handle_get : Handle -> <IO> (Int, Handle)
extern \"C\" symbol \"rs_frees\" frees : Int -> <IO> Int
";

#[test]
fn a_c_function_returns_an_int_in_both_modes() {
    let src = "\
extern \"C\" pure symbol \"rs_abs\" abs : Int -> Int

main : Unit -> <IO, Panic> Unit
main () = println (show (abs (0 - 5)))
";
    assert_eq!(run_both(src), "5\n");
}

#[test]
fn an_i32_argument_is_range_checked_before_the_call() {
    // 範囲の外の引数ではCの関数を呼ばない。呼ぶのは、両方のモードで最後の1回ずつだけである。`int32_t`の結果は
    // 符号を広げて読む
    let src = format!(
        "{ADD}
main : Unit -> <IO> Unit
main () =
  println (show (try_panic (fn () -> add 1 2147483648)))
  println (show (try_panic (fn () -> add (0 - 2147483649) 1)))
  println (show (try_panic (fn () -> add 2147483647 1)))
"
    );
    let before = ADD_I32_CALLS.load(Ordering::Relaxed);
    assert_eq!(
        run_both(&src),
        "Err \"argument 2 of `Main.add` does not fit in C `int32_t`: 2147483648\"\n\
         Err \"argument 1 of `Main.add` does not fit in C `int32_t`: -2147483649\"\n\
         Ok (-2147483648)\n"
    );
    assert_eq!(ADD_I32_CALLS.load(Ordering::Relaxed) - before, 2);
}

#[test]
fn a_null_handle_raises_panic_and_allocates_nothing() {
    // nullを返したハンドルの物体は作らないので、dtorは走らず、検査モードの終わりの検査もリークを見ない
    let src = format!(
        "{HANDLE}
make : Int -> <IO, Panic> Int
make value =
  let h = handle_new 100002 value
  let (v, h) = handle_get h
  drop h
  v

main : Unit -> <IO> Unit
main () =
  println (show (try_panic (fn () -> make (0 - 1))))
  println (show (frees 100002))
"
    );
    assert_eq!(
        run_both(&src),
        "Err \"`Main.handle_new` returned a null handle\"\n0\n"
    );
}

#[test]
fn a_handle_runs_its_dtor_once_when_dropped() {
    let src = format!(
        "{HANDLE}
main : Unit -> <IO, Panic> Unit
main () =
  let h = handle_new 100003 7
  let (v, h) = handle_get h
  let (w, h) = handle_get h
  drop h
  println (show (v + w))
  println (show (frees 100003))
"
    );
    assert_eq!(run_both(&src), "14\n1\n");
}

#[test]
fn a_c_function_reads_and_writes_raw_arrays() {
    // Cが書いた配列は、呼び手が組で受け取り直す同じ配列である
    let src = "\
import std.MutUnboxedArray
import std.UnboxedArray

extern \"C\" pure symbol \"rs_dot\" dot : UnboxedArray Float -> UnboxedArray Float -> Int -> Float
extern \"C\" pure symbol \"rs_fill\" fill : MutUnboxedArray Float -> Int -> Float -> (Unit, MutUnboxedArray Float)

main : Unit -> <IO, Panic> Unit
main () =
  let a = UnboxedArray.from_list [1.0, 2.0, 3.0]
  let b = UnboxedArray.from_list [4.0, 5.0, 6.0]
  println (show (dot a b 3))
  let m = MutUnboxedArray.make 3 0.0
  let ((), m) = fill m 3 1.5
  let (x, m) = MutUnboxedArray.read m 2
  drop m
  println (show x)
";
    assert_eq!(run_both(src), "32.0\n3.0\n");
}

#[test]
fn strings_and_bytes_pass_their_payload_pointer() {
    // 定数の文字列は凍結した塊にあり、連結した文字列とバイト列はヒープにある。長さは引数で別に渡す
    let src = "\
import std.Bytes

extern \"C\" pure symbol \"rs_bytes_sum\" string_sum : String -> Int -> Int
extern \"C\" pure symbol \"rs_bytes_sum\" bytes_sum : Bytes -> Int -> Int

main : Unit -> <IO> Unit
main () =
  let s = \"a\" ++ \"bc\"
  println (show (string_sum s 3))
  println (show (string_sum \"é\" 2))
  println (show (bytes_sum (Bytes.of_string \"xyz\") 2))
";
    assert_eq!(run_both(src), "294\n364\n241\n");
}

/// `blocking`で宣言した`rs_sub_i32`と、ハンドルの関数。`rs_add_i32`は呼んだ回数を数えるテストが使うので、並べて
/// 流しても数が混ざらないように使わない。
const BLOCKING: &str = "\
import std.Async (Async)

extern \"C\" blocking symbol \"rs_sub_i32\" sub : Int as int32_t -> Int as int32_t -> <IO, Panic, Async> Int as int32_t
extern \"C\" data Handle drop \"rs_handle_free\"
extern \"C\" blocking symbol \"rs_handle_new\" handle_new : Int -> Int -> <IO, Panic, Async> Handle
extern \"C\" symbol \"rs_frees\" frees : Int -> <IO> Int
";

/// テストのdriverを包み、受け付けた`Op::Job`と、`Done::Job`で届いた完了を数えるdriver。`refuse`が立っていれば、
/// 仕事を走らせずに受け付けで誤りを返す。
struct Jobs {
    inner: eml_io::TestDriver,
    refuse: bool,
    log: Arc<Mutex<(usize, usize)>>,
}

impl Jobs {
    fn new(refuse: bool) -> (Jobs, Arc<Mutex<(usize, usize)>>) {
        let log = Arc::new(Mutex::new((0, 0)));
        let jobs = Jobs {
            inner: eml_io::TestDriver::new(None),
            refuse,
            log: Arc::clone(&log),
        };
        (jobs, log)
    }
}

impl IoDriver for Jobs {
    fn now(&self) -> Duration {
        self.inner.now()
    }

    fn wait(&mut self, deadline_ms: Option<u64>) -> io::Result<bool> {
        self.inner.wait(deadline_ms)
    }

    fn submit(&mut self, key: OpKey, op: Op) -> Submit {
        if matches!(op, Op::Job(_)) {
            self.log.lock().unwrap().0 += 1;
            if self.refuse {
                return Submit::Done(Err(io::Error::other("the pool is gone")));
            }
        }
        self.inner.submit(key, op)
    }

    fn cancel(&mut self, key: OpKey) {
        self.inner.cancel(key);
    }

    fn completions(&mut self, out: &mut Vec<Completion>) {
        let start = out.len();
        self.inner.completions(out);
        let jobs = out[start..]
            .iter()
            .filter(|completion| matches!(completion.result, Ok(Done::Job(_))))
            .count();
        self.log.lock().unwrap().1 += jobs;
    }

    fn pending(&self) -> usize {
        self.inner.pending()
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        self.inner.waker()
    }

    fn bin(&self) -> Arc<HandleBin> {
        self.inner.bin()
    }

    fn close(&mut self, handle: IoHandle) {
        self.inner.close(handle);
    }

    fn adopt(&mut self, res: eml_heap::RawResource) -> io::Result<IoHandle> {
        self.inner.adopt(res)
    }

    fn pipe(&mut self, parent_reads: bool) -> io::Result<eml_heap::PipePair> {
        self.inner.pipe(parent_reads)
    }

    fn quiesce(&mut self, jobs: Duration) {
        self.inner.quiesce(jobs);
    }
}

/// `main`を`Jobs`のdriverの上で検査モードで流し、出力と、受け付けた仕事と`Done::Job`の完了の数を返す。
fn run_counting(main: &str, refuse: bool) -> (String, (usize, usize)) {
    let program = eml_test_support::lir(&format!("{BLOCKING}{main}"));
    let (driver, log) = Jobs::new(refuse);
    let host = capture();
    let out = host.output();
    let config = RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
    // SAFETY: R-3: `Jobs`は仕事を受け付けで断るか、操作と完了を`TestDriver`にそのまま渡す
    let result = unsafe {
        run_driven_linked(
            &program,
            &linked_all(&program),
            &config,
            host.into_ref(),
            move || Box::new(driver),
        )
    };
    result.unwrap_or_else(|error| panic!("{error}"));
    let counts = *log.lock().unwrap();
    (out.contents(), counts)
}

#[test]
fn a_blocking_call_is_submitted_as_a_job() {
    let main = "
main : Unit -> <IO, Panic, Async> Unit
main () = println (show (sub 7 2))
";
    assert_eq!(run_counting(main, false), ("5\n".to_string(), (1, 1)));
}

/// マシンのmoduleは橋渡しを定義しない。橋渡しはJITのホストの表にあり、見捨てた`blocking`の呼び出しはマシンを落とした
/// 後にもそこへ戻るためである (docs/spec/native.mdの「橋渡しの関数」)。同じ署名を読み込んだ2つのマシンは表の同じ
/// 橋渡しを指し、その番地はどちらのマシンの関数の範囲にもない。
#[test]
fn the_machines_share_a_bridge_outside_their_code() {
    let main = "
main : Unit -> <IO, Panic, Async> Unit
main () = println (show (sub 7 2))
";
    let program = eml_test_support::lir(&format!("{BLOCKING}{main}"));
    assert!(program.c_functions.iter().any(|function| function.blocking));
    let linked = linked_all(&program);
    let machines: Vec<eml_jit::NativeMachine> = (0..2)
        .map(|_| {
            let mut machine = eml_jit::NativeMachine::new(
                &RunConfig::new(Clock::virtual_time()),
                capture().into_ref(),
            );
            machine
                .load(&program, &linked)
                .unwrap_or_else(|error| panic!("{error}"));
            machine
        })
        .collect();
    let bridges: Vec<usize> = machines
        .iter()
        .map(|machine| {
            let image = machine.image().expect("a program is loaded");
            // SAFETY: マシンが生きている間、`Image`の表はマシンのもので変わらない
            let rows = unsafe { image.c.as_slice() };
            assert_eq!(rows.len(), 1);
            rows[0].call.bridge as usize
        })
        .collect();
    assert_eq!(bridges[0], bridges[1]);
    for machine in &machines {
        let symbols = machine.symbols();
        assert!(!symbols.is_empty());
        for symbol in symbols {
            assert!(!symbol.name.starts_with("eml$bridge$"), "{}", symbol.name);
            let start = symbol.address as usize;
            let end = start + symbol.size as usize;
            assert!(
                !(start..end).contains(&bridges[0]),
                "the bridge lies in {}",
                symbol.name
            );
        }
    }
    for machine in machines {
        machine.close();
    }
}

/// 取り消しの地点で投げるタスクは仕事を出さず、`io_wait`が`Cancelled`で再開し、取り出しが取り消しのIOの失敗を
/// 起こす (docs/spec/native.mdの「`blocking` の呼び出し」)。
#[test]
fn a_cancelled_task_submits_no_job() {
    let main = "
main : Unit -> <IO, Panic, Async> Unit
main () =
  let r = try_io (fn () -> Async.scope (fn s ->
    Async.cancel_scope s
    sub 7 2))
  match r with
    | Ok n -> println \"unreachable \\{show n}\"
    | Err e -> println \"\\{show e.kind}: \\{e}\"
";
    assert_eq!(
        run_counting(main, false),
        ("Cancelled: task was cancelled\n".to_string(), (0, 0))
    );
}

/// 仕事を出した後に取り消されたタスクは、仕事が終わってから`Cancelled`で再開する。返ったハンドルは取り出しが
/// その場でdtorに渡す (docs/spec/native.mdの「`blocking` の呼び出し」)。
#[test]
fn a_cancelled_blocking_call_destroys_its_handle_result() {
    let src = format!(
        "{BLOCKING}
body : Unit -> <IO, Panic, Async> Unit
body () =
  let t = Async.start (fn () ->
    let h = handle_new 100011 5
    println \"unreachable\"
    drop h)
  Async.yield_now ()
  Async.cancel t

main : Unit -> <IO, Panic, Async> Unit
main () =
  Async.scope (fn _ -> body ())
  println (show (frees 100011))
"
    );
    assert_eq!(run_both(&src), "1\n");
}

#[test]
fn a_blocking_call_whose_job_cannot_run_fails_with_io() {
    let main = "
main : Unit -> <IO, Panic, Async> Unit
main () =
  match try_io (fn () -> sub 7 2) with
    | Ok n -> println \"unreachable \\{show n}\"
    | Err e -> println \"\\{show e.kind}: \\{e}\"
";
    assert_eq!(
        run_counting(main, true),
        (
            "Other: cannot call `Main.sub`: the pool is gone\n".to_string(),
            (1, 0)
        )
    );
}

/// 範囲の外の引数は、記録も仕事も作らずに`Panic`を上げる。
#[test]
fn a_blocking_range_panic_creates_no_record() {
    let main = "
main : Unit -> <IO, Panic, Async> Unit
main () = println (show (try_panic (fn () -> sub 1 2147483648)))
";
    assert_eq!(
        run_counting(main, false),
        (
            "Err \"argument 2 of `Main.sub` does not fit in C `int32_t`: 2147483648\"\n"
                .to_string(),
            (0, 0)
        )
    );
}

/// 負の`Int as size_t`の引数も、同期の呼び出しと同じ文言の`Panic`を、記録も仕事も作らずに上げる。受け付けのエントリは
/// 範囲を見ないので、確かめるのは生成したコードだけである (docs/spec/native.mdの「Cの関数の呼び出し」)。範囲の中の
/// 呼び出しは、仕事を1つ出して答える。
#[test]
fn a_blocking_negative_size_t_panics_before_the_job() {
    let main = "
extern \"C\" blocking symbol \"rs_abs\" size : Int as size_t -> <IO, Panic, Async> Int

main : Unit -> <IO, Panic, Async> Unit
main () =
  println (show (try_panic (fn () -> size (-1))))
  println (show (size 3))
";
    assert_eq!(
        run_counting(main, false),
        (
            "Err \"argument 1 of `Main.size` does not fit in C `size_t`: -1\"\n3\n".to_string(),
            (1, 1)
        )
    );
}

/// nullのハンドルは取り出しで`Panic`を上げ、物体を作らないのでdtorは走らない。
#[test]
fn a_blocking_null_handle_panics() {
    let src = format!(
        "{BLOCKING}
make : Int -> <IO, Panic, Async> Unit
make value =
  let h = handle_new 100012 value
  drop h

main : Unit -> <IO, Panic, Async> Unit
main () =
  println (show (Async.scope (fn _ -> try_panic (fn () -> make (0 - 1)))))
  println (show (frees 100012))
"
    );
    assert_eq!(
        run_both(&src),
        "Err \"`Main.handle_new` returned a null handle\"\n0\n"
    );
}

/// 本物の時計で`workers`個のworkerを使い、検査モードで1回流す。出力と`Finished`を返す。
fn run_real(src: &str, workers: usize) -> (String, Finished) {
    let program = eml_test_support::lir(src);
    let control = Arc::new(Control::new(Limits {
        workers,
        ..Limits::default()
    }));
    let host = capture();
    let out = host.output();
    let config = RunConfig::new(Clock::real())
        .with_mode(CompileMode::Debug)
        .with_control(control)
        .with_job_budget(Duration::from_millis(20));
    let finished = execute(&program, &linked_all(&program), &config, host.into_ref())
        .unwrap_or_else(|error| panic!("{error}"));
    (out.contents(), finished)
}

/// 物体の引数をいろいろ混ぜた`blocking`の呼び出し。仕事は文字列、バイト列、配列を写して受け取り、取り出しは2つの
/// `MutUnboxedArray`の写しをそれぞれの配列に書き戻す。空の文字列と空のバイト列も渡す (docs/spec/native.mdの
/// 「`blocking` の呼び出し」)。
const MIX: &str = "\
import std.Async (Async)
import std.Async
import std.Bytes
import std.MutUnboxedArray
import std.UnboxedArray

extern \"C\" blocking symbol \"rs_mix\" mix : String -> Int -> UnboxedArray Int -> MutUnboxedArray Int -> Bytes -> Int -> MutUnboxedArray Int -> Int -> <IO, Async> (Int, MutUnboxedArray Int, MutUnboxedArray Int)

call : String -> Int -> Bytes -> Int -> <IO, Panic, Async> Unit
call s ns b nb =
  let a = UnboxedArray.from_list [1, 2, 3]
  let m1 = MutUnboxedArray.make 3 0
  let m2 = MutUnboxedArray.make 3 0
  let (r, m1, m2) = mix s ns a m1 b nb m2 3
  let l1 = UnboxedArray.to_list (MutUnboxedArray.freeze m1)
  let l2 = UnboxedArray.to_list (MutUnboxedArray.freeze m2)
  println \"\\{show r} \\{show l1} \\{show l2}\"

main : Unit -> <IO, Panic, Async> Unit
main () =
  call (\"a\" ++ \"b\") 2 (Bytes.empty ()) 0
  call \"\" 0 (Bytes.of_string \"xy\") 2
";

const MIXED: &str = "195000 [196, 197, 198] [10, 20, 30]\n241 [1, 2, 3] [251, 261, 271]\n";

#[test]
fn a_blocking_call_copies_mixed_object_arguments() {
    assert_eq!(run_both(MIX), MIXED);
}

#[test]
fn a_blocking_call_copies_mixed_object_arguments_on_the_pool() {
    assert_eq!(run_real(MIX, 1).0, MIXED);
}

/// 鍵の関数。`gate_wait`は`blocking`で、プールのスレッドで鍵を待つ。
const GATE: &str = "\
import std.Async (Async)
import std.Async

extern \"C\" blocking symbol \"rs_gate_wait\" gate_wait : Int -> <IO, Async> Int
extern \"C\" symbol \"rs_gate_open\" gate_open : Int -> <IO> Unit
";

/// プールのスレッドでCが書いた配列は、取り出しの後に呼び手が読む同じ配列である (docs/spec/io.mdの「時計と driver」)。
#[test]
fn a_blocking_call_writes_an_array_on_the_pool() {
    let src = "\
import std.Async (Async)
import std.Async
import std.MutUnboxedArray

extern \"C\" blocking symbol \"rs_fill\" fill : MutUnboxedArray Float -> Int -> Float -> <IO, Async> (Unit, MutUnboxedArray Float)

main : Unit -> <IO, Panic, Async> Unit
main () =
  let m = MutUnboxedArray.make 3 0.0
  let ((), m) = fill m 3 1.5
  let (x, m) = MutUnboxedArray.read m 1
  let (y, m) = MutUnboxedArray.read m 2
  drop m
  println \"\\{show x} \\{show y}\"
";
    assert_eq!(run_real(src, 1).0, "1.5 3.0\n");
}

/// `a`の呼び出しは`b`が鍵を開けるまで戻らないので、`a`が待つ間に同じworkerの`b`が動いている。
#[test]
fn another_task_runs_during_a_blocking_call() {
    let src = format!(
        "{GATE}
body : Unit -> <IO, Panic, Async> Unit
body () =
  let a = Async.start (fn () -> gate_wait 100020)
  let b = Async.start (fn () ->
    println \"b opens the gate\"
    gate_open 100020)
  Async.await b
  println (show (Async.await a))

main : Unit -> <IO, Panic, Async> Unit
main () = body ()
"
    );
    assert_eq!(run_real(&src, 1).0, "b opens the gate\n0\n");
}

/// 仕事を出した後に取り消されたタスクは、仕事が終わってから`Cancelled`で再開し、貸したハンドルを落とす。`gate_open`
/// と仕事の受け付けの間には何もないので、`body`が`a`を取り消すのは`a`が仕事を出した後である
/// (docs/spec/native.mdの「`blocking` の呼び出し」)。
#[test]
fn a_cancelled_blocking_call_resumes_after_its_job() {
    let src = format!(
        "{GATE}
extern \"C\" data Handle drop \"rs_handle_free\"
extern \"C\" symbol \"rs_handle_new\" handle_new : Int -> Int -> <IO, Panic> Handle
extern \"C\" blocking symbol \"rs_handle_wait\" handle_wait : Handle -> Int -> <IO, Async> (Int, Handle)
extern \"C\" symbol \"rs_frees\" frees : Int -> <IO> Int

wait_on : Int -> <IO, Panic, Async> Int
wait_on value =
  let h = handle_new 100021 value
  gate_open 100022
  let (v, h) = handle_wait h 100023
  drop h
  v

body : Unit -> <IO, Panic, Async> Unit
body () =
  let a = Async.start (fn () ->
    match try_io (fn () -> wait_on 5) with
      | Ok v -> println \"unreachable \\{{show v}}\"
      | Err e -> println \"\\{{show e.kind}}: \\{{e}}\")
  let _ = gate_wait 100022
  Async.cancel a
  gate_open 100023

main : Unit -> <IO, Panic, Async> Unit
main () =
  Async.scope (fn _ -> body ())
  println (show (frees 100021))
"
    );
    assert_eq!(run_real(&src, 1).0, "Cancelled: task was cancelled\n1\n");
}

/// 走っている仕事の後に取り消されたタスクでも、Cは写しに書き終える。ネイティブのコードの取り出しは、取り消しの起こしで
/// 答えを写しごと落とし、配列に書き戻さずに取り消しのIOの失敗を起こす。配列は巻き戻しで放されるので、書き戻すかどうかは
/// emlから見えない。検査モードの終わりの検査とAddressSanitizerが、写しも配列も漏れず、2度放されないことを確かめる
/// (docs/spec/native.mdの「Cの関数の呼び出し」)。
#[test]
fn a_cancelled_blocking_call_writes_its_array_back() {
    let src = format!(
        "import std.MutUnboxedArray
{GATE}
extern \"C\" blocking symbol \"rs_fill_gated\" fill_gated : MutUnboxedArray Int -> Int -> Int -> <IO, Async> (Unit, MutUnboxedArray Int)

fill : Unit -> <IO, Panic, Async> Unit
fill () =
  let m = MutUnboxedArray.make 3 0
  let ((), m) = fill_gated m 3 100013
  drop m

body : Unit -> <IO, Panic, Async> Unit
body () =
  let a = Async.start (fn () ->
    match try_io fill with
      | Ok () -> println \"unreachable\"
      | Err e -> println \"\\{{show e.kind}}: \\{{e}}\")
  let _ = gate_wait 100013
  Async.cancel a
  gate_open 100014

main : Unit -> <IO, Panic, Async> Unit
main () = body ()
"
    );
    assert_eq!(run_real(&src, 1).0, "Cancelled: task was cancelled\n");
    assert_eq!(rs_gate_wait(100015), 0, "C did not write the copy");
}

/// 本物の時計で`workers`個のworkerを使い、検査モード、次に速いモードで流す。どちらも通って同じ出力になることを
/// 確かめ、その出力を返す。
fn run_real_both(src: &str, workers: usize) -> String {
    let program = eml_test_support::lir(src);
    let outputs: Vec<String> = [CompileMode::Debug, CompileMode::Release]
        .into_iter()
        .map(|mode| {
            let config = RunConfig::new(Clock::real())
                .with_mode(mode)
                .with_control(Arc::new(Control::new(Limits {
                    workers,
                    ..Limits::default()
                })))
                .with_job_budget(Duration::from_millis(20));
            let host = capture();
            let out = host.output();
            execute(&program, &linked_all(&program), &config, host.into_ref())
                .unwrap_or_else(|error| panic!("{mode:?}: {error}"));
            out.contents()
        })
        .collect();
    assert_eq!(
        outputs[0], outputs[1],
        "the fast mode printed something else"
    );
    outputs[0].clone()
}

/// 同じ配列を同期の呼び出しと`blocking`の呼び出しに渡し、Cが受けた位置が同じかを出す。
fn same_position(elements: usize) -> String {
    format!(
        "import std.Async (Async)
import std.Async
import std.MutUnboxedArray
import std.UnboxedArray

extern \"C\" pure symbol \"rs_ptr\" at : UnboxedArray Int -> Int
extern \"C\" blocking symbol \"rs_ptr\" at_blocking : UnboxedArray Int -> <IO, Async> Int

main : Unit -> <IO, Panic, Async> Unit
main () =
  let a = MutUnboxedArray.freeze (MutUnboxedArray.make {elements} 0)
  let p = at a
  println (show (p == at_blocking a))
"
    )
}

/// 大きい物体のページにある配列は、写さずにその位置を貸す (docs/spec/native.mdの「`blocking` の呼び出し」)。
#[test]
fn a_blocking_call_receives_a_large_array_itself() {
    let src = same_position(10_000);
    assert_eq!(run_both(&src), "True\n");
    assert_eq!(run_real_both(&src, 1), "True\n");
}

/// 小さい物体のページにある配列は、写しを渡す (docs/spec/native.mdの「`blocking` の呼び出し」)。
#[test]
fn a_blocking_call_receives_a_copy_of_a_small_array() {
    let src = same_position(3);
    assert_eq!(run_both(&src), "False\n");
    assert_eq!(run_real_both(&src, 1), "False\n");
}

/// プールのスレッドでCが貸した大きい配列に書いた値は、取り出しの後に呼び手が読む同じ配列にある。
#[test]
fn a_blocking_call_fills_a_large_array_on_the_pool() {
    let src = "\
import std.Async (Async)
import std.Async
import std.MutUnboxedArray

extern \"C\" blocking symbol \"rs_fill\" fill : MutUnboxedArray Float -> Int -> Float -> <IO, Async> (Unit, MutUnboxedArray Float)

main : Unit -> <IO, Panic, Async> Unit
main () =
  let m = MutUnboxedArray.make 10000 0.0
  let ((), m) = fill m 10000 1.5
  let (x, m) = MutUnboxedArray.read m 0
  let (y, m) = MutUnboxedArray.read m 9999
  drop m
  println \"\\{show x} \\{show y}\"
";
    assert_eq!(run_real_both(src, 1), "0.0 14998.5\n");
}

/// Cに貸した大きい配列のページを留めている間に、同じworkerのほかのタスクが文字列と配列を確保して落とし、それから
/// Cに書かせる。Cが書いた値は、取り出しの後に呼び手が読む同じ配列にあり、検査モードの終わりの検査も通る。
#[test]
fn another_task_allocates_while_a_blocking_call_writes_a_large_array() {
    let src = format!(
        "import std.MutUnboxedArray
import std.String
import std.UnboxedArray
{GATE}
extern \"C\" blocking symbol \"rs_fill_gated\" fill_gated : MutUnboxedArray Int -> Int -> Int -> <IO, Async> (Unit, MutUnboxedArray Int)

fill : Unit -> <IO, Panic, Async> (Int, Int)
fill () =
  let m = MutUnboxedArray.make 10000 0
  let ((), m) = fill_gated m 10000 100130
  let (x, m) = MutUnboxedArray.read m 0
  let (y, m) = MutUnboxedArray.read m 9999
  drop m
  (x, y)

churn : Int -> Int -> <Panic> Int
churn k acc =
  if k == 0 then acc
  else
    let s = show k ++ \"!\"
    let a = MutUnboxedArray.freeze (MutUnboxedArray.make 300 k)
    churn (k - 1) (acc + String.byte_length s + UnboxedArray.length a)

body : Unit -> <IO, Panic, Async> Unit
body () =
  let a = Async.start fill
  let b = Async.start (fn () ->
    let _ = gate_wait 100130
    let n = churn 200 0
    gate_open 100131
    n)
  let n = Async.await b
  let (x, y) = Async.await a
  println \"\\{{show n}} \\{{show x}} \\{{show y}}\"
  let _ = gate_wait 100132
  ()

main : Unit -> <IO, Panic, Async> Unit
main () = body ()
"
    );
    assert_eq!(run_real_both(&src, 1), "60692 1 10000\n");
}

/// 文字列の引数の位置を同期の呼び出しと`blocking`の呼び出しで比べ、`blocking`の呼び出しが読んだバイトの和を出す。
const TEXT_AT: &str = "\
import std.Async (Async)
import std.Async
import std.String

extern \"C\" pure symbol \"rs_ptr\" at : String -> Int
extern \"C\" blocking symbol \"rs_ptr\" at_blocking : String -> <IO, Async> Int
extern \"C\" blocking symbol \"rs_bytes_sum\" sum_blocking : String -> Int -> <IO, Async> Int

grow : Int -> String -> <Panic> String
grow k s = if k == 0 then s else grow (k - 1) (s ++ s)

read : String -> <IO, Panic, Async> Unit
read s =
  let p = at s
  let same = p == at_blocking s
  println \"\\{show same} \\{show (sum_blocking s (String.byte_length s))}\"
";

/// 大きい定数の文字列は凍結した塊にあり、そのページを留めて貸す (docs/spec/object-model.mdの「ページの留め」)。
#[test]
fn a_blocking_call_reads_a_large_constant_string() {
    let src = format!(
        "{TEXT_AT}
main : Unit -> <IO, Panic, Async> Unit
main () = read \"{}\"
",
        "ab".repeat(1024)
    );
    assert_eq!(run_both(&src), "True 199680\n");
    assert_eq!(run_real_both(&src, 1), "True 199680\n");
}

/// 受け付けの取り消しの地点で投げるタスクは、大きい配列のページを留めた仕事を走らせずに落とす。留めはそのとき
/// 落ちるので、runが終わってヒープを放した後、ページは取り置かれていない (docs/spec/native.mdの「`blocking` の呼び出し」)。
#[test]
fn a_job_dropped_at_the_cancellation_point_releases_its_pin() {
    let src = "\
import std.Async (Async)
import std.Async
import std.MutUnboxedArray
import std.UnboxedArray

extern \"C\" symbol \"rs_publish\" publish : UnboxedArray Int -> Int -> <IO> Int
extern \"C\" blocking symbol \"rs_publish\" publish_blocking : UnboxedArray Int -> Int -> <IO, Async> Int

main : Unit -> <IO, Panic, Async> Unit
main () =
  let a = MutUnboxedArray.freeze (MutUnboxedArray.make 10000 0)
  let _ = publish a 100133
  let r = try_io (fn () -> Async.scope (fn s ->
    Async.cancel_scope s
    publish_blocking a 100134))
  match r with
    | Ok _ -> println \"unreachable\"
    | Err e -> println (show e.kind)
";
    let program = eml_test_support::lir(src);
    for mode in [CompileMode::Debug, CompileMode::Release] {
        let control = RunConfig::new(Clock::virtual_time()).control;
        let (out, result) = run_mode(&program, mode, control);
        result.unwrap_or_else(|error| panic!("{mode:?}: {error}"));
        assert_eq!(out, "Cancelled\n", "{mode:?}");
        let at = published(100133).expect("the synchronous call did not publish");
        assert!(
            !eml_heap::PagePin::parked(at as usize),
            "{mode:?}: the dropped job left its page parked"
        );
        assert_eq!(published(100134), None, "{mode:?}: C ran");
    }
}

#[test]
fn c_calls_on_two_workers() {
    // `par`の右の子はCの関数を呼び、ハンドルを作って捨てる。ほかのworkerが子を取れば、Cの関数もそのworkerで呼ぶ。
    // dtorはハンドルを解放したworkerで走る
    let src = "\
import std.Par

extern \"C\" pure symbol \"rs_abs\" abs : Int -> Int
extern \"C\" data Handle drop \"rs_handle_free\"
extern \"C\" pure symbol \"rs_handle_new\" handle_new : Int -> Int -> <Panic> Handle
extern \"C\" pure symbol \"rs_handle_get\" handle_get : Handle -> (Int, Handle)
extern \"C\" symbol \"rs_frees\" frees : Int -> <IO> Int

work : Int -> <Panic> Int
work n =
  let h = handle_new 100004 n
  let (v, h) = handle_get h
  drop h
  abs (0 - v)

main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> work 1) (fn () -> work 2)
  println (show (a + b))
  println (show (frees 100004))
";
    // 右の子をほかのworkerが取るかはスケジュールで決まり、`Finished`はそれを数えないので、置いたことは
    // 確かめない (docs/spec/native.mdの「実行の始めと終わり」)
    let (out, _) = run_both_on(&eml_test_support::lir(src), 2);
    assert_eq!(out, "3\n2\n");
}

/// 最初に`start`したタスクはworker 1に置かれ、そのworkerのdriverのプールで仕事が走る (docs/spec/tasks.mdの
/// 「`Async`のタスク」)。タスクは置いたworkerから動かないので、worker 1で動き続ける。
#[test]
fn a_blocking_call_runs_on_the_driver_of_worker_one() {
    let src = format!(
        "{BLOCKING}
body : Unit -> <IO, Panic, Async> Unit
body () =
  let t = Async.start (fn () -> sub 7 2)
  println (show (Async.await t))

main : Unit -> <IO, Panic, Async> Unit
main () = body ()
"
    );
    let (out, finished) = run_real(&src, 2);
    assert_eq!(out, "5\n");
    assert_eq!(finished.placed_tasks, 1, "{finished:?}");
    assert_eq!(finished.stats.completions, 1, "{finished:?}");
}

/// ほかのworkerのタスクに渡した大きい文字列も、そのページを留めて貸す。物体はworker 0のヒープにあり、留めは
/// worker 1が取る (docs/spec/object-model.mdの「ページの留め」)。
#[test]
fn a_blocking_call_reads_a_large_string_shared_with_another_worker() {
    let src = format!(
        "{TEXT_AT}
body : Unit -> <IO, Panic, Async> Unit
body () =
  let s = grow 10 \"ab\"
  Async.await (Async.start (fn () -> read s))

main : Unit -> <IO, Panic, Async> Unit
main () = body ()
"
    );
    assert_eq!(run_real_both(&src, 2), "True 199680\n");
}

/// runを致命的な誤りで終えるテスト。致命的な誤りの道のテストはmodule `fatal`に置く
/// (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
mod fatal {
    use eml_jit::NativeMachine;
    use eml_test_support::on_run_thread;

    use super::*;
    use crate::common::c::{rs_frees, rs_gate_open};
    use crate::common::native::options;

    #[test]
    fn an_uncaught_range_panic_is_a_runtime_error_at_the_call() {
        let src = format!(
            "{ADD}
main : Unit -> <IO, Panic> Unit
main () = println (show (add 1 2147483648))
"
        );
        let program = eml_test_support::lir(&src);
        for mode in [CompileMode::Debug, CompileMode::Release] {
            let control = RunConfig::new(Clock::virtual_time()).control;
            let (out, result) = run_mode(&program, mode, control);
            assert_eq!(out, "");
            let error = result.expect_err("the panic is not caught");
            assert_eq!(
                error.to_string(),
                "panicked: argument 2 of `Main.add` does not fit in C `int32_t`: 2147483648\n  at test.em:4:26",
                "{mode:?}"
            );
        }
    }

    /// `b`の`Panic`でスコープが失敗すると、`run`は`a`を取り消し、`a`の仕事が終わるまで待ってから`Panic`を起こし直す。
    /// runは止まらないので静止にも予算にも届かない。鍵を外から開けなければ、このrunは終わらない
    /// (docs/spec/unsafe.mdの「`blocking`の宣言」)。取り消しと完了のどちらが先に当たっても、ハンドルは1回だけ壊れる。
    #[test]
    fn a_failing_scope_waits_for_its_cancelled_blocking_call() {
        let src = format!(
        "{GATE}
extern \"C\" data Handle drop \"rs_handle_free\"
extern \"C\" symbol \"rs_handle_new\" handle_new : Int -> Int -> <IO, Panic> Handle
extern \"C\" blocking symbol \"rs_handle_wait\" handle_wait : Handle -> Int -> <IO, Async> (Int, Handle)

wait_on : Int -> <IO, Panic, Async> Int
wait_on value =
  let h = handle_new 100024 value
  gate_open 100025
  let (v, h) = handle_wait h 100026
  drop h
  v

body : Unit -> <IO, Panic, Async> Unit
body () =
  let a = Async.start (fn () -> wait_on 5)
  let b = Async.start (fn () ->
    let _ = gate_wait 100025
    gate_open 100027
    (panic \"boom\" : Unit))
  println (show (Async.await a))
  Async.await b

main : Unit -> <IO, Panic, Async> Unit
main () = body ()
"
    );
        let program = eml_test_support::lir(&src);
        let host = capture();
        let out = host.output();
        let config = RunConfig::new(Clock::real())
            .with_mode(CompileMode::Debug)
            .with_job_budget(Duration::from_millis(20));
        on_run_thread(|| {
            let mut machine = NativeMachine::new(&config, host.into_ref());
            let loaded = machine.load(&program, &linked_all(&program)).unwrap();
            // `b`が`panic`を呼ぶ直前に開く合図を待ってから、`a`の鍵を開ける
            let opener = std::thread::spawn(|| {
                assert_eq!(rs_gate_wait(100027), 0, "the task never signalled");
                // 取り消された待ちが仕事の完了の前に再開していれば、巻き戻しがもうハンドルを壊している
                assert_eq!(
                    rs_frees(100024),
                    0,
                    "the cancelled wait resumed before its job"
                );
                rs_gate_open(100026);
            });
            let result = machine.run(loaded, options());
            opener.join().unwrap();
            let error = result.unwrap_err();
            assert!(!error.interrupted(), "{error:?}");
            assert!(error.to_string().starts_with("panicked: boom"), "{error}");
            assert_eq!(rs_frees(100024), 1);
            machine.close();
        });
        assert_eq!(out.contents(), "");
    }
}

/// `program`を`session`に、このファイルのCの関数でつないで追記する。
fn extend_linked(
    session: &mut eml_jit::NativeSession,
    program: &Trusted,
) -> Result<eml_jit::Loaded, eml_jit::LoadError> {
    // SAFETY: P2はテストが負う。どのプログラムも、同じ名前の関数を同じコードで書き、根を使わない。Cの表は P2 に入らず、
    // 違えば`extend`が何も書く前に`CMismatch`で断る
    unsafe { session.extend(program, &linked_all(program)) }
}

/// 検査モードと速いモードの空のセッションを順に作り、`f`に渡す。どのセッションも`f`の後で閉じ、漏れがないことを
/// 確かめる。セッションは呼ぶスレッドの上で動くので、`on_run_thread`のスレッドで作る。
fn with_sessions(f: impl Fn(&mut eml_jit::NativeSession, &eml_test_support::Capture) + Sync) {
    eml_test_support::on_run_thread(|| {
        for mode in [CompileMode::Debug, CompileMode::Release] {
            let host = capture();
            let out = host.output();
            let config = RunConfig::new(Clock::virtual_time()).with_mode(mode);
            let mut session = eml_jit::NativeSession::new(&config, host.into_ref());
            f(&mut session, &out);
            assert_eq!(
                session.close(eml_runtime::image::Census::Check),
                Ok(()),
                "{mode:?}"
            );
        }
    });
}

/// `Main.abs`で-5の絶対値を出力する`first`。
const ABS_FIRST: &str = "\
cfn \"Main.abs\" symbol \"rs_abs\" pure link [] (i64) -> i64
entry first
fn first() -> unit {
  let n.0: int = extern \"core.Prelude.Num Int.-\"(0, 5)
  let a.1: int = extern Main.abs(n.0)
  let s.2: obj = extern \"core.Prelude.Show Int.show\"(a.1)
  let u.3: unit = extern std.Prelude.println(s.2)
  return u.3
}
";

/// `Main.abs`で-7の絶対値を出力する`second`。
const ABS_SECOND: &str = "\
cfn \"Main.abs\" symbol \"rs_abs\" pure link [] (i64) -> i64
entry second
fn second() -> unit {
  let n.0: int = extern \"core.Prelude.Num Int.-\"(0, 7)
  let a.1: int = extern Main.abs(n.0)
  let s.2: obj = extern \"core.Prelude.Show Int.show\"(a.1)
  let u.3: unit = extern std.Prelude.println(s.2)
  return u.3
}
";

/// 同じCの関数を宣言する3つの追記は、どれも受け付けられる。3つ目は1つ目と同じプログラムで、debugのビルドは`first`を
/// 下ろし直して比べる。
#[test]
fn loading_the_same_c_function_twice_keeps_one_entry() {
    let programs = [ABS_FIRST, ABS_SECOND, ABS_FIRST].map(crate::common::native::program);
    with_sessions(|session, out| {
        let loaded: Vec<_> = programs
            .iter()
            .map(|program| {
                extend_linked(session, program).unwrap_or_else(|error| panic!("{error:?}"))
            })
            .collect();
        for loaded in loaded {
            session
                .run(loaded)
                .unwrap_or_else(|error| panic!("{error}"));
        }
        assert_eq!(out.contents(), "5\n7\n5\n");
    });
}

/// 知っている名前のCの関数かハンドルの型を別の宣言で読み込む追記は、どのビルドでも、何も書く前に`CMismatch`で断る。
/// マシンは元のままなので、前の`Loaded`も、同じプログラムのもう一度の追記も動く。
#[test]
fn a_redeclared_c_function_with_another_signature_is_a_mismatch() {
    let other = "\
cfn \"Main.abs\" symbol \"rs_abs\" pure link [] (i32) -> i32
entry other
fn other() -> unit {
  let a.0: int = extern Main.abs(5)
  let s.1: obj = extern \"core.Prelude.Show Int.show\"(a.0)
  let u.2: unit = extern std.Prelude.println(s.1)
  return u.2
}
";
    // ハンドルの型も名前で照らす。2つ目の宣言はdtorを持たない
    let handle = |drop: &str, f: &str| {
        format!(
            "\
chandle \"Main.Handle\"{drop} link []
cfn \"Main.new\" symbol \"rs_handle_new\" link [] (i64, i64) -> handle \"Main.Handle\"
entry {f}
fn {f}() -> unit {{
  let h.0: obj lin = extern Main.new(100040, 1)
  let u.1: unit = drop h.0
  return u.1
}}
"
        )
    };
    let first = crate::common::native::program(ABS_FIRST);
    let with_drop = crate::common::native::program(&handle(" drop \"rs_handle_free\"", "keep"));
    let other = crate::common::native::program(other);
    let without_drop = crate::common::native::program(&handle("", "lose"));
    with_sessions(|session, out| {
        let loaded = extend_linked(session, &first).unwrap();
        extend_linked(session, &with_drop).unwrap();
        assert_eq!(
            extend_linked(session, &other),
            Err(eml_jit::LoadError::CMismatch("Main.abs".to_string()))
        );
        assert_eq!(
            extend_linked(session, &without_drop),
            Err(eml_jit::LoadError::CMismatch("Main.Handle".to_string()))
        );
        assert!(session.is_usable());
        session
            .run(loaded)
            .unwrap_or_else(|error| panic!("{error}"));
        let again = extend_linked(session, &first).unwrap();
        session.run(again).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(out.contents(), "5\n5\n");
    });
}

/// Cの記号の名前空間はプログラムに1つで、moduleは記号を1度だけ宣言する。ハンドルの型のdtorの記号を関数としても
/// 宣言でき、dtorも関数の呼び出しも同じCの関数に届く (docs/spec/native.mdの「Cの関数の呼び出し」)。
#[test]
fn a_dtor_and_a_function_share_a_c_symbol() {
    let src = "\
extern \"C\" data Handle drop \"rs_handle_free\"
extern \"C\" symbol \"rs_handle_new\" handle_new : Int -> Int -> <IO, Panic> Handle
extern \"C\" symbol \"rs_handle_free\" count_free : Int -> <IO> Unit
extern \"C\" symbol \"rs_frees\" frees : Int -> <IO> Int

main : Unit -> <IO, Panic> Unit
main () =
  let h = handle_new 100300 1
  drop h
  count_free (100300 * 4294967296)
  println (show (frees 100300))
";
    assert_eq!(run_both(src), "2\n");
}

/// 1つの記号を2つのシグネチャで宣言でき、どの呼び出しもその宣言のシグネチャで呼ぶ。`rs_sub_i32`は`int32_t`を受けるので、
/// `int64_t`で渡した引数の下の32ビットを読む。`rs_add_i32`は呼んだ回数を数えるテストが使うので、ここでは使わない。
#[test]
fn one_c_symbol_is_called_with_two_signatures() {
    let src = "\
extern \"C\" pure symbol \"rs_sub_i32\" sub : Int as int32_t -> Int as int32_t -> <Panic> Int as int32_t
extern \"C\" pure symbol \"rs_sub_i32\" sub_wide : Int -> Int -> Int as int32_t

main : Unit -> <IO, Panic> Unit
main () =
  println (show (sub 8 3))
  println (show (sub_wide 44 2))
";
    assert_eq!(run_both(src), "5\n42\n");
}

/// lib APIで作った`Trusted`は、ソースの診断を通らない。`eml_`で始まるCの記号を持つプログラムは、何も宣言する前に
/// JITのホストが内部の誤りで断り、誤りはその記号を持つ宣言を名指す。断らなければ、マシンの記号の表がエントリの記号を隠すことになる。
#[test]
fn a_reserved_c_symbol_in_a_trusted_program_is_refused() {
    let program = crate::common::native::program(
        "\
cfn \"Main.f\" symbol \"eml_fatal\" pure link [] (i64) -> i64
entry entry$main
fn entry$main() -> unit {
  let a.0: int = extern Main.f(5)
  return ()
}
",
    );
    let (_, callee) = calls()
        .into_iter()
        .find(|(symbol, _)| *symbol == "rs_abs")
        .expect("rs_abs is a call");
    let linked = linked(&program, &[("eml_fatal", callee)], &[]);
    let mut machine =
        eml_jit::NativeMachine::new(&RunConfig::new(Clock::virtual_time()), capture().into_ref());
    assert_eq!(
        machine.load(&program, &linked),
        Err(eml_jit::LoadError::CSymbol {
            name: "Main.f".to_string(),
            symbol: "eml_fatal".to_string(),
        })
    );
    machine.close();
    let error = execute(
        &program,
        &linked,
        &RunConfig::new(Clock::virtual_time()),
        capture().into_ref(),
    )
    .expect_err("the load is refused");
    insta::assert_snapshot!(error, @"internal error: the C symbol of a declaration is reserved or malformed in `Main.f`");
    // 何も書く前に断るので、セッションは使えるままで、後の追記を受け付ける
    let first = crate::common::native::program(ABS_FIRST);
    with_sessions(|session, out| {
        // SAFETY: P2はテストが負う。このプログラムは根を使わず、読み込みで断られる
        let refused = unsafe { session.extend(&program, &linked) };
        assert_eq!(
            refused.err(),
            Some(eml_jit::LoadError::CSymbol {
                name: "Main.f".to_string(),
                symbol: "eml_fatal".to_string(),
            })
        );
        assert!(session.is_usable());
        let loaded = extend_linked(session, &first).unwrap();
        session
            .run(loaded)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(out.contents(), "5\n");
    });
}

/// 同じ記号は1つのアドレスに解決する。プログラムの中で2つのアドレスに結んだ`Linked`は`LinkMismatch`で、前の追記が
/// 表に足した記号を別のアドレスに結ぶ追記は`CMismatch`で、何も書く前に断る。
#[test]
fn a_c_symbol_bound_to_two_addresses_is_refused() {
    let two = "\
cfn \"Main.abs\" symbol \"rs_abs\" pure link [] (i64) -> i64
cfn \"Main.again\" symbol \"rs_abs\" pure link [] (i64) -> i64
entry two
fn two() -> unit {
  let a.0: int = extern Main.abs(5)
  let b.1: int = extern Main.again(a.0)
  return ()
}
";
    let again = "\
cfn \"Main.again\" symbol \"rs_abs\" pure link [] (i64) -> i64
entry again
fn again() -> unit {
  let a.0: int = extern Main.again(5)
  return ()
}
";
    let calls = calls();
    let call = |symbol: &str| {
        let &(_, callee) = calls
            .iter()
            .find(|(name, _)| *name == symbol)
            .unwrap_or_else(|| panic!("no call `{symbol}`"));
        callee
    };
    // `rs_abs`の記号を、同じ署名の`rs_frees`のアドレスにも結ぶ
    let bound = |program: &Program, callees: &[&str]| {
        let calls = program
            .c_functions
            .iter()
            .zip(callees)
            .map(|(function, symbol)| (function.clone(), call(symbol)))
            .collect();
        // SAFETY: どの呼ぶ先も`(i64) -> i64`のRustの関数で、プロセスの間ずっとある。このテストのプログラムは読み込みで
        // 断られ、どれも呼ばない
        unsafe { Linked::new(calls, Vec::new()) }
    };
    let two = crate::common::native::program(two);
    let again = crate::common::native::program(again);
    let first = crate::common::native::program(ABS_FIRST);
    let two_bound = bound(&two, &["rs_abs", "rs_frees"]);
    let again_bound = bound(&again, &["rs_frees"]);
    with_sessions(|session, out| {
        // SAFETY: P2はテストが負う。どのプログラムも根を使わない
        let refused = unsafe { session.extend(&two, &two_bound) };
        assert_eq!(refused.err(), Some(eml_jit::LoadError::LinkMismatch));
        let loaded = extend_linked(session, &first).unwrap();
        // SAFETY: 上と同じ
        let refused = unsafe { session.extend(&again, &again_bound) };
        assert_eq!(
            refused.err(),
            Some(eml_jit::LoadError::CMismatch("Main.again".to_string()))
        );
        assert!(session.is_usable());
        session
            .run(loaded)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(out.contents(), "5\n");
    });
}

/// `CMismatch`で断った追記の後も、新しいプログラムの追記は受け付けられ、そのプログラムが動く。
#[test]
fn a_later_append_runs_after_a_c_mismatch() {
    let first = crate::common::native::program(ABS_FIRST);
    let other = crate::common::native::program(&ABS_SECOND.replace("(i64) -> i64", "(i32) -> i32"));
    let fresh = crate::common::native::program(
        "\
entry fresh
fn fresh() -> unit {
  let s.0: obj = const \"fresh\"
  let u.1: unit = extern std.Prelude.println(s.0)
  return u.1
}
",
    );
    with_sessions(|session, out| {
        extend_linked(session, &first).unwrap();
        assert_eq!(
            extend_linked(session, &other),
            Err(eml_jit::LoadError::CMismatch("Main.abs".to_string()))
        );
        let loaded = extend_linked(session, &fresh).unwrap_or_else(|error| panic!("{error:?}"));
        session
            .run(loaded)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(out.contents(), "fresh\n");
    });
}

/// `blocking`の行の受け付けと取り出しの形は宣言から決まるので、同じプログラムを同じ`Linked`でもう一度追記しても、
/// 宣言は同じに比べられる。Cが書いた配列は、取り出しの後の組で受け取り直す同じ配列である。
#[test]
fn two_appends_of_a_blocking_row_compare_equal() {
    let src = format!(
        "import std.MutUnboxedArray
{BLOCKING}
extern \"C\" blocking symbol \"rs_fill\" fill : MutUnboxedArray Float -> Int -> Float -> <IO, Async> (Unit, MutUnboxedArray Float)

main : Unit -> <IO, Panic, Async> Unit
main () =
  let m = MutUnboxedArray.make 3 0.0
  let ((), m) = fill m 3 1.5
  let (x, m) = MutUnboxedArray.read m 2
  drop m
  println (show x)
  println (show (sub 7 2))
"
    );
    let program = eml_test_support::lir(&src);
    with_sessions(|session, out| {
        let loaded: Vec<_> = (0..2)
            .map(|_| extend_linked(session, &program).unwrap_or_else(|error| panic!("{error:?}")))
            .collect();
        for loaded in loaded {
            session
                .run(loaded)
                .unwrap_or_else(|error| panic!("{error}"));
        }
        assert_eq!(out.contents(), "3.0\n5\n3.0\n5\n");
    });
}
