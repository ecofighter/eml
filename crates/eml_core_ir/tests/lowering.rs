//! Core IR から LIR への変換は、構造を写すだけである
//! (docs/spec/core-ir.md の「Core IR から LIR への変換」)。2つの IR に共通する命令は
//! 同じ表示になるので、EP の後の Core IR と、それを変換した LIR の表示は同じ文字列になる。LIRのパイプラインは
//! 最後にプログラムを正規形にする(docs/spec/lir.mdの「パスの順番」)。

use eml_core_ir::text::{read, write};
use eml_core_ir::{Pass, to_lir};

use std::num::NonZeroUsize;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::common::programs::{UiProgram, compiler_programs, ui_programs};
use crate::common::{core_text, function, read_back};

/// 書き手と読み手が印刷しながら振る番号と、`eml_lir::canonical`がメモリの上で振る番号は、同じ正規形の2つの
/// 独立な実装である(docs/spec/lir.mdの「正規形」)。どのプログラムでも、パスの生の出力を書いて読むと`lower`の
/// 出力にちょうど戻る。EPの後のCore IRは書いて読むと同じテキストに戻り、`to_lir`で写したLIRと同じテキストになる。
///
/// プログラムどうしは独立なので、コアの数のスレッドで分けて流す。`Session` は `Send + Sync` である
/// (docs/implementation/architecture.md の「CLI と lib API」)。
#[test]
fn every_program_reads_back_exactly() {
    let programs: Vec<UiProgram> = ui_programs()
        .into_iter()
        .chain(compiler_programs())
        .collect();
    let next = AtomicUsize::new(0);
    let workers = thread::available_parallelism().map_or(1, NonZeroUsize::get);
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(program) = programs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    reads_back_exactly(program);
                }
            });
        }
    });
}

fn reads_back_exactly(program: &UiProgram) {
    let name = &program.name;
    let (core, raw, lowered) =
        eml_test_support::with_modules(&program.entry, &program.module_refs())
            .session()
            .compile_with(|input| {
                (
                    eml_core_ir::core_until(input, Pass::Evidence),
                    eml_core_ir::lower_until(input, eml_lir::Pass::Reuse),
                    eml_core_ir::lower(input),
                )
            })
            .program
            .unwrap_or_else(|| panic!("{name}: the program has errors"));

    // EPの後のCore IR: 書いて読むと同じテキストに戻り、読んだIRはverifierを通る。写したLIRも同じテキストになる
    let shown = write(&core);
    read_back(&shown, Pass::Evidence);
    let lir = to_lir(core);
    assert_eq!(eml_lir::text::write(&lir), shown, "{name}");
    if let Err(error) = eml_lir::verify_lowered(&lir) {
        panic!("{name}: {error}");
    }

    // reuseの後のLIR: 生の出力を書いて読むと、`lower`が正規形にしたプログラムにちょうど戻る
    let text = eml_lir::text::write(&raw);
    let read = eml_lir::text::read(&text).unwrap_or_else(|error| panic!("{name}: {error}"));
    assert_eq!(
        eml_lir::text::write(&read),
        text,
        "{name}: the printed LIR must read back"
    );
    if read != lowered {
        panic!("{name}: {}", first_difference(&read, &lowered));
    }
    if let Err(error) = eml_lir::verify(&read) {
        panic!("{name}: the LIR read back must verify: {error}");
    }
}

/// 2つのプログラムの最初の違い。プログラムは大きいので、全体を並べずに違う欄か関数だけを挙げる。
fn first_difference(read: &eml_lir::Program, lowered: &eml_lir::Program) -> String {
    if let Some((a, b)) = read
        .functions
        .iter()
        .zip(&lowered.functions)
        .find(|(a, b)| a != b)
    {
        return format!(
            "function `{}` differs:\nread: {a:?}\nlowered: {b:?}",
            a.name
        );
    }
    let tables = [
        ("functions", read.functions.len() == lowered.functions.len()),
        ("entry", read.entry == lowered.entry),
        ("root", read.root == lowered.root),
        ("strings", read.strings == lowered.strings),
        ("layouts", read.layouts == lowered.layouts),
        ("structs", read.structs == lowered.structs),
        ("effects", read.effects == lowered.effects),
        ("files", read.files == lowered.files),
        ("sources", read.sources == lowered.sources),
        ("c_functions", read.c_functions == lowered.c_functions),
        ("c_handles", read.c_handles == lowered.c_handles),
    ];
    let differ: Vec<&str> = tables
        .iter()
        .filter(|(_, same)| !same)
        .map(|(table, _)| *table)
        .collect();
    format!("the tables {differ:?} differ")
}

