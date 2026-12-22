//! 1回だけ読み込むマシンの上の根 (docs/spec/object-model.mdの「セッションの根」)。forkの3か所 (`par`、`compute`の仕事、
//! `Async`のタスクの始め) は、子に渡す前に印のない根に共有の印を付ける。だから、同じworkerの子のIDは根を読める。
//! ほかのworkerと分かれた席のメインのworkerは自分の空の表を見るので、根を読むと`RootMisuse`でrunが終わる。根は
//! runの終わりに手放さないので、検査モードは根の物体を`Leak`として報告する。速いモードは`Census::Skip`で流す。
//! JITしたコードを動かすので、Miriでは流さない。
#![cfg(not(miri))]
use eml_runtime::CompileMode;
use std::sync::Arc;

use eml_heap::{Fault, HeapError};
use eml_io::Clock;
use eml_jit::NativeMachine;
use eml_lir::Trusted;
use eml_runtime::image::{Census, Options};
use eml_runtime::{Finished, RunConfig, RunFault, RuntimeError, Seat};
use eml_sched::{Control, Limits};
use eml_test_support::{capture, link, on_run_thread, options};

use crate::common::native::program;

/// 根の誤った読み書きでrunを終えるfault。
const ROOT_MISUSE: RunFault = RunFault::Extern(Fault::Heap(HeapError::RootMisuse));

/// 根を読む`par`の子と、`par`の組を表示する関数である。`read0`と`read1`は根0と根1を`dup`して返す。
const PAR_FUNCTIONS: &str = "\
fn read0(p.0: unit) -> tobj {
  let t.1: tobj = prim root_get[0]()
  return t.1
}
fn read1(p.0: unit) -> tobj {
  let t.1: tobj = prim root_get[1]()
  return t.1
}
fn print_pair(t.0: obj) -> unit {
  let (a.1: tobj, b.2: tobj) = unbox t.0 (,)
  dup a.1
  dup b.2
  decref t.0
  let u.3: unit = extern std.Prelude.println(a.1)
  let u.4: unit = extern std.Prelude.println(b.2)
  return u.4
}
";

/// `main`の後に`PAR_FUNCTIONS`を置いたLIR。エントリは最初の関数なので、`main`を先に置く。
fn par_program(main: &str) -> Trusted {
    program(&format!(
        "layout (,) {{ (,)(tobj, tobj) }}\n{main}{PAR_FUNCTIONS}"
    ))
}

/// 根0に文字列を置く`stash`と、根0を読む`peek`を持つソース。どちらも再帰するので、最適化がインライン化しない。
/// `with_roots`が、下ろしたLIRの2つの関数を根の命令に書き換える。
const MARKERS: &str = "\
import std.Async
stash : Int -> String -> <Panic> Unit
stash n s = if n == 0 then () else stash (n - 1) s
peek : Int -> <Panic> String
peek n = if n == 0 then \"\" else peek (n - 1)
";

/// `MARKERS`に`main`を足したソースを下ろし、`stash`を根0に置く関数に、`peek`を根0を読む関数に書き換える。
fn with_roots(main: &str) -> Trusted {
    let lowered = eml_lir::text::write(&eml_test_support::erase_origins(&eml_test_support::lir(
        format!("{MARKERS}{main}").as_str(),
    )));
    let text = replace_function(
        &lowered,
        "fn stash(n.0: int, borrowed s.1: obj) -> unit {",
        "\
  dup s.1
  let u.2: unit = prim root_set[0](s.1)
  return u.2
",
    );
    let text = replace_function(
        &text,
        "fn peek(n.0: int) -> obj {",
        "\
  let t.1: obj = prim root_get[0]()
  return t.1
",
    );
    program(&text)
}

/// `text`の中の、行`head`で始まる関数の本体を`body`にする。
fn replace_function(text: &str, head: &str, body: &str) -> String {
    let start = text
        .find(&format!("{head}\n"))
        .unwrap_or_else(|| panic!("no `{head}` in\n{text}"))
        + head.len()
        + 1;
    let end = start + text[start..].find("\n}\n").expect("the function ends") + 1;
    format!("{}{body}{}", &text[..start], &text[end..])
}

/// 検査モードと速いモードの設定。workerは`workers`個で、席は`seat`である。
fn configs(workers: usize, seat: Seat) -> [RunConfig; 2] {
    let config = || {
        let mut config =
            RunConfig::new(Clock::virtual_time()).with_control(Arc::new(Control::new(Limits {
                workers,
                ..Limits::default()
            })));
        config.seat = seat;
        config
    };
    [config().with_mode(CompileMode::Debug), config()]
}

/// 速いモードのrunは根を手放さずに終わるので、censusを数えない。
fn skip() -> Options {
    Options {
        census: Census::Skip,
        ..options()
    }
}

/// `program`を`config`で1回流し、標準出力と結果を返す。
fn run(program: &Trusted, config: &RunConfig) -> (String, Result<Finished, RuntimeError>) {
    let host = capture();
    let out = host.output();
    let host = host.into_ref();
    let result = on_run_thread(|| eml_jit::execute(program, &link(program), config, host, skip()));
    (out.contents(), result)
}

/// 根を読めたrunの結果。検査モードは、不変条件と持ち主の検査が通った後に、根の文字列を`Leak`として報告する。
/// 速いモードは`Ok`で終わる。
fn assert_read(config: &RunConfig, result: &Result<Finished, RuntimeError>) {
    if config.mode == CompileMode::Debug {
        match result {
            Err(RuntimeError::Leak(left)) => {
                assert!(
                    !left.is_empty() && left.iter().all(|(kind, _)| kind == "String"),
                    "{left:?}"
                );
            }
            other => panic!("expected the roots' leak, got {other:?}"),
        }
    } else {
        assert!(result.is_ok(), "{result:?}");
    }
}

