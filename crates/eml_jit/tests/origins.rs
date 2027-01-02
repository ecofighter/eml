//! 出どころの表 (docs/spec/native.mdの「出どころの表」)。debugモードはどの読み込みでも、releaseモードは`origins`が求めたときだけ、読み込みごとに表を1つ作る。表はコードを
//! 変えず、文と終端ごとの点を、コードのオフセットの範囲から引ける。JITしたコードを動かさず、読み込むだけである。
#![cfg(not(miri))]
use std::collections::BTreeSet;

use eml_extern::ExternRef;
use eml_io::Clock;
use eml_jit::NativeMachine;
use eml_lir::{Call, Prim, Program, Rhs, StmtKind, TermKind, Trusted};
use eml_native::rows::{self, Lowering};
use eml_native::{Callee, Frame, Origins, Role, SourceKind};
use eml_runtime::CompileMode;
use eml_runtime::RunConfig;
use eml_test_support::{link, lir};

use crate::common::native::{host, program};

/// 速いモードと検査モードの、`origins`を`origins`にした設定。
fn configs(origins: bool) -> [RunConfig; 2] {
    [CompileMode::Release, CompileMode::Debug].map(|mode| {
        RunConfig::new(Clock::virtual_time())
            .with_mode(mode)
            .with_origins(origins)
    })
}

/// `program`を読み込んだ、CLIFを残すマシン。
fn loaded(program: &Trusted, config: &RunConfig) -> NativeMachine {
    let mut machine = NativeMachine::new_with_clif(config, host());
    machine
        .load(program, &link(program))
        .unwrap_or_else(|error| panic!("{error}"));
    machine
}

/// 出どころの点のフレームを、比べやすい値にしたもの。ソースの種類と名前、位置のパス、行、列である。
type Shown = Vec<(SourceKind, String, Option<(String, u32, u32)>)>;

fn shown<'a>(frames: impl Iterator<Item = Frame<'a>>) -> Shown {
    frames
        .map(|frame| {
            (
                frame.source.kind.clone(),
                frame.source.name.to_string(),
                frame.at.map(|at| (at.path.to_string(), at.line, at.column)),
            )
        })
        .collect()
}

/// 文の種類、externの行の下ろし方、基本操作の種類で分けた、プログラムが持つ文と終端の名前。
fn kinds(program: &Program) -> BTreeSet<&'static str> {
    let mut kinds = BTreeSet::new();
    for function in &program.functions {
        for block in &function.blocks {
            for stmt in &block.stmts {
                kinds.insert(match &stmt.kind {
                    StmtKind::Let { rhs, .. } => match rhs {
                        Rhs::Call(Call::Direct(..)) => "call",
                        Rhs::Call(Call::Apply { .. }) => "apply",
                        Rhs::Call(Call::Clause { .. }) => "clause",
                        Rhs::Call(Call::Par { .. }) => "par",
                        Rhs::MakeClosure(..) => "closure",
                        Rhs::Extern {
                            ext: ExternRef::Std(ext),
                            ..
                        } => match rows::lowering(*ext) {
                            Lowering::Inline(_) => "inline row",
                            Lowering::Atomic(_) => "atomic row",
                            Lowering::Guarded(_) => "guarded row",
                            Lowering::Cell(_) => "cell row",
                            _ => "called row",
                        },
                        Rhs::Extern {
                            ext: ExternRef::C(_),
                            ..
                        } => "c call",
                        Rhs::Extern { .. } => "blocking c call",
                        Rhs::ConstString(_) => "const",
                        Rhs::Con { reuse: None, .. } => "con",
                        Rhs::Con { reuse: Some(_), .. } => "con with a token",
                        Rhs::Drop(_) => "drop",
                        Rhs::Box(_) => "box",
                        Rhs::Unbox(_) => "unbox",
                        Rhs::Prim(
                            Prim::Yielding
                            | Prim::YieldStatus
                            | Prim::YieldTo
                            | Prim::YieldAbort
                            | Prim::YieldContTake
                            | Prim::YieldContSet
                            | Prim::YieldFinish,
                            _,
                        ) => "yield prim",
                        Rhs::Prim(..) => "effect prim",
                        Rhs::Evidence { .. } => "evidence",
                    },
                    StmtKind::LetMany { .. } => "let many",
                    StmtKind::Unpack { .. } => "unpack",
                    StmtKind::UnboxStruct { .. } => "unbox struct",
                    StmtKind::Dup(_) => "dup",
                    StmtKind::Decref(_) => "decref",
                    StmtKind::Release { .. } => "release",
                    StmtKind::DropToken(_) => "drop token",
                });
            }
            kinds.insert(match &block.term.kind {
                TermKind::Return(_) => "return",
                TermKind::ReturnMany(_) => "return many",
                TermKind::TailCall(_) => "tail call",
                TermKind::Jump { .. } => "jump",
                TermKind::Switch { .. } => "switch",
            });
        }
    }
    kinds
}

/// 木に入れ、畳み、大きさを数える。構築子、tokenを使う構築子、関数の値と`apply`、直接の呼び出しと末尾の呼び出し、
/// インラインと呼び出しの行を持つ。
const TREE: &str = "\
data Tree a =
  | Leaf
  | Node (Tree a) a (Tree a)

insert : Int -> Tree Int -> Tree Int
insert x t = match t with
  | Leaf -> Node Leaf x Leaf
  | Node l v r ->
    if x < v then Node (insert x l) v r
    else if x > v then Node l v (insert x r)
    else Node l v r

build : Int -> Tree Int -> <Panic> Tree Int
build n t = if n == 0 then t else build (n - 1) (insert ((n * 7) % 10) t)

fold : (b -> a -> <Panic> b) -> b -> Tree a -> <Panic> b
fold f acc t = match t with
  | Leaf -> acc
  | Node l v r -> fold f (f (fold f acc l) v) r

