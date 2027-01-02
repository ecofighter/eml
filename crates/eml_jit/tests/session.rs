//! エンジンのセッション`NativeSession`。runは合わせた席の1つのworkerで、呼ぶスレッドの上で動き、ヒープはrunをまたいで
//! 生きる。runの終わりにヒープをどうするかは1つの表が決める (docs/spec/native.mdの「セッション」)。どのテストも
//! `on_run_thread`のスレッドで動く。JITしたコードを動かすので、Miriでは流さない。
#![cfg(not(miri))]
use eml_runtime::CompileMode;
use std::sync::Arc;

use eml_heap::{ArithFault, Fault, HeapError};
use eml_io::Clock;
use eml_jit::{LoadError, Loaded, NativeSession};
use eml_lir::Trusted;
use eml_runtime::image::Census;
use eml_runtime::{Finished, RunConfig, RunFault, RuntimeError};
use eml_sched::config::Sched;
use eml_sched::{Control, Limits};
use eml_test_support::{RecordingHost, capture, link, on_run_thread};

use crate::common::native::{interrupting_host, program, unverified};

/// 根の誤った読み書きでrunを終えるfault。
const ROOT_MISUSE: RunFault = RunFault::Extern(Fault::Heap(HeapError::RootMisuse));

/// ゼロ除算でrunを終えるfault。
const DIVISION_BY_ZERO: RunFault = RunFault::Extern(Fault::Arith(ArithFault::DivisionByZero));

/// 1を表示するLIR。
const PRINT_ONE: &str = "\
entry entry$main
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(1)
  let u.1: unit = extern std.Prelude.println(s.0)
  return u.1
}
";

/// 検査モードと速いモードの設定。設定はrunの止めるビットを持つので、テストごとに作る。
fn configs() -> [RunConfig; 2] {
    [
        RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug),
        RunConfig::new(Clock::virtual_time()),
    ]
}

/// `program`を`session`に読み込む。
fn extend(session: &mut NativeSession, program: &Trusted) -> Result<Loaded, LoadError> {
    // SAFETY: P2はテストが負う。どのテストも、同じ名前の関数を同じコードで書き、前の入力の根は置いた型のまま読む
    unsafe { session.extend(program, &link(program)) }
}

/// `program`を読み込んだ`config`のセッションと、その標準出力。
fn loaded(
    config: &RunConfig,
    program: &Trusted,
) -> (NativeSession, Loaded, eml_test_support::Capture) {
    let host = capture();
    let out = host.output();
    let mut session = NativeSession::new(config, host.into_ref());
    let loaded = extend(&mut session, program).unwrap_or_else(|error| panic!("{error:?}"));
    (session, loaded, out)
}

fn ok(result: Result<Finished, RuntimeError>) -> Finished {
    result.unwrap_or_else(|error| panic!("{error}"))
}

/// 止めるビットは、`extend`の前に立てても後に立てても、runの始めのループがどのコードより先に読み、runを止める。
/// 誤りはコードのアドレスを持たない`<native code>`を名指す。割り込みは続けられる誤りなので、セッションは回復して
/// 使い続けられる。
#[test]
fn an_interrupt_set_before_a_session_run_stops_it_before_any_code() {
    on_run_thread(|| {
        let program = program(PRINT_ONE);
        for before in [true, false] {
            for config in configs() {
                let host = capture();
                let out = host.output();
                let mut session = NativeSession::new(&config, host.into_ref());
                if before {
                    config.control.interrupt();
                }
                let loaded = extend(&mut session, &program).unwrap();
                if !before {
                    config.control.interrupt();
                }
                let result = session.run(loaded);
                assert_eq!(
                    result.map_err(|error| error.to_string()),
                    Err("interrupted in `<native code>`".to_string()),
                    "before: {before}, mode: {:?}",
                    config.mode
                );
                assert_eq!(out.contents(), "");
                assert!(session.is_usable());
                assert_eq!(session.close(Census::Check), Ok(()));
            }
        }
    })
}

/// セッションのrunは呼ぶスレッドをworker 0とメインのworkerにするので、固定したタスクも`main`も呼ぶスレッドで動く。
#[test]
fn run_on_main_in_a_session_runs_on_the_calling_thread() {
    on_run_thread(|| {
        let program = eml_test_support::lir(
            "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () -> println \"pinned\")
  println \"main\"
",
        );
        for config in configs() {
            let (host, _) = RecordingHost::new(None);
            let mut session = NativeSession::new(&config, host.host_ref());
            let loaded = extend(&mut session, &program).unwrap();
            let finished = ok(session.run(loaded));
            let lines = host.lines();
            let texts: Vec<&str> = lines.iter().map(|(line, _)| line.as_str()).collect();
            assert_eq!(texts, ["pinned", "main"]);
            let me = std::thread::current().id();
            assert!(lines.iter().all(|(_, thread)| *thread == me), "{lines:?}");
            assert_eq!(finished.pinned_tasks, 1);
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    })
}

/// 根に置いた文字列は、1回だけのrunの検査モードでは`Leak`になるが、セッションでは`close`が根を手放すので、
/// 漏れもcensusの残りもない。
#[test]
fn close_releases_roots_without_a_leak() {
    on_run_thread(|| {
        let program = program(
            "\
entry entry$main
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(56)
  let u.1: unit = prim root_set[0](s.0)
  return u.1
}
",
        );
        for config in configs() {
            let (mut session, loaded, _) = loaded(&config, &program);
            ok(session.run(loaded));
            assert!(session.is_usable());
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    })
}

/// 検査モードのセッションは、続けて使うヒープの漏れをrunごとには数えず、`close`で1回だけ数える。
#[test]
fn a_leak_is_reported_at_close_not_per_input() {
    on_run_thread(|| {
        // `f`は作った物体を手放さずに捨てる。verifierはこれを断る
        let program = unverified(
            "\
layout P { P(int) }
entry entry$main
fn entry$main() -> unit {
  let u.0: unit = call f(1)
  return u.0
}
fn f(n.0: int) -> unit {
  let d.1: obj = con P #0(n.0)
  return ()
}
",
        );
        let (mut session, loaded, _) = loaded(
            &RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug),
            &program,
        );
        ok(session.run(loaded));
        ok(session.run(loaded));
        assert!(session.is_usable());
        assert_eq!(
            session.close(Census::Check),
            Err(RuntimeError::Leak(vec![("Data".to_string(), 2)]))
        );
    })
}

