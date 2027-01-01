//! 下ろしたコードのタスク。タスクの項は、`std.Async`の`start_task`、`resume_task`、`resume_io`をコンパイルした関数に
//! thunkを通して入る (docs/spec/native.mdの「タスク」、docs/spec/native.mdの「`Image`」)。後半は`std.Async`の
//! プログラムのテストで、補助は`common::native`にある (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
//! JITしたコードを動かすので、Miriでは流さない。
#![cfg(not(miri))]
use eml_cabi::Linked;
use eml_io::Clock;
use eml_jit::{LoadError, NativeMachine};
use eml_runtime::CompileMode;
use eml_runtime::RunConfig;
use eml_sched::config::Sched;
use eml_test_support::{lir, schedule_independent};

use crate::common::native::{
    agree_source, execute, host, native, native_checked, program, run, run_source_stats, run_stats,
};

/// emlのソース`source`を、検査モードと速いモードのネイティブのコードで流して出力を比べ、検査モードのネイティブのコードでも
/// 流す。ネイティブの出力を返す。
fn both(source: &str) -> String {
    agree_source(source);
    let (out, result) = run_source_stats(source);
    result.unwrap_or_else(|error| panic!("{error}"));
    out
}

/// 始めたタスクの閉包は、`start_task`の`Async`のhandlerの中で動く。タスクの最初の操作が`Async`の操作でも、handlerが
/// それを受けて待ちに入り、再開した継続が続きを動かす。`start`の`Door`が閉包をhandlerなしで呼べば、最初の`yield_now`は
/// handlerを見つけずに失敗する。
#[test]
fn a_task_whose_first_operation_is_async_runs_under_the_handler() {
    let source = "\
import std.Async (Async)
import std.Async

main : Unit -> <IO, Panic, Async> Unit
main () =
  let t = Async.start (fn () ->
    Async.yield_now ()
    println \"after the yield\"
    7)
  println \"started\"
  println (show (Async.await t))
";
    assert_eq!(both(source), "started\nafter the yield\n7\n");
}

/// 取り消しは、待たないループを途中で止めない。取り消されたタスクのループは最後の周まで回り、次の待ちで`Cancelled`を
/// 投げる。待つ操作を持つループは、取り消した後の最初の待ちで止まる (docs/spec/tasks.mdの「取り消しの届け方」)。
#[test]
fn a_cancelled_loop_stops_at_its_next_wait() {
    let source = "\
import std.Async (Async)
import std.Async

count : Int -> Int -> <Panic> Int
count n acc = if n == 0 then acc else count (n - 1) (acc + 1)

waits : Int -> Async.Scope -> <IO, Panic, Async> Unit
waits n s =
  if n == 0 then println \"finished\"
  else
    println \"round \\{show n}\"
    if n == 3 then Async.cancel_scope s else ()
    println (show (count 10000 0))
    Async.yield_now ()
    waits (n - 1) s

main : Unit -> <IO, Panic, Async> Unit
main () =
  let r = try_io (fn () ->
    Async.scope (fn s ->
      let t = Async.start_in s (fn () -> waits 5 s)
      Async.await t))
  match r with
    | Ok () -> println \"ok\"
    | Err e -> println (show e.kind)
";
    assert_eq!(
        both(source),
        "round 5\n10000\nround 4\n10000\nround 3\n10000\nCancelled\n"
    );
}