main : Unit -> <IO, Panic> Unit
main () =
  let t = build 20 Leaf
  println (\"sum \" ++ show (fold (fn acc x -> acc + x) 0 t))
";

/// `Float`の関数の値。`apply`の引数と結果が箱を通る。
const FLOATS: &str = "\
import std.Env

half : Float -> <Panic> Float
half x = x * 0.5 + 1.0

twice : Float -> <Panic> Float
twice x = x * 2.0 - 1.0

pick : Unit -> <IO, Panic> (Float -> <Panic> Float)
pick () =
  match Env.args () with
    | Nil -> half
    | _ -> twice

loop : (Float -> <Panic> Float) -> Int -> Float -> <Panic> Float
loop f n acc = if n == 0 then acc else loop f (n - 1) (f acc)

main : Unit -> <IO, Panic> Unit
main () = println (show (loop (pick ()) 10 0.0))
";

/// 状態を持つhandler。節の呼び出し、evidence、yieldする呼び出しと基本操作を持つ。
const STATE: &str = "\
effect Counter where
  get : Unit -> Int
  put : Int -> Unit

count : Int -> <Counter, Panic> Int
count n = if n == 0 then 0 else
  put (get () + 1)
  count (n - 1)

main : Unit -> <IO, Panic> Unit
main () =
  let (_, final) =
    handle count 10 from 0 with
      | ctl get () k st -> k st st
      | ctl put n k _ -> k () n
      | return x st -> (x, st)
  println (show final)
";

/// `par`のforkとjoin。
const PAR: &str = "\
import std.Par

fib : Int -> <Panic> Int
fib n = if n < 2 then n else fib (n - 1) + fib (n - 2)

main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> fib 10) (fn () -> fib 11)
  println (show (a + b))
";

/// アトミックな行。
const ATOMIC: &str = "\
import std.Atomic

count : Int -> Atomic.Counter -> <IO, Panic> Int
count i c =
  if i == 0 then Atomic.load c
  else
    let _ = Atomic.add i c
    count (i - 1) c

main : Unit -> <IO, Panic> Unit
main () = println (show (count 10 (Atomic.new 0)))
";

/// ガードした行。どれの後にも別の文が続くので、合流と、合流の後の文も出どころを確かめる。
const GUARDED: &str = "\
import std.Byte
import std.String

main : Unit -> <IO, Panic> Unit
main () =
  let s = \"h\u{e9}llo\"
  let n = String.byte_length s
  let b = Byte.to_int (String.byte_at 1 s)
  println (show (n + b))
";

/// セルの行。`get`、`set`、`swap`を1つずつ持つ。
const CELL: &str = "\
import std.Arena (NewArena (..), finish, ref, get, set, swap)
import std.String

main : Unit -> <IO, Panic> Unit
main () =
  let New own = Arena.new ()
  let n = finish own (fn rg ->
    let r = ref rg \"a\"
    set r \"b\"
    let old = swap r \"c\"
    String.byte_length old + String.byte_length (get r))
  println (show n)
";

/// 利用者のCの関数の呼び出し。
const C_CALL: &str = "\
extern \"C\" pure symbol \"fixture_add_i32\" add : Int as int -> Int as int -> <Panic> Int as int

main : Unit -> <IO, Panic> Unit
main () = println (show (add 2 3))
";

/// 構造体の箱を開く文と、複数の値を返す終端。
const STRUCTS: &str = "\
layout V { V(float, obj, int, enum) }
entry entry$main
fn entry$main() -> unit {
  return ()
}
fn f(x.0: float, n.1: int, c.2: enum) -> (float, enum, enum) {
  let s.3: obj = extern \"core.Prelude.Show Int.show\"(n.1)
  let w.4: obj = con V #0(x.0, s.3, n.1, c.2)
  let (y.5: float, t.6: obj, _, d.7: enum) = unbox w.4 V
  let u.8: obj = extern \"core.Prelude.Show Int.show\"(n.1)
  let e.9: enum = extern \"core.Prelude.Eq String.==\"(t.6, u.8)
  decref u.8
  decref w.4
  return (y.5, d.7, e.9)
}
";

/// 複数の値を返す直接の呼び出し。
const MANY: &str = "\
entry entry$main
fn entry$main() -> unit {
  let (a.0: int, b.1: int) = call pair(1)
  return ()
}
fn pair(n.0: int) -> (int, int) {
  return (n.0, n.0)
}
";

/// 箱を手放してtokenにし、使わずに捨てる。
const TOKEN: &str = "\
layout P { P(obj, int) }
entry entry$main
fn entry$main() -> unit {
  let s.0: obj = const \"x\"
  let p.1: obj = con P #0(s.0, 1)
  let n.2: int = call first(p.1)
  return ()
}
fn first(x.0: obj) -> int {
  unpack x.0 P #0(a.1: obj, n.2: int)
  let r.3: token = release x.0 P #0(a.1, _)
  drop_token r.3
  decref a.1
  return n.2
}
";

/// 値を捨てる文。
const DROP: &str = "\
entry entry$main
fn entry$main() -> unit {
  let s.0: obj = const \"x\"
  let u.1: unit = drop s.0
  return u.1
}
";

/// 文と終端のどの種類も、externのどの下ろし方も持つプログラムの組。
fn programs() -> Vec<(&'static str, Trusted)> {
    let mut programs = vec![
        ("ir/mask.lir", program(include_str!("ir/mask.lir"))),
        (
            "ir/multi_resume.lir",
            program(include_str!("ir/multi_resume.lir")),
        ),
        ("structs", program(STRUCTS)),
        ("many", program(MANY)),
        ("token", program(TOKEN)),
        ("drop", program(DROP)),
    ];
    for (name, source) in [
        ("tree", TREE),
        ("floats", FLOATS),
        ("state", STATE),
        ("par", PAR),
        ("atomic", ATOMIC),
        ("guarded", GUARDED),
        ("cell", CELL),
        ("c call", C_CALL),
    ] {
        programs.push((name, lir(source)));
    }
    programs
}

#[test]
fn the_programs_cover_every_kind() {
    let covered: BTreeSet<&str> = programs()
        .iter()
        .flat_map(|(_, program)| kinds(program))
        .collect();
    let every: BTreeSet<&str> = [
        "call",
        "apply",
        "clause",
        "par",
        "closure",
        "inline row",
        "atomic row",
        "guarded row",
        "cell row",
        "called row",
        "c call",
        "const",
        "con",
        "con with a token",
        "drop",
        "box",
        "unbox",
        "yield prim",
        "effect prim",
        "evidence",
        "let many",
        "unpack",
        "unbox struct",
        "dup",
        "decref",
        "release",
        "drop token",
        "return",
        "return many",
        "tail call",
        "jump",
        "switch",
    ]
    .into();
    let missing: Vec<&&str> = every.difference(&covered).collect();
    assert!(missing.is_empty(), "{missing:?}");
}

