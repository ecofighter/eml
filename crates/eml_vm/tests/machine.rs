//! 入力をまたいで `CodeBase` と `Ctx` を持つ `Machine` (docs/spec/vm.md の「追記」)。手書きの LIR のプログラムを1つの
//! `Machine` に続けて読み込み、名前で照らした関数の番号、定数、エフェクト、位置のファイルの引き直しを確かめる。

use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eml_rt::{
    ArithFault, Checked, Completion, Done, Fast, Fault, HandleBin, HeapError, IoDriver, IoHandle,
    IoWaker, Op, OpKey, Submit,
};
use eml_sched::error::{RunFault, SourceLocation};
use eml_sched::{Control, Limits};
use eml_vm::{
    AnyMachine, CompileError, Machine, RunConfig, RuntimeError, capture_host, disassemble,
};

use crate::common::{trusted, unverified};

fn names<M: eml_rt::Mode>(machine: &Machine<M>) -> Vec<&str> {
    machine
        .code()
        .functions()
        .iter()
        .map(|f| f.name.as_str())
        .collect()
}

/// 2つのプログラムを1つの `Machine` に読み込み、それぞれのエントリを実行して出力を集める。両方のモードで流し、出力が
/// 同じことを確かめる。
fn run_two(first: &str, second: &str) -> String {
    let mut outputs = Vec::new();
    for debug_heap in [true, false] {
        let (host, out) = capture_host(Default::default());
        let config = RunConfig::default().with_debug_heap(debug_heap);
        let mut machine = AnyMachine::new(&config, host);
        for text in [first, second] {
            let program = trusted(text);
            // SAFETY: P2: 前に読み込んだプログラムと名前が同じ関数は同じコードで、根は書いた型のまま読む。debugのビルドは比べて確かめる
            let loaded = unsafe { machine.extend(&program, &eml_vm::Linked::default()) }
                .unwrap_or_else(|error| panic!("{error:?}"));
            machine
                .run(loaded)
                .unwrap_or_else(|error| panic!("{error}"));
        }
        machine.close().unwrap_or_else(|error| panic!("{error}"));
        outputs.push(out.contents());
    }
    assert_eq!(
        outputs[0], outputs[1],
        "the fast mode printed something else"
    );
    outputs.remove(0)
}

const SAY: &str = "\
fn say(s.0: obj) -> unit {
  let u.1: unit = extern Prelude.println(s.0)
  return u.1
}
";

#[test]
fn a_known_name_keeps_its_index_and_a_new_name_is_appended() {
    let first = format!(
        "\
fn main() -> unit {{
  let s.0: obj = const \"one\"
  tail call say(s.0)
}}
{SAY}"
    );
    let second = format!(
        "\
fn second() -> unit {{
  let s.0: obj = const \"two\"
  tail call say(s.0)
}}
{SAY}"
    );
    assert_eq!(run_two(&first, &second), "one\ntwo\n");

    let (host, _) = capture_host(Default::default());
    let mut machine = Machine::<Fast>::new(RunConfig::default().control, host);
    let a = machine
        .load(&trusted(&first), &eml_vm::Linked::default())
        .unwrap();
    // SAFETY: P2: 前に読み込んだプログラムと名前が同じ関数は同じコードで、根は書いた型のまま読む。debugのビルドは比べて確かめる
    let b = unsafe { machine.extend(&trusted(&second), &eml_vm::Linked::default()) }.unwrap();
    assert_eq!((a.entry(), b.entry()), (0, 2));
    assert_eq!(names(&machine), ["main", "say", "second"]);
}

/// 前に読み込んだ文字列は同じ定数を使い、新しい文字列と `i32` に収まらない `Int` の定数は新しい凍結した塊に置く。検査
/// モードは、付けていない塊の物体を指す語を断るので、2つ目の塊を実行のヒープに付け直したことも確かめられる。
#[test]
fn new_constants_go_to_a_new_chunk_and_old_ones_are_reused() {
    let first = format!(
        "\
fn main() -> unit {{
  let s.0: obj = const \"one\"
  tail call say(s.0)
}}
{SAY}"
    );
    let second = format!(
        "\
fn second() -> unit {{
  let s.0: obj = const \"one\"
  let u.1: unit = call say(s.0)
  let t.2: obj = const \"two\"
  let v.3: unit = call say(t.2)
  let b.4: tobj = box 4611686018427387904
  let n.5: int = unbox b.4
  decref b.4
  let w.6: obj = extern \"Prelude.Show Int.show\"(n.5)
  tail call say(w.6)
}}
{SAY}"
    );
    assert_eq!(
        run_two(&first, &second),
        "one\none\ntwo\n4611686018427387904\n"
    );

    let (host, _) = capture_host(Default::default());
    let mut machine = Machine::<Checked>::new(RunConfig::default().control, host);
    machine
        .load(&trusted(&first), &eml_vm::Linked::default())
        .unwrap();
    // SAFETY: P2: 前に読み込んだプログラムと名前が同じ関数は同じコードで、根は書いた型のまま読む。debugのビルドは比べて確かめる
    unsafe { machine.extend(&trusted(&second), &eml_vm::Linked::default()) }.unwrap();
    let text = disassemble(machine.code());
    let second_fn = &text[text.find("fn second").unwrap()..];
    assert!(second_fn.contains("load_const s0, c0"), "{second_fn}");
    assert!(second_fn.contains("load_const s0, c1"), "{second_fn}");
    assert!(second_fn.contains("box_const s0, c2"), "{second_fn}");
}

/// エフェクトの番号は名前で引き、`evv_mask` の並びも引き直す。2つ目のプログラムでは `B` が先に並ぶが、実行時の番号は
/// 先に読み込んだ `A` が 0 のままで、`B` が 1 になる。
#[test]
fn effects_are_renumbered_by_name() {
    let first = "\
effect A { a(unit) -> unit }
fn f(p.0: unit) -> unit {
  let r.1: unit = clause A.a(())
  return r.1
}
";
    let second = "\
effect B { b(unit) -> unit }
effect A { a(unit) -> unit }
fn g(p.0: unit) -> unit {
  let r.1: unit = clause A.a(())
  let r.2: unit = clause B.b(())
  let w.3: evv = prim evv_get()
  let w.4: evv = prim evv_mask[B, A@1](w.3)
  decref w.3
  decref w.4
  return ()
}
";
    let (host, _) = capture_host(Default::default());
    let mut machine = Machine::<Fast>::new(RunConfig::default().control, host);
    machine
        .load(&trusted(first), &eml_vm::Linked::default())
        .unwrap();
    // SAFETY: P2: 前に読み込んだプログラムと名前が同じ関数は同じコードで、根は書いた型のまま読む。debugのビルドは比べて確かめる
    unsafe { machine.extend(&trusted(second), &eml_vm::Linked::default()) }.unwrap();
    let text = disassemble(machine.code());
    let g = &text[text.find("fn g").unwrap()..];
    assert!(g.contains("= E0.op0("), "{g}");
    assert!(g.contains("= E1.op0("), "{g}");
    assert!(g.contains("evv_mask s1, [0@1, 1]"), "{g}");
}

