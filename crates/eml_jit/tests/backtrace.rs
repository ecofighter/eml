//! debugモードの捕まえない失敗のバックトレース (docs/spec/native.mdの「バックトレース」)。JITしたコードを動かすので、
//! Miriでは流さない。
#![cfg(not(miri))]
use std::sync::Arc;

use eml_heap::{Control, Limits};
use eml_io::Clock;
use eml_jit::NativeSession;
use eml_runtime::image::Census;
use eml_runtime::{CompileMode, RunConfig, RuntimeError};
use eml_sched::config::Sched;
use eml_test_support::{ENTRY_PATH, capture, link, lir, lir_inputs, on_run_thread};

use crate::common::native::execute;

fn config(mode: CompileMode) -> RunConfig {
    RunConfig::new(Clock::virtual_time()).with_mode(mode)
}

/// `source`を`mode`で流し、その誤り。
fn fails(source: &str, mode: CompileMode) -> RuntimeError {
    let program = lir(source);
    let (_, result) = execute(&program, &config(mode));
    result.expect_err("the program fails")
}

/// `source`をdebugモードで流し、そのバックトレース。
fn trace_of(source: &str) -> String {
    fails(source, CompileMode::Debug)
        .backtrace()
        .expect("the error has a backtrace")
        .to_string()
}

/// `tests/ui/run-fail/panic/deep_panic.em`のプログラム。行と列はファイルと同じである。
const DEEP_PANIC: &str = "\
-- comment
import std.Char
import std.Byte

go : Int -> <Panic> Int
go n = if n == 0 then Byte.to_int (Char.to_byte 'あ') else 1 + go (n - 1)

helper : Int -> <Panic> Int
helper n = go n * 2

main : Unit -> <IO, Panic> Unit
main () =
  println \"start\"
  println (show (helper 5))
";

#[test]
fn a_deep_panic_lists_its_frames_innermost_first() {
    let expected = [
        "  at std.Char.to_byte (<std>/Char.em:13:51)".to_string(),
        format!("  at go ({ENTRY_PATH}:6:36)  <- nearest user frame"),
        format!("  at go ({ENTRY_PATH}:6:63) (5 times)"),
        format!("  at helper ({ENTRY_PATH}:9:12)"),
        format!("  at main ({ENTRY_PATH}:14:18)"),
    ];
    assert_eq!(trace_of(DEEP_PANIC), expected.join("\n"));
}

#[test]
fn a_var_index_error_starts_at_the_index() {
    let source = include_str!("../../../tests/ui/run-fail/var/index_out_of_range.em");
    assert_eq!(
        trace_of(source),
        format!(
            "  at main$var0 ({ENTRY_PATH}:8:17)\n  at main ({ENTRY_PATH}:6:3)  <- nearest user frame"
        )
    );
}

#[test]
fn a_release_run_has_no_trace() {
    // 表を求めたreleaseのマシンは、記録があれば解けるので、記録しないことがここで見える
    let program = lir(DEEP_PANIC);
    let config = config(CompileMode::Release).with_origins(true);
    let release = execute(&program, &config).1.expect_err("the program fails");
    assert!(release.backtrace().is_none());
    assert_eq!(
        release.to_string(),
        fails(DEEP_PANIC, CompileMode::Debug).to_string()
    );
}

/// 捕まえた上げはたどらないので、後の捕まえない失敗のバックトレースに、捕まえた失敗のフレームは出ない。
#[test]
fn a_caught_panic_leaves_no_trace_behind() {
    let source = "\
a : Unit -> <Panic> Int
a () = panic \"a\"

b : Unit -> <Panic> Int
b () = panic \"b\"

main : Unit -> <IO, Panic> Unit
main () =
  match try_panic (fn () -> a ()) with
    | Ok n -> println (show n)
    | Err message -> println message
  println (show (b ()))
";
    let trace = trace_of(source);
    assert!(
        trace.lines().all(|line| !line.starts_with("  at a ")),
        "{trace}"
    );
    assert!(
        trace.lines().any(|line| line.starts_with("  at b ")),
        "{trace}"
    );
}

/// セッションの入力の関数のフレームは、それぞれの入力の位置を持つ。
#[test]
fn a_session_input_lists_frames_of_earlier_inputs() {
    let program = lir_inputs(&[
        "f : Int -> <Panic> Int\nf n = 10 / n",
        "g : Int -> <Panic> Int\ng n = f n + 1",
        "g 0",
    ]);
    on_run_thread(|| {
        let mut session = NativeSession::new(&config(CompileMode::Debug), capture().into_ref());
        // SAFETY: P2はテストが負う。読み込みは1回で、根を読まない
        let loaded = unsafe { session.extend(&program, &link(&program)) }.unwrap();
        let error = session.run(loaded).expect_err("the input fails");
        assert_eq!(
            error.backtrace().map(ToString::to_string).as_deref(),
            Some("  at f (<input 1>:2:10)\n  at g (<input 2>:2:7)\n  at input$3 (<input 3>:1:1)")
        );
        let _ = session.close(Census::Skip);
    });
}