/// releaseモードで表を求めない読み込みは表を作らない。
#[test]
fn no_tables_without_the_request() {
    for (name, program) in programs() {
        let [release, _] = configs(false);
        let machine = loaded(&program, &release);
        assert!(machine.origins().is_empty(), "{name}");
        machine.close();
    }
}

/// debugモードは表を求めなくても、読み込みごとに表を1つ作る。
#[test]
fn debug_mode_builds_a_table_without_the_request() {
    for (name, program) in programs() {
        let [_, debug] = configs(false);
        let machine = loaded(&program, &debug);
        assert_eq!(machine.origins().len(), 1, "{name}");
        machine.close();
    }
}

/// 表を求めた読み込みは、成功した読み込みごとに表を1つ作る。断った読み込みは表を足さない。
#[test]
fn one_origins_per_load() {
    let program = program(STRUCTS);
    for config in configs(true) {
        let mut machine = loaded(&program, &config);
        assert_eq!(machine.origins().len(), 1);
        assert!(machine.load(&program, &link(&program)).is_err());
        assert_eq!(machine.origins().len(), 1);
        let symbols: Vec<&str> = machine
            .origins()
            .iter()
            .flat_map(Origins::functions)
            .map(|function| function.symbol())
            .collect();
        assert_eq!(symbols, ["f:entry$main", "f:f"]);
        machine.close();
    }
}

/// 表を明示して求めた読み込みは、Rustのdebugビルドではコードを2回コンパイルして比べ、呼び出しの地点も確かめる。
/// それをどちらのモードでも通る。releaseモードでは、どの関数のCLIFも表を作らない読み込みのものと同じである。
/// debugモードの比べる相手も表を作るので、CLIFの一致は表の有無の確かめにならず、同じ文を保つだけである。
#[test]
fn a_load_with_origins_passes_the_code_check() {
    for (name, program) in programs() {
        for (with, without) in configs(true).iter().zip(configs(false)) {
            let with = loaded(&program, with);
            let without = loaded(&program, &without);
            for function in &program.functions {
                assert_eq!(
                    with.clif(&function.name),
                    without.clif(&function.name),
                    "{name}: {}",
                    function.name
                );
            }
            assert_eq!(with.origins().len(), 1, "{name}");
            with.close();
            without.close();
        }
    }
}

/// 入れ子のスコープの文は、内側から外側へフレームをたどり、最後は根のスコープである。
#[test]
fn a_statement_resolves_to_its_position_and_scope() {
    let program = program(
        "\
entry entry$main
fn entry$main() -> unit {
  scope s0: function \"main\" @\"a.em\":1:1..9:9
  scope s1: lambda \"main\" @\"a.em\":2:1..5:9 <- @\"a.em\":2:3
  scope s2: local \"h\" \"main\" @\"a.em\":3:1..4:9 <- @\"a.em\":3:4 s1
  let s.0: obj = const \"x\" @\"a.em\":3:7 s2
  decref s.0 @\"a.em\":4:2 s1
  return () @\"a.em\":6:1
}
",
    );
    for config in configs(true) {
        let machine = loaded(&program, &config);
        let origins = &machine.origins()[0];
        let main = origins.function("f:entry$main").expect("main has a table");
        assert_eq!(&*main.root().name, "main");
        assert_eq!(main.root().kind, SourceKind::Function);
        let at = |line, column| Some(("a.em".to_string(), line, column));
        let (range, point) = main
            .rows()
            .find(|(_, point)| shown(point.frames())[0].2 == at(3, 7))
            .expect("the const has a row");
        assert_eq!(
            shown(point.frames()),
            [
                (SourceKind::Local("h".into()), "main".to_string(), at(3, 7)),
                (SourceKind::Lambda, "main".to_string(), at(3, 4)),
                (SourceKind::Function, "main".to_string(), at(2, 3)),
            ]
        );
        assert_eq!(point.role, Role::Code);
        assert_eq!(point.callee, None);
        for offset in range {
            let resolved = main.resolve(offset).expect("an offset in a row resolves");
            assert_eq!(shown(resolved.frames()), shown(point.frames()));
        }
        // 検査モードでは、`decref`の最初の行はその監査の`Check`である
        let decref = main
            .rows()
            .find(|(_, point)| shown(point.frames())[0].2 == at(4, 2) && point.role != Role::Check)
            .expect("the decref has a row");
        assert_eq!(
            shown(decref.1.frames()),
            [
                (SourceKind::Lambda, "main".to_string(), at(4, 2)),
                (SourceKind::Function, "main".to_string(), at(2, 3)),
            ]
        );
        assert_eq!(decref.1.role, Role::Rc);
        machine.close();
    }
}

/// 行はオフセットの昇順に並び、重ならず、関数のコードの中にある。
#[test]
fn rows_are_ascending_and_disjoint() {
    for (name, program) in programs() {
        for config in configs(true) {
            let machine = loaded(&program, &config);
            for function in machine.origins()[0].functions() {
                let symbol = machine
                    .symbols()
                    .iter()
                    .find(|symbol| symbol.name == function.symbol())
                    .expect("a function of the table is a symbol");
                let mut end = 0;
                let mut rows = 0;
                for (range, _) in function.rows() {
                    assert!(end <= range.start && range.start < range.end, "{name}");
                    end = range.end;
                    rows += 1;
                }
                assert!(end <= symbol.size, "{name}: {}", function.symbol());
                assert!(rows > 0, "{name}: {}", function.symbol());
            }
            machine.close();
        }
    }
}

/// 補助の関数は表を持たず、プログラムの関数はどれも持つ。
#[test]
fn helpers_have_no_origins() {
    let program = lir(FLOATS);
    for config in configs(true) {
        let machine = loaded(&program, &config);
        let origins = &machine.origins()[0];
        let mut functions = 0;
        for symbol in machine.symbols() {
            let program_function = symbol.name.starts_with("f:");
            assert_eq!(
                origins.function(&symbol.name).is_some(),
                program_function,
                "{}",
                symbol.name
            );
            functions += usize::from(program_function);
        }
        assert!(machine.symbols().len() > functions);
        assert_eq!(origins.functions().count(), functions);
        machine.close();
    }
}

