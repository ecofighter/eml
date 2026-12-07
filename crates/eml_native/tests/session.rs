//! エンジンのセッション`NativeSession`。runは合わせた席の1つのworkerで、呼ぶスレッドの上で動き、ヒープはrunをまたいで
//! 生きる。runの終わりにヒープをどうするかは1つの表が決める (docs/spec/native.mdの「セッション」)。どのテストも
//! `on_run_thread`のスレッドで動く。JITしたコードを動かすので、Miriでは流さない。
#![cfg(not(miri))]
use std::sync::Arc;

use eml_heap::{ArithFault, Fault, HeapError};
use eml_lir::Trusted;
use eml_native::{LoadError, Loaded, NativeSession};
use eml_runtime::image::Census;
use eml_runtime::{Finished, RunConfig, RunFault, RuntimeError};
use eml_sched::{Control, Limits};
use eml_test_support::{RecordingHost, capture, link, on_run_thread};

use crate::common::native::{program, unverified};

/// 根の誤った読み書きでrunを終えるfault。
const ROOT_MISUSE: RunFault = RunFault::Extern(Fault::Heap(HeapError::RootMisuse));

/// ゼロ除算でrunを終えるfault。
const DIVISION_BY_ZERO: RunFault = RunFault::Extern(Fault::Arith(ArithFault::DivisionByZero));

/// 1を表示するLIR。
const PRINT_ONE: &str = "\
fn entry$main() -> unit {
  let s.0: obj = extern \"Prelude.Show Int.show\"(1)
  let u.1: unit = extern Prelude.println(s.0)
  return u.1
}
";

/// 検査モードと速いモードの設定。設定はrunの止めるビットを持つので、テストごとに作る。
fn configs() -> [RunConfig; 2] {
    [
        RunConfig::default().with_debug_heap(true),
        RunConfig::default(),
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
/// 誤りはコードのアドレスを持たない`<native code>`を名指す。止まったrunのヒープは今は落とす。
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
                    "before: {before}, checked: {}",
                    config.debug_heap
                );
                assert_eq!(out.contents(), "");
                assert!(!session.is_usable());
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
import Async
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
fn entry$main() -> unit {
  let s.0: obj = extern \"Prelude.Show Int.show\"(56)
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
        let (mut session, loaded, _) =
            loaded(&RunConfig::default().with_debug_heap(true), &program);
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

/// 誤りで終わったrunの後、セッションはヒープを持たない。`RootMisuse`は表の最後の行で落とし、回復できる誤りも、
/// 回復をまだしないので落とす。その後のrunは断られ、`extend`は`LoadError::Unusable`を返し、`close`は何もせずに終わる。
#[test]
fn a_run_ended_by_an_error_leaves_no_heap() {
    on_run_thread(|| {
        let misuse = program(
            "\
fn entry$main() -> unit {
  let t.0: obj = prim root_get[0]()
  decref t.0
  return ()
}
",
        );
        let division = eml_test_support::lir(
            "\
zero : Int -> <Panic> Int
zero n = if n == 0 then 0 else zero (n - 1)
main : Unit -> <IO, Panic> Unit
main () = println (show (1 / zero 3))
",
        );
        for (program, misused) in [(&misuse, true), (&division, false)] {
            for config in configs() {
                let (mut session, loaded, out) = loaded(&config, program);
                let error = session.run(loaded).unwrap_err();
                // `RootMisuse`は表の最後の行に入る壊れた誤りで、ゼロ除算は回復の行に入る続けられる誤りである。回復の行も
                // 今はヒープを落とす
                let expected = if misused {
                    ROOT_MISUSE
                } else {
                    DIVISION_BY_ZERO
                };
                match &error {
                    RuntimeError::Fault { fault, .. } => assert_eq!(*fault, expected, "{error:?}"),
                    other => panic!("{other:?}"),
                }
                assert_eq!(error.is_broken(), misused, "{error:?}");
                assert_eq!(out.contents(), "");
                assert!(!session.is_usable());
                assert_eq!(
                    session.run(loaded).map_err(|error| error.to_string()),
                    Err("internal error: the session has no heap in `<native code>`".to_string())
                );
                assert_eq!(extend(&mut session, program), Err(LoadError::Unusable));
                assert_eq!(session.close(Census::Check), Ok(()));
            }
        }
    })
}

/// rowに`Async`を持つ入力は根のタスクとして動き、同じ`Loaded`をセッションで2回動かせる。
#[test]
fn an_async_expression_input_runs_on_a_session_twice() {
    on_run_thread(|| {
        for (input, expected) in [
            ("Async.spawn (fn () -> println \"child\")", "child\nchild\n"),
            ("Async.await (Async.start (fn () -> 41)) + 1", ""),
        ] {
            let program = eml_test_support::lir_inputs(&["import Async", input]);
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
  let u.1: unit = extern Prelude.println(s.0)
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
fn entry$main() -> unit {
  let s.0: obj = extern \"Prelude.Show Int.show\"(56)
  let u.1: unit = prim root_set[0](s.0)
  return u.1
}
",
    );
    let read = program(
        "\
fn read() -> unit {
  let t.0: obj = prim root_get[0]()
  let u.1: unit = extern Prelude.println(t.0)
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
/// `a_session_carries_its_clock_across_runs`が確かめる (docs/spec/stdlib.mdの「`Std.Chan`」)。
#[test]
fn clock_and_generations_continue_across_runs() {
    let inputs = [
        "import Async",
        "import Chan",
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
