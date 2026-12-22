//! 1つのマシンへのコードの追記 (docs/spec/lir.mdの「追記」)。手書きのLIRのプログラムを1つの`NativeSession`に続けて
//! 読み込み、名前で照らした関数、定数、エフェクトの番号、位置のファイル、生成した補助の関数、根を確かめる。どのテストも
//! `on_run_thread`のスレッドで動く。JITしたコードを動かすので、Miriでは流さない。
#![cfg(not(miri))]
use eml_heap::{ArithFault, Fault};
use eml_io::Clock;
use eml_jit::{LoadError, Loaded, NativeSession};
use eml_lir::Trusted;
use eml_runtime::CompileMode;
use eml_runtime::image::Census;
use eml_runtime::{RunConfig, RunFault, RuntimeError};
use eml_sched::config::Sched;
use eml_test_support::{capture, link, on_run_thread};

use crate::common::native::{program, unverified};

/// 検査モードと速いモードの設定。設定はrunの止めるビットを持つので、テストごとに作る。
fn configs() -> [RunConfig; 2] {
    [
        RunConfig::new(Clock::virtual_time()).with_mode(CompileMode::Debug),
        RunConfig::new(Clock::virtual_time()),
    ]
}

/// `program`を`session`に追記する。
fn extend(session: &mut NativeSession, program: &Trusted) -> Result<Loaded, LoadError> {
    // SAFETY: P2はテストが負う。同じ名前の関数を、わざと違えるテストのほかは同じコードで書き、前の入力の根は置いた型の
    // まま読む。わざと違えるテストは、debugのビルドの比べか、どのビルドでも断るシグネチャの違いで断られ、その後は
    // 何も動かさない
    unsafe { session.extend(program, &link(program)) }
}

/// `config`の空のセッションと、その標準出力。
fn session(config: &RunConfig) -> (NativeSession, eml_test_support::Capture) {
    let host = capture();
    let out = host.output();
    (NativeSession::new(config, host.into_ref()), out)
}

/// `programs`を1つのセッションに順に追記し、追記するたびにそのプログラムを流す。`config`ごとに流し、どれも同じ出力に
/// なることと、`close`が漏れを報告しないことを確かめて、出力を返す。
fn run_loads_with(programs: &[Trusted], configs: &[RunConfig]) -> String {
    let mut outputs = Vec::new();
    for config in configs {
        let (mut session, out) = session(config);
        for program in programs {
            let loaded = extend(&mut session, program).unwrap_or_else(|error| panic!("{error:?}"));
            session
                .run(loaded)
                .unwrap_or_else(|error| panic!("{error}"));
        }
        assert_eq!(session.close(Census::Check), Ok(()));
        outputs.push(out.contents());
    }
    for other in &outputs[1..] {
        assert_eq!(
            other, &outputs[0],
            "another configuration printed something else"
        );
    }
    outputs.remove(0)
}

/// `run_loads_with`を検査モードと速いモードで流す。
fn run_loads(programs: &[Trusted]) -> String {
    on_run_thread(|| run_loads_with(programs, &configs()))
}

/// 名前が`name`の記号の数。
fn count(session: &NativeSession, name: &str) -> usize {
    session
        .symbols()
        .iter()
        .filter(|symbol| symbol.name == name)
        .count()
}

/// どの記号の名前も1回だけ現れる。記号の名前はmoduleの中で1つなので、同じ名前を2回定義すれば2つ並ぶ。
fn assert_defined_once(session: &NativeSession) {
    let mut names: Vec<&str> = session
        .symbols()
        .iter()
        .map(|symbol| symbol.name.as_str())
        .collect();
    names.sort_unstable();
    let total = names.len();
    names.dedup();
    assert_eq!(names.len(), total, "a symbol is defined twice");
}

const SAY: &str = "\
fn say(s.0: obj) -> unit {
  let u.1: unit = extern std.Prelude.println(s.0)
  return u.1
}
";

/// 1つ目のプログラム。`say`で`one`を出力する。
fn say_one() -> Trusted {
    program(&format!(
        "\
entry entry$main
fn entry$main() -> unit {{
  let s.0: obj = const \"one\"
  tail call say(s.0)
}}
{SAY}"
    ))
}

