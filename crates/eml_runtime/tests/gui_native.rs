//! ネイティブのGUIのbackendを作るrunのテスト (docs/implementation/testing.mdの「`eml_runtime`の検証」)。backendは、1つのrunが
//! `Gui.run`を求めたときだけ作る (docs/spec/native.mdの「GUIのPark」)。メインのworkerはrunを呼んだスレッドで動くので、
//! どのテストも本体を`on_run_thread`のスレッドで動かす。JITしたコードを動かすので、Miriでは流さない。
#![cfg(not(miri))]

use eml_runtime::CompileMode;
use std::sync::Arc;
use std::thread::ThreadId;

use eml_gui::stub;
use eml_io::Clock;
use eml_runtime::gui::Backend;
use eml_runtime::{Finished, RunConfig, RuntimeError};
#[cfg(all(
    feature = "gui-native",
    any(target_os = "macos", target_os = "linux", windows)
))]
use eml_sched::park::DefaultPark;
use eml_sched::{Control, Limits};
use eml_test_support::{RecordingHost, link, on_run_thread, options};

fn limits(workers: usize) -> Arc<Control> {
    Arc::new(Control::new(Limits {
        workers,
        ..Limits::default()
    }))
}

/// 書いた行と書いたスレッド、stubの記録、runの結果。
type Ran = (
    Vec<(String, ThreadId)>,
    Vec<String>,
    Result<Finished, RuntimeError>,
);

/// 検査モードで`config`のrunを`execute`で1回行い、書いた行とstubの記録を返す。runは呼ぶスレッドで動く。
fn run_with(src: &str, config: RunConfig) -> Ran {
    stub::take_transcript();
    let (host, _) = RecordingHost::new(None);
    let program = eml_test_support::lir(src);
    let result = eml_jit::execute(
        &program,
        &link(&program),
        &config.with_mode(CompileMode::Debug),
        host.host_ref(),
        options(),
    );
    (host.lines(), stub::take_transcript(), result)
}

fn texts(lines: &[(String, ThreadId)]) -> Vec<String> {
    lines.iter().map(|(line, _)| line.clone()).collect()
}

fn finished(result: Result<Finished, RuntimeError>) -> Finished {
    result.unwrap_or_else(|error| panic!("{error}"))
}

fn holds(finished: &Finished) -> (u64, u64) {
    (finished.holds_raised, finished.holds_lowered)
}

const APP: &str = "\
import std.Async (Async)
import std.Async
import std.Chan
import std.Gui (Gui(..))
import std.Gui

data Msg =
  | Click
  | Posted
  | Quit

app : String -> Unit -> <Gui Msg, IO, Panic, Async> Unit
app title () =
  use _ <- Gui.window title Quit
  let loop () =
    match Gui.wait () with
      | Quit -> println \"closed \\{title}\"
      | _ -> loop ()
  loop ()
";

fn with_app(main: &str) -> String {
    format!("{APP}\n{main}")
}