/// 表は、点が届くスコープとそのソースだけを持つ。
#[test]
fn only_referenced_scopes_are_kept() {
    let program = program(
        "\
entry entry$main
fn entry$main() -> unit {
  scope s0: function \"main\" @\"a.em\":1:1..9:9
  scope s1: lambda \"main\" @\"a.em\":2:1..5:9 <- @\"a.em\":2:3
  scope s2: generated \"nowhere\" <- @\"a.em\":7:1
  let s.0: obj = const \"x\" @\"a.em\":3:7 s1
  decref s.0 @\"a.em\":4:2
  return () @\"a.em\":6:1
}
",
    );
    for config in configs(true) {
        let machine = loaded(&program, &config);
        let origins = format!("{:?}", machine.origins());
        assert!(origins.contains("Lambda"), "{origins}");
        assert!(!origins.contains("nowhere"), "{origins}");
        machine.close();
    }
}

#[test]
fn the_roles_have_fixed_numbers_and_names() {
    let roles = [
        Role::Code,
        Role::Call,
        Role::Alloc,
        Role::Rc,
        Role::Box,
        Role::Ev,
        Role::Yield,
        Role::Check,
    ];
    let shown: Vec<(u8, &str)> = roles
        .iter()
        .map(|&role| (role as u8, role.name()))
        .collect();
    assert_eq!(
        shown,
        [
            (0, "code"),
            (1, "call"),
            (2, "alloc"),
            (3, "rc"),
            (4, "box"),
            (5, "ev"),
            (6, "yield"),
            (7, "check"),
        ]
    );
}

/// 位置のない文の点はフレームに位置を持たないが、根のソースは持つ。
#[test]
fn an_unplaced_statement_has_its_root_frame() {
    let program = program(DROP);
    for config in configs(true) {
        let machine = loaded(&program, &config);
        let main = machine.origins()[0]
            .function("f:entry$main")
            .expect("main has a table");
        for (_, point) in main.rows() {
            assert_eq!(
                shown(point.frames()),
                [(SourceKind::Generated, "entry$main".to_string(), None)]
            );
        }
        machine.close();
    }
}

/// 欄のあるcaseの行き先のブロックが最初に読む欄は、`switch`の点の行になる。前に下ろしたブロックの終端の点にはならない。
#[test]
fn a_case_field_read_belongs_to_its_switch() {
    let program = program(
        "\
layout T { A(int, int), B(int) }
entry entry$main
fn entry$main() -> unit {
  return ()
}
fn f(borrowed q.0: obj) -> int {
  scope s0: function \"f\" @\"a.em\":1:1..9:9
  switch q.0 T { #0(a.1: int, n.2: int) -> b2, #1(m.3: int) -> b1 } @\"a.em\":2:3
b1:
  return m.3 @\"a.em\":4:5
b2:
  return n.2 @\"a.em\":6:5
}
",
    );
    for config in configs(true) {
        let machine = loaded(&program, &config);
        let f = machine.origins()[0].function("f:f").expect("f has a table");
        let positions: Vec<_> = f
            .rows()
            .map(|(_, point)| shown(point.frames())[0].2.clone())
            .collect();
        let at = |line, column| Some(("a.em".to_string(), line, column));
        let last = positions
            .iter()
            .position(|position| *position == at(6, 5))
            .expect("the last return has a row");
        assert_eq!(positions[last - 1], at(2, 3), "{positions:?}");
        machine.close();
    }
}

/// 関数`symbol`の行ごとの、点の役割、呼び出しの入る先、最初のフレームの行と列。
type Part<'m> = (Role, Option<Callee<'m>>, Option<(u32, u32)>);

fn parts<'m>(machine: &'m NativeMachine, symbol: &str) -> Vec<Part<'m>> {
    machine.origins()[0]
        .function(symbol)
        .unwrap_or_else(|| panic!("`{symbol}` has a table"))
        .rows()
        .map(|(_, point)| {
            let first = point.frames().next().expect("a point has a frame");
            (
                point.role,
                point.callee,
                first.at.map(|at| (at.line, at.column)),
            )
        })
        .collect()
}

/// 関数`symbol`の、最初のフレームが`line`行`column`列の行の部分。
fn parts_at<'m>(machine: &'m NativeMachine, symbol: &str, line: u32, column: u32) -> Vec<Part<'m>> {
    parts(machine, symbol)
        .into_iter()
        .filter(|(_, _, at)| *at == Some((line, column)))
        .collect()
}

/// 数える物体の`dup`。インラインの速い道と遅い道の呼び出しは`Rc`で、検査モードの監査は`Check`である。
#[test]
fn a_dup_is_rc() {
    let program = program(
        "\
layout P { P(int) }
entry entry$main
fn entry$main() -> unit {
  scope s0: function \"main\" @\"a.em\":1:1..9:9
  let p.0: obj = con P #0(1) @\"a.em\":2:1
  dup p.0 @\"a.em\":3:1
  decref p.0 @\"a.em\":4:1
  decref p.0 @\"a.em\":4:5
  return () @\"a.em\":5:1
}
",
    );
    for (mode, config) in [CompileMode::Release, CompileMode::Debug]
        .into_iter()
        .zip(configs(true))
    {
        let machine = loaded(&program, &config);
        let dup = parts_at(&machine, "f:entry$main", 3, 1);
        assert!(dup.contains(&(Role::Rc, None, Some((3, 1)))), "{dup:?}");
        let slow = Some(Callee::Entry("eml_rt_dup_slow"));
        assert!(dup.contains(&(Role::Rc, slow, Some((3, 1)))), "{dup:?}");
        let audit = Some(Callee::Entry("eml_rt_audit_dup"));
        for (role, callee, _) in &dup {
            let expected = if *callee == audit {
                Role::Check
            } else {
                Role::Rc
            };
            assert_eq!(*role, expected, "{dup:?}");
        }
        assert_eq!(
            dup.iter().any(|part| part.1 == audit),
            mode == CompileMode::Debug
        );
        machine.close();
    }
}