/// 知っている名前`say`は1つ目の読み込みの記号を使い続け、新しい名前`second`は足す。
#[test]
fn a_known_name_keeps_its_symbol_and_a_new_name_is_appended() {
    let second = program(&format!(
        "\
entry second
fn second() -> unit {{
  let s.0: obj = const \"two\"
  tail call say(s.0)
}}
{SAY}"
    ));
    let programs = [say_one(), second];
    assert_eq!(run_loads(&programs), "one\ntwo\n");
    on_run_thread(|| {
        let (mut session, _) = session(&RunConfig::new(Clock::virtual_time()));
        for program in &programs {
            extend(&mut session, program).unwrap();
        }
        assert_eq!(count(&session, "f:say"), 1);
        assert_eq!(count(&session, "f:second"), 1);
        assert_defined_once(&session);
        assert_eq!(session.close(Census::Check), Ok(()));
    });
}

/// 前に読み込んだ文字列は1つ目の読み込みの値を読み、新しい文字列と`i32`に収まらない`Int`は2つ目の読み込みが値を
/// 作る。検査モードは、セッションのヒープに付けていない塊の物体を指す語を断るので、2つ目の読み込みの塊も付けたことが
/// 分かる。
#[test]
fn a_constant_of_load_1_is_read_after_a_new_chunk() {
    let second = program(&format!(
        "\
entry second
fn second() -> unit {{
  let s.0: obj = const \"one\"
  let u.1: unit = call say(s.0)
  let t.2: obj = const \"two\"
  let v.3: unit = call say(t.2)
  let b.4: tobj = box 4611686018427387904
  let n.5: int = unbox b.4
  decref b.4
  let w.6: obj = extern \"core.Prelude.Show Int.show\"(n.5)
  tail call say(w.6)
}}
{SAY}"
    ));
    assert_eq!(
        run_loads(&[say_one(), second]),
        "one\none\ntwo\n4611686018427387904\n"
    );
}

/// `A`のevidenceを置いて`f`を`()`に適用する`under_a`と、その節のエントリ。どの読み込みも同じコードで持つ。
const UNDER_A: &str = "\
fn under_a(f.0: tobj) -> tobj {
  let w.1: evv = prim evv_get()
  dup w.1
  dup w.1
  let s.2: tobj = box 7
  let e.3: ev lin = evidence A(s.2, w.1) [&a$entry]
  let w.4: evv = prim evv_enter(w.1, e.3)
  let u.5: unit = prim evv_set(w.4)
  let r.6: tobj = apply f.0(())
  let u.7: unit = prim evv_set(w.1)
  let u.8: unit = drop e.3
  return r.6
}
internal clause A.a fn a$entry(e.0: cev, u.1: unit) -> tobj {
  let s.2: tobj = prim ev_take_state(e.0)
  decref e.0
  return s.2
}
";

/// エフェクトは名前で番号を引く。2つ目のプログラムは`B`を先に宣言するが、`A`の番号は1つ目の読み込みが付けた0の
/// ままなので、2つ目の読み込みの`g`が呼ぶ`A`の節を、1つ目の読み込みの`under_a`が置いたevidenceが受ける。
#[test]
fn effects_are_numbered_by_name_across_loads() {
    let first = program(&format!(
        "\
effect A {{ a(unit) -> tobj }}
entry entry$main
fn entry$main() -> unit {{
  return ()
}}
{UNDER_A}"
    ));
    let second = program(&format!(
        "\
effect B {{ b(unit) -> tobj }}
effect A {{ a(unit) -> tobj }}
entry second
fn second() -> unit {{
  let r.0: tobj = call under_a(&g)
  let n.1: int = unbox r.0
  decref r.0
  let s.2: obj = extern \"core.Prelude.Show Int.show\"(n.1)
  let u.3: unit = extern std.Prelude.println(s.2)
  let d.4: unit = drop &g
  return u.3
}}
fn g(p.0: unit) -> tobj {{
  let r.1: tobj = clause A.a(())
  return r.1
}}
{UNDER_A}"
    ));
    assert_eq!(run_loads(&[first, second]), "7\n");
}