/// 取り消されたタスクの再開は、起こし`Cancelled`を受け取る。根のスコープは子のタスクの失敗で取り消され、眠っていた
/// もう1つの子は`Cancelled`で再開する。`sleep_ms`はそれを取り消しの失敗にし、子はそれを捕まえて出力する。`resume`の
/// `Door`が起こしを生のタグのまま`enum`の仮引数に渡さなければ、`sleep_ms`の`match`は`Cancelled`を見ない。
#[test]
fn a_cancelled_task_resumes_with_cancelled() {
    let source = "\
import std.Async (Async)
import std.Async

main : Unit -> <IO, Panic, Async> Unit
main () =
  Async.spawn (fn () ->
    match Async.try_all (fn () -> Async.sleep_ms 1000) with
      | Ok () -> println \"slept\"
      | Err e -> println \"woke: \\{show e}\")
  Async.spawn (fn () ->
    Async.sleep_ms 10
    panic \"boom\")
  println \"before\"
";
    agree_source(source);
    let (out, result) = run_source_stats(source);
    assert_eq!(
        out,
        "before\nwoke: IOFailed IOError { kind = Cancelled, message = \"task was cancelled\" }\n"
    );
    assert_eq!(
        result.map(|_| ()).map_err(|error| error.to_string()),
        Err("panicked: boom in `main`".to_string())
    );
}

/// テストのdriverのファイルの書きと読みは、受け付けでは終わらず、タスクは`park_io`で待ち、`resume_io`の`Door`で
/// 再開する。`resume_io`は継続に起こしと操作の番号の組を渡し、継続はその番号で記録を引いて (`op_writer`、
/// `op_reader`) 書き手と読み手と結果を取り出す。`Door`が番号を渡し違えれば、引いた記録は呼んだタスクのものでなく、
/// runは内部の誤りで止まる (docs/spec/tasks.mdの「操作の記録」)。
#[test]
fn a_task_resumed_from_an_operation_reads_its_number() {
    let source = "\
import std.Async (Async)
import std.Stream

main : Unit -> <IO, Panic, Async> Unit
main () =
  let w = Stream.create \"out.txt\"
  let w = Stream.write_line \"alpha\" w
  Stream.close_writer w
  let r = Stream.open \"out.txt\"
  let (text, r) = Stream.read_all r
  Stream.close r
  println text
";
    // 番号を渡し違えたrunは何も書かずに内部の誤りで止まるので、検査モードと速いモードの比べと出力の比べで落ちる
    agree_source(source);
    let (out, result) = run_source_stats(source);
    assert_eq!(out, "alpha\n\n");
    let stats = result.unwrap_or_else(|error| panic!("{error}"));
    // 書きと読みと、読みの終わりの空の読みの、少なくとも3つの完了を待って再開した
    assert!(stats.completions >= 3, "{stats:?}");
    assert!(stats.parks >= 3, "{stats:?}");
}

/// `std.Async`を読み込むプログラムだけが、タスクの項が入る3つの関数のthunkを持つ。`load`はそれをプログラムの関数と
/// 一緒に作り、種類の並びごとに1つである。`start_task`は`[i] -> [i]`、`resume_task`は`[ii] -> [i]`、`resume_io`は
/// `[iii] -> [i]`の並びを持つ。2つのプログラムはどちらも、根の項の入口`[] -> [i]`のthunkも持つ。
#[test]
fn the_task_door_thunks_are_made_only_for_a_program_with_std_async() {
    let thunks = |program: &eml_lir::Trusted| {
        let mut machine = NativeMachine::new(&RunConfig::new(Clock::virtual_time()), host());
        machine
            .load(program, &Linked::default())
            .unwrap_or_else(|error| panic!("{error:?}"));
        let mut names: Vec<String> = machine
            .symbols()
            .iter()
            .map(|symbol| symbol.name.clone())
            .filter(|name| name.starts_with("eml$thunk$"))
            .collect();
        names.sort();
        names
    };
    let plain = eml_test_support::lir("main : Unit -> <IO> Unit\nmain () = println \"plain\"\n");
    assert_eq!(thunks(&plain), ["eml$thunk$$i"]);
    let tasks = eml_test_support::lir(
        "import std.Async (Async)\n\nmain : Unit -> <IO, Async> Unit\nmain () = println \"tasks\"\n",
    );
    assert_eq!(
        thunks(&tasks),
        [
            "eml$thunk$$i",
            "eml$thunk$i$i",
            "eml$thunk$ii$i",
            "eml$thunk$iii$i"
        ]
    );
}

/// タスクの項が入る関数の仮引数のReprが決まった形と違えば、`load`はどのビルドでも何も作らずに断る。thunkは`argv`の語を
/// そのまま渡すので、起こしの生のタグが`tobj`の仮引数に届けば、物体として読まれうる。
#[test]
fn a_door_function_of_another_shape_is_refused() {
    let resume = |wake: &str| {
        format!(
            "\
entry entry$main
fn std.Async.resume_task(k.0: tobj, w.1: {wake}) -> unit {{
  decref k.0
  return ()
}}
fn entry$main() -> unit {{
  return ()
}}
"
        )
    };
    let load = |text: &str| {
        NativeMachine::new(&RunConfig::new(Clock::virtual_time()), host())
            .load(&program(text), &Linked::default())
            .map(|_| ())
    };
    assert_eq!(load(&resume("enum")), Ok(()));
    assert_eq!(
        load(&resume("int")),
        Err(LoadError::Door {
            function: "std.Async.resume_task".to_string()
        })
    );
}

/// `source`のプログラムを、`stack`バイトのworkerのスタックで、検査モード (`checked`) か速いモードのネイティブのコードで
/// 流す。runはcensusで終わり、検査モードでは終わりの検査が参照の数を確かめる。出力と結果を返す。
fn run_on_stack(
    source: &str,
    mode: CompileMode,
    stack: usize,
) -> (
    String,
    Result<eml_runtime::Finished, eml_runtime::RuntimeError>,
) {
    let program = eml_test_support::lir(source);
    let host = eml_test_support::capture();
    let out = host.output();
    let config = RunConfig::new(Clock::virtual_time()).with_mode(mode);
    let mut machine = NativeMachine::new(&config, host.into_ref());
    let loaded = machine
        .load(&program, &Linked::default())
        .unwrap_or_else(|error| panic!("{error:?}"));
    let options = eml_jit::Options {
        stack,
        ..crate::common::native::options()
    };
    let finished = machine.run(loaded, options);
    machine.close();
    (out.contents(), finished)
}

/// 深さ`n`の再帰の底でIOの失敗を上げ、`try_io`で受ける試みを、タスクの中で深さを2分して繰り返す。`c`は底に着いたかを
/// 記録する。底に着く最も深い`n`では、底のフレームはまだ`real`より上にあり、1つ深いフレームの入口は`real`を越える。
/// そこで上げたふつうの失敗は、`eml$raise`のフレームの下で`try_io`の節のエントリに入り、その入口の安全点が`real`を越えて
/// いるので、類`Task`のまま`ResourceLimit`を上げる。上限の失敗は上げていたふつうの失敗に置き換わる
/// (docs/spec/native.mdの「タスクの上限」)。
const NEST: &str = "\
import std.Async (Async)
import std.Async
import std.Atomic

dive : Atomic.Counter -> Int -> <IO, Panic> Int
dive c n =
  if n == 0 then
    Atomic.store 1 c
    fail_io Other \"bottom\"
  else 1 + dive c (n - 1)

attempt : Atomic.Counter -> Int -> <IO, Panic> (Bool, IOErrorKind)
attempt c n =
  Atomic.store 0 c
  match try_io (fn () -> dive c n) with
    | Ok _ -> (True, Other)
    | Err e -> (Atomic.load c == 1, e.kind)

grow : Atomic.Counter -> Int -> <IO, Panic> Int
grow c n =
  let (reached, _) = attempt c n
  if reached then grow c (n * 2) else n

search : Atomic.Counter -> Int -> Int -> <IO, Panic> Int
search c lo hi =
  if hi - lo <= 1 then lo
  else
    let mid = lo + (hi - lo) / 2
    let (reached, _) = attempt c mid
    if reached then search c mid hi else search c lo mid

main : Unit -> <IO, Panic, Async> Unit
main () =
  let t = Async.start (fn () ->
    let c = Atomic.new 0
    let (_, shallow) = attempt c 10
    let deepest = search c 0 (grow c 1024)
    let (reached, nested) = attempt c deepest
    let (_, again) = attempt c 10
    println \"shallow \\{show shallow}\"
    println \"deepest \\{show reached} \\{show nested}\"
    println \"after \\{show again}\")
  Async.await t
";

/// `real`より下の節のエントリで上げた失敗は入れ子になる。節のエントリは引数 (閉包、evidence、種類、文言) を所有したまま
/// 入口で上げるので、検査モードの終わりの検査とcensusが、どの引数も手放したことを確かめる。上限の失敗を受けた後の試みは、
/// 着地で`Task`に戻った類の下で、ふつうの失敗をそのまま受ける。
#[test]
fn a_raise_at_a_clause_entry_nests() {
    for mode in [CompileMode::Debug, CompileMode::Release] {
        let (out, finished) = run_on_stack(NEST, mode, 8 << 20);
        finished.unwrap_or_else(|error| panic!("{mode:?}: {error}"));
        assert_eq!(
            out, "shallow Other\ndeepest True ResourceLimit\nafter Other\n",
            "{mode:?}"
        );
    }
}

/// タスクが結果として預ける物体は、`finish_ok`の行がタスクのIDへ預けた印を付け (JG-6)、待つタスクがそれを受け取る。
/// 下ろしたコードは語を行に渡すだけで、所有の参照は行へ移る。検査モードの終わりの検査が、持ち主の表と参照の数を確かめる。
#[test]
fn a_deposited_object_reaches_the_awaiting_task() {
    let source = "\
import std.Async (Async)
import std.Async

main : Unit -> <IO, Panic, Async> Unit
main () =
  let t = Async.start (fn () ->
    Async.yield_now ()
    \"made in a task: \\{show 7}\")
  let u = Async.start (fn () -> [1, 2, 3])
  println (Async.await t)
  println (show (Async.await u))
";
    assert_eq!(both(source), "made in a task: 7\n[1, 2, 3]\n");
}

/// `root`のないプログラムのエントリが引数を取れば、`NativeMachine::run`はどちらのモードでも何も実行せずに、
/// 内部の誤りで断る。verifierはこのエントリの引数に規則を持たないので、断るのはrunの確かめだけである。断りが
/// なければ、本体は`exit 3`を実行する (docs/spec/lir.mdの「エンジンの約束」のR-17)。
#[test]
fn an_entry_with_parameters_is_refused_without_a_root() {
    let text = "\
entry entry$main
fn entry$main(borrowed s.0: obj) -> unit {
  let z.1: unit = extern std.Prelude.exit(3)
  return z.1
}
";
    assert_eq!(program(text).root, None);
    let (out, fast) = native(text);
    assert_eq!(out, "");
    let fast = fast.unwrap_err();
    assert!(
        fast.contains("the entry function takes parameters"),
        "{fast}"
    );
    let (out, checked) = native_checked(text);
    assert_eq!(out, "");
    let checked = checked.unwrap_err().to_string();
    assert!(
        checked.contains("the entry function takes parameters"),
        "{checked}"
    );
}

/// 始めの関数が`exit`すれば、runはその終了コードで終わり、エントリへは移らない。エントリは引数を`decref`して出力する
/// だけなので、エントリへ移ったrunは出力を残す (docs/spec/native.mdの「実行の始めと終わり」)。
#[test]
fn an_exit_in_the_start_function_skips_the_entry() {
    let text = "\
entry entry$main
root start
fn start() -> obj {
  let s.0: obj = const \"start\"
  let u.1: unit = extern std.Prelude.println(s.0)
  let x.2: tobj = extern std.Prelude.exit(3)
  decref x.2
  let t.3: obj = const \"handle\"
  return t.3
}
fn entry$main(t.0: obj) -> unit {
  decref t.0
  let s.1: obj = const \"entry\"
  let u.2: unit = extern std.Prelude.println(s.1)
  return u.2
}
";
    let (out, fast) = native(text);
    assert_eq!((out.as_str(), fast), ("start\n", Ok(Some(3))));
    let (out, checked) = native_checked(text);
    let checked = checked.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!((out.as_str(), checked.exit), ("start\n", Some(3)));
}

/// rowに`Async`を持つREPLの入力は、`main`と同じく始めの関数とエントリに分かれるので、1回だけ読み込むマシンでも
/// 根のタスクとして動く。runは入力のタスクが始めた子を待ってから終わり、値を書く入力のエントリが返す文字列は
/// 漏れずに放される。`let`の入力のエントリは根の`Task`から取った値を根に置き、runはきれいに終わる
/// (docs/spec/core-ir.mdの「REPLの入力」)。
#[test]
fn an_async_expression_input_runs_on_a_one_shot_machine() {
    for (input, expected) in [
        ("Async.spawn (fn () -> println \"child\")", "child\n"),
        ("Async.await (Async.start (fn () -> 41)) + 1", ""),
        ("let x = Async.await (Async.start (fn () -> 41))", ""),
    ] {
        let program = eml_test_support::lir_inputs(&["import std.Async", input]);
        assert!(program.root.is_some(), "{input}");
        // `let`の入力のエントリは、根の`Task`から取った値を根に置く
        let entry = eml_lir::text::write(&eml_test_support::erase_origins(&program));
        let stores =
            entry.contains("extern std.Async.root_result(") && entry.contains("prim root_set[2](");
        assert_eq!(stores, input.starts_with("let "), "{entry}");
        for config in [
            RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug),
            RunConfig::new(Clock::virtual_time()),
        ] {
            let (out, result) = execute(&program, &config);
            result.unwrap_or_else(|error| panic!("{input}: {error}"));
            assert_eq!(out, expected, "{input}");
        }
    }
}

/// 離れたスコープへの`start_in`は、panic `the scope is closed`を起こし、`try_panic`がそれを受ける。行は
/// 閉包を呼ばずに手放すので、検査モードの終わりの検査とcensusが何も残っていないことを確かめる
/// (docs/spec/tasks.mdの「`Async`のタスク」)。
#[test]
fn a_start_in_a_left_scope_panics_with_the_pinned_text() {
    let source = "\
import std.Async (Async)
import std.Async

main : Unit -> <IO, Panic, Async> Unit
main () =
  let s = Async.scope (fn s ->
    let t = Async.start_in s (fn () -> \"in scope\")
    println (Async.await t)
    s)
  match try_panic (fn () -> Async.start_in s (fn () -> \"never\")) with
    | Ok t -> println (Async.await t)
    | Err m -> println \"panicked: \\{m}\"
";
    assert_eq!(both(source), "in scope\npanicked: the scope is closed\n");
}

/// `par`と`std.Async`を両方持つプログラムでは、`start`の`Door`と`job`の`Door`がどちらもある。始めたタスクは、
/// `start`の`Door`の`start_task`を通って`Async`のhandlerの中で動くので、最初の操作が`yield_now`でも続きを動かす。
/// `start`の`Door`に`job`の`Door`を渡せば、閉包をhandlerなしで呼び、`yield_now`はhandlerを見つけずに失敗する
/// (docs/spec/native.mdの「`Image`」)。
#[test]
fn a_task_in_a_program_with_par_runs_under_the_handler() {
    let source = "\
import std.Async (Async)
import std.Async
import std.Par

main : Unit -> <IO, Panic, Async> Unit
main () =
  let (a, b) = Par.par (fn () -> 1 + 2) (fn () -> 3 * 4)
  let t = Async.start (fn () ->
    Async.yield_now ()
    println \"after the yield\"
    a + b)
  println \"started\"
  println (show (Async.await t))
";
    assert_eq!(both(source), "started\nafter the yield\n15\n");
}

/// スコープに属するタスクが`shield`の中でそのスコープを待つと、どのタスクも進めず、runはデッドロックで止まる。
/// 誤りはどの関数も名指さない (docs/spec/scheduler.mdの「誤り、止めること、終わり」)。
#[test]
fn a_deadlock_ends_the_run_with_the_pinned_error() {
    let source = "\
import std.Async (Async)

main : Unit -> <IO, Panic, Async> Unit
main () =
  println \"before\"
  Async.scope (fn s ->
    Async.spawn_in s (fn () -> Async.shield (fn () -> Async.drain_within 10 s)))
  println \"unreachable\"
";
    agree_source(source);
    let (out, result) = run_source_stats(source);
    assert_eq!(out, "before\n");
    assert_eq!(
        result.map(|_| ()).map_err(|error| error.to_string()),
        Err("deadlock: every task is waiting and no timer is pending".to_string())
    );
}

/// 検査モードと速いモードで流し、どちらも成功して同じ標準出力を返すことを確かめて、その出力を返す。
fn run_both(src: &str) -> String {
    let (checked, result) = run(src);
    result.unwrap_or_else(|error| panic!("the checked run failed: {error}"));
    let (fast, result) = execute(&lir(src), &RunConfig::new(Clock::virtual_time()));
    result.unwrap_or_else(|error| panic!("the fast run failed: {error}"));
    assert_eq!(fast, checked, "the fast mode printed something else");
    checked
}

#[test]
fn scope_returns_the_value_of_its_body() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () = println (show (Async.scope (fn _ -> 41 + 1)))
";
    assert_eq!(run_both(src), "42\n");
}

/// rowに`Async`を持つ`main`は、runの根のタスクとして動く。runは、待たれていない子が終わるまで終わらない。
#[test]
fn main_is_the_root_task() {
    let body = "  Async.spawn (fn () ->
    Async.sleep_ms 10
    println \"late\")
  println \"main\"";
    for row in [
        "<Async>",
        "<IO, Async>",
        "<Panic, Async>",
        "<IO, Panic, Async>",
    ] {
        // タスクを始める操作はどれも`IO`を求めるので、`IO`のない`main`は何もせずに終わる
        let (body, expected) = if row.contains("IO") {
            (body, "main\nlate\n")
        } else {
            ("  ()", "")
        };
        let src = format!(
            "import std.Async (Async)\nimport std.Async\nmain : Unit -> {row} Unit\nmain () =\n{body}\n"
        );
        assert_eq!(run_both(&src), expected, "{row}");
    }
    let point_free = format!(
        "import std.Async (Async)\nimport std.Async\nmain : Unit -> <IO, Async> Unit\nmain = fn () ->\n{body}\n"
    );
    assert_eq!(run_both(&point_free), "main\nlate\n");
}

/// 根のタスクは、本体が始めた子と、子が始めた孫を待ってから終わる。孫も同じ根のスコープに入る。seedの方針は実行待ちの
/// 列から乱数で選ぶので、出力の順がスケジュールによらないように、`b`を出力するタスクは`a`を出力した後で始める。
const TWO_CHILDREN: &str = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  println \"main\"
  Async.spawn (fn () ->
    println \"a\"
    Async.spawn (fn () -> println \"b\"))
";

#[test]
fn run_waits_for_the_tasks_started_in_its_scope() {
    assert_eq!(run_both(TWO_CHILDREN), "main\na\nb\n");
}

/// seedの方針でも、出力とスケジュールによらない`RunStats`は逐次と同じである。
#[test]
fn the_seeded_runs_agree_with_the_sequential_run() {
    let program = lir(TWO_CHILDREN);
    let checked = || RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
    let (out, sequential) = execute(&program, &checked());
    let sequential = sequential.expect("the sequential run");
    for seed in [1, 2026] {
        let (seeded_out, seeded) = execute(&program, &checked().with_sched(Sched::Seeded(seed)));
        let seeded = seeded.unwrap_or_else(|error| panic!("seed {seed}: {error}"));
        assert_eq!(seeded_out, out, "seed {seed}");
        assert_eq!(
            schedule_independent(seeded),
            schedule_independent(sequential),
            "seed {seed}"
        );
    }
}

/// 相手が終わる前の`await`は継続だけになって待ち、終わった後の`await`もいつも継続を渡してから再開する。
#[test]
fn await_returns_the_value_before_and_after_the_task_ends() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let before = Async.start (fn () -> \"x\")
  println (Async.await before)
  let after = Async.start (fn () -> \"x\")
  Async.yield_now ()
  println (Async.await after)
";
    assert_eq!(run_both(src), "x\nx\n");
}

/// `yield_now`は実行待ちの列の後ろへ回るので、逐次の方針では3つのタスクが順に1行ずつ出力する。
#[test]
fn yield_now_takes_turns() {
    let src = "\
import std.Async (Async)
import std.Async
twice : String -> Unit -> <IO, Async> Unit
twice name () =
  println (name ++ \"1\")
  Async.yield_now ()
  println (name ++ \"2\")
  Async.yield_now ()
main : Unit -> <IO, Panic, Async> Unit
main () =
  Async.spawn (twice \"a\")
  Async.spawn (twice \"b\")
  Async.spawn (twice \"c\")
";
    assert_eq!(run_both(src), "a1\nb1\nc1\na2\nb2\nc2\n");
}

/// 待たないタスクの`MutArray`の結果は、ハンドルを落とした知らせでセルを放すときに落ちる。
#[test]
fn an_unawaited_lin_result_does_not_leak() {
    let src = "\
import std.Async
import std.MutArray
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  drop (Async.start (fn () -> MutArray.make 3 \"a\"))
  println \"started\"
";
    assert_eq!(run_both(src), "started\n");
}

/// `Lin`の結果はthunkに包まず、値のまま預かる行を通って`await`に届く。
#[test]
fn await_returns_a_lin_result() {
    let src = "\
import std.Async
import std.MutArray
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () -> MutArray.empty ())
  let m : MutArray String = Async.await t
  let (n, m) = MutArray.length m
  drop m
  println (show n)
";
    assert_eq!(run_both(src), "0\n");
}

/// タスクの結果は`finish_ok`が預ける前に印を付ける。`Int`は即値で印が要らず、`String`の物体は1つ印を付ける。
#[test]
fn a_task_result_is_marked_before_it_is_deposited() {
    let program = |result: &str, print: &str| {
        format!(
            "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () -> {result})
  println {print}
"
        )
    };
    let int = program("1", "(show (Async.await t))");
    let string = program("\"a\" ++ show 1", "(Async.await t)");
    let (out, stats) = run_stats(&int);
    assert_eq!(out, "1\n");
    assert_eq!(stats.expect("the checked run").shared_objects, 0);
    let (out, stats) = run_stats(&string);
    assert_eq!(out, "a1\n");
    assert_eq!(stats.expect("the checked run").shared_objects, 1);
    assert_eq!(run_both(&int), "1\n");
    assert_eq!(run_both(&string), "a1\n");
}

/// スコープの最初の失敗より後の失敗だけを`dropped_failures`に数える。失敗する子が2つなら、1つが残らない。
#[test]
fn the_second_failure_of_a_scope_is_counted_as_dropped() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let r = try_panic (fn () ->
    Async.scope (fn _ ->
      Async.spawn (fn () -> panic \"one\")
      Async.spawn (fn () -> panic \"two\")))
  match r with
    | Ok () -> println \"ok\"
    | Err _ -> println \"failed\"
";
    let (out, stats) = run_stats(src);
    let stats = stats.expect("the checked run");
    assert_eq!(out, "failed\n");
    assert_eq!(stats.dropped_failures, 1);
    assert_eq!(stats.tasks, 3);
}

/// 本体が2つの子を始めて両方を待つと、タスクは3つ、継続を渡す待ちは2つである。`shared_objects`は、始めるときの
/// `share`が数える。4つの欄はseedによらない。
#[test]
fn the_task_counts_do_not_depend_on_the_schedule() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let x = \"a\" ++ show 1
  let y = \"b\" ++ show 2
  let a = Async.start (fn () -> x)
  let b = Async.start (fn () -> y)
  println (Async.await a)
  println (Async.await b)
";
    let program = lir(src);
    let checked = || RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
    let (out, sequential) = execute(&program, &checked());
    let sequential = sequential.expect("the sequential run");
    assert_eq!(out, "a1\nb2\n");
    assert_eq!(sequential.tasks, 3);
    assert_eq!(sequential.parks, 2);
    assert_eq!(sequential.dropped_failures, 0);
    assert!(sequential.shared_objects > 0);
    for seed in [1, 2026] {
        let (seeded_out, seeded) = execute(&program, &checked().with_sched(Sched::Seeded(seed)));
        let seeded = seeded.unwrap_or_else(|error| panic!("seed {seed}: {error}"));
        assert_eq!(seeded_out, out, "seed {seed}");
        let (a, b) = (seeded, sequential);
        assert_eq!(
            (a.tasks, a.parks, a.dropped_failures, a.shared_objects),
            (b.tasks, b.parks, b.dropped_failures, b.shared_objects),
            "seed {seed}"
        );
    }
}

/// 落としたハンドルのタスクが継続で待っていれば、受け箱の処理が待ちを外して`Cancelled`で再開する。実行待ちの列に
/// いる`yield_now`のタスクは、再開するときに`Cancelled`を受ける。逐次の方針の数を固定する。
#[test]
fn a_dropped_handle_cancels_a_parked_task() {
    let src = "\
import std.Async (Async)
import std.Async
forever : Unit -> <IO, Async> Int
forever () =
  Async.yield_now ()
  forever ()
main : Unit -> <IO, Panic, Async> Unit
main () =
  let t = Async.start (fn () -> Async.await (Async.start forever))
  Async.yield_now ()
  drop t
  println \"dropped\"
";
    assert_eq!(run_both(src), "dropped\n");
    let (_, stats) = run_stats(src);
    let s = stats.expect("the checked run");
    assert_eq!(
        (s.tasks, s.parks, s.dropped_failures, s.cancels),
        (3, 3, 0, 2)
    );
}

/// `check_cancelled`は128回目の呼び出しで予算を使い切り、1回だけ`yield_now`でほかのタスクにworkerを渡す。
#[test]
fn the_budget_yields_once_every_128_checks() {
    let src = |n: u32| {
        format!(
            "\
import std.Async (Async)
import std.Async
checks : Int -> <IO, Panic, Async> Unit
checks n =
  if n == 0 then ()
  else
    Async.check_cancelled ()
    checks (n - 1)
main : Unit -> <IO, Panic, Async> Unit
main () = checks {n}
"
        )
    };
    for (n, parks) in [(127, 0), (128, 1), (256, 2)] {
        let (_, stats) = run_stats(&src(n));
        let s = stats.expect("the checked run");
        assert_eq!((s.parks, s.cancels), (parks, 0), "{n} checks");
    }
}

/// 仮想の時計では、すべてのタスクが待つときだけ時間が進むので、眠りは待たずに終わる (docs/spec/tasks.mdの「時間の待ち」)。
#[test]
fn a_task_sleeps_and_prints() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.sleep_ms 100
  println \"a\"
";
    assert_eq!(run_both(src), "a\n");
    let (_, stats) = run_stats(src);
    let s = stats.expect("the checked run");
    assert_eq!((s.parks, s.timers), (1, 1));
}

/// 同じ忙しい期間に登録した眠りは、どのスケジュールでも長さの順に満ちる。
#[test]
fn sleeps_registered_together_end_in_the_order_of_their_lengths() {
    let src = "\
import std.Async (Async)
import std.Async
nap : Int -> <IO, Async> Unit
nap ms =
  Async.sleep_ms ms
  println (show ms)
main : Unit -> <IO, Panic, Async> Unit
main () =
  let a = Async.start (fn () -> nap 50)
  let b = Async.start (fn () -> nap 100)
  let c = Async.start (fn () -> nap 70)
  Async.await a
  Async.await b
  Async.await c
";
    assert_eq!(run_both(src), "50\n70\n100\n");
    let program = lir(src);
    let checked = || RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
    for sched in [Sched::InOrder, Sched::Seeded(1), Sched::Seeded(2026)] {
        let (out, result) = execute(&program, &checked().with_sched(sched));
        result.unwrap_or_else(|error| panic!("{sched:?}: {error}"));
        assert_eq!(out, "50\n70\n100\n", "{sched:?}");
    }
    let counts = |sched| {
        let (_, result) = execute(&program, &checked().with_sched(sched));
        let s = result.expect("the checked run");
        (s.tasks, s.parks, s.timers)
    };
    let sequential = counts(Sched::InOrder);
    assert_eq!(sequential.2, 3);
    for sched in [Sched::Seeded(1), Sched::Seeded(2026)] {
        assert_eq!(counts(sched), sequential, "{sched:?}");
    }
}

/// 0以下の眠りは、輪に載らずに列の後ろへ回るだけである。
#[test]
fn a_sleep_of_zero_or_less_yields() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.sleep_ms 0
  println \"zero\"
  Async.sleep_ms (-1)
  println \"negative\"
";
    assert_eq!(run_both(src), "zero\nnegative\n");
    let (_, stats) = run_stats(src);
    let s = stats.expect("the checked run");
    assert_eq!((s.parks, s.timers, s.cancels), (2, 0, 0));
}

/// 眠るタスクのハンドルを落とすと、受け箱の処理が輪の項ごと待ちを外し、タスクは眠り切らずに`Cancelled`で終わる。
#[test]
fn a_dropped_handle_cancels_a_sleeping_task() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () ->
    Async.sleep_ms 10000
    println \"woke\")
  Async.yield_now ()
  drop t
  println \"dropped\"
";
    assert_eq!(run_both(src), "dropped\n");
    let (_, stats) = run_stats(src);
    let s = stats.expect("the checked run");
    assert_eq!((s.tasks, s.dropped_failures, s.cancels), (2, 0, 1));
    assert_eq!((s.timers, s.cancels), (1, 1));
}

/// `shield`の中の眠りは取り消しで外れず、眠り切った後の最初の取り消しの地点でタスクが`Cancelled`で終わる。
#[test]
fn a_shielded_sleep_is_not_cancelled() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  drop (Async.start (fn () ->
    Async.shield (fn () ->
      Async.sleep_ms 10
      println \"slept\")
    Async.check_cancelled ()
    println \"not cancelled\"))
  println \"dropped\"
";
    assert_eq!(run_both(src), "dropped\nslept\n");
    let (_, stats) = run_stats(src);
    let s = stats.expect("the checked run");
    assert_eq!((s.tasks, s.dropped_failures, s.cancels), (2, 0, 1));
}

/// 期限は飽和するので、どんな長さの眠りも誤りにならない。仮想の時計が端に着いた後の眠りは、次の空きで満ちる。
#[test]
fn the_longest_sleeps_saturate() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.sleep_ms 9223372036854775807
  Async.sleep_ms 9223372036854775807
  Async.sleep_ms 1
  Async.sleep_ms 1
  println \"end\"
";
    assert_eq!(run_both(src), "end\n");
}

/// 仮想の時計は60秒の眠りを待たない。
#[test]
fn a_long_sleep_on_the_virtual_clock_does_not_wait() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.sleep_ms 60000
  println \"woke\"
";
    assert_eq!(run_both(src), "woke\n");
}

/// `timeout`は本体を呼んだタスクで動かし、期限のタスクを1つだけ始める。数え方はdocs/spec/stdlib.mdの「時間」のとおり。
#[test]
fn timeout_runs_the_body_in_the_calling_task() {
    let programs = [
        (
            "import std.Async (Async)\nimport std.Async\nmain : Unit -> <IO, Panic, Async> Unit\nmain () = println (show (Async.scope (fn _ -> Async.timeout 100 (fn () -> 42))))\n",
            "Some 42\n",
            (2, 4, 1, 1),
        ),
        (
            "import std.Async (Async)\nimport std.Async\nmain : Unit -> <IO, Panic, Async> Unit\nmain () = println (show (Async.scope (fn _ -> Async.timeout 50 (fn () ->\n  Async.sleep_ms 100\n  1))))\n",
            "None\n",
            (2, 5, 2, 1),
        ),
        (
            "import std.Async (Async)\nimport std.Async\nmain : Unit -> <IO, Panic, Async> Unit\nmain () = println (show (Async.scope (fn _ -> Async.timeout 100 (fn () ->\n  Async.sleep_ms 50\n  1))))\n",
            "Some 1\n",
            (2, 5, 2, 1),
        ),
        (
            "import std.Async (Async)\nimport std.Async\nmain : Unit -> <IO, Panic, Async> Unit\nmain () = println (show (Async.scope (fn _ -> Async.timeout 0 (fn () ->\n  Async.sleep_ms 50\n  1))))\n",
            "None\n",
            (1, 4, 0, 1),
        ),
    ];
    for (src, out, counts) in programs {
        let program = lir(src);
        let config = RunConfig::new(Clock::virtual_time())
            .with_mode(CompileMode::Debug)
            .with_sched(Sched::InOrder);
        let (got, result) = execute(&program, &config);
        let s = result.expect("the checked run");
        assert_eq!(got, out, "{src}");
        assert_eq!((s.tasks, s.parks, s.timers, s.cancels), counts, "{src}");
    }
}

/// `race`は腕のタスクを2つ始め、勝ちを`claim_scope`の1行で決める。数え方はdocs/spec/stdlib.mdの「時間」のとおり。
#[test]
fn race_decides_the_winner_in_one_claim() {
    let programs = [
        (
            "import std.Async (Async)\nimport std.Async\nmain : Unit -> <IO, Panic, Async> Unit\nmain () = println (show (Async.scope (fn _ -> Async.race (fn () ->\n  Async.sleep_ms 30\n  1) (fn () ->\n  Async.sleep_ms 60\n  2))))\n",
            "Left 1\n",
            (3, 6, 2, 1, 0),
        ),
        (
            "import std.Async (Async)\nimport std.Async\nmain : Unit -> <IO, Panic, Async> Unit\nmain () = println (show (Async.scope (fn _ -> Async.try_all (fn () -> Async.race (fn () ->\n  Async.sleep_ms 30\n  let x : Int = panic \"a\"\n  x) (fn () ->\n  match try_io (fn () -> Async.sleep_ms 60) with\n    | Ok () -> 2\n    | Err _ -> panic \"b\")))))\n",
            "Err (Panicked \"a\")\n",
            (3, 6, 2, 1, 1),
        ),
    ];
    for (src, out, counts) in programs {
        let program = lir(src);
        let config = RunConfig::new(Clock::virtual_time())
            .with_mode(CompileMode::Debug)
            .with_sched(Sched::InOrder);
        let (got, result) = execute(&program, &config);
        let s = result.expect("the checked run");
        assert_eq!(got, out, "{src}");
        assert_eq!(
            (s.tasks, s.parks, s.timers, s.cancels, s.dropped_failures),
            counts,
            "{src}"
        );
    }
}

/// `drain_within`は`s`に属するタスクがなくなるのを待ち、その待ちを`timeout`で区切る。数え方は
/// docs/spec/stdlib.mdの「時間」のとおり。
#[test]
fn drain_within_waits_until_the_scope_has_no_task() {
    let programs = [
        (
            "import std.Async (Async)\nimport std.Async\nmain : Unit -> <IO, Panic, Async> Unit\nmain () = Async.scope (fn _ -> Async.scope (fn s ->\n  Async.spawn_in s (fn () -> Async.sleep_ms 30)\n  Async.drain_within 100 s\n  let t = Async.start_in s (fn () -> 5)\n  println (show (Async.await t))))\n",
            "5\n",
            (4, 8, 2, 1),
        ),
        (
            "import std.Async (Async)\nimport std.Async\nmain : Unit -> <IO, Panic, Async> Unit\nmain () = Async.scope (fn _ -> Async.scope (fn s ->\n  Async.spawn_in s (fn () -> Async.sleep_ms 300)\n  Async.drain_within 100 s\n  println \"after\"))\n",
            "after\n",
            (3, 8, 2, 2),
        ),
        (
            "import std.Async (Async)\nimport std.Async\nmain : Unit -> <IO, Panic, Async> Unit\nmain () = Async.scope (fn _ ->\n  let s = Async.scope (fn s -> s)\n  Async.drain_within 100 s\n  Async.drain_within 0 s\n  println \"at once\")\n",
            "at once\n",
            (2, 10, 1, 2),
        ),
    ];
    for (src, out, counts) in programs {
        let program = lir(src);
        let config = RunConfig::new(Clock::virtual_time())
            .with_mode(CompileMode::Debug)
            .with_sched(Sched::InOrder);
        let (got, result) = execute(&program, &config);
        let s = result.expect("the checked run");
        assert_eq!(got, out, "{src}");
        assert_eq!((s.tasks, s.parks, s.timers, s.cancels), counts, "{src}");
    }
}

/// `compute`で待つタスクは継続だけになってparkし、その間にworkerはほかのタスクと仕事を動かす。`compute`1回で
/// `parks`が1つ増え、`tasks`は増えない (docs/spec/scheduler.mdの「`RunStats`」)。
#[test]
fn a_task_parked_on_a_job_lets_the_worker_run_other_tasks() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () -> println \"t\")
  println (show (Async.compute (fn () -> 41)))
  Async.await t
";
    assert_eq!(run_both(src), "t\n41\n");
    let (_, stats) = run_stats(src);
    let s = stats.expect("the checked run");
    assert_eq!((s.tasks, s.parks, s.cancels), (2, 2, 0));
}

/// 仕事を待つタスクへの取り消しは、仕事が終わってから届く。`drop_job`は終わった仕事の`Lin`の結果を落とすので、
/// 検査モードで漏れが出ない (docs/spec/tasks.mdの「取り消しの届け方」)。
#[test]
fn a_cancel_reaches_a_task_parked_on_a_job_only_after_the_job() {
    let src = "\
import std.Async (Async)
import std.Async
import std.MutArray
main : Unit -> <IO, Panic, Async> Unit
main () =
  Async.scope (fn s ->
    Async.spawn_in s (fn () ->
      match try_io (fn () -> Async.compute (fn () -> MutArray.make 2 7)) with
        | Ok a ->
          drop a
          println \"job: done\"
        | Err e -> println \"job: \\{show e.kind}\")
    Async.yield_now ()
    Async.cancel_scope s)
  println \"after\"
";
    let (out, stats) = run_stats(src);
    let s = stats.unwrap_or_else(|error| panic!("the checked run failed: {error}"));
    assert_eq!(out, "job: Cancelled\nafter\n");
    assert_eq!(s.cancels, 1);
}

/// 自分のスコープを取り消してから`compute`を呼ぶと、仕事は最後まで動き、仕事の後で取り消しが1回だけ届く。どの
/// スケジュールでも出力と`parks`は逐次と同じである。
#[test]
fn a_cancelled_compute_counts_one_park_and_one_cancel_under_every_schedule() {
    let src = |job: &str| {
        format!(
            "\
import std.Async (Async)
import std.Async
import std.MutArray
spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)
main : Unit -> <IO, Panic, Async> Unit
main () =
  let t = Async.start (fn () ->
    Async.scope (fn s ->
      Async.cancel_scope s
      match try_io (fn () -> {job}) with
        | Ok a ->
          drop a
          println \"done\"
        | Err e -> println \"job: \\{{show e.kind}}\"))
  Async.await t
"
        )
    };
    let program = lir(src("Async.compute (fn () -> MutArray.make 2 (spin 40))").as_str());
    // 同じプログラムで`compute`を呼ばずに配列を作るrunと比べ、`compute`の待ちが`parks`をちょうど1つ足すことを確かめる
    let (_, without) = execute(
        &lir(src("MutArray.make 2 (spin 40)").as_str()),
        &RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug),
    );
    let without = without.unwrap_or_else(|error| panic!("the run without compute: {error}"));
    let checked = |sched| {
        RunConfig::new(Clock::virtual_time())
            .with_mode(CompileMode::Debug)
            .with_sched(sched)
    };
    let (out, sequential) = execute(&program, &checked(Sched::InOrder));
    let sequential = sequential.unwrap_or_else(|error| panic!("the sequential run: {error}"));
    assert_eq!(out, "job: Cancelled\n");
    assert_eq!(sequential.cancels, 1);
    assert_eq!(sequential.parks, without.parks + 1);
    for seed in [1, 2026] {
        let (seeded_out, seeded) = execute(&program, &checked(Sched::Seeded(seed)));
        let seeded = seeded.unwrap_or_else(|error| panic!("seed {seed}: {error}"));
        assert_eq!(seeded_out, out, "seed {seed}");
        assert_eq!(
            (seeded.parks, seeded.cancels),
            (sequential.parks, 1),
            "seed {seed}"
        );
    }
}

/// 1つのworkerでは、ループは通りが終わると自分の開いた一覧から`compute`の仕事を取り、その通りの間に準備のできたタスクより
/// 先に動かす (docs/spec/scheduler.mdの「workerのループ」の`Detached`、「仕事の一覧」)。根のタスクは仕事を出して待ち、
/// 仕事が起こした根は`t1`と同じ通りで再開して、`t1`が始めた`t2`より先に`1`を出す。どちらの順も言語の約束ではない
/// (docs/spec/stdlib.mdの「`compute`」)。
#[test]
fn a_compute_job_runs_before_the_tasks_readied_in_its_pass() {
    let src = "\
import std.Async (Async)
main : Unit -> <IO, Panic, Async> Unit
main () =
  let t1 = Async.start (fn () ->
    let t2 = Async.start (fn () -> println \"t2\")
    println \"t1\"
    Async.await t2)
  println (show (Async.compute (fn () -> 1)))
  Async.await t1
";
    let program = lir(src);
    for mode in [CompileMode::Release, CompileMode::Debug] {
        let host = eml_test_support::capture();
        let out = host.output();
        let config = RunConfig::new(Clock::virtual_time())
            .with_mode(mode)
            .with_sched(Sched::InOrder);
        let finished =
            eml_test_support::execute(&program, &Linked::default(), &config, host.into_ref());
        finished.unwrap_or_else(|error| panic!("{mode:?}: {error}"));
        assert_eq!(out.contents(), "t1\n1\nt2\n", "{mode:?}");
    }
}

/// 実行待ちに積んだままの仕事があっても、`exit`はrunを捨てて終わる。
#[test]
fn exit_abandons_a_queued_job() {
    let src = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.spawn (fn () -> println (show (Async.compute (fn () -> 1))))
  Async.yield_now ()
  (exit 3 : Unit)
";
    let host = eml_test_support::capture();
    let out = host.output();
    let config = RunConfig::new(Clock::virtual_time())
        .with_mode(CompileMode::Debug)
        .with_sched(Sched::InOrder);
    let finished =
        eml_test_support::execute(&lir(src), &Linked::default(), &config, host.into_ref()).unwrap();
    assert_eq!(out.contents(), "");
    assert_eq!(finished.exit, Some(3));
    assert_eq!(finished.stats.parks, 2);
}

/// 根のタスクの失敗で終わるrunは、致命的な誤りの道を通る。
mod fatal {
    use eml_cabi::Linked;
    use eml_io::Clock;
    use eml_runtime::{CompileMode, RunConfig};
    use eml_test_support::lir;

    use crate::common::native::{execute, program as trusted, run};

    use super::run_both;

    /// `compute`の仕事の中の`exit`は、`par`の子の中と同じく、runを終える`exit`にならず、内部の誤りでrunを終える。仕事は
    /// 左の子のない`par`の右の子と同じ形で動き、中断は子の境目に着くからである (docs/spec/native.mdの「`par`」、
    /// docs/spec/scheduler.mdの「`compute`の仕事」)。仕事の行の`f`は`<Panic>`なので、型を通ったプログラムは仕事の中で`exit`を呼べない。LIRは
    /// エフェクトに型を付けないので、コンパイルしたLIRの仕事の本体に`exit`を足す。ネイティブのコードは位置のない誤りで
    /// `<native code>`を名指す (docs/spec/scheduler.mdの「誤り、止めること、終わり」)。
    #[test]
    fn an_exit_in_a_compute_job_is_an_internal_error() {
        let src = "\
import std.Async (Async)
import std.Async
main : Unit -> <IO, Panic, Async> Unit
main () = println (show (Async.compute (fn () -> 41)))
";
        let body = "fn main$lambda0(p.0: unit) -> tobj {\n  let b.1: tobj = box 41";
        let text = eml_lir::text::write(&eml_test_support::erase_origins(&lir(src)));
        assert!(text.contains(body), "the job's body is not found:\n{text}");
        let text = text.replace(
            body,
            "fn main$lambda0(p.0: unit) -> tobj {\n  let z.9: unit = extern std.Prelude.exit(3)\n  let b.1: tobj = box 41",
        );
        let program = trusted(&text);
        for mode in [CompileMode::Debug, CompileMode::Release] {
            let host = eml_test_support::capture();
            let out = host.output();
            let config = RunConfig::new(Clock::virtual_time()).with_mode(mode);
            let result =
                eml_test_support::execute(&program, &Linked::default(), &config, host.into_ref());
            assert_eq!(out.contents(), "", "{mode:?}");
            assert_eq!(
                result.map(|f| f.exit).map_err(|error| error.to_string()),
                Err(
                    "internal error: an abort reached the boundary of a par child \
                     in `<native code>`"
                        .to_string()
                ),
                "{mode:?}"
            );
        }
    }

    /// 根のタスクの失敗は、`main`の中で起きても子のタスクで起きても、位置を持たず`main`の名前を付けて報告する
    /// (docs/spec/scheduler.mdの「誤り、止めること、終わり」)。
    #[test]
    fn a_root_failure_names_main() {
        let in_main = "\
import std.Async (Async)
main : Unit -> <IO, Panic, Async> Unit
main () =
  println \"before\"
  panic \"boom\"
";
        let in_child = "\
import std.Async (Async)
import std.Async
main : Unit -> <IO, Panic, Async> Unit
main () =
  Async.spawn (fn () ->
    Async.sleep_ms 10
    panic \"boom\")
  println \"before\"
";
        for src in [in_main, in_child] {
            let (out, checked) = run(src);
            assert_eq!(out, "before\n");
            let checked = checked.expect_err("the checked run fails").to_string();
            assert_eq!(checked, "panicked: boom in `main`");
            let (fast_out, fast) = execute(&lir(src), &RunConfig::new(Clock::virtual_time()));
            assert_eq!(fast_out, out);
            assert_eq!(fast.expect_err("the fast run fails").to_string(), checked);
        }
    }

    /// 子の`panic`は`await`が文言のまま起こし直す。捕まえなければ根のタスクの失敗になって`main`の名前で報告され、
    /// `await`を`try_panic`で囲めば捕まえられる。
    #[test]
    fn await_raises_the_panic_of_the_task_again() {
        let uncaught = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () -> panic \"boom\")
  let n : Int = Async.await t
  println (show n)
";
        let (_, checked) = run(uncaught);
        let checked = checked.expect_err("the checked run fails").to_string();
        // 根の失敗には位置がなく、エントリの関数の名前が付く (docs/spec/scheduler.mdの「誤り、止めること、終わり」)
        assert_eq!(checked, "panicked: boom in `main`");
        let (_, fast) = execute(&lir(uncaught), &RunConfig::new(Clock::virtual_time()));
        assert_eq!(fast.expect_err("the fast run fails").to_string(), checked);
        let caught = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let r = try_panic (fn () ->
    Async.scope (fn _ ->
      let t = Async.start (fn () -> panic \"boom\")
      match try_panic (fn () -> Async.await t) with
        | Ok n -> println (show (n + 0))
        | Err m -> println (\"Err \" ++ m)))
  match r with
    | Ok () -> ()
    | Err _ -> ()
";
        assert_eq!(run_both(caught), "Err boom\n");
    }
}

/// 自分を末尾で呼ぶループでもある関数の入口が深さの上限に当たる。奇数の段が末尾でない呼び出しで深くなる。
const LOOP_DIVE: &str = "\
import std.Async (Async)
import std.Async

dive : List Int -> Int -> <IO, Panic> Int
dive xs n =
  if n == 0 then fail_io Other \"bottom\"
  else if n % 2 == 0 then dive (n :: xs) (n - 1)
  else
    let r = dive [n] (n - 1)
    r + sum xs

sum : List Int -> <Panic> Int
sum xs = match xs with
  | [] -> 0
  | x :: rest -> x + sum rest

kind : Int -> <IO, Panic> IOErrorKind
kind n = match try_io (fn () -> dive [n] n) with
  | Ok _ -> NotFound
  | Err e -> e.kind

main : Unit -> <IO, Panic, Async> Unit
main () =
  let t = Async.start (fn () ->
    println (show (kind 10))
    println (show (kind 10000000))
    println (show (kind 10)))
  Async.await t
";

/// ループの関数の入口が`ResourceLimit`を上げると、入口の値の引数を手放して戻る。捕まえた後もrunは続き、漏れはない
/// (docs/spec/native.mdの「安全点」、「タスクの上限」)。
#[test]
fn a_loop_that_hits_the_depth_limit_at_its_entry_releases_its_arguments() {
    for mode in [CompileMode::Debug, CompileMode::Release] {
        let (out, finished) = run_on_stack(LOOP_DIVE, mode, 8 << 20);
        finished.unwrap_or_else(|error| panic!("{mode:?}: {error}"));
        assert_eq!(out, "Other\nResourceLimit\nOther\n", "{mode:?}");
    }
}