/// 何も動かさずに断るrunは、ヒープに触れないので、セッションはそのまま使える。
#[test]
fn refusals_leave_the_session_usable() {
    let program = program(PRINT_ONE);
    // ほかのマシンの`Loaded`は断り、その後で自分の`Loaded`が動く
    on_run_thread(|| {
        for config in configs() {
            let (mut session, own, out) = loaded(&config, &program);
            let (mut other, foreign, _) = loaded(&config, &program);
            assert_eq!(
                session.run(foreign).map_err(|error| error.to_string()),
                Err("internal error: a loaded entry of another machine in ``".to_string())
            );
            assert!(session.is_usable());
            ok(session.run(own));
            assert_eq!(out.contents(), "1\n");
            ok(other.run(foreign));
            assert_eq!(session.close(Census::Check), Ok(()));
            assert_eq!(other.close(Census::Check), Ok(()));
        }
    });
    // workerを2つ持つ設定のrunは断る。workerの数は`Control`が決めるので、同じセッションのrunはどれも断られる。
    // 1つのworkerの設定のセッションは動く
    on_run_thread(|| {
        for config in configs() {
            let two = config.clone().with_control(Arc::new(Control::new(Limits {
                workers: 2,
                ..Limits::default()
            })));
            let (mut session, loaded, out) = self::loaded(&two, &program);
            assert_eq!(
                session.run(loaded).map_err(|error| error.to_string()),
                Err("internal error: a session run has one worker in `<native code>`".to_string())
            );
            assert!(session.is_usable());
            assert_eq!(out.contents(), "");
            assert_eq!(session.close(Census::Check), Ok(()));
            let (mut session, loaded, out) = self::loaded(&config, &program);
            ok(session.run(loaded));
            assert_eq!(out.contents(), "1\n");
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    });
    // 1 MiBの呼ぶスレッドは小さすぎるので断る。セッションはスレッドの間を動かないので、動くrunは`on_run_thread`の
    // スレッドのセッションで確かめる
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(1 << 20)
            .spawn_scoped(scope, || {
                for config in configs() {
                    let (mut session, loaded, out) = loaded(&config, &program);
                    assert_eq!(
                        session.run(loaded).map_err(|error| error.to_string()),
                        Err(format!(
                            "internal error: {} in `<native code>`",
                            eml_runtime::run::TOO_SMALL
                        ))
                    );
                    assert!(session.is_usable());
                    assert_eq!(out.contents(), "");
                    assert_eq!(session.close(Census::Check), Ok(()));
                }
            })
            .expect("the small thread starts")
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
    });
    on_run_thread(|| {
        for config in configs() {
            let (mut session, loaded, out) = loaded(&config, &program);
            ok(session.run(loaded));
            assert_eq!(out.contents(), "1\n");
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    });
    // 根の項がなく、入口が引数を取るrunは断る (R-17)。読み込みは1つなので、ほかに動かす`Loaded`はない
    let with_parameters = self::program(
        "\
entry entry$main
fn entry$main(n.0: int) -> unit {
  return ()
}
",
    );
    on_run_thread(|| {
        for config in configs() {
            let (mut session, loaded, out) = loaded(&config, &with_parameters);
            let error = session.run(loaded).unwrap_err().to_string();
            assert!(
                error.contains("the entry function takes parameters"),
                "{error}"
            );
            assert!(session.is_usable());
            assert_eq!(out.contents(), "");
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    });
}

/// 壊れた誤りで終わったrunの後、セッションはヒープを持たない。`RootMisuse`は表の最後の行で落とし、その後のrunは
/// 断られ、`extend`は`LoadError::Unusable`を返し、`close`は何もせずに終わる。続けられる誤りのゼロ除算は回復の行に
/// 入るので、セッションは使い続けられ、後のrunが前の入力の根を読み、`close`は漏れを報告しない。
#[test]
fn a_run_ended_by_an_error_leaves_no_heap() {
    on_run_thread(|| {
        let misuse = program(
            "\
entry entry$main
fn entry$main() -> unit {
  let t.0: obj = prim root_get[0]()
  decref t.0
  return ()
}
",
        );
        for config in configs() {
            let (mut session, loaded, out) = loaded(&config, &misuse);
            let error = session.run(loaded).unwrap_err();
            match &error {
                RuntimeError::Fault { fault, .. } => assert_eq!(*fault, ROOT_MISUSE, "{error:?}"),
                other => panic!("{other:?}"),
            }
            assert!(error.is_broken());
            assert_eq!(out.contents(), "");
            assert!(!session.is_usable());
            assert_eq!(
                session.run(loaded).map_err(|error| error.to_string()),
                Err("internal error: the session has no heap in `<native code>`".to_string())
            );
            assert_eq!(extend(&mut session, &misuse), Err(LoadError::Unusable));
            assert_eq!(session.close(Census::Check), Ok(()));
        }
        let division = eml_test_support::lir(
            "\
zero : Int -> <Panic> Int
zero n = if n == 0 then 0 else zero (n - 1)
main : Unit -> <IO, Panic> Unit
main () = println (show (1 / zero 3))
",
        );
        let (keep, read) = (program(KEEP_56), program(READ_ROOT_0));
        for config in configs() {
            let (mut session, kept, out) = loaded(&config, &keep);
            ok(session.run(kept));
            let loaded = extend(&mut session, &division).unwrap();
            let error = session.run(loaded).unwrap_err();
            match &error {
                RuntimeError::Fault { fault, .. } => {
                    assert_eq!(*fault, DIVISION_BY_ZERO, "{error:?}")
                }
                other => panic!("{other:?}"),
            }
            assert!(!error.is_broken());
            assert!(session.is_usable());
            let loaded = extend(&mut session, &read).unwrap();
            ok(session.run(loaded));
            assert_eq!(out.contents(), "56\n");
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    })
}

/// 根0に文字列`56`を置く入力。
const KEEP_56: &str = "\
entry keep
fn keep() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(56)
  let u.1: unit = prim root_set[0](s.0)
  return u.1
}
";

/// 根0の文字列を出力する入力。
const READ_ROOT_0: &str = "\
entry read
fn read() -> unit {
  let t.0: obj = prim root_get[0]()
  let u.1: unit = extern std.Prelude.println(t.0)
  return u.1
}
";

/// rowに`Async`を持つ入力は根のタスクとして動き、同じ`Loaded`をセッションで2回動かせる。
#[test]
fn an_async_expression_input_runs_on_a_session_twice() {
    on_run_thread(|| {
        for (input, expected) in [
            ("Async.spawn (fn () -> println \"child\")", "child\nchild\n"),
            ("Async.await (Async.start (fn () -> 41)) + 1", ""),
        ] {
            let program = eml_test_support::lir_inputs(&["import std.Async", input]);
            assert!(program.root.is_some(), "{input}");
            for config in configs() {
                let (mut session, loaded, out) = loaded(&config, &program);
                ok(session.run(loaded));
                ok(session.run(loaded));
                assert_eq!(out.contents(), expected, "{input}");
                assert_eq!(session.close(Census::Check), Ok(()), "{input}");
            }
        }
    })
}

/// 出力する関数`say`。
const SAY: &str = "\
fn say(s.0: obj) -> unit {
  let u.1: unit = extern std.Prelude.println(s.0)
  return u.1
}
";