/// 失敗しうる行の extern の文の位置は、実行時エラーの報告の位置になる (docs/spec/native.md の「externの失敗」)。
/// 文の位置の持ち方を変えたときに、変える前と後の出力を比べる (docs/implementation/testing.md の「よく使うコマンド」)。
#[test]
#[ignore = "prints the positions of faulting externs; compared by hand when the positions of statements change"]
fn faulting_extern_positions() {
    let programs = ui_programs();
    let next = AtomicUsize::new(0);
    let workers = thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let lines = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(program) = programs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let lir = eml_test_support::lir_until(
                        eml_test_support::with_modules(&program.entry, &program.module_refs()),
                        eml_lir::Pass::Reuse,
                    );
                    let found = fault_lines(&program.name, &lir);
                    lines.lock().unwrap().extend(found);
                }
            });
        }
    });
    let mut lines = lines.into_inner().unwrap();
    lines.sort();
    for line in lines {
        println!("{line}");
    }
}

/// `fault <プログラム>\t<関数>\t<extern>\t<パス>:<行>:<列>` の行。位置のない文は `-` と書く。
fn fault_lines(program: &str, lir: &eml_lir::Program) -> Vec<String> {
    let mut lines = Vec::new();
    for function in &lir.functions {
        for block in &function.blocks {
            for stmt in &block.stmts {
                let eml_lir::StmtKind::Let {
                    rhs: eml_lir::Rhs::Extern { ext, .. },
                    ..
                } = &stmt.kind
                else {
                    continue;
                };
                let row = lir.row(*ext);
                if !row.faults {
                    continue;
                }
                let position = stmt.at.loc.map_or("-".to_string(), |at| {
                    format!("{}:{}:{}", lir.files[at.file as usize], at.line, at.column)
                });
                lines.push(format!(
                    "fault {program}\t{}\t{}\t{position}",
                    function.name, row.name
                ));
            }
        }
    }
    lines
}