/// 位置のファイルはパスで引く。2つ目のプログラムの `Program.files` では `b.em` が 0 番だが、誤りの位置は `b.em` を指す。
#[test]
fn files_are_remapped_by_path() {
    let first = "\
fn main() -> unit {
  let n.0: int = extern \"Prelude.Num Int.+\"(1, 2) @\"a.em\":1:1
  return ()
}
";
    let second = "\
fn second() -> unit {
  let n.0: int = extern \"Prelude.Div Int./\"(1, 0) @\"b.em\":2:3
  return ()
}
";
    let (host, _) = capture_host(Default::default());
    let mut machine = Machine::<Checked>::new(RunConfig::default().control, host);
    let a = machine
        .load(&trusted(first), &eml_vm::Linked::default())
        .unwrap();
    machine.run(a).unwrap();
    // SAFETY: P2: 前に読み込んだプログラムと名前が同じ関数は同じコードで、根は書いた型のまま読む。debugのビルドは比べて確かめる
    let b = unsafe { machine.extend(&trusted(second), &eml_vm::Linked::default()) }.unwrap();
    assert_eq!(
        machine.run(b).unwrap_err(),
        RuntimeError::Fault {
            fault: RunFault::Extern(Fault::Arith(ArithFault::DivisionByZero)),
            function: "second".to_string(),
            at: Some(SourceLocation {
                path: "b.em".to_string(),
                line: 2,
                column: 3,
            }),
        }
    );
}

/// 名前が同じなのにコードが違う関数は、debug ビルドの一致の確かめが捕まえる。
#[cfg(debug_assertions)]
#[test]
fn a_known_name_with_other_code_is_a_mismatch() {
    let first = "\
fn one() -> int {
  return 1
}
";
    let second = "\
fn one() -> int {
  return 2
}
";
    let (host, _) = capture_host(Default::default());
    let mut machine = Machine::<Fast>::new(RunConfig::default().control, host);
    machine
        .load(&trusted(first), &eml_vm::Linked::default())
        .unwrap();
    assert_eq!(
        // SAFETY: このテストはP2をわざと破る。debugのビルドだけで動き、比べが`Mismatch`で断った後は`Machine`を実行しない
        unsafe { machine.extend(&trusted(second), &eml_vm::Linked::default()) }.unwrap_err(),
        CompileError::Mismatch {
            function: "one".to_string()
        }
    );
}

/// コードを持つマシンへの`load`は、どのビルドでもpanicする。追記は`extend`で行う (docs/spec/vm.mdの「追記」)。
#[test]
#[should_panic(expected = "load on a machine that has code")]
fn a_load_into_a_machine_with_code_panics() {
    let text = "\
fn main() -> unit {
  return ()
}
";
    let (host, _) = capture_host(Default::default());
    let mut machine = Machine::<Fast>::new(RunConfig::default().control, host);
    machine
        .load(&trusted(text), &eml_vm::Linked::default())
        .unwrap();
    let _ = machine.load(&trusted(text), &eml_vm::Linked::default());
}

/// 表を書き始めた後の読み込みの誤りは`Machine`を使えなくする。その後の`load`、`extend`、`run`、`run_shown`は、
/// どのビルドでもpanicする。誤りは`MissingEntry`で、`Async`の行を持つのにタスクのエントリの関数を持たない
/// プログラムが、関数を書いた後に起こす (docs/spec/vm.mdの「追記」)。
#[test]
fn a_machine_after_a_failed_load_panics() {
    let first = "\
fn main() -> unit {
  return ()
}
";
    let failing = "\
fn second() -> unit {
  return ()
}
fn detach(t.0: obj) -> unit {
  let u.1: unit = extern Std.Async.detach(t.0)
  return u.1
}
";
    let (host, _) = capture_host(Default::default());
    let mut machine = Machine::<Fast>::new(RunConfig::default().control, host);
    let loaded = machine
        .load(&trusted(first), &eml_vm::Linked::default())
        .unwrap();
    let error =
        // SAFETY: P2: 2つのプログラムは同じ名前の関数を持たない
        unsafe { machine.extend(&trusted(failing), &eml_vm::Linked::default()) }.unwrap_err();
    assert!(
        matches!(error, CompileError::MissingEntry { .. }),
        "{error:?}"
    );
    let mut panics = |what: &str, call: &mut dyn FnMut(&mut Machine<Fast>)| {
        let payload = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call(&mut machine)))
            .expect_err(what);
        let message = payload
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        assert!(message.contains("after a failed load"), "{what}: {message}");
    };
    panics("load", &mut |machine| {
        let _ = machine.load(&trusted(first), &eml_vm::Linked::default());
    });
    panics("extend", &mut |machine| {
        // SAFETY: P2: 同じプログラムを読み直す
        let _ = unsafe { machine.extend(&trusted(first), &eml_vm::Linked::default()) };
    });
    panics("run", &mut |machine| {
        let _ = machine.run(loaded);
    });
    panics("run_shown", &mut |machine| {
        // SAFETY: P4: エントリの`ret`はRCのReprでないので約束に入らない。この`Machine`は実行する前にpanicする
        let _ = unsafe { machine.run_shown(loaded, 10) };
    });
}

/// マシンはほかのマシンの`load`が返した`Loaded`を内部の誤りで断り、その後も自分の`Loaded`を実行する
/// (docs/spec/vm.mdの「追記」)。
#[test]
fn a_loaded_of_another_machine_is_refused() {
    let text = "\
fn main() -> unit {
  let s.0: obj = const \"ran\"
  let u.1: unit = extern Prelude.println(s.0)
  return u.1
}
";
    let (host, out) = capture_host(Default::default());
    let mut machine = Machine::<Fast>::new(RunConfig::default().control, host);
    let (other_host, _) = capture_host(Default::default());
    let mut other = Machine::<Fast>::new(RunConfig::default().control, other_host);
    let own = machine
        .load(&trusted(text), &eml_vm::Linked::default())
        .unwrap();
    let foreign = other
        .load(&trusted(text), &eml_vm::Linked::default())
        .unwrap();
    let error = machine.run(foreign).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("a loaded entry of another machine"),
        "{error}"
    );
    assert_eq!(out.contents(), "");
    machine.run(own).unwrap();
    assert_eq!(out.contents(), "ran\n");
    machine.close().unwrap();
    other.close().unwrap();
}