/// 位置のファイルは読み込みごとの表で引く。2つ目のプログラムの`Program.files`では`b.em`が0番だが、誤りの位置は
/// `b.em`を指す。
#[test]
fn an_error_in_code_of_a_later_load_names_that_loads_file() {
    let first = program(
        "\
entry entry$main
fn entry$main() -> unit {
  let n.0: int = extern \"core.Prelude.Num Int.+\"(1, 2) @\"a.em\":1:1
  return ()
}
",
    );
    let second = program(
        "\
entry second
fn second() -> unit {
  let n.0: int = extern \"core.Prelude.Div Int./\"(1, 0) @\"b.em\":2:3
  return ()
}
",
    );
    on_run_thread(|| {
        for config in configs() {
            let (mut session, _) = session(&config);
            let loaded = extend(&mut session, &first).unwrap();
            session.run(loaded).unwrap();
            let loaded = extend(&mut session, &second).unwrap();
            // debugモードの誤りはバックトレースも持つので、それ以外の欄を比べる
            let error = session.run(loaded).unwrap_err();
            assert!(
                matches!(
                    &error,
                    RuntimeError::Fault {
                        fault: RunFault::Extern(Fault::Arith(ArithFault::DivisionByZero)),
                        function,
                        at: Some(at),
                        ..
                    } if function == "second" && (at.path.as_str(), at.line, at.column) == ("b.em", 2, 3)
                ),
                "{error:?}"
            );
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    });
}

/// 名前が同じなのにコードが違う関数は、debugのビルドの比べが捕まえる。
#[cfg(debug_assertions)]
#[test]
fn a_known_name_with_other_code_is_a_mismatch() {
    let first = program("entry one\nfn one() -> int {\n  return 1\n}\n");
    let second = program("entry one\nfn one() -> int {\n  return 2\n}\n");
    on_run_thread(|| {
        let (mut session, _) = session(&RunConfig::new(Clock::virtual_time()));
        extend(&mut session, &first).unwrap();
        assert_eq!(
            extend(&mut session, &second),
            Err(LoadError::CodeMismatch("one".to_string()))
        );
        assert_eq!(session.close(Census::Check), Ok(()));
    });
}

/// 1つ目の読み込みの`one`と、引数を1つ取る同じ名前の`one`。2つ目は宣言のシグネチャが違うので、どのビルドでも断る。
fn one_with_two_signatures() -> (Trusted, Trusted) {
    let first = program(
        "\
entry entry$main
fn entry$main() -> unit {
  let n.0: int = call one()
  return ()
}
fn one() -> int {
  return 1
}
",
    );
    let second = program(
        "\
entry second
fn second() -> unit {
  let n.0: int = call one(2)
  return ()
}
fn one(n.0: int) -> int {
  return n.0
}
",
    );
    (first, second)
}

/// 知っている名前の関数を別のシグネチャで宣言するプログラムは、release のビルドでも`CodeMismatch`で断る。
#[test]
fn a_known_function_with_another_signature_is_a_mismatch_in_release() {
    let (first, second) = one_with_two_signatures();
    on_run_thread(|| {
        for config in configs() {
            let (mut session, _) = session(&config);
            extend(&mut session, &first).unwrap();
            assert_eq!(
                extend(&mut session, &second),
                Err(LoadError::CodeMismatch("one".to_string()))
            );
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    });
}

/// 書き始めた後の誤りはマシンを使えなくする。後の`extend`は`Unusable`を返し、前の`Loaded`のrunも内部の誤りで断り、
/// `is_usable`は偽になる。どれもpanicしない。
#[test]
fn a_machine_after_a_failed_append_is_unusable() {
    let (first, second) = one_with_two_signatures();
    on_run_thread(|| {
        for config in configs() {
            let (mut session, out) = session(&config);
            let loaded = extend(&mut session, &first).unwrap();
            session.run(loaded).unwrap();
            assert!(session.is_usable());
            assert_eq!(
                extend(&mut session, &second),
                Err(LoadError::CodeMismatch("one".to_string()))
            );
            assert!(!session.is_usable());
            assert_eq!(extend(&mut session, &first), Err(LoadError::Unusable));
            assert_eq!(
                session.run(loaded).map_err(|error| error.to_string()),
                Err(
                    "internal error: the machine failed in an earlier load in `<native code>`"
                        .to_string()
                )
            );
            assert_eq!(out.contents(), "");
            assert_eq!(session.close(Census::Check), Ok(()));
        }
    });
}

/// 前に並ぶ関数が違っても、同じ関数のコードは同じである。CLIFは関数を名前で書き、ブロックの番号は関数の中の
/// ものなので、debugのビルドの比べは一致する。
#[test]
fn the_same_function_at_another_position_matches() {
    let pick = "\
layout Bool { False, True }
entry pick
fn pick(b.0: enum) -> int {
  switch b.0 Bool { #0 -> b1, #1 -> b2 }
b1:
  return 10
b2:
  tail call pick(#0)
}
";
    let first = program(pick);
    let second = program(&pick.replace(
        "entry pick\nfn pick",
        "entry other\nfn other() -> int {\n  return 3\n}\nfn pick",
    ));
    on_run_thread(|| {
        let (mut session, _) = session(&RunConfig::new(Clock::virtual_time()));
        extend(&mut session, &first).unwrap();
        extend(&mut session, &second).unwrap();
        assert_eq!(count(&session, "f:pick"), 1);
        assert_eq!(count(&session, "f:other"), 1);
        assert_eq!(session.close(Census::Check), Ok(()));
    });
}

/// 根に置いた値はrunをまたいで残り、`close`が手放す。検査モードでも漏れは残らない。
#[test]
fn a_root_outlives_its_run_and_is_released_at_close() {
    let first = program(
        "\
entry entry$main
fn entry$main() -> unit {
  let s.0: obj = const \"kept\"
  let u.1: unit = prim root_set[1](s.0)
  return u.1
}
",
    );
    let second = program(
        "\
entry second
fn second() -> unit {
  let t.0: obj = prim root_get[1]()
  let u.1: unit = extern std.Prelude.println(t.0)
  return u.1
}
",
    );
    assert_eq!(run_loads(&[first, second]), "kept\n");
}

/// 2つ目のプログラムの新しい文字列は2つ目の読み込みの塊に置き、セッションのヒープはその塊も付ける。1つ目の読み込みの
/// 文字列も読み続ける。
#[test]
fn a_second_append_attaches_a_new_chunk() {
    let first = program(
        "\
entry entry$main
fn entry$main() -> unit {
  let s.0: obj = const \"one\"
  let u.1: unit = extern std.Prelude.println(s.0)
  return u.1
}
",
    );
    let second = program(
        "\
entry second
fn second() -> unit {
  let s.0: obj = const \"one\"
  let t.1: obj = const \"two\"
  let u.2: obj = extern \"core.Prelude.++\"(s.0, t.1)
  let v.3: unit = extern std.Prelude.println(u.2)
  return v.3
}
",
    );
    assert_eq!(run_loads(&[first, second]), "one\nonetwo\n");
}

/// 組の構築子。宣言はプログラムの先頭に要る。
const LAYOUT: &str = "layout (,) { (,)(tobj, tobj) }\n";

/// 根0と根2の組を読む関数と、組を出力する関数。エントリは最初の関数なので、入力の後に置く。どの入力も、同じ名前の
/// 関数を同じコードで持つ。
const READERS: &str = "\
fn first(p.0: unit) -> tobj {
  let a.1: obj = prim root_get[0]()
  let (x.2: tobj, y.3: tobj) = unbox a.1 (,)
  dup x.2
  decref a.1
  return x.2
}
fn third(p.0: unit) -> tobj {
  let a.1: obj = prim root_get[2]()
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
const KEEP: &str = "\
entry keep
fn keep() -> unit {
  let b.0: tobj = box 5
  let c.1: tobj = box 6
  let a.2: obj = con (,) #0(b.0, c.1)
  let u.3: unit = prim root_set[0](a.2)
  return u.3
}
";

/// 根2に組を置く入力。根0より先に置く。
const KEEP_LATER_ROOT: &str = "\
entry keep_later
fn keep_later() -> unit {
  let b.0: tobj = box 7
  let c.1: tobj = box 8
  let a.2: obj = con (,) #0(b.0, c.1)
  let u.3: unit = prim root_set[2](a.2)
  return u.3
}
";

/// 両方の子が根2を読む入力。
const READ_LATER_ROOT: &str = "\
entry read_later
fn read_later() -> unit {
  let t.0: obj = par (,) #0(&third, &third)
  tail call show_pair(t.0)
}
";

/// 右の子がもう一度forkし、その2つの子が根0を読む入力。内側の右の子は、右の子のIDから出したIDで読む。
const NESTED: &str = "\
entry nested
fn nested() -> unit {
  let t.0: obj = par (,) #0(&first, &inner)
  let (a.1: tobj, b.2: tobj) = unbox t.0 (,)
  dup b.2
  decref t.0
  tail call show_pair(b.2)
}
fn inner(p.0: unit) -> tobj {
  let t.1: obj = par (,) #0(&first, &first)
  return t.1
}
";

/// 両方の子が根0を読む入力。右の子は子のIDで読む。
const READ: &str = "\
entry read
fn read() -> unit {
  let t.0: obj = par (,) #0(&first, &first)
  tail call show_pair(t.0)
}
";

/// 入力を1つのセッションに順に追記して流し、出力を返す。2つのモードと、逐次とseedの方針で流し、どれも同じに
/// なることと、最後の`close`が漏れを報告しないことを確かめる。
fn run_inputs(inputs: &[&str]) -> String {
    let programs: Vec<Trusted> = inputs
        .iter()
        .map(|input| program(&format!("{LAYOUT}{input}{READERS}")))
        .collect();
    let configs: Vec<RunConfig> = configs()
        .into_iter()
        .flat_map(|config| {
            [Sched::InOrder, Sched::Seeded(1)].map(|sched| config.clone().with_sched(sched))
        })
        .collect();
    on_run_thread(|| run_loads_with(&programs, &configs))
}

/// 前の入力が根に置いた組を、`par`の右の子が読める。forkが根に共有の印を付けるので、検査モードは子のIDでの読み込みを
/// `WrongOwner`で断らない。
#[test]
fn a_right_child_reads_a_root_of_an_earlier_input() {
    assert_eq!(run_inputs(&[KEEP, READ]), "5\n5\n");
}

/// 印の付いた根は、次の入力のforkでも共有のままである。印を付け直さなくても、右の子が読める。
#[test]
fn a_root_shared_by_an_earlier_fork_is_read_again() {
    assert_eq!(run_inputs(&[KEEP, READ, READ]), "5\n5\n5\n5\n");
}

/// 右の子の中のforkでも、根は共有のままなので、内側の右の子が読める。
#[test]
fn a_nested_right_child_reads_a_root() {
    assert_eq!(run_inputs(&[KEEP, NESTED]), "5\n5\n");
}

/// 印を付け終えた根より前の番号に後から置いた根にも、次のforkが印を付ける。
#[test]
fn a_root_set_below_the_shared_ones_is_shared_at_the_next_fork() {
    assert_eq!(
        run_inputs(&[KEEP_LATER_ROOT, READ_LATER_ROOT, KEEP, READ]),
        "7\n7\n5\n5\n"
    );
}

/// 前の入力が根に置いた値を、`Async`の行を持つ入力の始めたタスクが読む。タスクの始めも根に共有の印を付ける。
#[test]
fn an_async_input_reads_a_root_of_an_earlier_input() {
    let inputs = ["import std.Async", "let x = show (20 + 1)"];
    let programs = [
        eml_test_support::lir_inputs(&inputs),
        eml_test_support::lir_inputs(&[
            inputs[0],
            inputs[1],
            "Async.await (Async.start (fn () -> println x))",
        ]),
    ];
    assert!(programs[1].root.is_some());
    assert_eq!(run_loads(&programs), "21\n");
}

/// 文字列を3つつないで出力する`join3`。
const JOIN3: &str = "\
fn join3(a.0: obj, b.1: obj, c.2: obj) -> unit {
  let r.3: obj = extern \"core.Prelude.++\"(a.0, b.1)
  let q.4: obj = extern \"core.Prelude.++\"(r.3, c.2)
  let u.5: unit = extern std.Prelude.println(q.4)
  return u.5
}
";

/// 文字列を5つつないで出力する`join5`。そのクロージャのエントリは引数を5つ待つので、読み込みは4つまで待つPAPの
/// アダプタを持つ。
const JOIN5: &str = "\
fn join5(a.0: obj, b.1: obj, c.2: obj, d.3: obj, e.4: obj) -> unit {
  let r.5: obj = extern \"core.Prelude.++\"(a.0, b.1)
  let q.6: obj = extern \"core.Prelude.++\"(r.5, c.2)
  let p.7: obj = extern \"core.Prelude.++\"(q.6, d.3)
  let o.8: obj = extern \"core.Prelude.++\"(p.7, e.4)
  let u.9: unit = extern std.Prelude.println(o.8)
  return u.9
}
";

/// 何もしない入力。前の入力の値を読む入力との間に、別の読み込みをはさむ。
const IDLE: &str = "\
entry idle
fn idle() -> unit {
  return ()
}
";

/// 1つ目の読み込みが作り、根0に置いたクロージャを、3つ目の読み込みのコードが呼ぶ。クロージャのエントリ`c1:join3`は
/// 1つ目の読み込みのコードで、間の読み込みは何も動かさない。
#[test]
fn a_closure_of_load_1_is_called_from_load_3() {
    let first = program(&format!(
        "\
entry entry$main
fn entry$main() -> unit {{
  let s.0: obj = const \"a\"
  let c.1: tobj = closure join3(s.0)
  let u.2: unit = prim root_set[0](c.1)
  return u.2
}}
{JOIN3}"
    ));
    let third = program(&format!(
        "\
entry third
fn third() -> unit {{
  let c.0: tobj = prim root_get[0]()
  let s.1: obj = const \"b\"
  let t.2: obj = const \"c\"
  tail apply c.0(s.1, t.2)
}}
{JOIN3}"
    ));
    assert_eq!(run_loads(&[first, program(IDLE), third]), "abc\n");
}

/// 1つ目の読み込みが作り、根0に置いたPAPを、3つ目の読み込みのコードが適用する。間の読み込みは`join5`で`eml$pap$3`と
/// `eml$pap$4`を足すが、1つ目の読み込みの`eml$pap$1`と`eml$pap$2`は定義し直さない。3つ目の読み込みは、1つ目の
/// PAPをさらに部分適用して、1つ目の読み込みの`eml$pap$1`を待つPAPも作る。
#[test]
fn a_pap_of_load_1_is_applied_by_load_3_after_load_2_widened_the_adapters() {
    let first = program(&format!(
        "\
entry entry$main
fn entry$main() -> unit {{
  let s.0: obj = const \"a\"
  let p.1: tobj = apply &join3(s.0)
  let u.2: unit = prim root_set[0](p.1)
  let d.3: unit = drop &join3
  return u.2
}}
{JOIN3}"
    ));
    let second = program(&format!(
        "\
entry second
fn second() -> unit {{
  let s.0: obj = const \"z\"
  let p.1: tobj = apply &join5(s.0)
  decref p.1
  let d.2: unit = drop &join5
  return ()
}}
{JOIN5}"
    ));
    let third = program(&format!(
        "\
entry third
fn third() -> unit {{
  let p.0: tobj = prim root_get[0]()
  dup p.0
  let s.1: obj = const \"b\"
  let t.2: obj = const \"c\"
  let u.3: unit = apply p.0(s.1, t.2)
  let x.4: obj = const \"x\"
  let q.5: tobj = apply p.0(x.4)
  let y.6: obj = const \"y\"
  tail apply q.5(y.6)
}}
{JOIN3}"
    ));
    let programs = [first, second, third];
    assert_eq!(run_loads(&programs), "abc\naxy\n");
    on_run_thread(|| {
        let (mut session, _) = session(&RunConfig::new(Clock::virtual_time()));
        for program in &programs {
            extend(&mut session, program).unwrap();
        }
        for rest in 1..=4 {
            assert_eq!(count(&session, &format!("eml$pap${rest}")), 1, "{rest}");
        }
        assert_eq!(count(&session, "eml$pap$5"), 0);
        assert_defined_once(&session);
        assert_eq!(session.close(Census::Check), Ok(()));
    });
}

/// 1つ目の読み込みの`part`は、受けた関数の値を1つの引数に適用する。2つ目の読み込みが`&join5`を渡すと、`part`の
/// 適用は4つを待つPAPを作り、そのアダプタ`eml$pap$4`は2つ目の読み込みが定義したものである。
#[test]
fn an_adapter_of_load_2_serves_a_closure_applied_by_load_1() {
    let part = "\
fn part(f.0: tobj, x.1: obj) -> tobj {
  tail apply f.0(x.1)
}
";
    let first = program(&format!(
        "\
entry entry$main
fn entry$main() -> unit {{
  return ()
}}
{part}"
    ));
    let second = program(&format!(
        "\
entry second
fn second() -> unit {{
  let a.0: obj = const \"a\"
  let p.1: tobj = call part(&join5, a.0)
  let b.2: obj = const \"b\"
  let c.3: obj = const \"c\"
  let d.4: obj = const \"d\"
  let e.5: obj = const \"e\"
  tail apply p.1(b.2, c.3, d.4, e.5)
}}
{part}{JOIN5}"
    ));
    assert_eq!(run_loads(&[first, second]), "abcde\n");
}

/// 1つ目の読み込みは1つの引数の`apply`だけを使い、2つ目の読み込みが初めて4つの引数の`apply`を使う。2つ目の読み込みは
/// `eml$apply$2`から`eml$apply$4`までを足し、`eml$apply$1`は定義し直さない。
#[test]
fn apply_4_first_needed_in_load_2() {
    let first = program(&format!(
        "\
entry entry$main
fn entry$main() -> unit {{
  let s.0: obj = const \"a\"
  let p.1: tobj = apply &join5(s.0)
  let u.2: unit = prim root_set[0](p.1)
  let d.3: unit = drop &join5
  return u.2
}}
{JOIN5}"
    ));
    let second = program(
        "\
entry second
fn second() -> unit {
  let p.0: tobj = prim root_get[0]()
  let b.1: obj = const \"b\"
  let c.2: obj = const \"c\"
  let d.3: obj = const \"d\"
  let e.4: obj = const \"e\"
  tail apply p.0(b.1, c.2, d.3, e.4)
}
",
    );
    let programs = [first, second];
    assert_eq!(run_loads(&programs), "abcde\n");
    on_run_thread(|| {
        let (mut session, _) = session(&RunConfig::new(Clock::virtual_time()));
        extend(&mut session, &programs[0]).unwrap();
        assert_eq!(count(&session, "eml$apply$1"), 1);
        assert_eq!(count(&session, "eml$apply$4"), 0);
        extend(&mut session, &programs[1]).unwrap();
        for args in 1..=4 {
            assert_eq!(count(&session, &format!("eml$apply${args}")), 1, "{args}");
        }
        assert_defined_once(&session);
        assert_eq!(session.close(Census::Check), Ok(()));
    });
}

/// `A`と`B`を隠す`masked`。項目はプログラムのエフェクトの順に`items`と書く。
fn masked(items: &str) -> String {
    format!(
        "\
fn masked(w.0: evv) -> unit {{
  let m.1: evv = prim evv_mask[{items}](w.0)
  decref w.0
  let u.2: unit = prim evv_set(m.1)
  return u.2
}}
"
    )
}