/// 根の項を持つプログラムで、引数を取る始めの関数と、引数がちょうど1つでない入口は、runがどちらのモードでも何も
/// 実行せずに断る。セッションは使い続けられ、後の追記が動く。verifierも拒むので`unverified`で包む。始めの2つの
/// 入口の`t.0`は所有する値で、本体が`decref`する。残りの引数 (始めの関数の`n.0`と入口の`u.1`) は貸された値で、
/// 本体は読まない (docs/spec/lir.mdの「エンジンの約束」のR-17)。
#[test]
fn a_root_with_other_arities_is_refused() {
    let start = |params: &str| {
        format!(
            "\
entry entry$main
root start
fn start({params}) -> obj {{
  let s.1: obj = const \"start\"
  let u.2: unit = call say(s.1)
  let t.3: obj = const \"handle\"
  return t.3
}}
"
        )
    };
    let entry = |params: &str, head: &str| {
        format!(
            "\
fn entry$main({params}) -> unit {{
{head}  let s.5: obj = const \"entry\"
  tail call say(s.5)
}}
{SAY}"
        )
    };
    let cases = [
        (
            format!(
                "{}{}",
                start("borrowed n.0: int"),
                entry("t.0: obj", "  decref t.0\n")
            ),
            "the start function takes parameters",
        ),
        (
            format!(
                "{}{}",
                start(""),
                entry("t.0: obj, borrowed u.1: obj", "  decref t.0\n")
            ),
            "the entry function does not take one parameter",
        ),
        (
            format!("{}{}", start(""), entry("", "")),
            "the entry function does not take one parameter",
        ),
    ];
    let after = program(&format!(
        "\
entry after
fn after() -> unit {{
  let s.0: obj = const \"after\"
  tail call say(s.0)
}}
{SAY}"
    ));
    on_run_thread(|| {
        for (text, expected) in &cases {
            for config in configs() {
                let (mut session, refused, out) = loaded(&config, &unverified(text));
                let error = session.run(refused).unwrap_err().to_string();
                assert!(error.contains(expected), "{error}\n{text}");
                assert!(session.is_usable());
                assert_eq!(out.contents(), "");
                let loaded = extend(&mut session, &after).unwrap();
                ok(session.run(loaded));
                assert_eq!(out.contents(), "after\n");
                assert_eq!(session.close(Census::Check), Ok(()));
            }
        }
    })
}

/// 1つ目の追記が根に置いた文字列を、2つ目の追記の`Loaded`が2回のrunで読む。根はrunをまたいで残り、読むrunは
/// 根を変えない。`close`が根を手放すので漏れはない。
#[test]
fn a_root_persists_across_runs() {
    let keep = program(
        "\
entry entry$main
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(56)
  let u.1: unit = prim root_set[0](s.0)
  return u.1
}
",
    );
    let read = program(
        "\
entry read
fn read() -> unit {
  let t.0: obj = prim root_get[0]()
  let u.1: unit = extern std.Prelude.println(t.0)
  return u.1
}
",
    );
    on_run_thread(|| {
        for config in configs() {
            let (mut session, loaded, out) = loaded(&config, &keep);
            ok(session.run(loaded));
            let loaded = extend(&mut session, &read).unwrap();
            ok(session.run(loaded));
            ok(session.run(loaded));
            assert_eq!(out.contents(), "56\n56\n");
            assert!(session.is_usable());
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    })
}

/// セッションのrunは、前のrunのchannelのgenerationを受け継ぐ。根に置いた`Chan Int`は、置いたrunの終わりに放される。
/// 後のrunは同じslotに`Chan Bool`を開くが、generationが違うので、古いハンドルは閉じて空のchannelとして読める。同じ
/// slotになるのは、登録表が空いた添字の小さいものから使い、`c`を作るrunでも`probe`のrunでも、`Async`の行がなく
/// タスクのセルを持たないので、そのchannelがrunで最初のセルになるからである。眠る入力は、セッションのrunで
/// タイマーが動くことだけを示す。時計そのものを受け継ぐことは、`eml_runtime::session`の
/// `a_session_carries_its_clock_across_runs`が確かめる (docs/spec/stdlib.mdの「`std.Chan`」)。
#[test]
fn clock_and_generations_continue_across_runs() {
    let inputs = [
        "import std.Async",
        "import std.Chan",
        "let c : Chan.Chan Int = Chan.new 1",
        "Async.sleep_ms 5",
        "\
probe : Chan.Chan Int -> Chan.Chan Bool -> <IO> Unit
probe old live =
  let _ = Chan.try_send True live
  println \"\\{show (Chan.try_recv old)} \\{show (Chan.try_recv live)}\"
",
        "probe c (Chan.new 1)",
        "Async.sleep_ms 5",
    ];
    // 宣言だけの入力は関数を持たないので、REPLと同じく、式と`let`の入力だけを追記して流す
    let programs: Vec<Trusted> = [3, 4, 6, 7]
        .into_iter()
        .map(|count| eml_test_support::lir_inputs(&inputs[..count]))
        .collect();
    on_run_thread(|| {
        for config in configs() {
            let host = capture();
            let out = host.output();
            let mut session = NativeSession::new(&config, host.into_ref());
            for program in &programs {
                let loaded =
                    extend(&mut session, program).unwrap_or_else(|error| panic!("{error:?}"));
                ok(session.run(loaded));
            }
            assert_eq!(out.contents(), "Drained Got True\n");
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    })
}

/// 回復の行の後のrunを流す入力の列。`prefix`の後に`fail`を置き、最後の入力で根の`x`を読む。どの読み込みも、前の
/// 入力を同じ番号で持つので、同じ名前の関数は同じコードである。
fn recovery_inputs<'a>(prefix: &[&'a str], fail: &'a str, last: &'a str) -> [Trusted; 3] {
    let mut inputs = prefix.to_vec();
    let first = eml_test_support::lir_inputs(&inputs);
    inputs.push(fail);
    let failing = eml_test_support::lir_inputs(&inputs);
    inputs.push(last);
    [first, failing, eml_test_support::lir_inputs(&inputs)]
}