/// 位置だけが違う同じ関数は一致する。命令の位置は関数の先頭からの位置にそろえて比べるので、別の関数の後ろに並べ直した
/// 写しも同じコードである。
#[test]
fn the_same_function_at_another_position_matches() {
    let first = "\
layout Bool { False, True }
fn pick(b.0: enum) -> int {
  switch b.0 Bool { #0 -> b1, #1 -> b2 }
b1:
  return 10
b2:
  tail call pick(#0)
}
";
    let second = "\
layout Bool { False, True }
fn other() -> int {
  return 3
}
fn pick(b.0: enum) -> int {
  switch b.0 Bool { #0 -> b1, #1 -> b2 }
b1:
  return 10
b2:
  tail call pick(#0)
}
";
    let (host, _) = capture_host(Default::default());
    let mut machine = Machine::<Fast>::new(RunConfig::default().control, host);
    machine
        .load(&trusted(first), &eml_vm::Linked::default())
        .unwrap();
    // SAFETY: P2: 前に読み込んだプログラムと名前が同じ関数は同じコードで、根は書いた型のまま読む。debugのビルドは比べて確かめる
    unsafe { machine.extend(&trusted(second), &eml_vm::Linked::default()) }.unwrap();
    assert_eq!(names(&machine), ["pick", "other"]);
}

#[test]
fn a_broken_error_is_a_heap_or_internal_fault() {
    let fault = |fault| RuntimeError::Fault {
        fault,
        function: "f".to_string(),
        at: None,
    };
    assert!(fault(RunFault::Internal("x")).is_broken());
    assert!(fault(RunFault::Driver("x".to_string())).is_broken());
    assert!(
        fault(RunFault::Extern(Fault::Heap(
            eml_rt::HeapError::UseAfterFree
        )))
        .is_broken()
    );
    assert!(!fault(RunFault::Extern(Fault::Arith(ArithFault::DivisionByZero))).is_broken());
    assert!(!RuntimeError::Leak(Vec::new()).is_broken());
}

#[test]
fn an_engine_held_failure_is_broken() {
    let error = RuntimeError::Fault {
        fault: RunFault::Extern(Fault::Engine),
        function: "f".to_string(),
        at: None,
    };
    assert!(error.is_broken());
}

/// 根に置いた値は実行をまたいで残り、`close` で手放す。検査モードでも、閉じた後にリークは残らない。
#[test]
fn a_root_outlives_its_run_and_is_released_at_close() {
    let first = "\
fn main() -> unit {
  let s.0: obj = const \"kept\"
  let u.1: unit = prim root_set[1](s.0)
  return u.1
}
";
    let second = "\
fn second() -> unit {
  let t.0: obj = prim root_get[1]()
  let u.1: unit = extern Prelude.println(t.0)
  return u.1
}
";
    assert_eq!(run_two(first, second), "kept\n");
}

/// 続けられる誤りの後は、根から届く物体を新しいヒープに写して古いヒープを捨てる。evv と yield の状態は空に戻るので、
/// 次の実行は終わりの確かめを通り、スタックと evv に残った物体も消えるので、閉じるときのリークの検査も通る
/// (docs/spec/object-model.md の「回復」)。
#[test]
fn a_continuable_error_recovers_the_heap_for_the_next_run() {
    let first = "\
effect A { a(unit) -> unit }
fn main() -> unit {
  let w.0: evv = prim evv_get()
  dup w.0
  let e.1: ev lin = evidence A((), w.0) [&a$entry]
  let w.2: evv = prim evv_enter(w.0, e.1)
  let u.3: unit = prim evv_set(w.2)
  let u.6: unit = drop e.1
  let n.4: int = extern \"Prelude.Div Int.%\"(1, 0)
  return ()
}
internal clause A.a fn a$entry(e.0: cev, u.1: unit) -> unit {
  decref e.0
  return ()
}
";
    let second = "\
fn second() -> unit {
  let s.0: obj = const \"after\"
  let u.1: unit = extern Prelude.println(s.0)
  return u.1
}
";
    for debug_heap in [true, false] {
        let (host, out) = capture_host(Default::default());
        let config = RunConfig::default().with_debug_heap(debug_heap);
        let mut machine = AnyMachine::new(&config, host);
        let first = machine
            .load(&trusted(first), &eml_vm::Linked::default())
            .unwrap();
        let error = machine.run(first).unwrap_err();
        assert_eq!(error.to_string(), "division by zero in `main`");
        assert!(!error.is_broken());
        // SAFETY: P2: 前に読み込んだプログラムと名前が同じ関数は同じコードで、根は書いた型のまま読む。debugのビルドは比べて確かめる
        let second =
            unsafe { machine.extend(&trusted(second), &eml_vm::Linked::default()) }.unwrap();
        machine
            .run(second)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(out.contents(), "after\n");
        machine.close().unwrap_or_else(|error| panic!("{error}"));
    }
}

/// 数え終わってから表示するので、割り込みで止まれば何も表示しない。
const COUNT_THEN_SAY: &str = "\
layout Bool { False, True }
fn main() -> unit {
  tail call count(0)
}
fn count(n.0: int) -> unit {
  let d.1: enum = extern \"Prelude.Eq Int.==\"(n.0, 100000)
  switch d.1 Bool { #0 -> b1, #1 -> b2 }
b1:
  let m.2: int = extern \"Prelude.Num Int.+\"(n.0, 1)
  tail call count(m.2)
b2:
  let s.3: obj = const \"done\"
  let u.4: unit = extern Prelude.println(s.3)
  return u.4
}
";

/// `load` は止める理由のビットを見ないので、`load` の前に立てた割り込みは、実行の最初の安全点まで保留される。`load`
/// の後に立てたときと同じく、実行は何も表示せずに止まる (docs/spec/vm.md の「追記」)。
#[test]
fn an_interrupt_before_load_is_held_until_the_first_safe_point() {
    for debug_heap in [true, false] {
        for before_load in [true, false] {
            let control = Arc::new(Control::new(Limits::default()));
            let config = RunConfig::default()
                .with_debug_heap(debug_heap)
                .with_control(Arc::clone(&control));
            let (host, out) = capture_host(Default::default());
            let mut machine = AnyMachine::new(&config, host);
            if before_load {
                control.interrupt();
            }
            let loaded = machine
                .load(&trusted(COUNT_THEN_SAY), &eml_vm::Linked::default())
                .unwrap();
            if !before_load {
                control.interrupt();
            }
            let error = machine.run(loaded).unwrap_err();
            assert_eq!(error.to_string(), "interrupted in `main`");
            assert_eq!(out.contents(), "");
            machine.close().unwrap_or_else(|error| panic!("{error}"));
        }
    }
}

/// 回復の写しの確保と `dup` は `RunStats` に数えない。1つ目の実行は根に共有のある値を置き (写すと子に `dup` が要る)、
/// 根に置かない物体も同時に作るので、物体の数の最大は回復の後のヒープより大きい。RC の仕事をしない実行で失敗させて
/// 回復し、何もしない3つ目の実行の統計が1つ目と同じことを確かめる (docs/spec/scheduler.md の「`RunStats`」)。
#[test]
fn recovery_work_is_not_counted_in_run_stats() {
    let first = "\
layout (,) { (,)(tobj, tobj) }
fn main() -> unit {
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
";
    let fail = "\
fn fail() -> unit {
  let n.0: int = extern \"Prelude.Div Int.%\"(1, 0)
  return ()
}
";
    let third = "\
fn third() -> unit {
  return ()
}
";
    let (host, _) = capture_host(Default::default());
    let mut machine = Machine::<Checked>::new(RunConfig::default().control, host);
    let mut run = |text: &str| {
        // SAFETY: P2: 前に読み込んだプログラムと名前が同じ関数は同じコードで、根は書いた型のまま読む。debugのビルドは比べて確かめる
        let loaded = unsafe { machine.extend(&trusted(text), &eml_vm::Linked::default()) }.unwrap();
        machine.run(loaded).map(|finished| finished.stats)
    };
    let before = run(first).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(before.peak_objects, 4, "{before:?}");
    assert_eq!(
        run(fail).unwrap_err().to_string(),
        "division by zero in `fail`"
    );
    let after = run(third).unwrap_or_else(|error| panic!("{error}"));
    // `peak_stack` だけはその実行の値である
    let mut expected = before;
    expected.peak_stack = after.peak_stack;
    assert_eq!(after, expected);
    machine.close().unwrap_or_else(|error| panic!("{error}"));
}

/// 根の値は `Unr` なので、検証を通ったプログラムの根は `FileIn` に届かない。検証を通らない手書きの LIR で `FileIn` を根に
/// 置き、続けられる誤りで止めると、回復は `FileIn` を写せずに失敗する。その誤りは元の誤りと回復できない理由を持ち、
/// セッションを使えなくする (docs/spec/vm.md の「追記」)。
#[test]
fn a_failed_recovery_breaks_the_session() {
    let root = std::env::temp_dir().join(format!("eml-vm-unrecovered-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("a.txt"), "abc").unwrap();
    let text = "\
fn main() -> unit {
  let p.0: obj = const \"a.txt\"
  let h.1: obj lin = extern \"Std.FileIn.open\"(p.0)
  let u.2: unit = prim root_set[1](h.1)
  let n.3: int = extern \"Prelude.Div Int.%\"(1, 0)
  return ()
}
";
    let mut errors = Vec::new();
    for debug_heap in [true, false] {
        let (host, _) = capture_host(root.clone());
        let config = RunConfig::default().with_debug_heap(debug_heap);
        let mut machine = AnyMachine::new(&config, host);
        // 根に`lin`の値を置くのはわざと入れた誤りで、回復の見張りが断る
        let loaded = machine
            .load(&unverified(text), &eml_vm::Linked::default())
            .unwrap();
        errors.push(machine.run(loaded).unwrap_err());
    }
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
                    RuntimeError::Fault {
                        fault: RunFault::Extern(Fault::Arith(ArithFault::DivisionByZero)),
                        ..
                    }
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

/// 文字列を返すエントリ。`run_shown` が結果を写して手放すので、検査モードの `close` はリークを報告しない
/// (docs/spec/vm.md の「追記」)。
const SHOWN: &str = "\
fn shown() -> obj {
  let s.0: obj = const \"x = \"
  let n.1: obj = extern \"Prelude.Show Int.show\"(42)
  let t.2: obj = extern \"Prelude.++\"(s.0, n.1)
  let u.3: obj = const \"printed\"
  let v.4: unit = extern Prelude.println(u.3)
  return t.2
}
";

#[test]
fn a_shown_entry_returns_its_text_after_the_output() {
    for debug_heap in [true, false] {
        let (host, out) = capture_host(Default::default());
        let config = RunConfig::default().with_debug_heap(debug_heap);
        let mut machine = AnyMachine::new(&config, host);
        let program = trusted(SHOWN);
        let loaded = machine.load(&program, &eml_vm::Linked::default()).unwrap();
        // SAFETY: P4: `SHOWN`のエントリは文字列を返す
        let (_, text) = unsafe { machine.run_shown(loaded, 100) }.unwrap();
        assert_eq!(text.as_deref(), Some("x = 42"));
        // エントリが書いた行は、結果を返す前に書き出してある
        assert_eq!(out.contents(), "printed\n");
        // SAFETY: 上と同じ
        let (_, text) = unsafe { machine.run_shown(loaded, 3) }.unwrap();
        assert_eq!(text.as_deref(), Some("x ="));
        machine.write_line("x = 42 : Int").unwrap();
        assert_eq!(out.contents(), "printed\nprinted\nx = 42 : Int\n");
        machine.close().unwrap_or_else(|error| panic!("{error}"));
    }
}

/// `Unit` を返すエントリは文字列を返さないので、`run_shown` は内部の誤りにする。速いモードで文字列でない語を読まないため
/// である。
#[test]
fn a_shown_entry_must_return_an_object() {
    let (host, _) = capture_host(Default::default());
    let mut machine = Machine::<Fast>::new(RunConfig::default().control, host);
    let loaded = machine
        .load(
            &trusted("fn main() -> unit {\n  return ()\n}\n"),
            &eml_vm::Linked::default(),
        )
        .unwrap();
    // SAFETY: P4: エントリの`ret`はRCのReprでないので約束に入らず、`run_shown`は実行する前に内部の誤りで断る
    let error = unsafe { machine.run_shown(loaded, 10) }.unwrap_err();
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
}

/// 操作を受け付けず、`quiesce`で`Control`の終わりの欄を消すdriver。`Finish`の後、`run_shown`が結果を写す前に、
/// ほかの`Machine`のrunの始まりか`Control::clear`が欄を開いた形を作る。
struct ClearingDriver {
    control: Arc<Control>,
}

impl IoDriver for ClearingDriver {
    fn now(&self) -> Duration {
        Duration::ZERO
    }

    fn wait(&mut self, _deadline_ms: Option<u64>) -> io::Result<bool> {
        Ok(false)
    }

    fn submit(&mut self, _key: OpKey, _op: Op) -> Submit {
        unreachable!("the program submits no ops")
    }

    fn cancel(&mut self, _key: OpKey) {}

    fn completions(&mut self, _out: &mut Vec<Completion>) {}

    fn pending(&self) -> usize {
        0
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        Arc::new(NoWaker)
    }

    fn bin(&self) -> Arc<HandleBin> {
        Arc::new(HandleBin::default())
    }

    fn close(&mut self, _handle: IoHandle) {}

    fn adopt(&mut self, _res: eml_rt::RawResource) -> std::io::Result<IoHandle> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn pipe(&mut self, _parent_reads: bool) -> std::io::Result<eml_rt::PipePair> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn quiesce(&mut self, _jobs: Duration) {
        self.control.clear();
    }
}

/// `exit`で終わった`run_shown`は、`Control`の終わりの欄が後で消えても、エントリの結果のダミーを文字列として写さない。
/// 写すかどうかはタスク自身の`exit`の記録で決める。欄はほかの持ち主が安全な関数で開けるためである
/// (docs/spec/vm.mdの「追記」)。
#[test]
fn a_shown_run_ended_by_exit_copies_nothing_after_the_end_field_is_cleared() {
    let control = RunConfig::default().control;
    let driver = ClearingDriver {
        control: Arc::clone(&control),
    };
    let (host, _) = capture_host(Default::default());
    // SAFETY: R-3: `ClearingDriver`は操作を受け付けないので、完了も貸された記憶への書き込みもない
    let mut machine =
        unsafe { Machine::<Checked>::new(control, host).with_driver(Box::new(driver)) };
    let loaded = machine
        .load(
            &trusted(
                "\
fn shown() -> tobj {
  let x.0: tobj = extern Prelude.exit(3)
  return x.0
}
",
            ),
            &eml_vm::Linked::default(),
        )
        .unwrap();
    // SAFETY: P4: エントリは`exit`で終わり、結果を返さない
    let (_, text) =
        unsafe { machine.run_shown(loaded, 10) }.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(text, None);
}

/// 完了を返さない driver。`wait` はいつも壊れた driver の誤りを返す。`quiesce` は呼ばれた回数を数え、`drains` のときだけ
/// 保留の操作を空にする。落とされると`dropped`を立てる。
struct FakeDriver {
    drains: bool,
    pending: usize,
    quiesces: Arc<AtomicUsize>,
    dropped: Arc<AtomicBool>,
}

impl FakeDriver {
    fn new(drains: bool) -> (FakeDriver, Arc<AtomicUsize>) {
        let quiesces = Arc::new(AtomicUsize::new(0));
        let driver = FakeDriver {
            drains,
            pending: 0,
            quiesces: Arc::clone(&quiesces),
            dropped: Arc::default(),
        };
        (driver, quiesces)
    }
}

impl Drop for FakeDriver {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::SeqCst);
    }
}