/// 1つ目の読み込みは`A`、`B`の順に宣言し、2つ目は`B`、`A`の順に宣言して、同じ`masked`を持つ。マスクの記号の名前は
/// エフェクトの名前で並べた項目から決まるので、2つ目の`masked`のCLIFは1つ目と同じで、debugのビルドの比べは一致する。
/// 2つ目の読み込みの`g`が呼ぶ`A`の節は、1つ目の読み込みの`under_a`が置いたevidenceが受ける。
#[test]
fn two_effect_orders_share_one_mask_symbol() {
    let first = program(&format!(
        "\
effect A {{ a(unit) -> tobj }}
effect B {{ b(unit) -> tobj }}
entry entry$main
fn entry$main() -> unit {{
  return ()
}}
{}{UNDER_A}",
        masked("A, B@1*2")
    ));
    let second = program(&format!(
        "\
effect B {{ b(unit) -> tobj }}
effect A {{ a(unit) -> tobj }}
entry second
fn second() -> unit {{
  let r.0: tobj = call under_a(&g)
  let n.1: int = unbox r.0
  decref r.0
  let s.2: obj = extern \"core.Prelude.Show Int.show\"(n.1)
  let u.3: unit = extern std.Prelude.println(s.2)
  let d.4: unit = drop &g
  return u.3
}}
fn g(p.0: unit) -> tobj {{
  let r.1: tobj = clause A.a(())
  return r.1
}}
{}{UNDER_A}",
        masked("B@1*2, A")
    ));
    let programs = [first, second];
    assert_eq!(run_loads(&programs), "7\n");
    on_run_thread(|| {
        let (mut session, _) = session(&RunConfig::new(Clock::virtual_time()));
        for program in &programs {
            extend(&mut session, program).unwrap();
        }
        assert_eq!(count(&session, "f:masked"), 1);
        assert_eq!(session.close(Census::Check), Ok(()));
    });
}

