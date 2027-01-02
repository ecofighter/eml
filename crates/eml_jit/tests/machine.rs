//! JITのホスト`NativeMachine`と、呼び出しのない関数の下ろしと、入口の安全点 (docs/spec/native.md の「関数の形」、
//! docs/spec/native.md の「安全点」)。JITしたコードにエントリのstubを通して入るので、Miriでは流さない。
#![cfg(not(miri))]
use std::sync::atomic::{AtomicUsize, Ordering};

use eml_cabi::Linked;
use eml_io::Clock;
use eml_jit::{Arg, LoadError, NativeMachine};
use eml_runtime::RunConfig;
use eml_runtime::image::Options;
use eml_test_support::{capture, on_run_thread};

use crate::common::native::{
    agree, agree_lowered, call, clif, machine, native, native_unverified, options, program,
    unverified,
};

const MAIN: &str = "entry entry$main\nfn entry$main() -> unit {\n  return ()\n}\n";

#[test]
fn a_function_returns_its_argument() {
    let text = "entry f\nfn f(x.0: int) -> int {\n  return x.0\n}\n";
    for n in [0, 42, -7, i64::MIN, i64::MAX] {
        assert_eq!(call(text, "f", &[Arg::I64(n)]), [Arg::I64(n)]);
    }
    let text = format!("{MAIN}fn g(x.0: float) -> float {{\n  return x.0\n}}\n");
    assert_eq!(call(&text, "g", &[Arg::F64(-2.5)]), [Arg::F64(-2.5)]);
}

#[test]
fn many_values_return_in_order() {
    let text = format!(
        "{MAIN}\
         fn f(a.0: int, x.1: float) -> (int, float, int) {{\n  return (7, x.1, a.0)\n}}\n\
         fn g() -> (enum, tobj, unit) {{\n  return (#1, #2, ())\n}}\n"
    );
    assert_eq!(
        call(&text, "f", &[Arg::I64(3), Arg::F64(1.5)]),
        [Arg::I64(7), Arg::F64(1.5), Arg::I64(3)]
    );
    // タグは`enum`の位置ではその番号、`tobj`の位置では即値の語で、Unitは値0の即値である
    assert_eq!(
        call(&text, "g", &[]),
        [Arg::I64(1), Arg::I64((2 << 1) | 1), Arg::I64(1)]
    );
    let f = clif(&text, "f");
    assert!(f.contains("(i64, i64, f64) -> i64, f64, i64 tail"), "{f}");
}

#[test]
fn a_jump_passes_block_arguments() {
    let text = format!(
        "{MAIN}\
         fn f(a.0: int, b.1: int, x.2: float) -> (int, int, float) {{\n  jump b1(b.1, a.0, 2.5)\n\
         b1(c.3: int, d.4: int, y.5: float):\n  jump b2(y.5, c.3, d.4)\n\
         b2(z.6: float, e.7: int, g.8: int):\n  return (e.7, g.8, z.6)\n}}\n"
    );
    assert_eq!(
        call(&text, "f", &[Arg::I64(1), Arg::I64(2), Arg::F64(0.5)]),
        [Arg::I64(2), Arg::I64(1), Arg::F64(2.5)]
    );
}