#[test]
fn lowering_keeps_names_marks_and_tables() {
    let core = read(
        "\
layout Option { None, Some(tobj) }
effect State { get(unit) -> tobj, put(tobj) -> unit }
entry entry$main
fn entry$main() -> unit {
  let t.0: tobj = call f(())
  let s.1: obj = const \"x\"
  let u.2: unit = extern std.Prelude.println(s.1) @\"lib/Util.em\":3:7
  return u.2
}
internal yields fn f(p.0: unit) -> tobj {
  return #0
}
internal yields clause State.get fn g(e.0: obj, u.1: unit) -> tobj {
  let s.2: tobj = prim ev_take_state(e.0)
  return s.2
}
",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let lir = to_lir(core.clone());
    assert_eq!(lir.entry, core.entry);
    assert_eq!(lir.strings, core.strings);
    assert_eq!(lir.layouts, core.layouts);
    assert_eq!(lir.effects, core.effects);
    assert_eq!(lir.files, core.files);
    let marks = |name: &str, internal: bool, yields: bool, clause: Option<(u32, u32)>| {
        (name.to_string(), internal, yields, clause)
    };
    let lowered: Vec<_> = lir
        .functions
        .iter()
        .map(|function| {
            marks(
                &function.name,
                function.internal,
                function.yields,
                function.clause,
            )
        })
        .collect();
    assert_eq!(
        lowered,
        vec![
            marks("entry$main", false, false, None),
            marks("f", true, true, None),
            marks("g", true, true, Some((0, 0))),
        ]
    );
    assert_eq!(lir.functions[1].vars, core.functions[1].vars);
}

#[test]
#[should_panic(expected = "internal error: an effect instruction reaches the lowering to LIR")]
fn lowering_rejects_a_perform() {
    let core = read(
        "\
effect State { get(unit) -> tobj }
entry f
fn f() -> tobj {
  let p.0: tobj = perform State.get(())
  return p.0
}
",
    )
    .unwrap();
    to_lir(core);
}

#[test]
#[should_panic(expected = "internal error: a mask reaches the lowering to LIR")]
fn lowering_rejects_a_mask() {
    let core = read(
        "\
effect State { get(unit) -> tobj }
entry f
fn f(c.0: tobj) -> tobj {
  let t.1: tobj = mask [State] apply c.0(())
  return t.1
}
",
    )
    .unwrap();
    to_lir(core);
}

/// ランタイムが名前で呼ぶエントリは、何も呼ばなくても最適化を越えて残る (docs/spec/core-ir.md の「最適化」)。
#[test]
fn runtime_entries_stay_when_nothing_calls_them() {
    let lir = eml_test_support::lir("import std.Async\nmain : Unit -> Unit\nmain () = ()");
    for &entry in eml_extern::RuntimeEntry::ALL {
        assert!(
            lir.functions
                .iter()
                .any(|function| function.name == entry.name()),
            "`{}` stays",
            entry.name()
        );
    }
}

/// `std.Async` を読み込まなければ、エントリは根にならない。
#[test]
fn runtime_entries_are_absent_without_the_import() {
    let lir = eml_test_support::lir("main : Unit -> Unit\nmain () = ()");
    for &entry in eml_extern::RuntimeEntry::ALL {
        assert!(
            lir.functions
                .iter()
                .all(|function| function.name != entry.name()),
            "`{}` is absent",
            entry.name()
        );
    }
}

/// `blocking` の C の関数と、それを呼ぶ関数。`count` は文字列を借り、`fill` は配列を借りて組で返す。
const BLOCKING: &str = "\
import std.Async (Async)
import std.MutUnboxedArray

extern \"C\" blocking count : String -> Int -> <IO, Async> Int
extern \"C\" blocking fill : Int -> MutUnboxedArray Float -> <IO, Async> (Unit, MutUnboxedArray Float)

go : String -> MutUnboxedArray Float -> <IO, Async> (Int, MutUnboxedArray Float)
go s a =
  let n = count s 3
  let ((), a) = fill n a
  (n, a)

main : Unit -> <IO, Panic, Async> Unit
main () =
  let a : MutUnboxedArray Float = MutUnboxedArray.empty ()
  let (n, a) = Async.scope (fn _ -> go \"x\" a)
  drop a
  println (show n)
";

/// `blocking` の呼び出しは、受け付け、`std.Async.io_wait`、組の `unpack`、取り出しの4つの文になる。取り出しは記録の
/// 番号と `Wake` に続けて物体の引数を借り、`lin` の引数は組で返る (docs/spec/core-ir.md の「組を返す extern」)。
#[test]
fn a_blocking_call_waits_between_submit_and_take() {
    insta::assert_snapshot!(function(&core_text(BLOCKING, Pass::Translate), "go"), @"
    yields fn go(s.0: obj, a.1: obj lin) -> (,){int, obj lin} lin {
      let op.2: int = extern submit Main.count(s.0, 3)
      let r.3: (,){enum, int} lin = call std.Async.io_wait(op.2)
      unpack r.3 (,) #0(w.4: enum, op.5: int)
      let t.6: int = extern take Main.count(op.5, w.4, s.0)
      let op.7: int = extern submit Main.fill(t.6, a.1)
      let r.8: (,){enum, int} lin = call std.Async.io_wait(op.7)
      unpack r.8 (,) #0(w.9: enum, op.10: int)
      let t.11: unit = extern take Main.fill(op.10, w.9, a.1)
      let d.12: (,){unit, obj lin} lin = con (,) #0(t.11, a.1)
      unpack d.12 (,) #0(x.13: unit, a.14: obj lin)
      let d.15: (,){int, obj lin} lin = con (,) #0(t.6, a.14)
      return d.15
    }
    ");
}

/// 値として使う `blocking` の C の関数を包む関数は、受け付けと取り出しの間で止まるので yield する。
#[test]
fn a_blocking_wrapper_yields() {
    let text = BLOCKING.replace("let n = count s 3", "let f = count s\n  let n = f 3");
    insta::assert_snapshot!(function(&core_text(&text, Pass::Translate), "go$extern0"), @"
    internal yields uniform from 0 fn go$extern0(p.0: obj, p.1: int) -> int {
      let op.2: int = extern submit Main.count(p.0, p.1)
      let r.3: (,){enum, int} lin = call std.Async.io_wait(op.2)
      unpack r.3 (,) #0(w.4: enum, op.5: int)
      let t.6: int = extern take Main.count(op.5, w.4, p.0)
      return t.6
    }
    ");
}