fn is_root_misuse(result: &Result<Finished, RuntimeError>) -> bool {
    matches!(result, Err(RuntimeError::Fault { fault, .. }) if *fault == ROOT_MISUSE)
}

/// 1つのworkerでは、`par`の両方の子が、forkの前に置いた根を読む。右の子は子のIDの下で動くので、印がなければ
/// 検査モードは持ち主の誤りを返す。
#[test]
fn par_children_read_a_root_of_their_worker() {
    let program = par_program(
        "\
entry main
fn main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(56)
  let u.1: unit = prim root_set[0](s.0)
  let t.2: obj = par (,) #0(&read0, &read0)
  tail call print_pair(t.2)
}
",
    );
    for config in configs(1, Seat::Merged) {
        let (out, result) = run(&program, &config);
        assert_eq!(out, "56\n56\n");
        assert_read(&config, &result);
    }
}

/// `compute`の仕事は、仕事のIDの下で、仕事を出したタスクが置いた根を読む。
#[test]
fn a_compute_job_reads_a_root() {
    let program = with_roots(
        "\
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  stash 0 (show 56)
  println (Async.compute (fn () -> peek 0))
",
    );
    for config in configs(1, Seat::Merged) {
        let (out, result) = run(&program, &config);
        assert_eq!(out, "56\n");
        assert_read(&config, &result);
    }
}

/// 同じworkerで始めた`Async`のタスクは、タスクのIDの下で、始める前に置いた根を読む。
#[test]
fn an_async_task_reads_a_root() {
    let program = with_roots(
        "\
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  stash 0 (show 56)
  println (Async.await (Async.start (fn () -> peek 0)))
",
    );
    for config in configs(1, Seat::Merged) {
        let (out, result) = run(&program, &config);
        assert_eq!(out, "56\n");
        assert_read(&config, &result);
    }
}

/// 最初のforkの後に置いた根は、次のforkが印を付ける。
#[test]
fn a_root_set_after_the_first_fork_is_marked_at_the_next() {
    let program = par_program(
        "\
entry main
fn main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(5)
  let u.1: unit = prim root_set[0](s.0)
  let t.2: obj = par (,) #0(&read0, &read0)
  let u.3: unit = call print_pair(t.2)
  let s.4: obj = extern \"core.Prelude.Show Int.show\"(6)
  let u.5: unit = prim root_set[1](s.4)
  let t.6: obj = par (,) #0(&read0, &read1)
  tail call print_pair(t.6)
}
",
    );
    for config in configs(1, Seat::Merged) {
        let (out, result) = run(&program, &config);
        assert_eq!(out, "5\n5\n5\n6\n");
        assert_read(&config, &result);
    }
}

/// 印を付け終えた根より前の空の根に置くと、数がその番号まで下がり、次のforkがその根に印を付ける。
#[test]
fn a_root_set_below_the_count_is_marked_again() {
    let program = par_program(
        "\
entry main
fn main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(6)
  let u.1: unit = prim root_set[1](s.0)
  let t.2: obj = par (,) #0(&read1, &read1)
  let u.3: unit = call print_pair(t.2)
  let s.4: obj = extern \"core.Prelude.Show Int.show\"(5)
  let u.5: unit = prim root_set[0](s.4)
  let t.6: obj = par (,) #0(&read1, &read0)
  tail call print_pair(t.6)
}
",
    );
    for config in configs(1, Seat::Merged) {
        let (out, result) = run(&program, &config);
        assert_eq!(out, "6\n6\n6\n5\n");
        assert_read(&config, &result);
    }
}

/// 2つのworkerでは、右の子をほかのworkerが取りうる。そのworkerの表は空なので、子は`RootMisuse`でrunを終える。
/// どのrunも、値を表示して根を読めたrunの結果で終わるか、何も表示せずに`RootMisuse`で終わる。
#[test]
fn two_workers_read_a_root_or_report_root_misuse() {
    let program = par_program(
        "\
entry main
fn main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(56)
  let u.1: unit = prim root_set[0](s.0)
  let t.2: obj = par (,) #0(&read0, &read0)
  tail call print_pair(t.2)
}
",
    );
    for config in configs(2, Seat::Merged) {
        let host = capture();
        let out = host.output();
        let host = host.into_ref();
        on_run_thread(|| {
            let mut machine = NativeMachine::new(&config, host);
            let loaded = machine
                .load(&program, &link(&program))
                .unwrap_or_else(|error| panic!("{error:?}"));
            let mut printed = 0;
            for _ in 0..20 {
                let result = machine.run(loaded, skip());
                let total = out.contents().len();
                if is_root_misuse(&result) {
                    assert_eq!(total, printed, "a failed run printed");
                } else {
                    assert_eq!(&out.contents()[printed..], "56\n56\n");
                    assert_read(&config, &result);
                }
                printed = total;
            }
            machine.close();
        });
    }
}

/// worker 0が置いた根を、分かれた席のメインのworkerに固定したタスクが読む。メインのworkerの表は空なので、runは
/// `RootMisuse`で終わる。
#[test]
fn a_pinned_task_on_the_separate_main_worker_reports_root_misuse() {
    let program = with_roots(
        "\
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  stash 0 (show 56)
  println (Async.run_on_main (fn () -> peek 0))
",
    );
    for config in configs(1, Seat::Separate) {
        let (out, result) = run(&program, &config);
        assert_eq!(out, "");
        assert!(is_root_misuse(&result), "{result:?}");
    }
}