/// `con`は`Alloc`で、確保の呼び出しはエントリ`eml_rt_alloc_data`に入る。
#[test]
fn an_allocation_is_alloc_with_its_entry() {
    let program = program(
        "\
layout P { P(obj, int) }
entry entry$main
fn entry$main() -> unit {
  scope s0: function \"main\" @\"a.em\":1:1..9:9
  let s.0: obj = const \"x\" @\"a.em\":2:1
  let p.1: obj = con P #0(s.0, 1) @\"a.em\":3:1
  decref p.1 @\"a.em\":4:1
  return () @\"a.em\":5:1
}
",
    );
    for config in configs(true) {
        let machine = loaded(&program, &config);
        let con = parts_at(&machine, "f:entry$main", 3, 1);
        let alloc = Some(Callee::Entry("eml_rt_alloc_data"));
        assert!(con.contains(&(Role::Alloc, alloc, Some((3, 1)))), "{con:?}");
        assert!(
            con.iter()
                .all(|(role, _, _)| matches!(role, Role::Alloc | Role::Check)),
            "{con:?}"
        );
        machine.close();
    }
}

/// 利用者のCの関数の呼び出しは`Call`で、その関数の正規の名前を入る先に持つ。
#[test]
fn a_c_call_names_its_function() {
    let program = lir(C_CALL);
    for config in configs(true) {
        let machine = loaded(&program, &config);
        let calls: Vec<_> = machine.origins()[0]
            .functions()
            .flat_map(|function| parts(&machine, function.symbol()))
            .filter_map(|(role, callee, _)| match callee {
                Some(Callee::C(name)) => Some((role, name)),
                _ => None,
            })
            .collect();
        assert_eq!(calls, [(Role::Call, "Main.add")]);
        machine.close();
    }
}

/// 戻る呼び出しの後の中断の確かめは`Yield`である。呼び出しそのものは入る先のない`Call`である。
#[test]
fn the_yield_test_is_yield() {
    let program = program(
        "\
entry entry$main
fn entry$main() -> unit {
  scope s0: function \"main\" @\"a.em\":1:1..9:9
  let (a.0: int, b.1: int) = call pair(1) @\"a.em\":2:1
  return () @\"a.em\":3:1
}
fn pair(n.0: int) -> (int, int) {
  return (n.0, n.0)
}
",
    );
    for config in configs(true) {
        let machine = loaded(&program, &config);
        let call = parts_at(&machine, "f:entry$main", 2, 1);
        assert!(call.contains(&(Role::Call, None, Some((2, 1)))), "{call:?}");
        assert!(
            call.contains(&(Role::Yield, None, Some((2, 1)))),
            "{call:?}"
        );
        machine.close();
    }
}

/// 入口の安全点は、根のスコープの位置のない出どころの`Check`で、冷たい側は`eml$raise`か`eml_rt_safepoint`を呼ぶ。
#[test]
fn the_entry_safepoint_is_check() {
    let program = program(MANY);
    for config in configs(true) {
        let machine = loaded(&program, &config);
        for (symbol, callee) in [
            ("f:entry$main", Callee::Entry("eml_rt_safepoint")),
            ("f:pair", Callee::Helper("eml$raise")),
        ] {
            let parts = parts(&machine, symbol);
            assert_eq!(parts[0], (Role::Check, None, None), "{symbol}: {parts:?}");
            assert!(
                parts.contains(&(Role::Check, Some(callee), None)),
                "{symbol}: {parts:?}"
            );
        }
        machine.close();
    }
}

/// 検査モードの監査と数の呼び出しはどれも`Check`で、そのエントリを入る先に持つ。速いモードには監査がない。
#[test]
fn audits_are_check_in_checked_mode() {
    for (name, program) in programs() {
        for (mode, config) in [CompileMode::Release, CompileMode::Debug]
            .into_iter()
            .zip(configs(true))
        {
            let machine = loaded(&program, &config);
            let mut audits = 0;
            for function in machine.origins()[0].functions() {
                for (role, callee, _) in parts(&machine, function.symbol()) {
                    if let Some(Callee::Entry(entry)) = callee
                        && entry.starts_with("eml_rt_audit_")
                    {
                        assert_eq!(role, Role::Check, "{name}: {entry}");
                        audits += 1;
                    }
                }
            }
            assert_eq!(audits > 0, mode == CompileMode::Debug, "{name}");
            machine.close();
        }
    }
}

/// 速いモードの箱の配列の`Get`の行。見張りと要素の読み込みは`Code`、読んだ要素の`dup`とその遅い道の呼び出しは`Rc`、
/// 行自身のエントリの呼び出しは遅い道にだけあって`Call`である。検査モードでは行はエントリの呼び出し1つで、`Code`である。
#[test]
fn a_guarded_get_dups_under_rc() {
    let program = program(
        "\
entry entry$main
fn entry$main() -> unit {
  scope s0: function \"main\" @\"a.em\":1:1..9:9
  return () @\"a.em\":2:1
}
fn get(borrowed a.0: obj, i.1: int) -> tobj {
  scope s0: function \"get\" @\"a.em\":4:1..9:9
  let x.2: tobj = extern std.Array.get(a.0, i.1) @\"a.em\":5:3
  return x.2 @\"a.em\":6:1
}
",
    );
    let [fast, checked] = configs(true);
    let machine = loaded(&program, &fast);
    let row = parts_at(&machine, "f:get", 5, 3);
    assert!(row.contains(&(Role::Code, None, Some((5, 3)))), "{row:?}");
    assert!(row.contains(&(Role::Rc, None, Some((5, 3)))), "{row:?}");
    let dup = Some(Callee::Entry("eml_rt_dup_slow"));
    assert!(row.contains(&(Role::Rc, dup, Some((5, 3)))), "{row:?}");
    let entry = Some(Callee::Entry("eml_x_ArrayGet"));
    assert!(row.contains(&(Role::Call, entry, Some((5, 3)))), "{row:?}");
    for (role, callee, _) in &row {
        if let Some(callee) = callee {
            let expected = match callee {
                Callee::Entry("eml_rt_dup_slow") => Role::Rc,
                Callee::Entry("eml_x_ArrayGet") => Role::Call,
                Callee::Helper("eml$raise") => Role::Check,
                _ => panic!("unexpected callee {callee:?} in {row:?}"),
            };
            assert_eq!(*role, expected, "{row:?}");
        }
    }
    machine.close();
    let machine = loaded(&program, &checked);
    let row = parts_at(&machine, "f:get", 5, 3);
    assert!(row.contains(&(Role::Code, entry, Some((5, 3)))), "{row:?}");
    assert!(row.iter().all(|(role, _, _)| *role != Role::Rc), "{row:?}");
    machine.close();
}