/// 続けられる終わりのどれの後も、セッションは回復し、後の入力が前の入力の根を読み、`close`は漏れを報告しない。
/// 終わりは、externの誤り (ゼロ除算)、`exit`、割り込み、デッドロック、確保量の上限である。止めるビットは`clear`で
/// しか下りないので、REPLと同じく次のrunの前に下ろす。確保量の上限は、回復の後の小さいヒープには当たらない。
#[test]
fn every_recoverable_end_recovers_and_reads_an_earlier_root() {
    let prefix = [
        "import std.Async",
        "\
zero : Int -> <Panic> Int
zero n = if n == 0 then 0 else zero (n - 1)
",
        "\
grow : Int -> String -> <Panic> String
grow k s = if k == 0 then s else grow (k - 1) (s ++ s)
",
        "let x = show 56",
    ];
    let cases = [
        ("println (show (1 / zero 3))", "division by zero"),
        ("(exit 3 : Unit)", "exit 3"),
        ("println \"never\"", "interrupted"),
        (
            "Async.scope (fn s -> Async.spawn_in s (fn () -> Async.shield (fn () -> Async.drain_within 10 s)))",
            "deadlock",
        ),
        ("println (grow 40 \"ab\")", "the memory limit is exceeded"),
    ];
    on_run_thread(|| {
        for (fail, expected) in cases {
            let programs = recovery_inputs(&prefix, fail, "println x");
            for mode in [CompileMode::Debug, CompileMode::Release] {
                let control = Arc::new(Control::new(Limits {
                    max_bytes: 16 << 20,
                    ..Limits::default()
                }));
                let config = RunConfig::new(Clock::virtual_time())
                    .with_mode(mode)
                    .with_control(Arc::clone(&control));
                let (mut session, loaded, out) = loaded(&config, &programs[0]);
                ok(session.run(loaded));
                let loaded = extend(&mut session, &programs[1]).unwrap();
                if expected == "interrupted" {
                    control.interrupt();
                }
                let ended = match session.run(loaded) {
                    Ok(finished) => format!("exit {}", finished.exit.unwrap_or(-1)),
                    Err(error) => {
                        assert!(!error.is_broken(), "{error:?}");
                        error.to_string()
                    }
                };
                assert!(ended.starts_with(expected), "{ended}");
                assert!(session.is_usable(), "{fail}");
                control.clear();
                let loaded = extend(&mut session, &programs[2]).unwrap();
                ok(session.run(loaded));
                assert_eq!(out.contents(), "56\n", "{fail}");
                assert_eq!(session.close(Census::Check), Ok(()), "{fail}");
            }
        }
    })
}

/// 割り込みと確保量の上限が、領域を開いたまま回るループを止める。持ち回る領域と、その周が開いた領域は、セルの持つ文字列ごと
/// 回復が捨て、`close`は漏れを報告しない (docs/spec/object-model.mdの「回復」)。割り込みは周の中の書き込みが立て、`within`の中の
/// ループの頭が読む。
#[test]
fn a_loop_that_holds_regions_is_stopped_without_a_leak() {
    let prefix = [
        "import std.Arena as Arena (Heap, NewArena (..), Region, finish, get, ref, within)",
        "\
fill : Region h -> Int -> Int -> <Heap h, IO, Panic> Unit
fill outer said n =
  if n == said then println \"round\" else ()
  let New a = Arena.new ()
  finish a (fn g ->
    let mine = ref g (show n)
    let _ = ref outer (get mine)
    ())
  fill outer said (n + 1)
",
        "\
hold : Int -> <IO, Panic> Unit
hold said =
  let New a = Arena.new ()
  let ((), a) = within a (fn g -> fill g said 0)
  Arena.close a
",
        "let x = show 56",
    ];
    let cases = [
        ("hold 20", "interrupted in `fill", "round\n"),
        ("hold (0 - 1)", "the memory limit is exceeded in `", ""),
    ];
    on_run_thread(|| {
        for (fail, expected, printed) in cases {
            let programs = recovery_inputs(&prefix, fail, "let y = x ++ x");
            for mode in [CompileMode::Debug, CompileMode::Release] {
                let control = Arc::new(Control::new(Limits {
                    max_bytes: 4 << 20,
                    ..Limits::default()
                }));
                let config = RunConfig::new(Clock::virtual_time())
                    .with_mode(mode)
                    .with_control(Arc::clone(&control));
                let (host, out) = interrupting_host(&control);
                let mut session = NativeSession::new(&config, host);
                let first = extend(&mut session, &programs[0]).unwrap();
                ok(session.run(first));
                let failing = extend(&mut session, &programs[1]).unwrap();
                let error = session.run(failing).unwrap_err();
                assert!(error.to_string().starts_with(expected), "{error}");
                assert!(!error.is_broken(), "{error:?}");
                assert_eq!(out.lock().unwrap().as_slice(), printed.as_bytes());
                control.clear();
                let last = extend(&mut session, &programs[2]).unwrap();
                ok(session.run(last));
                assert_eq!(session.close(Census::Check), Ok(()), "{fail}, {mode:?}");
            }
        }
    })
}