/// 関数`f`は同じCLIFだが、捕まえる値のReprが違うので、クロージャのエントリ`c1:f`のコードが違う。debugのビルドの比べは
/// 生成したエントリも比べるので、`c1:f`を名指して断る。2つ目のプログラムは捕まえる値を借りる`f`を持ち、verifierは
/// 借りる引数への`closure`を拒むので、`unverified`で包む。断った後は何も動かさない。
#[cfg(debug_assertions)]
#[test]
fn a_helper_with_other_code_is_a_mismatch() {
    let first = program(
        "\
entry entry$main
fn entry$main() -> unit {
  let c.0: tobj = closure f(1)
  decref c.0
  return ()
}
fn f(c.0: int, x.1: tobj) -> tobj {
  return x.1
}
",
    );
    let second = unverified(
        "\
entry second
fn second(s.0: obj) -> unit {
  let c.1: tobj = closure f(s.0)
  decref c.1
  return ()
}
fn f(borrowed c.0: obj, x.1: tobj) -> tobj {
  return x.1
}
",
    );
    on_run_thread(|| {
        let (mut session, _) = session(&RunConfig::new(Clock::virtual_time()));
        extend(&mut session, &first).unwrap();
        assert_eq!(
            extend(&mut session, &second),
            Err(LoadError::CodeMismatch("c1:f".to_string()))
        );
        assert_eq!(session.close(Census::Check), Ok(()));
    });
}

