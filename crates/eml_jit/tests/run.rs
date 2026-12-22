//! `NativeMachine`のrunの席 (docs/spec/native.mdの「実行の始めと終わり」)。JITしたコードにエントリのstubを通して入るので、
//! Miriでは流さない。
#![cfg(not(miri))]
use std::sync::Arc;

use eml_cabi::Linked;
use eml_heap::{Control, Limits};
use eml_io::Clock;
use eml_jit::NativeMachine;
use eml_runtime::{Finished, RunConfig, RuntimeError};
use eml_test_support::capture;

use crate::common::native::{options, program};

const HELLO: &str = "\
entry entry$main
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(1)
  let u.1: unit = extern std.Prelude.println(s.0)
  return u.1
}
";

/// `stack`バイトのスタックを持つスレッドで、`HELLO`を流す。`driver`なら`with_driver`のマシン、そうでなければ`new`の
/// マシンである。標準出力と結果を返す。
fn run_on(
    stack: usize,
    driver: bool,
    config: &RunConfig,
) -> (String, Result<Finished, RuntimeError>) {
    let (out, mut finished) = runs_on(stack, driver, config, 1);
    (out, finished.remove(0))
}

/// `run_on`と同じ1つのマシンで、読み込んだ`HELLO`を`runs`回流す。最後の標準出力と、各runの結果を返す。
fn runs_on(
    stack: usize,
    driver: bool,
    config: &RunConfig,
    runs: usize,
) -> (String, Vec<Result<Finished, RuntimeError>>) {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(stack)
            .spawn_scoped(scope, || {
                let host = capture();
                let out = host.output();
                let mut machine = if driver {
                    // SAFETY: R-3: `TestDriver`は自分がしたことだけを報告し、貸されたbufferにはその操作の間だけ触れる
                    unsafe {
                        NativeMachine::with_driver(
                            config,
                            host.into_ref(),
                            Box::new(eml_io::TestDriver::new(None)),
                        )
                    }
                } else {
                    NativeMachine::new(config, host.into_ref())
                };
                let loaded = machine
                    .load(&program(HELLO), &Linked::default())
                    .unwrap_or_else(|error| panic!("{error:?}"));
                let finished = (0..runs).map(|_| machine.run(loaded, options())).collect();
                machine.close();
                (out.contents(), finished)
            })
            .expect("the calling thread starts")
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
    })
}

/// `workers`個のworkerのrunの設定。
fn config(workers: usize) -> RunConfig {
    let mut config = RunConfig::new(Clock::virtual_time());
    config.control = Arc::new(Control::new(Limits {
        workers,
        ..Limits::default()
    }));
    config
}

/// 小さい呼ぶスレッドのスタックのバイト数。glibcは終わったスレッドのスタックを取っておき、求めた大きさの4倍までの
/// ものを渡すので、2 MiBを求めると4 MiBより大きいスタックを受けうる。1 MiBを求めれば4 MiBを超えない。
const SMALL: usize = 1 << 20;

const TOO_SMALL: &str = "internal error: the calling thread's stack is too small for main-thread tasks in `<native code>`";

/// 渡したdriverのマシンは、呼ぶスレッドをworker 0とする合わせた席で、workerを1つ流す。だから小さい呼ぶスレッドでは
/// runは何も動かさずに断り、同じスレッドの`new`のマシン (分かれた席) は流れる。
#[test]
fn an_injected_driver_runs_one_merged_worker() {
    let (out, finished) = run_on(16 << 20, true, &config(1));
    assert_eq!(out, "1\n");
    assert_eq!(
        finished.map(|finished| (finished.exit, finished.workers)),
        Ok((None, 0))
    );
    let (out, finished) = run_on(SMALL, true, &config(1));
    assert_eq!(
        (out.as_str(), finished.map_err(|error| error.to_string())),
        ("", Err(TOO_SMALL.to_string()))
    );
    let (out, finished) = run_on(SMALL, false, &config(1));
    assert_eq!(
        (out.as_str(), finished.map(|finished| finished.exit)),
        ("1\n", Ok(None))
    );
}

/// 席はrunごとに、そのrunが持っていくdriverで決まる。driverを最初のrunが持っていった後の`with_driver`のマシンの
/// runは、分かれた席で流れるので、小さい呼ぶスレッドでも流れる (docs/spec/native.mdの「実行の始めと終わり」)。
/// 最初のrunは呼ぶスレッドが小さいので断られるが、それでもdriverを持っていく。このテストはそれに頼る。
#[test]
fn a_run_after_the_driver_is_spent_is_separate() {
    let (out, finished) = runs_on(SMALL, true, &config(1), 2);
    let finished: Vec<_> = finished
        .into_iter()
        .map(|finished| {
            finished
                .map(|finished| finished.exit)
                .map_err(|e| e.to_string())
        })
        .collect();
    assert_eq!(
        (out.as_str(), finished),
        ("1\n", vec![Err(TOO_SMALL.to_string()), Ok(None)])
    );
}

/// 渡したdriverのrunは、workerが2つなら何も始めずに断る (docs/spec/scheduler.mdの「I/Oの受け持ち」)。
#[test]
fn an_injected_driver_at_two_workers_is_refused() {
    let (out, finished) = run_on(16 << 20, true, &config(2));
    assert_eq!(
        (out.as_str(), finished.map_err(|error| error.to_string())),
        (
            "",
            Err(
                "internal error: an injected driver runs one worker in `<native code>`".to_string()
            )
        )
    );
}