/// backendを作れないrunでは、`Gui.run`は作るときの誤りで失敗する。`open_ui_raw`がゲートを放して印を下ろすので、
/// 誤りは次の`Gui.run`でも同じで、その後のプログラムは終わり、デッドロックもまた判定される。
#[cfg(all(
    feature = "gui",
    not(all(
        feature = "gui-native",
        any(target_os = "macos", target_os = "linux", windows)
    ))
))]
#[test]
fn a_failed_backend_creation_fails_each_run_and_lowers_the_holds() {
    on_run_thread(|| {
        let attempt = "\
main : Unit -> <IO, Panic, Async.Async> Unit
main () = Async.scope (fn _ ->
  let attempt () = match try_io (fn () -> Async.scope (fn _ -> Gui.run (app \"native\"))) with
    | Ok () -> println \"opened\"
    | Err e -> println (show e)
  attempt ()
  attempt ()";
        let error = "IOError { kind = NotAvailable, message = \"cannot open the GUI: built without the native toolkit\" }";
        let native = |src: &str| {
            let control = limits(1);
            let interrupt = Arc::clone(&control);
            let config = RunConfig::new(Clock::virtual_time())
                .with_control(control)
                .with_main_park(eml_runtime::gui::park(
                    Backend::Native,
                    Arc::new(move || interrupt.interrupt()),
                ));
            run_with(&with_app(src), config)
        };

        let (lines, transcript, result) = native(&format!("{attempt}\n  println \"after\")\n"));
        let finished = finished(result);
        assert_eq!(texts(&lines), [error, error, "after"]);
        assert_eq!(holds(&finished), (2, 2));
        assert!(transcript.is_empty(), "{transcript:?}");

        let (lines, _, result) = native(&format!(
            "{attempt}\n  let c : Chan.Chan Int = Chan.new 1\n  let _ = Chan.recv c\n  println \"unreachable\")\n"
        ));
        let Err(error_after) = result else {
            panic!("the run did not fail");
        };
        assert!(
            matches!(error_after, RuntimeError::Deadlock),
            "{error_after}"
        );
        assert_eq!(texts(&lines), [error, error]);
    })
}

/// GUIを求めないプログラムは、ネイティブのbackendの`Park`でも`DefaultPark`と同じに終わり、印も立たないので、backendを
/// 作ろうともしない。求めるプログラムでは作るのに失敗し、`Gui.run`ごとにその誤り`error`が届く。
#[cfg(all(
    feature = "gui-native",
    any(target_os = "macos", target_os = "linux", windows)
))]
fn assert_the_native_backend_is_made_only_when_a_run_asks_for_a_gui(error: &str) {
    let native = |src: &str| {
        let control = limits(1);
        let interrupt = Arc::clone(&control);
        let config = RunConfig::new(Clock::virtual_time())
            .with_control(control)
            .with_main_park(eml_runtime::gui::park(
                Backend::Native,
                Arc::new(move || interrupt.interrupt()),
            ));
        run_with(src, config)
    };
    let plain = "\
import std.Async
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  Async.run_on_main (fn () -> println \"pinned\")
";
    let (lines, _, result) = native(plain);
    let default = RunConfig::new(Clock::virtual_time())
        .with_control(limits(1))
        .with_main_park(Arc::new(|| Box::new(DefaultPark)));
    let (_, _, default_result) = run_with(plain, default);
    let (ran, default) = (finished(result), finished(default_result));
    assert_eq!(texts(&lines), ["pinned"]);
    assert_eq!(ran.stats, default.stats);
    assert_eq!(holds(&ran), (0, 0));

    let (lines, _, result) = native(&with_app(
        "\
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let attempt () = match try_io (fn () -> Async.scope (fn _ -> Gui.run (app \"native\"))) with
    | Ok () -> println \"opened\"
    | Err e -> println (show e)
  attempt ()
  attempt ()
",
    ));
    assert_eq!(texts(&lines), [error, error]);
    assert_eq!(holds(&finished(result)), (2, 2));
}

/// AppKitのbackendはメインのスレッドでしか作れず、テストはメインのスレッドで走らない。
#[cfg(all(feature = "gui-native", target_os = "macos"))]
#[test]
fn the_appkit_backend_is_made_only_when_a_run_asks_for_a_gui() {
    on_run_thread(|| {
        assert_the_native_backend_is_made_only_when_a_run_asks_for_a_gui(
            "IOError { kind = NotAvailable, message = \"cannot open the GUI: AppKit needs the main thread\" }",
        );
    })
}

/// Qtのbackendもメインのスレッドでしか作らないので、テストの中ではQApplicationを作らず、画面を開かない。
#[cfg(all(feature = "gui-native", target_os = "linux"))]
#[test]
fn the_qt_backend_is_made_only_when_a_run_asks_for_a_gui() {
    on_run_thread(|| {
        assert_the_native_backend_is_made_only_when_a_run_asks_for_a_gui(
            "IOError { kind = NotAvailable, message = \"cannot open the GUI: Qt needs the main thread\" }",
        );
    })
}

/// WinUIのbackendもメインのスレッドでしか作らないので、テストの中ではWindows App SDKのruntimeを読み込まず、画面を開かない。
#[cfg(all(feature = "gui-native", windows))]
#[test]
fn the_winui_backend_is_made_only_when_a_run_asks_for_a_gui() {
    on_run_thread(|| {
        assert_the_native_backend_is_made_only_when_a_run_asks_for_a_gui(
            "IOError { kind = NotAvailable, message = \"cannot open the GUI: the GUI opens only on the main thread\" }",
        );
    })
}