/// 速いモードの箱の配列の`Set`の行。見張りと要素の読み書きは`Code`、上書きした要素の`decref`とその遅い道の呼び出しは
/// `Rc`、行自身のエントリの呼び出しは遅い道にだけあって`Call`である。検査モードでは行はエントリの呼び出し1つで、`Code`
/// である。
#[test]
fn a_guarded_set_decrefs_under_rc() {
    let program = program(
        "\
entry entry$main
fn entry$main() -> unit {
  scope s0: function \"main\" @\"a.em\":1:1..9:9
  return () @\"a.em\":2:1
}
fn set(a.0: obj, i.1: int, x.2: tobj) -> obj {
  scope s0: function \"set\" @\"a.em\":4:1..9:9
  let b.3: obj = extern std.Array.set(a.0, i.1, x.2) @\"a.em\":5:3
  return b.3 @\"a.em\":6:1
}
",
    );
    let [fast, checked] = configs(true);
    let machine = loaded(&program, &fast);
    let row = parts_at(&machine, "f:set", 5, 3);
    assert!(row.contains(&(Role::Code, None, Some((5, 3)))), "{row:?}");
    assert!(row.contains(&(Role::Rc, None, Some((5, 3)))), "{row:?}");
    let decref = Some(Callee::Entry("eml_rt_decref_slow"));
    assert!(row.contains(&(Role::Rc, decref, Some((5, 3)))), "{row:?}");
    let entry = Some(Callee::Entry("eml_x_ArraySet"));
    assert!(row.contains(&(Role::Call, entry, Some((5, 3)))), "{row:?}");
    for (role, callee, _) in &row {
        if let Some(callee) = callee {
            let expected = match callee {
                Callee::Entry("eml_rt_decref_slow") => Role::Rc,
                Callee::Entry("eml_x_ArraySet") => Role::Call,
                Callee::Helper("eml$raise") => Role::Check,
                _ => panic!("unexpected callee {callee:?} in {row:?}"),
            };
            assert_eq!(*role, expected, "{row:?}");
        }
    }
    machine.close();
    let machine = loaded(&program, &checked);
    let row = parts_at(&machine, "f:set", 5, 3);
    assert!(row.contains(&(Role::Code, entry, Some((5, 3)))), "{row:?}");
    assert!(row.iter().all(|(role, _, _)| *role != Role::Rc), "{row:?}");
    machine.close();
}

/// 速いモードのセルの行の`get`。slotの読み込みは`Code`、読んだ値の`dup`とその遅い道の呼び出しは`Rc`で、行のエントリは
/// 呼ばない。検査モードでは行はエントリの呼び出し1つで、`Code`である。
#[test]
fn a_cell_get_dups_under_rc() {
    let program = program(
        "\
entry entry$main
fn entry$main() -> unit {
  scope s0: function \"main\" @\"a.em\":1:1..9:9
  return () @\"a.em\":2:1
}
fn get(r.0: int) -> tobj {
  scope s0: function \"get\" @\"a.em\":4:1..9:9
  let x.1: tobj = extern std.Arena.get(r.0) @\"a.em\":5:3
  return x.1 @\"a.em\":6:1
}
",
    );
    let [fast, checked] = configs(true);
    let machine = loaded(&program, &fast);
    let row = parts_at(&machine, "f:get", 5, 3);
    assert!(row.contains(&(Role::Code, None, Some((5, 3)))), "{row:?}");
    assert!(row.contains(&(Role::Rc, None, Some((5, 3)))), "{row:?}");
    let dup = Some(Callee::Entry("eml_rt_dup_slow"));
    assert!(row.contains(&(Role::Rc, dup, Some((5, 3)))), "{row:?}");
    for (role, callee, _) in &row {
        if let Some(callee) = callee {
            assert_eq!(*callee, Callee::Entry("eml_rt_dup_slow"), "{row:?}");
            assert_eq!(*role, Role::Rc, "{row:?}");
        }
    }
    machine.close();
    let machine = loaded(&program, &checked);
    let row = parts_at(&machine, "f:get", 5, 3);
    let entry = Some(Callee::Entry("eml_x_HeapGet"));
    assert!(row.contains(&(Role::Code, entry, Some((5, 3)))), "{row:?}");
    assert!(row.iter().all(|(role, _, _)| *role != Role::Rc), "{row:?}");
    machine.close();
}

/// 速いモードのセルの行の`set`と`swap`。slotの読み書きは`Code`である。`set`の古い値の`decref`とその遅い道の呼び出しは
/// `Rc`で、`swap`は数に触れない。どちらも行のエントリを呼ばない。検査モードでは行はエントリの呼び出し1つで、`Code`である。
#[test]
fn a_cell_set_decrefs_under_rc() {
    let program = program(
        "\
entry entry$main
fn entry$main() -> unit {
  scope s0: function \"main\" @\"a.em\":1:1..9:9
  return () @\"a.em\":2:1
}
fn set(r.0: int, x.1: tobj) -> unit {
  scope s0: function \"set\" @\"a.em\":4:1..9:9
  let u.2: unit = extern std.Arena.set(r.0, x.1) @\"a.em\":5:3
  return u.2 @\"a.em\":6:1
}
fn swap(r.0: int, x.1: tobj) -> tobj {
  scope s0: function \"swap\" @\"a.em\":7:1..9:9
  let y.2: tobj = extern std.Arena.swap(r.0, x.1) @\"a.em\":8:3
  return y.2 @\"a.em\":9:1
}
",
    );
    let [fast, checked] = configs(true);
    let machine = loaded(&program, &fast);
    let row = parts_at(&machine, "f:set", 5, 3);
    assert!(row.contains(&(Role::Code, None, Some((5, 3)))), "{row:?}");
    assert!(row.contains(&(Role::Rc, None, Some((5, 3)))), "{row:?}");
    let decref = Some(Callee::Entry("eml_rt_decref_slow"));
    assert!(row.contains(&(Role::Rc, decref, Some((5, 3)))), "{row:?}");
    for (role, callee, _) in &row {
        if let Some(callee) = callee {
            assert_eq!(*callee, Callee::Entry("eml_rt_decref_slow"), "{row:?}");
            assert_eq!(*role, Role::Rc, "{row:?}");
        }
    }
    let row = parts_at(&machine, "f:swap", 8, 3);
    assert!(row.contains(&(Role::Code, None, Some((8, 3)))), "{row:?}");
    assert!(
        row.iter()
            .all(|(role, callee, _)| *role == Role::Code && callee.is_none()),
        "{row:?}"
    );
    machine.close();
    let machine = loaded(&program, &checked);
    for (function, line, symbol) in [
        ("f:set", 5, "eml_x_HeapSet"),
        ("f:swap", 8, "eml_x_HeapSwap"),
    ] {
        let row = parts_at(&machine, function, line, 3);
        let entry = Some(Callee::Entry(symbol));
        assert!(
            row.contains(&(Role::Code, entry, Some((line, 3)))),
            "{row:?}"
        );
        assert!(row.iter().all(|(role, _, _)| *role != Role::Rc), "{row:?}");
    }
    machine.close();
}