/// `one`が、`shift`行だけ位置をずらした`a.em`のスコープを持つプログラム。コードは`shift`に依らない。
fn one_placed(shift: u32) -> Trusted {
    program(&format!(
        "\
entry one
fn one() -> int {{
  scope s0: function \"one\" @\"a.em\":1:1..99:9
  scope s1: lambda \"one\" @\"a.em\":2:1..99:9 <- @\"a.em\":2:1
  let n.0: int = extern \"core.Prelude.Num Int.+\"(1, 2) @\"a.em\":{}:5 s1
  return n.0 @\"a.em\":{}:1
}}
",
        3 + shift,
        4 + shift
    ))
}

/// コードが同じで出どころだけが違う関数は、debugのビルドの比べが`CodeMismatch`で断る。
#[cfg(debug_assertions)]
#[test]
fn a_function_whose_origins_changed_is_refused() {
    let first = one_placed(0);
    let second = one_placed(1);
    on_run_thread(|| {
        let (mut session, _) = session(&RunConfig::new(Clock::virtual_time()));
        extend(&mut session, &first).unwrap();
        assert_eq!(
            extend(&mut session, &second),
            Err(LoadError::CodeMismatch("one".to_string()))
        );
        assert_eq!(session.close(Census::Check), Ok(()));
    });
}