#[test]
fn an_int_switch_takes_the_default() {
    let text = "\
layout core.Prelude.Bool { False, True }
entry f
fn f(n.0: int) -> int {
  switch n.0 { -3 -> b1, 1 -> b2, 2 -> b3, _ -> b4 }
b1:
  return 30
b2:
  return 10
b3:
  return 11
b4:
  return n.0
}
fn g(c.1: enum) -> int {
  switch c.1 core.Prelude.Bool { #0 -> b1, #1 -> b2 }
b1:
  return 20
b2:
  return 21
}
fn h() -> int {
  switch 2 { 1 -> b1, _ -> b2 }
b1:
  return 1
b2:
  return 2
}
";
    for (n, expected) in [
        (-3, 30),
        (1, 10),
        (2, 11),
        (0, 0),
        (5, 5),
        (i64::MIN, i64::MIN),
    ] {
        assert_eq!(call(text, "f", &[Arg::I64(n)]), [Arg::I64(expected)]);
    }
    assert_eq!(call(text, "g", &[Arg::I64(0)]), [Arg::I64(20)]);
    assert_eq!(call(text, "g", &[Arg::I64(1)]), [Arg::I64(21)]);
    // 定数のscrutineeは、コード生成の時点で行き先を決める
    assert_eq!(call(text, "h", &[]), [Arg::I64(2)]);
}

#[test]
fn an_entry_with_two_results_is_refused() {
    for text in [
        "entry entry$main\nfn entry$main() -> (int, int) {\n  return (1, 2)\n}\n",
        "entry entry$main\nfn entry$main() -> float {\n  return 1.5\n}\n",
    ] {
        let mut m = machine();
        assert_eq!(
            m.load(&program(text), &Linked::default()),
            Err(LoadError::Entry {
                function: "entry$main".to_string()
            })
        );
        m.close();
    }
}

/// 始めの関数が1語を返さなければ、`load`は誤りで始めの関数を名指す。
#[test]
fn a_start_function_with_two_results_is_refused() {
    let text = "\
entry entry$main
root start
fn start() -> (int, int) {
  return (1, 2)
}
fn entry$main(t.0: int) -> unit {
  return ()
}
";
    let mut m = machine();
    assert_eq!(
        m.load(&unverified(text), &Linked::default()),
        Err(LoadError::Start {
            function: "start".to_string()
        })
    );
    m.close();
    // `execute`の内部の誤りも、実行の入口でなく始めの関数を名指す
    let (out, result) = native_unverified(text);
    assert_eq!(out, "");
    let error = result.unwrap_err();
    assert!(
        matches!(&error, eml_runtime::RuntimeError::Fault { function, .. } if function == "start"),
        "{error:?}"
    );
    assert!(
        error
            .to_string()
            .contains("the start function does not return one word"),
        "{error}"
    );
}

#[test]
fn a_second_load_is_refused() {
    let text = format!("{MAIN}fn f(x.0: int) -> int {{\n  return x.0\n}}\n");
    let program = program(&text);
    let mut m = machine();
    let loaded = m.load(&program, &Linked::default()).unwrap();
    assert_eq!(m.load(&program, &Linked::default()), Err(LoadError::Loaded));
    // 断った後も、読み込んだプログラムはそのまま動く
    assert_eq!(m.run(loaded, options()).unwrap().exit, None);
    assert_eq!(
        // SAFETY: R-5: `f`はエフェクトを使わず、`int`の引数に前提はない
        unsafe { m.call("f", &[Arg::I64(4)], options()) }.unwrap(),
        [Arg::I64(4)]
    );
    m.close();

    // 失敗した読み込みも、マシンの1回の読み込みである
    let mut m = machine();
    let refused = crate::common::native::program(
        "entry entry$main\nfn entry$main() -> float {\n  return 1.5\n}\n",
    );
    assert!(matches!(
        m.load(&refused, &Linked::default()),
        Err(LoadError::Entry { .. })
    ));
    assert_eq!(m.load(&program, &Linked::default()), Err(LoadError::Loaded));
    m.close();
}

/// マシンはほかのマシンの`load`が返した`Loaded`を内部の誤りで断り、その後も自分の`Loaded`を実行する
/// (docs/spec/native.mdの「関数の形」)。
#[test]
fn a_loaded_of_another_machine_is_refused() {
    let program = program(MAIN);
    let mut m = machine();
    let mut other = machine();
    let own = m.load(&program, &Linked::default()).unwrap();
    let foreign = other.load(&program, &Linked::default()).unwrap();
    let error = m.run(foreign, options()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("a loaded entry of another machine"),
        "{error}"
    );
    assert_eq!(m.run(own, options()).unwrap().exit, None);
    m.close();
    other.close();
}

#[test]
fn symbols_cover_every_function() {
    let text = format!(
        "{MAIN}\
         fn f(x.0: int) -> int {{\n  return x.0\n}}\n\
         fn g(x.0: float, n.1: int) -> (float, int) {{\n  return (x.0, n.1)\n}}\n\
         fn h() -> unit {{\n  return ()\n}}\n"
    );
    let program = program(&text);
    let names = |m: &eml_jit::NativeMachine| {
        let mut names: Vec<String> = m.symbols().iter().map(|s| s.name.clone()).collect();
        names.sort();
        names
    };
    let mut m = machine();
    let loaded = m.load(&program, &Linked::default()).unwrap();
    // runと`call`が作るthunkも記号を持つ
    m.run(loaded, options()).unwrap();
    // SAFETY: R-5: `f`はエフェクトを使わず、`int`の引数に前提はない
    unsafe { m.call("f", &[Arg::I64(1)], options()) }.unwrap();

    let image = m.image().unwrap();
    // SAFETY: マシンが生きている間、`Image`の表は生きていて変わらない
    let rows = unsafe { image.functions.as_slice() };
    assert_eq!(rows.len(), program.functions.len());
    let symbols = m.symbols();
    for row in rows {
        let code = row.code.addr();
        // SAFETY: 上と同じ
        let name = unsafe { row.name.as_str() };
        let holder = symbols
            .iter()
            .find(|s| s.address.addr() <= code && code < s.address.addr() + s.size as usize)
            .unwrap_or_else(|| panic!("no symbol holds `{name}`"));
        assert_eq!(holder.name, format!("f:{name}"));
        assert_eq!(holder.size, row.size);
    }
    let mut ranges: Vec<(usize, usize)> = symbols
        .iter()
        .map(|s| (s.address.addr(), s.address.addr() + s.size as usize))
        .collect();
    ranges.sort();
    for pair in ranges.windows(2) {
        assert!(pair[0].1 <= pair[1].0, "symbols overlap: {pair:?}");
    }
    assert!(symbols.iter().all(|s| s.size > 0));

    let mut fresh = machine();
    let loaded = fresh.load(&program, &Linked::default()).unwrap();
    fresh.run(loaded, options()).unwrap();
    // SAFETY: R-5: `f`はエフェクトを使わず、`int`の引数に前提はない
    unsafe { fresh.call("f", &[Arg::I64(1)], options()) }.unwrap();
    assert_eq!(names(&m), names(&fresh));
    m.close();
    fresh.close();
}

/// 関数の値のエントリと`apply`の補助の関数も記号を持つ。`main`は`&make`を3つの引数に適用するので、moduleは
/// `eml$apply$1`から`eml$apply$3`を定義する。値として使う関数`make`と`add`は、それぞれ`c0`のエントリを持つ。
#[test]
fn symbols_cover_adapters_and_helpers() {
    let text = "\
entry entry$main
fn make(x.0: tobj) -> tobj {
  decref x.0
  return &add
}
fn add(s.0: obj, b.1: tobj) -> unit {
  decref s.0
  decref b.1
  return ()
}
fn entry$main() -> unit {
  let s.0: obj = const \"s\"
  let a.1: tobj = box 1
  let b.2: tobj = box 2
  dup s.0
  let u.3: unit = apply &make(a.1, s.0, b.2)
  let c.4: tobj = closure add(s.0)
  let d.5: tobj = box 3
  let v.6: unit = apply c.4(d.5)
  return v.6
}
";
    // プログラムの関数、thunk、`eml$raise`のほかに定義する記号。後のエントリと補助の関数も、ここに名前を足す
    let adapters = [(0, "make"), (0, "add"), (1, "add")];
    // 関数の値が待つ引数の数の最大は`&add`の2なので、PAPのアダプタは`eml$pap$1`だけである
    let helpers = ["eml$apply$1", "eml$apply$2", "eml$apply$3", "eml$pap$1"];
    let mut expected: Vec<String> = adapters
        .iter()
        .map(|(captures, name)| format!("c{captures}:{name}"))
        .chain(helpers.iter().map(|name| name.to_string()))
        .collect();
    expected.sort();

    let mut m = machine();
    m.load(&program(text), &Linked::default()).unwrap();
    let symbols = m.symbols();
    let mut others: Vec<String> = symbols
        .iter()
        .map(|s| s.name.clone())
        .filter(|name| {
            !name.starts_with("f:") && !name.starts_with("eml$thunk$") && name != "eml$raise"
        })
        .collect();
    others.sort();
    assert_eq!(others, expected);
    assert!(symbols.iter().all(|s| s.size > 0));
    let mut ranges: Vec<(usize, usize)> = symbols
        .iter()
        .map(|s| (s.address.addr(), s.address.addr() + s.size as usize))
        .collect();
    ranges.sort();
    for pair in ranges.windows(2) {
        assert!(pair[0].1 <= pair[1].0, "symbols overlap: {pair:?}");
    }
    // 静的なクロージャのコードの語は、その関数の`c0`のエントリの始めである
    let image = m.image().unwrap();
    // SAFETY: マシンが生きている間、`Image`の表は生きていて変わらない
    let (rows, data) = unsafe { (image.functions.as_slice(), image.data.as_slice()) };
    let valued: Vec<_> = rows.iter().filter(|row| !row.value.is_null()).collect();
    assert_eq!(
        valued.len(),
        adapters
            .iter()
            .filter(|(captures, _)| *captures == 0)
            .count()
    );
    for row in valued {
        // SAFETY: 上と同じ
        let name = unsafe { row.name.as_str() };
        let datum = data
            .iter()
            .find(|datum| datum.slot == row.value)
            .unwrap_or_else(|| panic!("no datum for `{name}`"));
        let adapter = symbols
            .iter()
            .find(|s| s.name == format!("c0:{name}"))
            .unwrap_or_else(|| panic!("no adapter for `{name}`"));
        assert_eq!(datum.code, adapter.address, "{name}");
    }
    // `Image.paps`の行は、PAPのアダプタの記号ごとに1つで、そのコードを指す
    // SAFETY: 上と同じ
    let paps = unsafe { image.paps.as_slice() };
    let mut rows: Vec<(String, *const u8)> = paps
        .iter()
        .map(|row| (format!("eml$pap${}", row.rest), row.code))
        .collect();
    rows.sort();
    let mut pap_symbols: Vec<(String, *const u8)> = symbols
        .iter()
        .filter(|s| s.name.starts_with("eml$pap$"))
        .map(|s| (s.name.clone(), s.address))
        .collect();
    pap_symbols.sort();
    assert_eq!(rows, pap_symbols);
    m.close();
}

#[test]
fn a_function_without_calls_agrees_across_modes() {
    agree(MAIN);
    let (out, end) = native(MAIN);
    insta::assert_snapshot!(out, @"");
    insta::assert_debug_snapshot!(end, @"
    Ok(
        None,
    )
    ");
}

#[test]
fn a_lowered_function_without_calls_agrees_across_modes() {
    agree_lowered(MAIN);
    let (out, end) = native(MAIN);
    insta::assert_snapshot!(out, @"");
    insta::assert_debug_snapshot!(end, @"
    Ok(
        None,
    )
    ");
}

/// `text`のプログラムを`config`と`options`で流し、標準出力と、終了コードか誤りの文を返す。
fn run_with(
    text: &str,
    config: &RunConfig,
    options: Options,
) -> (String, Result<Option<i64>, String>) {
    let host = capture();
    let out = host.output();
    let mut machine = NativeMachine::new(config, host.into_ref());
    let loaded = machine
        .load(&program(text), &Linked::default())
        .unwrap_or_else(|error| panic!("{error:?}"));
    let finished = machine
        .run(loaded, options)
        .map(|finished| finished.exit)
        .map_err(|error| error.to_string());
    machine.close();
    (out.contents(), finished)
}

/// runを致命的な誤りで終えるテスト。致命的な誤りの道のテストはmodule `fatal`に置く
/// (docs/implementation/testing.mdの「ネイティブのコードの検証」)。
mod fatal {
    use eml_cabi::Linked;
    use eml_io::Clock;
    use eml_jit::NativeMachine;
    use eml_runtime::RunConfig;
    use eml_runtime::image::Options;

    use super::run_with;
    use crate::common::native::{interrupting_host, options, program};

    #[test]
    fn deep_recursion_hits_the_stack_limit() {
        // 末尾でない自分への呼び出しは、workerのスタックを使い切るまで深くなる。深さの上限はスタックなので、64 MiBの
        // スタックではおよそ10^6のフレームで止まる
        let text = "\
entry entry$main
fn f(n.0: int) -> int {
  let r.1: int = call f(n.0)
  return r.1
}
fn entry$main() -> unit {
  let r.0: int = call f(0)
  return ()
}
";
        let options = Options {
            stack: 64 << 20,
            ..options()
        };
        assert_eq!(
            run_with(text, &RunConfig::new(Clock::virtual_time()), options),
            (
                String::new(),
                Err("the call depth limit is exceeded in `f`".to_string())
            )
        );
    }

    #[test]
    fn a_stop_bit_set_before_the_run_stops_it_before_any_code() {
        // 止めるビットはrunの始めでも下りない。ループは根の項を開く前にそれを読んで止まりを記録するので、どのコードも
        // 動かず、誤りはコードのアドレスを持たない`<native code>`を名指す (docs/spec/scheduler.mdの「誤り、止めること、終わり」)
        let text = "\
entry entry$main
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(1)
  let u.1: unit = extern std.Prelude.println(s.0)
  return u.1
}
";
        let config = RunConfig::new(Clock::virtual_time());
        config.control.interrupt();
        assert_eq!(
            run_with(text, &config, options()),
            (
                String::new(),
                Err("interrupted in `<native code>`".to_string())
            )
        );
    }

    #[test]
    fn an_interrupt_during_the_run_names_the_function_at_its_safepoint() {
        // 表示の書き込みが割り込みを立てる。次の関数の入口の安全点がそれを読み、その関数を名指してrunを止める。
        // `eml run`と同じ分かれた席で流す。メインのworkerのループが先に止まりを記録しても、誤りは安全点で
        // 止まったworkerの関数を名指す (docs/spec/native.mdの「実行の始めと終わり」)
        let text = "\
entry entry$main
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(1)
  let u.1: unit = extern std.Prelude.println(s.0)
  let u.2: unit = call f()
  return u.2
}
fn f() -> unit {
  return ()
}
";
        let config = RunConfig::new(Clock::virtual_time());
        let (host, out) = interrupting_host(&config.control);
        let mut machine = NativeMachine::new(&config, host);
        let loaded = machine
            .load(&program(text), &Linked::default())
            .unwrap_or_else(|error| panic!("{error:?}"));
        let finished = machine.run(loaded, options());
        machine.close();
        assert_eq!(
            finished.map_err(|error| error.to_string()),
            Err("interrupted in `f`".to_string())
        );
        assert_eq!(out.lock().unwrap().as_slice(), b"1\n");
    }

    /// 自分を末尾で呼ぶループは、周ごとに頭で止める語を読む。1周目に立てた割り込みは次の周の頭で止める
    /// (docs/spec/native.mdの「安全点」)。
    #[test]
    fn an_interrupt_in_a_loop_stops_it_at_the_next_round() {
        let text = "\
entry entry$main
fn entry$main() -> unit {
  let u.0: unit = call f(3)
  return u.0
}
fn f(n.0: int) -> unit {
  switch n.0 { 0 -> b1, _ -> b2 }
b1:
  return ()
b2:
  let s.1: obj = extern \"core.Prelude.Show Int.show\"(n.0)
  let u.2: unit = extern std.Prelude.println(s.1)
  let m.3: int = extern \"core.Prelude.Num Int.-\"(n.0, 1)
  tail call f(m.3)
}
";
        for mode in [
            eml_runtime::CompileMode::Release,
            eml_runtime::CompileMode::Debug,
        ] {
            let config = RunConfig::new(Clock::virtual_time()).with_mode(mode);
            let (host, out) = interrupting_host(&config.control);
            let mut machine = NativeMachine::new(&config, host);
            let loaded = machine
                .load(&program(text), &Linked::default())
                .unwrap_or_else(|error| panic!("{error:?}"));
            let finished = machine.run(loaded, options());
            machine.close();
            assert_eq!(
                finished.map_err(|error| error.to_string()),
                Err("interrupted in `f`".to_string())
            );
            assert_eq!(out.lock().unwrap().as_slice(), b"3\n");
        }
    }
}

const PRINTS: &str = "\
entry entry$main
fn entry$main() -> unit {
  let s.0: obj = extern \"core.Prelude.Show Int.show\"(1)
  let u.1: unit = extern std.Prelude.println(s.0)
  return u.1
}
";

/// `execute_with`を`config`で流し、コールバックを呼んだ数と、標準出力と、結果を返す。コールバックは`seen`にマシンを渡す。
fn execute_with_seen(
    text: &str,
    config: &RunConfig,
    seen: impl FnOnce(&NativeMachine) + Send,
) -> (usize, String, Result<eml_runtime::Finished, String>) {
    let trusted = program(text);
    let host = capture();
    let out = host.output();
    let calls = AtomicUsize::new(0);
    let finished = on_run_thread(|| {
        eml_jit::execute_with(
            &trusted,
            &Linked::default(),
            config,
            host.into_ref(),
            options(),
            |machine| {
                calls.fetch_add(1, Ordering::SeqCst);
                seen(machine);
            },
        )
    });
    (
        calls.load(Ordering::SeqCst),
        out.contents(),
        finished.map_err(|error| error.to_string()),
    )
}

#[test]
fn execute_with_shows_the_loaded_machine() {
    let config = RunConfig::new(Clock::virtual_time()).with_origins(true);
    let (calls, out, finished) = execute_with_seen(PRINTS, &config, |machine| {
        // 入口のthunkまで定義し終えたマシンが見える。出どころはロード1回分で、最後の記号はそのthunkである
        assert_eq!(machine.origins().len(), 1);
        let last = machine.symbols().last().expect("the thunk is defined");
        assert!(last.name.starts_with("eml$thunk$"), "{}", last.name);
    });
    assert_eq!(calls, 1);
    let finished = finished.unwrap_or_else(|error| panic!("{error}"));
    // 実行は`execute`と同じ結果になる
    let (expected, ended) = native(PRINTS);
    assert_eq!(out, expected);
    assert_eq!(finished.exit, ended.unwrap());
}

#[test]
fn execute_with_calls_back_once_under_load_only() {
    let config = RunConfig::new(Clock::virtual_time()).with_load_only(true);
    let (calls, out, finished) = execute_with_seen(PRINTS, &config, |machine| {
        assert!(!machine.symbols().is_empty());
    });
    assert_eq!(calls, 1);
    assert_eq!(out, "");
    let finished = finished.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(finished.exit, None);
    assert_eq!(finished.workers, 0);
}

#[test]
fn execute_with_does_not_call_back_when_the_load_fails() {
    // 結果が2語の入口は、ロードが断る
    let text = "entry entry$main\nfn entry$main() -> (int, int) {\n  return (1, 2)\n}\n";
    let (calls, out, finished) =
        execute_with_seen(text, &RunConfig::new(Clock::virtual_time()), |_| {
            panic!("the machine is not shown when the load fails")
        });
    assert_eq!(calls, 0);
    assert_eq!(out, "");
    let (_, expected) = native(text);
    assert_eq!(finished.err(), Some(expected.unwrap_err()));
}