struct NoWaker;

impl IoWaker for NoWaker {
    fn wake(&self) {}
}

impl IoDriver for FakeDriver {
    fn now(&self) -> Duration {
        Duration::ZERO
    }

    fn wait(&mut self, _deadline_ms: Option<u64>) -> io::Result<bool> {
        Err(io::Error::other("broken"))
    }

    fn submit(&mut self, _key: OpKey, _op: Op) -> Submit {
        self.pending += 1;
        Submit::Pending
    }

    fn cancel(&mut self, _key: OpKey) {}

    fn completions(&mut self, _out: &mut Vec<Completion>) {}

    fn pending(&self) -> usize {
        self.pending
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        Arc::new(NoWaker)
    }

    fn bin(&self) -> Arc<HandleBin> {
        Arc::new(HandleBin::default())
    }

    fn close(&mut self, _handle: IoHandle) {}

    fn adopt(&mut self, _res: eml_rt::RawResource) -> std::io::Result<IoHandle> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn pipe(&mut self, _parent_reads: bool) -> std::io::Result<eml_rt::PipePair> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn quiesce(&mut self, _jobs: Duration) {
        self.quiesces.fetch_add(1, Ordering::SeqCst);
        if self.drains {
            self.pending = 0;
        }
    }
}

/// 渡した driver は run の外に保留の操作を残さないように、run の後に `quiesce` を受ける (docs/spec/io.md の「時計と
/// driver」)。
#[test]
fn every_run_quiesces_its_driver() {
    let (driver, quiesces) = FakeDriver::new(true);
    let (host, out) = capture_host(Default::default());
    // SAFETY: R-3: `FakeDriver`は完了を返さず、貸された記憶に書かない
    let mut machine = unsafe {
        Machine::<Checked>::new(RunConfig::default().control, host).with_driver(Box::new(driver))
    };
    let loaded = machine
        .load(
            &trusted(&format!(
                "\
fn main() -> unit {{
  let s.0: obj = const \"ran\"
  tail call say(s.0)
}}
{SAY}"
            )),
            &eml_vm::Linked::default(),
        )
        .unwrap();
    machine
        .run(loaded)
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(quiesces.load(Ordering::SeqCst) >= 1);
    machine.close().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out.contents(), "ran\n");
}