/// `Async`の行を持つ入力のタスクが前の入力の根を読んでから誤りで終わる。回復の後、次の`Async`の入力のタスクが
/// また根を読む。回復は印の付いた根を局所の物体として写し、印を付け終えた根の数を0に戻すので、次のタスクの始めが
/// 根にまた印を付ける。
#[test]
fn an_async_input_fails_recovers_and_the_next_reads_a_root() {
    let prefix = [
        "import std.Async",
        "\
zero : Int -> <Panic> Int
zero n = if n == 0 then 0 else zero (n - 1)
",
        "let x = show (20 + 1)",
    ];
    let programs = recovery_inputs(
        &prefix,
        "\
Async.await (Async.start (fn () ->
  println x
  1 / zero 3))
",
        "Async.await (Async.start (fn () -> println x))",
    );
    assert!(programs[1].root.is_some());
    assert!(programs[2].root.is_some());
    on_run_thread(|| {
        for config in configs() {
            let (mut session, loaded, out) = loaded(&config, &programs[0]);
            ok(session.run(loaded));
            let loaded = extend(&mut session, &programs[1]).unwrap();
            // タスクの誤りは、`await`が根のタスクで起こし直す`Panic`になる
            let error = session.run(loaded).unwrap_err();
            assert_eq!(error.to_string(), "panicked: division by zero in `input$4`");
            assert!(!error.is_broken());
            assert!(session.is_usable());
            let loaded = extend(&mut session, &programs[2]).unwrap();
            ok(session.run(loaded));
            assert_eq!(out.contents(), "21\n21\n");
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    })
}

/// `evv`にevidenceを置いたままゼロ除算で止まったrunの後、セッションは回復する。次のrunは終わりの確かめを通り、
/// 捨てたスタックと`evv`に残った物体も消えるので、`close`の漏れの検査も通る (docs/spec/object-model.mdの「回復」)。
#[test]
fn a_continuable_error_recovers_the_heap_for_the_next_run() {
    let first = program(
        "\
effect A { a(unit) -> unit }
entry main
fn main() -> unit {
  let w.0: evv = prim evv_get()
  dup w.0
  let e.1: ev lin = evidence A((), w.0) [&a$entry]
  let w.2: evv = prim evv_enter(w.0, e.1)
  let u.3: unit = prim evv_set(w.2)
  let u.6: unit = drop e.1
  let n.4: int = extern \"core.Prelude.Div Int.%\"(1, 0)
  return ()
}
internal clause A.a fn a$entry(e.0: cev, u.1: unit) -> unit {
  decref e.0
  return ()
}
",
    );
    let second = program(
        "\
entry second
fn second() -> unit {
  let s.0: obj = const \"after\"
  let u.1: unit = extern std.Prelude.println(s.0)
  return u.1
}
",
    );
    on_run_thread(|| {
        for config in configs() {
            let (mut session, loaded, out) = loaded(&config, &first);
            let error = session.run(loaded).unwrap_err();
            assert_eq!(error.to_string(), "division by zero in `main`");
            assert!(!error.is_broken());
            assert!(session.is_usable());
            let loaded = extend(&mut session, &second).unwrap();
            ok(session.run(loaded));
            assert_eq!(out.contents(), "after\n");
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    })
}

/// 回復の写しの確保と`dup`は`RunStats`に数えない。1つ目のrunは根に共有のある値を置き (写すと子に`dup`が要る)、根に
/// 置かない物体も作る。RCの仕事をしないrunで失敗させて回復しても、何もしない3つ目のrunの数は、失敗するrunを
/// はさまないセッションの3つ目のrunと同じである (docs/spec/scheduler.mdの「`RunStats`」)。
#[test]
fn recovery_work_is_not_counted_in_run_stats() {
    let first = program(
        "\
layout (,) { (,)(tobj, tobj) }
entry first
fn first() -> unit {
  let s.0: obj = const \"leaf\"
  dup s.0
  dup s.0
  dup s.0
  let x.1: obj = con (,) #0(s.0, s.0)
  dup x.1
  let y.2: obj = con (,) #0(x.1, x.1)
  let z.3: obj = con (,) #0(s.0, s.0)
  decref z.3
  let u.4: unit = prim root_set[1](y.2)
  return u.4
}
",
    );
    let fail = program(
        "\
entry fail
fn fail() -> unit {
  let n.0: int = extern \"core.Prelude.Div Int.%\"(1, 0)
  return ()
}
",
    );
    let third = program(
        "\
entry third
fn third() -> unit {
  return ()
}
",
    );
    let stats = |programs: &[&Trusted]| {
        let host = capture();
        let mut session = NativeSession::new(
            &RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug),
            host.into_ref(),
        );
        let mut last = None;
        for program in programs {
            let loaded = extend(&mut session, program).unwrap();
            last = Some(session.run(loaded).map(|finished| finished.stats));
        }
        assert_eq!(session.close(Census::Check), Ok(()));
        last.expect("one run")
    };
    on_run_thread(|| {
        let with_fail = stats(&[&first, &fail, &third]).unwrap_or_else(|e| panic!("{e}"));
        let without = stats(&[&first, &third]).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(with_fail, without);
        assert_eq!(
            stats(&[&first, &fail]).map_err(|error| error.to_string()),
            Err("division by zero in `fail`".to_string())
        );
    })
}