/// 深い再帰は1行にまとまり、外側の呼び手も残る。
#[test]
fn a_deep_recursion_keeps_its_callers() {
    let source = "\
go : Int -> <Panic> Int
go n = if n == 0 then panic \"bottom\" else 1 + go (n - 1)

helper : Int -> <Panic> Int
helper n = go n * 2

main : Unit -> <IO, Panic> Unit
main () = println (show (helper 1000))
";
    let trace = trace_of(source);
    let lines: Vec<&str> = trace.lines().collect();
    let deep = lines
        .iter()
        .position(|line| line.starts_with("  at go ") && line.contains("(1000 times)"))
        .unwrap_or_else(|| panic!("{trace}"));
    assert!(lines[deep + 1].starts_with("  at helper "), "{trace}");
    assert!(lines[deep + 2].starts_with("  at main "), "{trace}");
    assert!(!trace.contains("..."), "{trace}");
}

/// `source`を、workerが1つで`Sched::InOrder`のdebugモードで流し、そのバックトレース。`par`の右の子はどれもその場で動く。
fn trace_on_one_worker(source: &str) -> String {
    let program = lir(source);
    let mut config = config(CompileMode::Debug).with_sched(Sched::InOrder);
    config.control = Arc::new(Control::new(Limits {
        workers: 1,
        ..Limits::default()
    }));
    let (_, result) = execute(&program, &config);
    result
        .expect_err("the program fails")
        .backtrace()
        .expect("the error has a backtrace")
        .to_string()
}

/// その場で動いた左の子の`Panic`は、子のフレームから親のフレームまでを書く。子の閉包の呼び出しは末尾呼び出しでないので、
/// そのフレームも残る。
#[test]
fn an_in_place_left_child_lists_its_frames_and_its_parents() {
    let source = "\
import std.Par

boom : Int -> <Panic> Int
boom n = if n == 0 then panic \"left\" else 1 + boom (n - 1)

main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> boom 3 + 1) (fn () -> 2)
  println (show (a + b))
";
    let trace = trace_on_one_worker(source);
    let lines: Vec<&str> = trace.lines().collect();
    assert!(lines[0].starts_with("  at boom ("), "{trace}");
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("  at main.<fn> (")),
        "{trace}"
    );
    assert!(lines.last().unwrap().starts_with("  at main ("), "{trace}");
}

/// その場で動いた右の子の`Panic`も、子のフレームから親のフレームまでを書く。
#[test]
fn an_in_place_right_child_lists_its_frames_and_its_parents() {
    let source = "\
import std.Par

boom : Int -> <Panic> Int
boom n = if n == 0 then panic \"right\" else 1 + boom (n - 1)

main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> 1) (fn () -> boom 3 + 1)
  println (show (a + b))
";
    let trace = trace_on_one_worker(source);
    let lines: Vec<&str> = trace.lines().collect();
    assert!(lines[0].starts_with("  at boom ("), "{trace}");
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("  at main.<fn> (")),
        "{trace}"
    );
    assert!(lines.last().unwrap().starts_with("  at main ("), "{trace}");
}

/// 両方の子がpanicすれば左の子のものが勝ち、バックトレースも左の子のものである。
#[test]
fn a_left_panic_keeps_its_own_trace_when_both_children_panic() {
    let source = "\
import std.Par

lefty : Int -> <Panic> Int
lefty n = if n == 0 then panic \"left\" else 1 + lefty (n - 1)

righty : Int -> <Panic> Int
righty n = if n == 0 then panic \"right\" else 1 + righty (n - 1)

main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> lefty 3) (fn () -> righty 3)
  println (show (a + b))
";
    let trace = trace_on_one_worker(source);
    assert!(trace.starts_with("  at lefty ("), "{trace}");
    assert!(!trace.contains("righty"), "{trace}");
    assert!(
        trace.lines().last().unwrap().starts_with("  at main ("),
        "{trace}"
    );
}

/// インライン化で1つの枠に入った複数のフレームが繰り返されると、そのフレームを1度ずつ順に書き、続く1行で組の回数を
/// 書く。フレームごとに回数を付けると、交互に並ぶ呼び出しが別々の再帰に見えるためである。
#[test]
fn a_repeated_inlined_pair_prints_as_one_group() {
    let source = "\
import std.Par

nest : Int -> <Panic> Int
nest d =
  if d == 0 then panic \"bottom\" else
    let (a, b) = Par.par (fn () -> nest (d - 1) + 1) (fn () -> 2)
    a + b

main : Unit -> <IO, Panic> Unit
main () = println (show (nest 5))
";
    let expected = [
        format!("  at nest ({ENTRY_PATH}:5:18)"),
        format!("  at nest.<fn> ({ENTRY_PATH}:6:36)"),
        format!("  at nest ({ENTRY_PATH}:6:18)"),
        format!("  at nest.<fn> ({ENTRY_PATH}:6:36)"),
        "  (the 2 frames above, 4 times)".to_string(),
        format!("  at nest ({ENTRY_PATH}:6:18)"),
        format!("  at main ({ENTRY_PATH}:10:26)"),
    ];
    assert_eq!(trace_on_one_worker(source), expected.join("\n"));
}