/// `main` の `Finish` に届かない誤りの run でも、worker を join した後と回復の前に driver を空にする。2回はこの2か所の
/// 分である (docs/spec/io.md の「時計と driver」)。
#[test]
fn a_failed_run_quiesces_its_driver_before_recovery() {
    let (driver, quiesces) = FakeDriver::new(true);
    let (host, _) = capture_host(Default::default());
    // SAFETY: R-3: `FakeDriver`は完了を返さず、貸された記憶に書かない
    let mut machine = unsafe {
        Machine::<Checked>::new(RunConfig::default().control, host).with_driver(Box::new(driver))
    };
    let loaded = machine
        .load(
            &trusted(
                "\
fn main() -> unit {
  let n.0: int = extern \"Prelude.Div Int.%\"(1, 0)
  return ()
}
",
            ),
            &eml_vm::Linked::default(),
        )
        .unwrap();
    let error = machine.run(loaded).unwrap_err();
    assert_eq!(error.to_string(), "division by zero in `main`");
    assert_eq!(quiesces.load(Ordering::SeqCst), 2);
    machine.close().unwrap_or_else(|error| panic!("{error}"));
}

/// `Net.listen` で待つプログラム。待つ操作のほかに走れるタスクも期限もないので、空きのループが driver を待つ。
const WAITS_ON_A_LISTEN: &str = "\
import Async
import Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () = Net.close_listener (Net.listen \"127.0.0.1\" 0)
";

/// 待ちの中で driver の `wait` が誤りを返すと、run は壊れた run として driver の誤りで終わる
/// (docs/spec/io.md の「時計と driver」)。
#[test]
fn a_failing_driver_breaks_the_run() {
    let (driver, _) = FakeDriver::new(true);
    let (host, _) = capture_host(Default::default());
    // SAFETY: R-3: `FakeDriver`は完了を返さず、貸された記憶に書かない
    let mut machine = unsafe {
        Machine::<Checked>::new(RunConfig::default().control, host).with_driver(Box::new(driver))
    };
    let loaded = machine
        .load(
            &eml_test_support::lir(WAITS_ON_A_LISTEN),
            &eml_vm::Linked::default(),
        )
        .unwrap();
    let error = machine.run(loaded).unwrap_err();
    assert!(error.is_broken(), "{error}");
    assert!(
        error
            .to_string()
            .starts_with("the I/O driver failed: broken"),
        "{error}"
    );
}

/// `quiesce`の後も保留の操作が残れば、runはどのヒープにも触れる前にそのdriverを落とす。runは壊れたrunとして
/// driverの誤りで終わる (docs/spec/io.mdの「時計と driver」)。
#[test]
fn a_driver_left_pending_is_dropped_with_the_run() {
    let (driver, _) = FakeDriver::new(false);
    let dropped = Arc::clone(&driver.dropped);
    let (host, _) = capture_host(Default::default());
    // SAFETY: R-3: `FakeDriver`は完了を返さず、貸された記憶に書かない
    let mut machine = unsafe {
        Machine::<Checked>::new(RunConfig::default().control, host).with_driver(Box::new(driver))
    };
    let loaded = machine
        .load(
            &eml_test_support::lir(WAITS_ON_A_LISTEN),
            &eml_vm::Linked::default(),
        )
        .unwrap();
    let error = machine.run(loaded).unwrap_err();
    assert!(error.is_broken(), "{error}");
    assert!(
        error
            .to_string()
            .starts_with("the I/O driver failed: broken"),
        "{error}"
    );
    assert!(dropped.load(Ordering::SeqCst));
    drop(machine);
}

/// 操作を持ったまま終わらせない driver。`cancel` は記録するだけで操作を終わらせず、取り消しを頼まれた操作は次の
/// `wait` で成功として終わる。`wait` は期限まで時計を進める。`quiesce` は保留の操作をすべて終わらせて捨てる。
/// 受け付け、取り消し、完了の受け渡し、`quiesce` を順に `log` に書く。
#[derive(Default)]
struct StubDriver {
    now_ms: u64,
    held: Vec<OpKey>,
    cancelled: Vec<OpKey>,
    done: Vec<Completion>,
    log: Arc<Mutex<Vec<String>>>,
}

impl StubDriver {
    fn note(&self, event: String) {
        self.log.lock().unwrap().push(event);
    }
}

impl IoDriver for StubDriver {
    fn now(&self) -> Duration {
        Duration::from_millis(self.now_ms)
    }

    fn wait(&mut self, deadline_ms: Option<u64>) -> io::Result<bool> {
        if let Some(deadline) = deadline_ms {
            self.now_ms = self.now_ms.max(deadline);
        }
        let cancelled = std::mem::take(&mut self.cancelled);
        for key in cancelled {
            self.held.retain(|&k| k != key);
            self.done.push(Completion {
                key,
                result: Ok(Done::Listener {
                    handle: key,
                    port: 1,
                }),
                cancelled: false,
            });
        }
        Ok(deadline_ms.is_some() || !self.done.is_empty())
    }

    fn submit(&mut self, key: OpKey, _op: Op) -> Submit {
        self.note("submit".to_string());
        self.held.push(key);
        Submit::Pending
    }

    fn cancel(&mut self, key: OpKey) {
        self.note("cancel".to_string());
        self.cancelled.push(key);
    }

    fn completions(&mut self, out: &mut Vec<Completion>) {
        if !self.done.is_empty() {
            self.note("completed".to_string());
        }
        out.append(&mut self.done);
    }

    fn pending(&self) -> usize {
        self.held.len() + self.done.len()
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        Arc::new(NoWaker)
    }

    fn bin(&self) -> Arc<HandleBin> {
        Arc::new(HandleBin::default())
    }

    fn close(&mut self, _handle: IoHandle) {}

    fn adopt(&mut self, _res: eml_rt::RawResource) -> std::io::Result<IoHandle> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn pipe(&mut self, _parent_reads: bool) -> std::io::Result<eml_rt::PipePair> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn quiesce(&mut self, _jobs: Duration) {
        self.note(format!("quiesce {}", self.pending()));
        self.held.clear();
        self.cancelled.clear();
        self.done.clear();
    }
}

/// `StubDriver` の上で検査モードの `Machine` を流して閉じ、出力、結果、`log` を返す。
fn run_on_stub(src: &str) -> (String, eml_vm::Finished, Vec<String>) {
    let driver = StubDriver::default();
    let log = Arc::clone(&driver.log);
    let (host, out) = capture_host(Default::default());
    // SAFETY: R-3: `StubDriver`は貸された記憶に書かず、受け付けた鍵ごとに完了を高々1つ返す
    let mut machine = unsafe {
        Machine::<Checked>::new(RunConfig::default().control, host).with_driver(Box::new(driver))
    };
    let loaded = machine
        .load(&eml_test_support::lir(src), &eml_vm::Linked::default())
        .unwrap();
    let finished = machine
        .run(loaded)
        .unwrap_or_else(|error| panic!("{error}"));
    machine.close().unwrap_or_else(|error| panic!("{error}"));
    let log = log.lock().unwrap().clone();
    (out.contents(), finished, log)
}

/// 期限で取り消されたタスクの待ちは、driver が取り消しを無視しても、操作の完了が届くまで続き、それから `Cancelled` で
/// 再開する。driver が書き終えるまで記録の記憶を放さないためである。完了は成功でも、`timeout` は `None` を返し、
/// 作られたリスナーは落とす (docs/spec/tasks.md の「取り消しの届け方」)。
#[test]
fn a_cancelled_wait_resumes_only_after_the_driver_completes() {
    let src = "\
import Async
import Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  match Async.timeout 20 (fn () -> Net.close_listener (Net.listen \"127.0.0.1\" 0)) with
    | Some _ -> println \"Some\"
    | None -> println \"None\"
";
    let (out, finished, log) = run_on_stub(src);
    assert_eq!(out, "None\n");
    assert_eq!((finished.stats.completions, finished.stats.cancels), (1, 1));
    assert_eq!(log[..3], ["submit", "cancel", "completed"]);
    assert!(log[3..].iter().all(|event| event == "quiesce 0"), "{log:?}");
}

/// 操作を待つタスクを残して `exit` で終わる run は、ヒープを落とす前に driver の `quiesce` で保留の操作を終わらせる。
/// 終了コードはそのまま報告し、検査モードの漏れの検査も通る (docs/spec/io.md の「時計と driver」)。
#[test]
fn an_exit_quiesces_pending_driver_work() {
    let src = "\
import Async
import Net
main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let t = Async.start (fn () -> Net.listen \"127.0.0.1\" 0)
  Async.yield_now ()
  println \"exiting\"
  (exit 3 : Unit)
  Net.close_listener (Async.await t)
";
    let (out, finished, log) = run_on_stub(src);
    assert_eq!(finished.exit, Some(3));
    assert_eq!(out, "exiting\n");
    assert_eq!(log[..2], ["submit", "quiesce 1"]);
    assert!(log[2..].iter().all(|event| event == "quiesce 0"), "{log:?}");
}

/// 時計の止まった driver。`wait` はすぐ戻り、受け付けた操作は終わらせない。`quiesce` は受け取った待ちの長さを
/// `jobs` に書き、`drains` のときだけ保留の操作を空にする。
struct BudgetDriver {
    drains: bool,
    pending: usize,
    jobs: Arc<Mutex<Vec<Duration>>>,
}

impl BudgetDriver {
    fn new(drains: bool) -> (BudgetDriver, Arc<Mutex<Vec<Duration>>>) {
        let jobs = Arc::new(Mutex::new(Vec::new()));
        let driver = BudgetDriver {
            drains,
            pending: 0,
            jobs: Arc::clone(&jobs),
        };
        (driver, jobs)
    }
}

impl IoDriver for BudgetDriver {
    fn now(&self) -> Duration {
        Duration::from_millis(7)
    }

    fn wait(&mut self, _deadline_ms: Option<u64>) -> io::Result<bool> {
        Ok(true)
    }

    fn submit(&mut self, _key: OpKey, _op: Op) -> Submit {
        self.pending += 1;
        Submit::Pending
    }

    fn cancel(&mut self, _key: OpKey) {}

    fn completions(&mut self, _out: &mut Vec<Completion>) {}

    fn pending(&self) -> usize {
        self.pending
    }

    fn waker(&self) -> Arc<dyn IoWaker> {
        Arc::new(NoWaker)
    }

    fn bin(&self) -> Arc<HandleBin> {
        Arc::new(HandleBin::default())
    }

    fn close(&mut self, _handle: IoHandle) {}

    fn adopt(&mut self, _res: eml_rt::RawResource) -> std::io::Result<IoHandle> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn pipe(&mut self, _parent_reads: bool) -> std::io::Result<eml_rt::PipePair> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn quiesce(&mut self, jobs: Duration) {
        self.jobs.lock().unwrap().push(jobs);
        if self.drains {
            self.pending = 0;
        }
    }
}

/// run の最初の静止は予算をまるごと受け取る。既定の予算は 1 秒で、`with_job_budget` で変わる。誤りの run の後の回復も
/// 予算をまるごと受け取る (docs/spec/io.md の「時計と driver」)。
#[test]
fn every_quiesce_gets_the_job_budget() {
    let quiesced = |budget: Option<Duration>, src: &str| {
        let (driver, jobs) = BudgetDriver::new(true);
        let (host, _) = capture_host(Default::default());
        // SAFETY: R-3: `BudgetDriver`は完了を返さず、貸された記憶に書かない
        let mut machine = unsafe {
            Machine::<Checked>::new(RunConfig::default().control, host)
                .with_driver(Box::new(driver))
        };
        if let Some(budget) = budget {
            machine = machine.with_job_budget(budget);
        }
        let loaded = machine
            .load(&trusted(src), &eml_vm::Linked::default())
            .unwrap();
        let ran = machine.run(loaded).map(|_| ());
        machine.close().unwrap_or_else(|error| panic!("{error}"));
        let jobs = jobs.lock().unwrap().clone();
        (ran, jobs)
    };
    let ok = format!(
        "\
fn main() -> unit {{
  let s.0: obj = const \"ran\"
  tail call say(s.0)
}}
{SAY}"
    );
    let ms = Duration::from_millis;
    assert_eq!(quiesced(None, &ok), (Ok(()), vec![ms(1000)]));
    assert_eq!(quiesced(Some(ms(5)), &ok), (Ok(()), vec![ms(5)]));
    let fails = "\
fn main() -> unit {
  let n.0: int = extern \"Prelude.Div Int.%\"(1, 0)
  return ()
}
";
    let (ran, jobs) = quiesced(Some(ms(5)), fails);
    assert_eq!(ran.unwrap_err().to_string(), "division by zero in `main`");
    assert_eq!(jobs, [ms(5), ms(5)]);
}

/// `exit`で終わったrunは、静止の後に操作が残っても終了コードを返す。`Machine`は回復し、後の`close`は成功する
/// (docs/spec/io.mdの「時計と driver」)。
fn exit_keeps_its_code(src: &str) {
    let (driver, _) = BudgetDriver::new(false);
    let (host, _) = capture_host(Default::default());
    // SAFETY: R-3: `BudgetDriver`は完了を返さず、貸された記憶に書かない
    let mut machine = unsafe {
        Machine::<Checked>::new(RunConfig::default().control, host).with_driver(Box::new(driver))
    };
    let loaded = machine
        .load(&eml_test_support::lir(src), &eml_vm::Linked::default())
        .unwrap();
    let finished = machine
        .run(loaded)
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(finished.exit, Some(3));
    machine.close().unwrap_or_else(|error| panic!("{error}"));
}

/// 待つタスクとは別のタスクの `exit` が run を捨てる。
#[test]
fn an_exit_with_an_op_left_pending_keeps_its_code() {
    exit_keeps_its_code(
        "\
import Async (Async)
import Async
import Net
body : Unit -> <IO, Panic, Async> Unit
body () =
  let x = Async.start (fn () -> Net.close_listener (Net.listen \"127.0.0.1\" 0))
  let y = Async.start (fn () -> (exit 3 : Unit))
  Async.await x
  Async.await y
main : Unit -> <IO, Panic, Async> Unit
main () = body ()
",
    );
}

/// 渡されたdriverが静止の後にも操作を残したら、runはそれを落とし、次のrunは時計から新しいdriverを作って動く
/// (docs/spec/io.mdの「時計と driver」)。
#[test]
fn a_machine_runs_again_after_its_injected_driver_kept_an_op() {
    let (driver, _) = BudgetDriver::new(false);
    let (host, out) = capture_host(Default::default());
    // SAFETY: R-3: `BudgetDriver`は完了を返さず、貸された記憶に書かない
    let mut machine = unsafe {
        Machine::<Checked>::new(RunConfig::default().control, host).with_driver(Box::new(driver))
    };
    let loaded = machine
        .load(
            &eml_test_support::lir(
                "\
import Async (Async)
import Async
import Net
body : Unit -> <IO, Panic, Async> Unit
body () =
  let x = Async.start (fn () -> Net.close_listener (Net.listen \"127.0.0.1\" 0))
  let y = Async.start (fn () -> (exit 3 : Unit))
  Async.await x
  Async.await y
main : Unit -> <IO, Panic, Async> Unit
main () = body ()
",
            ),
            &eml_vm::Linked::default(),
        )
        .unwrap();
    let finished = machine
        .run(loaded)
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(finished.exit, Some(3));
    let again = format!(
        "\
fn main() -> unit {{
  let s.0: obj = const \"ran\"
  tail call say(s.0)
}}
{SAY}"
    );
    // SAFETY: P2: 前に読み込んだプログラムと名前が同じ関数は同じコードで、根は書いた型のまま読む。debugのビルドは比べて確かめる
    let loaded = unsafe { machine.extend(&trusted(&again), &eml_vm::Linked::default()) }.unwrap();
    machine
        .run(loaded)
        .unwrap_or_else(|error| panic!("{error}"));
    machine.close().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(out.contents(), "ran\n");
}

/// 待つタスクを始めた後に、`body` が `exit` する。
#[test]
fn a_main_exit_with_an_op_left_pending_keeps_its_code() {
    exit_keeps_its_code(
        "\
import Async (Async)
import Async
import Net
body : Unit -> <IO, Panic, Async> Unit
body () =
  let x = Async.start (fn () -> Net.close_listener (Net.listen \"127.0.0.1\" 0))
  Async.yield_now ()
  (exit 3 : Unit)
  Async.await x
main : Unit -> <IO, Panic, Async> Unit
main () = body ()
",
    );
}

/// `root`のないプログラムのエントリが引数を取れば、`run`はどちらのモードでも何も実行せずにネイティブのコードと同じ文言の
/// 内部の誤りで断り、`Machine`はその後も使える。引数は貸された`obj`で、本体はそれを読まない。断りがなければ`()`の入った
/// 引数を読まずに`println`を実行するので、誤りがなくなり出力が残る (docs/spec/lir.mdの「エンジンの約束」)。
#[test]
fn an_entry_with_parameters_is_refused_without_a_root() {
    let text = format!(
        "\
fn main(borrowed s.0: obj) -> unit {{
  let t.1: obj = const \"ran\"
  tail call say(t.1)
}}
{SAY}"
    );
    let program = trusted(&text);
    assert_eq!(program.root, None);
    refused(&program, "the entry function takes parameters");
}

/// `root`を持つプログラムでは、引数を取る始めの関数と、引数がちょうど1つでないエントリを、`run`がどちらのモードでも
/// 何も実行せずに断る。verifierも拒むので`Trusted::unverified`で包む。始めの2つのエントリの`t.0`は所有する値で、
/// 本体が`decref`する。残りの引数 (始めの関数の`n.0`とエントリの`u.1`) は貸された値で、本体は読まない。3つ目の
/// エントリは引数を取らず、ただ1つの変数を書いてから読む (docs/spec/lir.mdの「エンジンの約束」)。
#[test]
fn a_root_with_other_arities_is_refused() {
    let start_takes_one = format!(
        "\
root start
fn start(borrowed n.0: int) -> obj {{
  let s.1: obj = const \"start\"
  let u.2: unit = call say(s.1)
  let t.3: obj = const \"handle\"
  return t.3
}}
fn entry$main(t.0: obj) -> unit {{
  decref t.0
  let s.1: obj = const \"entry\"
  tail call say(s.1)
}}
{SAY}"
    );
    refused(
        &unverified(&start_takes_one),
        "the start function takes parameters",
    );
    let entry_takes_two = format!(
        "\
root start
fn start() -> obj {{
  let s.0: obj = const \"start\"
  let u.1: unit = call say(s.0)
  let t.2: obj = const \"handle\"
  return t.2
}}
fn entry$main(t.0: obj, borrowed u.1: obj) -> unit {{
  decref t.0
  let s.2: obj = const \"entry\"
  tail call say(s.2)
}}
{SAY}"
    );
    refused(
        &unverified(&entry_takes_two),
        "the entry function does not take one parameter",
    );
    let entry_takes_none = format!(
        "\
root start
fn start() -> obj {{
  let s.0: obj = const \"start\"
  let u.1: unit = call say(s.0)
  let t.2: obj = const \"handle\"
  return t.2
}}
fn entry$main() -> unit {{
  let s.0: obj = const \"entry\"
  tail call say(s.0)
}}
{SAY}"
    );
    refused(
        &unverified(&entry_takes_none),
        "the entry function does not take one parameter",
    );
}

/// 始めの関数が`exit`すれば、runはその終了コードで終わり、エントリへは移らない。`exit`の後の底のスロットには根の`Task`
/// でなく`()`が入っている。エントリは引数を`decref`して出力するだけで、`decref`は即値も受け付けるので、エントリへ
/// 移ったrunは出力を残す (docs/spec/vm.mdの「追記」)。
#[test]
fn an_exit_in_the_start_function_skips_the_entry() {
    let text = format!(
        "\
root start
fn start() -> obj {{
  let s.0: obj = const \"start\"
  let u.1: unit = call say(s.0)
  let x.2: tobj = extern Prelude.exit(3)
  decref x.2
  let t.3: obj = const \"handle\"
  return t.3
}}
fn entry$main(t.0: obj) -> unit {{
  decref t.0
  let s.1: obj = const \"entry\"
  tail call say(s.1)
}}
{SAY}"
    );
    let program = trusted(&text);
    for debug_heap in [true, false] {
        let (host, out) = capture_host(Default::default());
        let config = RunConfig::default().with_debug_heap(debug_heap);
        let mut machine = AnyMachine::new(&config, host);
        let loaded = machine
            .load(&program, &eml_vm::Linked::default())
            .unwrap_or_else(|error| panic!("{error:?}"));
        let finished = machine
            .run(loaded)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(finished.exit, Some(3));
        machine.close().unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(out.contents(), "start\n");
    }
}

/// `program`を両方のモードで読み込み、`run`が何も実行せずに`message`の内部の誤りで断り、その後の`run`が動くことを
/// 確かめる。
fn refused(program: &eml_lir::Trusted, message: &str) {
    for debug_heap in [true, false] {
        let (host, out) = capture_host(Default::default());
        let config = RunConfig::default().with_debug_heap(debug_heap);
        let mut machine = AnyMachine::new(&config, host);
        let loaded = machine
            .load(program, &eml_vm::Linked::default())
            .unwrap_or_else(|error| panic!("{error:?}"));
        let error = machine.run(loaded).unwrap_err();
        assert!(
            matches!(
                &error,
                RuntimeError::Fault {
                    fault: RunFault::Internal(what),
                    ..
                } if *what == message
            ),
            "{error:?}"
        );
        assert_eq!(out.contents(), "");
        let again = format!(
            "\
fn again() -> unit {{
  let s.0: obj = const \"again\"
  tail call say(s.0)
}}
{SAY}"
        );
        // SAFETY: P2: 前に読み込んだプログラムと名前が同じ関数`say`は同じコードである。debugのビルドは比べて確かめる
        let loaded = unsafe { machine.extend(&trusted(&again), &eml_vm::Linked::default()) }
            .unwrap_or_else(|error| panic!("{error:?}"));
        machine
            .run(loaded)
            .unwrap_or_else(|error| panic!("{error}"));
        machine.close().unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(out.contents(), "again\n");
    }
}

/// 始めの関数の`Task`のスタックも`peak_stack`に数える。runはエントリへ移る前に、始めの関数の`Task`が使った語の数を
/// 覚える (docs/spec/scheduler.mdの「`RunStats`」)。
#[test]
fn the_peak_stack_counts_the_start_function() {
    let peak = |n: u32| {
        let text = format!(
            "\
layout Bool {{ False, True }}
root start
fn start() -> obj {{
  let u.0: unit = call depth({n})
  let t.1: obj = const \"handle\"
  return t.1
}}
fn depth(n.0: int) -> unit {{
  let d.1: enum = extern \"Prelude.Eq Int.==\"(n.0, 0)
  switch d.1 Bool {{ #0 -> b1, #1 -> b2 }}
b1:
  let m.2: int = extern \"Prelude.Num Int.-\"(n.0, 1)
  let u.3: unit = call depth(m.2)
  return u.3
b2:
  return ()
}}
fn entry$main(t.0: obj) -> unit {{
  decref t.0
  return ()
}}
"
        );
        let (host, _) = capture_host(Default::default());
        // `peak_stack`は検査モードだけが数える
        let mut machine = Machine::<Checked>::new(RunConfig::default().control, host);
        let loaded = machine
            .load(&trusted(&text), &eml_vm::Linked::default())
            .unwrap_or_else(|error| panic!("{error:?}"));
        let finished = machine
            .run(loaded)
            .unwrap_or_else(|error| panic!("{error}"));
        machine.close().unwrap_or_else(|error| panic!("{error}"));
        finished.stats.peak_stack
    };
    assert!(peak(50) >= peak(0) + 50, "{} {}", peak(50), peak(0));
}