/// 失敗するインラインの行の計算は`Code`で、失敗の分岐とその`eml$raise`の呼び出しは`Check`である。
#[test]
fn the_failing_branch_of_an_inline_row_is_check() {
    let program = program(
        "\
entry entry$main
fn entry$main() -> unit {
  scope s0: function \"main\" @\"a.em\":1:1..9:9
  let n.0: int = call add(1, 2) @\"a.em\":2:1
  return () @\"a.em\":3:1
}
fn add(a.0: int, b.1: int) -> int {
  scope s0: function \"add\" @\"a.em\":5:1..9:9
  let t.2: int = extern \"core.Prelude.Num Int.+\"(a.0, b.1) @\"a.em\":6:3
  return t.2 @\"a.em\":7:1
}
",
    );
    for config in configs(true) {
        let machine = loaded(&program, &config);
        let row = parts_at(&machine, "f:add", 6, 3);
        assert!(row.contains(&(Role::Code, None, Some((6, 3)))), "{row:?}");
        let raise = Some(Callee::Helper("eml$raise"));
        assert!(row.contains(&(Role::Check, raise, Some((6, 3)))), "{row:?}");
        assert!(
            row.iter()
                .all(|(role, _, _)| matches!(role, Role::Code | Role::Check | Role::Yield)),
            "{row:?}"
        );
        machine.close();
    }
}

/// 補助の関数を入る先に持つのは、失敗を上げる`eml$raise`の呼び出しだけで、どれも`Check`である。
#[test]
fn a_raise_call_names_its_helper() {
    let mut raises = 0;
    for (name, program) in programs() {
        for config in configs(true) {
            let machine = loaded(&program, &config);
            for function in machine.origins()[0].functions() {
                for (role, callee, _) in parts(&machine, function.symbol()) {
                    if let Some(Callee::Helper(helper)) = callee {
                        assert_eq!((role, helper), (Role::Check, "eml$raise"), "{name}");
                        raises += 1;
                    }
                }
            }
            machine.close();
        }
    }
    assert!(raises > 0);
}

/// debugビルドの読み込みは、どの戻りアドレスも`Call`の点か入る先のある点の行にあることを確かめ、そうでなければ断る。
/// どの種類の呼び出しも持つプログラムの組がそれを通り、呼び出しの種類ごとに、そういう点の行がある。
#[test]
fn every_call_site_resolves_to_a_call_or_a_callee() {
    let kept = [
        "eml_rt_alloc_data",
        "eml_rt_fork",
        "eml_rt_left",
        "eml_rt_join",
        "eml_rt_ev_lookup",
        "eml_rt_ev_clause",
    ];
    let mut kinds = BTreeSet::new();
    for (name, program) in programs() {
        for config in configs(true) {
            let machine = loaded(&program, &config);
            for function in machine.origins()[0].functions() {
                for (role, callee, _) in parts(&machine, function.symbol()) {
                    let kind = match callee {
                        None if role == Role::Call => "call".to_string(),
                        Some(Callee::Entry(entry)) if kept.contains(&entry) => entry.to_string(),
                        Some(Callee::Entry(entry)) if entry.starts_with("eml_x_") => {
                            "called row".to_string()
                        }
                        Some(Callee::C(_)) => "c".to_string(),
                        Some(Callee::Helper(helper)) => helper.to_string(),
                        _ => continue,
                    };
                    kinds.insert(kind);
                }
            }
            assert_eq!(machine.origins().len(), 1, "{name}");
            machine.close();
        }
    }
    let every: BTreeSet<String> = ["call", "called row", "c", "eml$raise"]
        .into_iter()
        .chain(kept)
        .map(String::from)
        .collect();
    assert_eq!(kinds, every);
}

/// 表の、読み手が見るものすべて。関数ごとに、記号、根のソース、行ごとの範囲、役割、入る先、フレームである。
fn observed(origins: &Origins) -> Vec<String> {
    origins
        .functions()
        .map(|function| {
            let rows: Vec<String> = function
                .rows()
                .map(|(range, point)| {
                    format!(
                        "{range:?} {:?} {:?} {:?}",
                        point.role,
                        point.callee,
                        point.frames().collect::<Vec<_>>()
                    )
                })
                .collect();
            format!("{} {:?} {rows:?}", function.symbol(), function.root())
        })
        .collect()
}

/// 表を符号にして読み戻すと、読み手が見るものはどれも元の表と同じで、記号で関数を引け、行のオフセットは同じ点になる。
#[test]
fn the_encoding_round_trips() {
    for (name, program) in programs() {
        for config in configs(true) {
            let machine = loaded(&program, &config);
            let origins = &machine.origins()[0];
            let decoded = Origins::decode(&origins.encode())
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(observed(&decoded), observed(origins), "{name}");
            assert_eq!(decoded.encode(), origins.encode(), "{name}");
            for function in origins.functions() {
                let read = decoded
                    .function(function.symbol())
                    .expect("a decoded table finds its functions");
                for (range, point) in function.rows() {
                    let resolved = read.resolve(range.start).expect("a row resolves");
                    assert_eq!(
                        format!("{:?}", resolved.frames().collect::<Vec<_>>()),
                        format!("{:?}", point.frames().collect::<Vec<_>>()),
                        "{name}"
                    );
                }
            }
            machine.close();
        }
    }
}

