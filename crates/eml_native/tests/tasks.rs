//! 下ろしたコードのタスク。タスクの項は、`Std.Async`の`start_task`、`resume_task`、`resume_io`をコンパイルした関数に
//! thunkを通して入る (docs/spec/native.mdの「タスク」、docs/spec/native.mdの「`Image`」)。JITしたコードを動かすので、
//! Miriでは流さない。
#![cfg(not(miri))]
use eml_cabi::Linked;
use eml_native::{LoadError, NativeMachine};
use eml_nrt::RunConfig;

use crate::common::native::{
    agree_source, host, native, native_checked, program, run_source_stats,
};

/// emlのソース`source`を、VMの検査モードと速いネイティブのコードで流して出力を比べ、検査モードのネイティブのコードでも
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
import Async (Async)
import Async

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

/// 取り消されたタスクの再開は、起こし`Cancelled`を受け取る。根のスコープは子のタスクの失敗で取り消され、眠っていた
/// もう1つの子は`Cancelled`で再開する。`sleep_ms`はそれを取り消しの失敗にし、子はそれを捕まえて出力する。`resume`の
/// `Door`が起こしを生のタグのまま`enum`の仮引数に渡さなければ、`sleep_ms`の`match`は`Cancelled`を見ない。
#[test]
fn a_cancelled_task_resumes_with_cancelled() {
    let source = "\
import Async (Async)
import Async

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

/// `Std.Async`を読み込むプログラムだけが、タスクの項が入る3つの関数のthunkを持つ。`load`はそれをプログラムの関数と
/// 一緒に作り、種類の並びごとに1つである。`start_task`は`[i] -> [i]`、`resume_task`は`[ii] -> [i]`、`resume_io`は
/// `[iii] -> [i]`の並びを持つ。
#[test]
fn the_door_thunks_are_made_only_for_a_program_with_std_async() {
    let thunks = |program: &eml_lir::Trusted| {
        let mut machine = NativeMachine::new(&RunConfig::default(), host());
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
    assert_eq!(thunks(&plain), Vec::<String>::new());
    let tasks = eml_test_support::lir(
        "import Async (Async)\n\nmain : Unit -> <IO, Async> Unit\nmain () = println \"tasks\"\n",
    );
    assert_eq!(
        thunks(&tasks),
        ["eml$thunk$i$i", "eml$thunk$ii$i", "eml$thunk$iii$i"]
    );
}

/// タスクの項が入る関数の仮引数のReprが決まった形と違えば、`load`はどのビルドでも何も作らずに断る。thunkは`argv`の語を
/// そのまま渡すので、起こしの生のタグが`tobj`の仮引数に届けば、物体として読まれうる。
#[test]
fn a_door_function_of_another_shape_is_refused() {
    let resume = |wake: &str| {
        format!(
            "\
fn \"Std.Async.resume_task\"(k.0: tobj, w.1: {wake}) -> unit {{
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
        NativeMachine::new(&RunConfig::default(), host())
            .load(&program(text), &Linked::default())
            .map(|_| ())
    };
    assert_eq!(load(&resume("enum")), Ok(()));
    assert_eq!(
        load(&resume("int")),
        Err(LoadError::Door {
            function: "Std.Async.resume_task".to_string()
        })
    );
}

/// `source`のプログラムを、`stack`バイトのworkerのスタックで、検査モード (`checked`) か速いモードのネイティブのコードで
/// 流す。runはcensusで終わり、検査モードでは終わりの検査が参照の数を確かめる。出力と結果を返す。
fn run_on_stack(
    source: &str,
    checked: bool,
    stack: usize,
) -> (String, Result<eml_nrt::Finished, eml_nrt::RuntimeError>) {
    let program = eml_test_support::lir(source);
    let host = eml_test_support::capture();
    let out = host.output();
    let config = RunConfig::default().with_debug_heap(checked);
    let mut machine = NativeMachine::new(&config, host.into_ref());
    let loaded = machine
        .load(&program, &Linked::default())
        .unwrap_or_else(|error| panic!("{error:?}"));
    let options = eml_native::Options {
        stack,
        ..crate::common::native::native_options()
    };
    let finished = machine.run(loaded, options);
    machine.close();
    (out.contents(), finished)
}

/// 深さ`n`の再帰の底でIOの失敗を上げ、`try_io`で受ける試みを、タスクの中で深さを2分して繰り返す。`c`は底に着いたかを
/// 記録する。底に着く最も深い`n`では、底のフレームはまだ`real`より上にあり、1つ深いフレームの入口は`real`を越える。
/// そこで上げたふつうの失敗は、`eml$raise`のフレームの下で`try_io`の節のエントリに入り、その入口の安全点が`real`を越えて
/// いるので、類`Task`のまま`ResourceLimit`を上げる。上限の失敗は上げていたふつうの失敗に置き換わる。VMの`abort_to`は
/// 安全点を通らずに節に入るので、元の失敗を届ける (docs/spec/native.mdの「VMとの違い」の1)。
const NEST: &str = "\
import Async (Async)
import Async
import Atomic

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
    for checked in [true, false] {
        let (out, finished) = run_on_stack(NEST, checked, 8 << 20);
        finished.unwrap_or_else(|error| panic!("checked {checked}: {error}"));
        assert_eq!(
            out, "shallow Other\ndeepest True ResourceLimit\nafter Other\n",
            "checked {checked}"
        );
    }
}

/// タスクが結果として預ける物体は、`finish_ok`の行がタスクのIDへ預けた印を付け (JG-6)、待つタスクがそれを受け取る。
/// 下ろしたコードは語を行に渡すだけで、所有の参照は行へ移る。検査モードの終わりの検査が、持ち主の表と参照の数を確かめる。
#[test]
fn a_deposited_object_reaches_the_awaiting_task() {
    let source = "\
import Async (Async)
import Async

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

/// `root`のないプログラムのエントリが引数を取れば、`NativeMachine::run`はどちらのモードでも何も実行せずに、VMと同じ
/// 文言の内部の誤りで断る。verifierはこのエントリの引数に規則を持たないので、断るのはrunの確かめだけである。断りが
/// なければ、本体は`exit 3`を実行する (docs/spec/lir.mdの「エンジンの約束」のR-17)。
#[test]
fn an_entry_with_parameters_is_refused_without_a_root() {
    let text = "\
fn entry$main(borrowed s.0: obj) -> unit {
  let z.1: unit = extern Prelude.exit(3)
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

/// 離れたスコープへの`start_in`は、VMと同じくpanic `the scope is closed`を起こし、`try_panic`がそれを受ける。行は
/// 閉包を呼ばずに手放すので、検査モードの終わりの検査とcensusが何も残っていないことを確かめる
/// (docs/spec/vm.mdの「`Async` のタスク」)。
#[test]
fn a_start_in_a_left_scope_panics_as_on_the_vm() {
    let source = "\
import Async (Async)
import Async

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

/// `par`と`Std.Async`を両方持つプログラムでは、`start`の`Door`と`job`の`Door`がどちらもある。始めたタスクは、
/// `start`の`Door`の`start_task`を通って`Async`のhandlerの中で動くので、最初の操作が`yield_now`でも続きを動かす。
/// `start`の`Door`に`job`の`Door`を渡せば、閉包をhandlerなしで呼び、`yield_now`はhandlerを見つけずに失敗する
/// (docs/spec/native.mdの「`Image`」)。
#[test]
fn a_task_in_a_program_with_par_runs_under_the_handler() {
    let source = "\
import Async (Async)
import Async
import Std.Par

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
/// ネイティブのコードもVMと同じく、どの関数も名指さない誤りで止まる (docs/spec/native.mdの「VMとの違い」)。
#[test]
fn a_deadlock_ends_the_run_as_on_the_vm() {
    let source = "\
import Async (Async)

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