/// `files`と`sources`の順、スコープを足した順、使わないスコープが違うだけの追記は、同じ出どころとして通る。
#[cfg(debug_assertions)]
#[test]
fn renumbered_files_sources_and_scopes_compare_equal() {
    let first = program(
        "\
entry two
fn two() -> int {
  scope s0: function \"two\" @\"b.em\":1:1..9:9
  return 2 @\"b.em\":2:1
}
fn one() -> int {
  scope s0: function \"one\" @\"a.em\":1:1..99:9
  scope s1: lambda \"one\" @\"a.em\":2:1..99:9 <- @\"a.em\":2:1
  scope s2: local \"h\" \"one\" @\"a.em\":5:1..99:9 <- @\"a.em\":5:1
  let n.0: int = extern \"core.Prelude.Num Int.+\"(1, 2) @\"a.em\":3:5 s1
  let m.1: int = extern \"core.Prelude.Num Int.+\"(n.0, 2) @\"a.em\":6:5 s2
  return n.0 @\"a.em\":7:1
}
",
    );
    let second = program(
        "\
entry one
fn one() -> int {
  scope s0: function \"one\" @\"a.em\":1:1..99:9
  scope s1: local \"h\" \"one\" @\"a.em\":5:1..99:9 <- @\"a.em\":5:1
  scope s2: lambda \"one\" @\"a.em\":2:1..99:9 <- @\"a.em\":2:1
  scope s3: generated \"unused\" <- @\"a.em\":8:1
  let n.0: int = extern \"core.Prelude.Num Int.+\"(1, 2) @\"a.em\":3:5 s2
  let m.1: int = extern \"core.Prelude.Num Int.+\"(n.0, 2) @\"a.em\":6:5 s1
  return n.0 @\"a.em\":7:1
}
fn two() -> int {
  scope s0: function \"two\" @\"b.em\":1:1..9:9
  return 2 @\"b.em\":2:1
}
",
    );
    on_run_thread(|| {
        let (mut session, _) = session(&RunConfig::new(Clock::virtual_time()));
        extend(&mut session, &first).unwrap();
        extend(&mut session, &second).unwrap();
        assert_eq!(session.close(Census::Check), Ok(()));
    });
}
