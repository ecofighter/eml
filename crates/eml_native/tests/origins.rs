//! 出どころの表 (docs/spec/native.mdの「出どころの表」)。設定が求めたときだけ、読み込みごとに表を1つ作る。表はコードを
//! 変えず、文と終端ごとの点を、コードのオフセットの範囲から引ける。JITしたコードを動かさず、読み込むだけである。
#![cfg(not(miri))]
use std::collections::BTreeSet;

use eml_extern::ExternRef;
use eml_lir::{Call, Prim, Program, Rhs, SourceKind, StmtKind, TermKind, Trusted};
use eml_native::rows::{self, Lowering};
use eml_native::{Frame, NativeMachine, Origins, Role};
use eml_runtime::RunConfig;
use eml_test_support::{link, lir};

use crate::common::native::{host, program};

/// 速いモードと検査モードの、`origins`を`origins`にした設定。
fn configs(origins: bool) -> [RunConfig; 2] {
    [false, true].map(|checked| {
        RunConfig::default()
            .with_debug_heap(checked)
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
                frame.source.name.clone(),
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
import Env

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
import Std.Par

fib : Int -> <Panic> Int
fib n = if n < 2 then n else fib (n - 1) + fib (n - 2)

main : Unit -> <IO, Panic> Unit
main () =
  let (a, b) = Par.par (fn () -> fib 10) (fn () -> fib 11)
  println (show (a + b))
";

/// アトミックな行。
const ATOMIC: &str = "\
import Std.Atomic

count : Int -> Atomic.Counter -> <IO, Panic> Int
count i c =
  if i == 0 then Atomic.load c
  else
    let _ = Atomic.add i c
    count (i - 1) c

main : Unit -> <IO, Panic> Unit
main () = println (show (count 10 (Atomic.new 0)))
";

/// 利用者のCの関数の呼び出し。
const C_CALL: &str = "\
extern \"C\" pure symbol \"eml_fixture_add_i32\" add : Int as int -> Int as int -> <Panic> Int as int

main : Unit -> <IO, Panic> Unit
main () = println (show (add 2 3))
";

/// 構造体の箱を開く文と、複数の値を返す終端。
const STRUCTS: &str = "\
layout V { V(float, obj, int, enum) }
fn entry$main() -> unit {
  return ()
}
fn f(x.0: float, n.1: int, c.2: enum) -> (float, enum, enum) {
  let s.3: obj = extern \"Prelude.Show Int.show\"(n.1)
  let w.4: obj = con V #0(x.0, s.3, n.1, c.2)
  let (y.5: float, t.6: obj, _, d.7: enum) = unbox w.4 V
  let u.8: obj = extern \"Prelude.Show Int.show\"(n.1)
  let e.9: enum = extern \"Prelude.Eq String.==\"(t.6, u.8)
  decref u.8
  decref w.4
  return (y.5, d.7, e.9)
}
";

/// 複数の値を返す直接の呼び出し。
const MANY: &str = "\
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

/// 表を求めない読み込みは表を作らない。
#[test]
fn no_tables_without_the_request() {
    for (name, program) in programs() {
        for config in configs(false) {
            let machine = loaded(&program, &config);
            assert!(machine.origins().is_empty(), "{name}");
            machine.close();
        }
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

/// 表を作る読み込みは、debugビルドではコードを2回コンパイルして比べる。それを通り、どの関数のCLIFも表を作らない
/// 読み込みのものと同じである。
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
        assert_eq!(main.root().name, "main");
        assert_eq!(main.root().kind, SourceKind::Function);
        let at = |line, column| Some(("a.em".to_string(), line, column));
        let (range, point) = main
            .rows()
            .find(|(_, point)| shown(point.frames())[0].2 == at(3, 7))
            .expect("the const has a row");
        assert_eq!(
            shown(point.frames()),
            [
                (
                    SourceKind::Local("h".to_string()),
                    "main".to_string(),
                    at(3, 7)
                ),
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
        let decref = main
            .rows()
            .find(|(_, point)| shown(point.frames())[0].2 == at(4, 2))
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