/// 小さな表の符号。
fn small_encoding() -> Vec<u8> {
    let program = program(STRUCTS);
    let machine = loaded(&program, &configs(true)[0]);
    let bytes = machine.origins()[0].encode();
    machine.close();
    bytes
}

/// 符号のどの切れ端も読み戻せない。
#[test]
fn every_truncation_is_refused() {
    for (name, program) in programs() {
        let machine = loaded(&program, &configs(true)[1]);
        let bytes = machine.origins()[0].encode();
        for end in 0..bytes.len() {
            assert!(Origins::decode(&bytes[..end]).is_err(), "{name}: {end}");
        }
        machine.close();
    }
}

/// 符号のどのバイトをどの値に変えても、読み戻しは断るか、読み手が最後まで読める表を返す。受け入れたバイト列は、
/// 読み戻した表の符号そのものである。
#[test]
fn bit_flips_never_panic() {
    let bytes = small_encoding();
    let mut accepted = 0;
    for index in 0..bytes.len() {
        for value in 0..=u8::MAX {
            if value == bytes[index] {
                continue;
            }
            let mut changed = bytes.clone();
            changed[index] = value;
            let Ok(decoded) = Origins::decode(&changed) else {
                continue;
            };
            accepted += 1;
            assert_eq!(decoded.encode(), changed, "{index}: {value}");
            for function in decoded.functions() {
                let found = decoded.function(function.symbol()).expect("found");
                assert_eq!(found.symbol(), function.symbol());
                let _ = function.root();
                for (range, point) in function.rows() {
                    assert!(range.start < range.end);
                    assert!(function.resolve(range.start).is_some());
                    assert!(point.frames().count() > 0);
                }
                let _ = function.resolve(u32::MAX);
            }
        }
    }
    // 位置の列を変えたものなどは、正しい符号のまま読み戻せる
    assert!(accepted > 0);
}

/// 版のバイトが違う符号と、空のバイト列は読み戻せない。
#[test]
fn a_wrong_version_is_refused() {
    let mut bytes = small_encoding();
    assert!(Origins::decode(&bytes).is_ok());
    bytes[0] = bytes[0].wrapping_add(1);
    assert!(Origins::decode(&bytes).is_err());
    assert!(Origins::decode(&[]).is_err());
}

/// LEB128の数。
fn leb128(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// 長い文字列を1つだけ持ち、たくさんのパスとソースがそれを指すバイト列。指すたびに文字列を写すか比べる読み戻しなら、
/// バイト列の長さの2乗のメモリか時間を使う。文字列を分け合うので、読み戻しはすぐ断る。
#[test]
fn many_references_to_one_long_string_stay_small() {
    let length = 1 << 20;
    let references = 1 << 20;
    let mut bytes = vec![1];
    leb128(&mut bytes, 1);
    leb128(&mut bytes, length);
    bytes.resize(bytes.len() + length as usize, b'a');
    leb128(&mut bytes, references);
    bytes.resize(bytes.len() + references as usize, 0);
    leb128(&mut bytes, references);
    for _ in 0..references {
        // 範囲を持つ局所の関数のソース。名前、種類の名前、範囲のパスがどれも長い文字列を指す
        bytes.extend_from_slice(&[0x11, 0, 0, 0, 1, 1, 0, 1]);
    }
    assert!(Origins::decode(&bytes).is_err());
}

/// 長い文字列を1つだけ持ち、たくさんの関数の記号がそれを指すバイト列。記号が同じかは文字列の番号で分かるので、
/// 読み戻しは2つめの関数ですぐ断る。
#[test]
fn many_functions_with_one_long_symbol_are_refused_at_once() {
    let length = 1 << 20;
    let functions = 1 << 18;
    let mut bytes = vec![1];
    leb128(&mut bytes, 1);
    leb128(&mut bytes, length);
    bytes.resize(bytes.len() + length as usize, b'a');
    // パスはなく、ソースは名前が長い文字列の生成された関数1つで、入る先の名前はない
    bytes.extend_from_slice(&[0, 1, 6, 0, 0]);
    leb128(&mut bytes, functions);
    for _ in 0..functions {
        // 記号、根のスコープ1つ、点と行はない
        bytes.extend_from_slice(&[0, 1, 0, 0, 0, 0]);
    }
    assert!(Origins::decode(&bytes).is_err());
    let one = bytes.len() - 6 * (functions as usize - 1);
    let mut single = bytes[..one].to_vec();
    // 関数の数を1にすると、正しい符号になる
    let count = single.len() - 6 - 3;
    single.splice(count..count + 3, [1]);
    assert!(Origins::decode(&single).is_ok());
}

/// ループの頭の安全点の役割は`Check`で、頭への`jump`は末尾呼び出しの位置と役割`Call`を持ち、入る先を持たない
/// (docs/spec/native.mdの「出どころの表」)。
#[test]
fn the_head_of_a_loop_is_check_and_its_round_is_the_tail_call() {
    let program = program(
        "\
entry entry$main
fn entry$main() -> unit {
  scope s0: function \"main\" @\"a.em\":1:1..9:9
  return () @\"a.em\":2:1
}
fn f(n.0: int, k.1: int) -> int {
  scope s0: function \"f\" @\"a.em\":4:1..9:9
  switch n.0 { 0 -> b1, _ -> b2 } @\"a.em\":5:3
b1:
  return k.1 @\"a.em\":6:3
b2:
  let m.2: int = extern \"core.Prelude.Num Int.-\"(n.0, 1) @\"a.em\":7:3
  tail call f(m.2, 7) @\"a.em\":8:3
}
",
    );
    for config in configs(true) {
        let machine = loaded(&program, &config);
        let parts = parts(&machine, "f:f");
        for callee in [
            Callee::Helper("eml$raise"),
            Callee::Entry("eml_rt_safepoint"),
        ] {
            assert!(
                parts.contains(&(Role::Check, Some(callee), None)),
                "{parts:?}"
            );
        }
        let round = parts_at(&machine, "f:f", 8, 3);
        assert!(
            !round.is_empty()
                && round
                    .iter()
                    .all(|(role, callee, _)| *role == Role::Call && callee.is_none()),
            "{round:?}"
        );
        machine.close();
    }
}