/// 根の値は`Unr`なので、検証を通ったプログラムの根は`FileIn`に届かない。検証を通らない手書きのLIRで`FileIn`を根に
/// 置き、続けられる誤りで止めると、回復は`FileIn`を写せずに失敗する。その誤りは元の誤りと回復できない理由を持ち、
/// 壊れた誤りで、セッションはヒープを失う (docs/spec/native.mdの「セッション」)。
#[test]
fn a_failed_recovery_breaks_the_session() {
    let root = std::env::temp_dir().join(format!("eml_native-unrecovered-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("a.txt"), "abc").unwrap();
    // 根に`lin`の値を置くのはわざと入れた誤りで、回復が断る
    let text = unverified(
        "\
entry main
fn main() -> unit {
  let p.0: obj = const \"a.txt\"
  let h.1: obj lin = extern std.FileIn.open(p.0)
  let u.2: unit = prim root_set[1](h.1)
  let n.3: int = extern \"core.Prelude.Div Int.%\"(1, 0)
  return ()
}
",
    );
    let errors = on_run_thread(|| {
        configs().map(|config| {
            let host = eml_test_support::CaptureHost::new(root.clone());
            let mut session = NativeSession::new(&config, host.into_ref());
            let loaded = extend(&mut session, &text).unwrap();
            let error = session.run(loaded).unwrap_err();
            assert!(!session.is_usable());
            assert_eq!(session.close(Census::Check), Ok(()));
            error
        })
    });
    std::fs::remove_dir_all(&root).unwrap();
    for error in errors {
        assert!(
            matches!(
                &error,
                RuntimeError::Unrecovered {
                    cause,
                    reason: HeapError::Unrecoverable,
                } if matches!(
                    **cause,
                    RuntimeError::Fault { fault: DIVISION_BY_ZERO, .. }
                )
            ),
            "{error:?}"
        );
        assert!(error.is_broken());
        assert_eq!(
            error.to_string(),
            "division by zero in `main`\n\
             recovery failed: a session root reaches an object that recovery cannot copy"
        );
    }
}

/// `exit 3`で終わるプログラム。
const EXIT: &str = "\
entry main
fn main() -> unit {
  let z.0: unit = extern std.Prelude.exit(3)
  return z.0
}
";

/// 終わりの欄はrunごとに開くので、`exit`で終わったセッションの次のrunは`exit`を報告しない
/// (docs/spec/scheduler.mdの「誤り、止めること、終わり」)。
#[test]
fn a_session_runs_again_after_an_exit() {
    let quiet = program(
        "\
entry second
fn second() -> unit {
  return ()
}
",
    );
    on_run_thread(|| {
        let control = Arc::new(Control::new(Limits::default()));
        let config = RunConfig::new(Clock::virtual_time())
            .with_mode(CompileMode::Debug)
            .with_control(Arc::clone(&control));
        let (mut session, first, _) = loaded(&config, &program(EXIT));
        let second = extend(&mut session, &quiet).unwrap();
        assert_eq!(ok(session.run(first)).exit, Some(3));
        assert!(session.is_usable());
        assert_eq!(ok(session.run(second)).exit, None);
        assert_eq!(control.exit_code(), None);
        assert_eq!(session.close(Census::Check), Ok(()));
    })
}

/// 本体が`FileIn`を持ち、別のタスクが中の`Async.scope`で待つ間に、タスク`t`が`exit 3`を呼ぶ。タスクの底の`exit`は
/// ほかのタスクを動かさずにrunを捨て、回復がヒープを入れ替えるので、`close`は漏れを報告せず、同じセッションの次の
/// runも動く (docs/spec/scheduler.mdの「誤り、止めること、終わり」)。
#[test]
fn an_exit_from_a_task_recovers_and_reports_the_code() {
    let src = "\
import std.Async
import std.FileIn
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let f = FileIn.open \"a.txt\"
  let t = Async.start (fn () ->
    Async.yield_now ()
    println \"exiting\"
    (exit 3 : Unit))
  let u = Async.start (fn () ->
    Async.scope (fn _ ->
      Async.yield_now ()
      Async.yield_now ()
      println \"never\"))
  Async.await t
  Async.await u
  FileIn.close f
";
    let quiet = program(
        "\
entry second
fn second() -> unit {
  return ()
}
",
    );
    let first = eml_test_support::lir(src);
    let root = std::env::temp_dir().join(format!("eml_native-task-exit-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("a.txt"), "abc").unwrap();
    let outputs = on_run_thread(|| {
        configs().map(|config| {
            let host = eml_test_support::CaptureHost::new(root.clone());
            let out = host.output();
            let mut session = NativeSession::new(&config, host.into_ref());
            let first = extend(&mut session, &first).unwrap();
            let second = extend(&mut session, &quiet).unwrap();
            assert_eq!(ok(session.run(first)).exit, Some(3));
            assert!(session.is_usable());
            assert_eq!(ok(session.run(second)).exit, None);
            assert_eq!(session.close(Census::Check), Ok(()));
            out.contents()
        })
    });
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(outputs, ["exiting\n", "exiting\n"]);
}

/// 組の構築子。宣言はプログラムの先頭に要る。
const LAYOUT: &str = "layout (,) { (,)(tobj, tobj) }\n";

/// 根0の組を読む関数と、組を出力する関数。エントリは最初の関数なので、入力の後に置く。
const READERS: &str = "\
fn first(p.0: unit) -> tobj {
  let a.1: obj = prim root_get[0]()
  let (x.2: tobj, y.3: tobj) = unbox a.1 (,)
  dup x.2
  decref a.1
  return x.2
}
fn show_pair(t.0: tobj) -> unit {
  let (a.1: tobj, b.2: tobj) = unbox t.0 (,)
  let m.3: int = unbox a.1
  let n.4: int = unbox b.2
  decref t.0
  let s.5: obj = extern \"core.Prelude.Show Int.show\"(m.3)
  let u.6: unit = extern std.Prelude.println(s.5)
  let s.7: obj = extern \"core.Prelude.Show Int.show\"(n.4)
  let u.8: unit = extern std.Prelude.println(s.7)
  return u.8
}
";

/// REPLの`let`のように、組を根0に置く入力。
const KEEP_PAIR: &str = "\
entry keep
fn keep() -> unit {
  let b.0: tobj = box 5
  let c.1: tobj = box 6
  let a.2: obj = con (,) #0(b.0, c.1)
  let u.3: unit = prim root_set[0](a.2)
  return u.3
}
";

/// 右の子が根0を読んでから、深さの上限で止まる入力。`Panic`でない子の誤りなので、forkを開いたまま子の中でrunを
/// 終える (docs/spec/scheduler.mdの「子の誤り」)。
const FAIL_IN_A_CHILD: &str = "\
entry fail
fn fail() -> unit {
  let t.0: obj = par (,) #0(&first, &sink)
  tail call show_pair(t.0)
}
fn sink(p.0: unit) -> tobj {
  let x.1: tobj = call first(())
  decref x.1
  let t.2: tobj = call deeper(())
  return t.2
}
fn deeper(p.0: unit) -> tobj {
  let t.1: tobj = call deeper(())
  return t.1
}
";

/// 両方の子が根0を読む入力。右の子は子のIDで読む。
const READ_PAIR: &str = "\
entry read
fn read() -> unit {
  let t.0: obj = par (,) #0(&first, &first)
  tail call show_pair(t.0)
}
";

/// 子の誤りの後の回復は、共有の印の付いた根をエントリのタスクのIDの局所の物体として写し、印を付け終えた根の数を
/// 0に戻す。次の入力のforkがまた印を付けるので、同じセッションの`par`の子がまた根を読む。2つのモードと、逐次と
/// seedの方針で流し、どれも同じ結果になる。
#[test]
fn a_par_after_a_child_error_reads_the_roots_again() {
    let programs: Vec<Trusted> = [KEEP_PAIR, FAIL_IN_A_CHILD, READ_PAIR]
        .iter()
        .map(|input| program(&format!("{LAYOUT}{input}{READERS}")))
        .collect();
    let configs: Vec<RunConfig> = configs()
        .into_iter()
        .flat_map(|config| {
            [Sched::InOrder, Sched::Seeded(1)].map(|sched| config.clone().with_sched(sched))
        })
        .collect();
    on_run_thread(|| {
        for config in configs {
            let host = capture();
            let out = host.output();
            let mut session = NativeSession::new(&config, host.into_ref());
            let results: Vec<Result<(), String>> = programs
                .iter()
                .map(|program| {
                    let loaded = extend(&mut session, program).unwrap();
                    session.run(loaded).map(|_| ()).map_err(|error| {
                        assert!(!error.is_broken(), "{error}");
                        error.to_string()
                    })
                })
                .collect();
            assert_eq!(
                results,
                [
                    Ok(()),
                    Err("the call depth limit is exceeded in `deeper`".to_string()),
                    Ok(())
                ],
                "{} {:?}",
                config.mode == CompileMode::Debug,
                config.sched
            );
            assert_eq!(
                out.contents(),
                "5\n5\n",
                "{} {:?}",
                config.mode == CompileMode::Debug,
                config.sched
            );
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    })
}

/// `session`で`loaded`を表示するrunとして流す。
fn shown(
    session: &mut NativeSession,
    loaded: Loaded,
    max_chars: usize,
) -> (Finished, Option<String>) {
    // SAFETY: P4はテストが負う。表示するどのテストの入口も、結果を数える語で返すなら文字列を返す
    unsafe { session.run_shown(loaded, max_chars) }.unwrap_or_else(|error| panic!("{error}"))
}

/// 文字列を返す入口。表示するrunが結果を写して手放すので、検査モードの`close`は漏れを報告しない。
const SHOWN: &str = "\
entry shown
fn shown() -> obj {
  let s.0: obj = const \"x = \"
  let n.1: obj = extern \"core.Prelude.Show Int.show\"(42)
  let t.2: obj = extern core.Prelude.++(s.0, n.1)
  let u.3: obj = const \"printed\"
  let v.4: unit = extern std.Prelude.println(u.3)
  return t.2
}
";

/// 表示するrunは、入口が書いた行を書き出した後で、入口の結果の先頭の`max_chars`文字を返す。
#[test]
fn a_shown_entry_returns_its_text_after_the_output() {
    on_run_thread(|| {
        for config in configs() {
            let (mut session, loaded, out) = loaded(&config, &program(SHOWN));
            let (_, text) = shown(&mut session, loaded, 100);
            assert_eq!(text.as_deref(), Some("x = 42"));
            assert_eq!(out.contents(), "printed\n");
            let (_, text) = shown(&mut session, loaded, 3);
            assert_eq!(text.as_deref(), Some("x ="));
            assert_eq!(out.contents(), "printed\nprinted\n");
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    })
}

/// `Unit`を返す入口は文字列を返さないので、表示するrunは何も実行せずに内部の誤りで断る。速いモードで文字列でない
/// 語を読まないためである。セッションは使い続けられ、同じ`Loaded`の普通のrunは動く。
#[test]
fn a_shown_entry_must_return_an_object() {
    let program = program(PRINT_ONE);
    on_run_thread(|| {
        for config in configs() {
            let (mut session, loaded, out) = loaded(&config, &program);
            // SAFETY: P4: 入口の結果はRCのReprでないので約束に入らず、`run_shown`は実行する前に断る
            let error = unsafe { session.run_shown(loaded, 10) }.unwrap_err();
            assert!(
                matches!(
                    error,
                    RuntimeError::Fault {
                        fault: RunFault::Internal(_),
                        ..
                    }
                ),
                "{error:?}"
            );
            assert_eq!(
                error.to_string(),
                "internal error: the shown entry does not return an object in `entry$main`"
            );
            assert_eq!(out.contents(), "");
            assert!(session.is_usable());
            ok(session.run(loaded));
            assert_eq!(out.contents(), "1\n");
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    })
}

/// `exit`で終わった表示するrunは、入口の結果の代わりの値を文字列として写さず、終了コードを返す。写すのは入口が戻った
/// ときだけである。回復したセッションの次の表示するrunは、また結果を写す。
#[test]
fn a_shown_run_ended_by_exit_copies_nothing() {
    let exits = program(
        "\
entry exits
fn exits() -> tobj {
  let x.0: tobj = extern std.Prelude.exit(3)
  return x.0
}
",
    );
    on_run_thread(|| {
        for config in configs() {
            let (mut session, first, _) = loaded(&config, &exits);
            let second = extend(&mut session, &program(SHOWN)).unwrap();
            let (finished, text) = shown(&mut session, first, 10);
            assert_eq!((finished.exit, text), (Some(3), None));
            assert!(session.is_usable());
            let (finished, text) = shown(&mut session, second, 10);
            assert_eq!((finished.exit, text.as_deref()), (None, Some("x = 42")));
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    })
}

/// 表示するrunの結果の文字列は、`par`の右の子が子のIDで作ったものである。写して手放すと、子のIDの物体の解放が
/// 積まれる。終わりの検査の前にそれを取り込むので、検査モードの確かめは通る。
#[test]
fn a_shown_result_from_a_child_is_released_before_the_checks() {
    let program = program(&format!(
        "{LAYOUT}\
entry shown
fn shown() -> obj {{
  let t.0: obj = par (,) #0(&one, &text)
  let (x.1: tobj, s.2: tobj) = unbox t.0 (,)
  dup s.2
  decref t.0
  return s.2
}}
fn text(p.0: unit) -> tobj {{
  let s.1: obj = extern \"core.Prelude.Show Int.show\"(12345)
  return s.1
}}
fn one(p.0: unit) -> tobj {{
  let n.1: tobj = box 1
  return n.1
}}
"
    ));
    on_run_thread(|| {
        for config in configs() {
            let (mut session, loaded, _) = loaded(&config, &program);
            let (_, text) = shown(&mut session, loaded, 100);
            assert_eq!(text.as_deref(), Some("12345"));
            assert!(session.is_usable());
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    })
}

/// 表示するrunは、入口が連結で作った文字列を写す。写す長さは文字で数える。
#[test]
fn a_shown_entry_copies_its_result() {
    let program = program(
        "\
entry shown
fn shown() -> obj {
  let s.0: obj = const \"é\"
  let n.1: obj = extern \"core.Prelude.Show Int.show\"(7)
  let t.2: obj = extern core.Prelude.++(s.0, n.1)
  return t.2
}
",
    );
    on_run_thread(|| {
        for config in configs() {
            let (mut session, loaded, _) = loaded(&config, &program);
            let (_, text) = shown(&mut session, loaded, 10);
            assert_eq!(text.as_deref(), Some("é7"));
            let (_, text) = shown(&mut session, loaded, 1);
            assert_eq!(text.as_deref(), Some("é"));
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    })
}

/// rowに`Async`を持つ式の入力は、根のタスクとして動く。表示するrunは、入口が根のタスクの結果から作った文字列を写す。
/// 同じ`Loaded`を2回流しても、どちらのrunも写す。
#[test]
fn a_shown_task_entry_copies_the_root_tasks_result() {
    let program = eml_test_support::lir_inputs(&[
        "import std.Async",
        "Async.await (Async.start (fn () -> 41)) + 1",
    ]);
    assert!(program.root.is_some());
    on_run_thread(|| {
        for config in configs() {
            let (mut session, loaded, out) = loaded(&config, &program);
            for _ in 0..2 {
                let (_, text) = shown(&mut session, loaded, 100);
                assert_eq!(text.as_deref(), Some("42"));
            }
            assert_eq!(out.contents(), "");
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    })
}

/// 検査モードの表示するrunは、写す前に結果の種類を確かめる。入口が文字列でない数える語 (データの物体か、即値の
/// `tobj`) を返すと、何も写さずに`WrongKind`で終わる。ヒープの誤りは壊れた誤りなので、表の最後の行でヒープを落とし、
/// セッションは使えなくなる。panicはしない。
#[test]
fn a_checked_shown_run_of_a_non_string_drops_the_heap() {
    let entries = [
        "\
layout P { P(int) }
entry shown
fn shown() -> obj {
  let d.0: obj = con P #0(1)
  return d.0
}
",
        "\
entry shown
fn shown() -> tobj {
  let n.0: tobj = box 1
  return n.0
}
",
    ];
    on_run_thread(|| {
        for entry in entries {
            let config = RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug);
            let (mut session, loaded, out) = loaded(&config, &program(entry));
            // SAFETY: P4を破るが、検査モードは写す前に種類を確かめて`WrongKind`で止めるので、文字列でない語を読まない
            let error = unsafe { session.run_shown(loaded, 10) }.unwrap_err();
            assert!(
                matches!(
                    error,
                    RuntimeError::Fault {
                        fault: RunFault::Extern(Fault::Heap(HeapError::WrongKind)),
                        ..
                    }
                ),
                "{error:?}"
            );
            assert!(error.is_broken());
            assert_eq!(out.contents(), "");
            assert!(!session.is_usable());
            assert_eq!(
                extend(&mut session, &program(PRINT_ONE)),
                Err(LoadError::Unusable)
            );
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    })
}

/// 追記ごとに、その追記が定義した関数の出どころの表が1つ足される。すでにある関数は前の表にだけあり、前の表は変わらない
/// (docs/spec/native.mdの「出どころの表」)。
#[test]
fn each_extend_adds_its_own_origins() {
    let first = "\
entry entry$main
fn entry$main() -> unit {
  let n.0: int = call one()
  return ()
}
fn one() -> int {
  return 1
}
";
    let second = "\
entry entry$two
fn entry$two() -> unit {
  let n.0: int = call one()
  let m.1: int = call two()
  return ()
}
fn one() -> int {
  return 1
}
fn two() -> int {
  return 2
}
";
    on_run_thread(|| {
        let symbols = |session: &NativeSession, load: usize| -> Vec<String> {
            session.origins()[load]
                .functions()
                .map(|function| function.symbol().to_string())
                .collect()
        };
        for config in configs() {
            let config = config.with_origins(true);
            let mut session = NativeSession::new(&config, capture().into_ref());
            extend(&mut session, &program(first)).unwrap();
            assert_eq!(session.origins().len(), 1);
            let before = format!("{:?}", session.origins()[0]);
            extend(&mut session, &program(second)).unwrap();
            assert_eq!(session.origins().len(), 2);
            assert_eq!(format!("{:?}", session.origins()[0]), before);
            assert_eq!(symbols(&session, 0), ["f:entry$main", "f:one"]);
            assert_eq!(symbols(&session, 1), ["f:entry$two", "f:two"]);
            assert_eq!(session.close(Census::Check), Ok(()));
        }
        let mut session =
            NativeSession::new(&RunConfig::new(Clock::virtual_time()), capture().into_ref());
        extend(&mut session, &program(first)).unwrap();
        assert!(session.origins().is_empty());
        assert_eq!(session.close(Census::Check), Ok(()));
    })
}
