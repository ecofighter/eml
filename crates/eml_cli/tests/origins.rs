//! パイプライン全体を通した出どころの表 (docs/spec/native.mdの「出どころの表」)。`.em`のテキストを`eml_test_support`で
//! LIRにし、表を求めたマシンに読み込み、表の点を読む。コードは動かさない。
#![cfg(not(miri))]
use eml_io::Clock;
use eml_jit::NativeMachine;
use eml_lir::{Rhs, StmtKind, Trusted};
use eml_native::{Callee, Point, Role, SourceKind};
use eml_runtime::RunConfig;
use eml_test_support::{capture, link, lir};

/// `program`を表を求めて読み込んだマシン。
fn loaded(program: &Trusted) -> NativeMachine {
    let config = RunConfig::new(Clock::virtual_time()).with_origins(true);
    let mut machine = NativeMachine::new(&config, capture().into_ref());
    machine
        .load(program, &link(program))
        .unwrap_or_else(|error| panic!("{error}"));
    machine
}

/// 点のフレーム。ソースの種類と名前、位置の行と列である。
type Shown = Vec<(SourceKind, String, Option<(u32, u32)>)>;

fn shown(point: &Point<'_>) -> Shown {
    point
        .frames()
        .map(|frame| {
            (
                frame.source.kind.clone(),
                frame.source.name.to_string(),
                frame.at.map(|at| (at.line, at.column)),
            )
        })
        .collect()
}

/// データに通して隠した値。取り出した関数の値の呼び出しは特殊化されない (docs/spec/core-ir.mdの「既知の閉包」)。
const HIDE: &str = "\
data Box a = | Box a

hide : Int -> a -> <Panic> Box a
hide n x = if n <= 0 then Box x else hide (n - 1) x
";

/// 利用者のラムダを渡したstdの関数の写しは、ラムダの本体を展開して持つ。その文の点は、内側からラムダのソースとその
/// 行、…、写しの根のソースのフレームを持つ。
#[test]
fn a_user_lambda_inlined_into_a_std_copy_has_its_frames() {
    let program = lir("\
import std.List

main : Unit -> <IO, Panic> Unit
main () =
  let xs = List.map (fn x ->
    x * 3) [1, 2, 3]
  println (show (List.fold (fn acc x -> acc + x) 0 xs))
");
    let machine = loaded(&program);
    let mut found = 0;
    for function in machine.origins()[0].functions() {
        for (_, point) in function.rows() {
            let frames: Vec<_> = point.frames().collect();
            if frames[0].source.kind != SourceKind::Lambda || frames.len() < 2 {
                continue;
            }
            let root = frames.last().expect("a point has a frame").source;
            assert_eq!(root, function.root(), "{}", function.symbol());
            assert!(root.std, "{}", function.symbol());
            assert!(root.name.starts_with("std.List."), "{}", root.name);
            assert_eq!(&*frames[0].source.name, "main");
            assert!(!frames[0].source.std);
            let line = frames[0]
                .at
                .expect("a lambda statement has a position")
                .line;
            assert!(line == 6 || line == 7, "{:?}", shown(&point));
            found += 1;
        }
    }
    assert!(found > 0);
    machine.close();
}

/// handlerの複製は、`perform`の地点に節を展開する。展開した文の点は、節のソースの下に`perform`を書いた行のフレームを
/// 持つ。
#[test]
fn a_clause_expanded_at_a_perform_is_under_the_performing_line() {
    let program = lir("\
effect Walk where
  step : Int -> Unit
  never stop : Unit -> a

walk : Int -> <Walk, Panic> Unit
walk i =
  if i > 9 then stop ()
  else
    let j = if i == 4 then
        step i
        i + 1
      else
        step (0 - i)
        i + 2
    walk j

main : Unit -> <IO, Panic> Unit
main () =
  handle walk 1 with
    | fn step n -> println (show n)
    | ctl stop () -> println \"stopped\"
");
    let machine = loaded(&program);
    let mut performs = std::collections::BTreeSet::new();
    for function in machine.origins()[0].functions() {
        for (_, point) in function.rows() {
            let frames = shown(&point);
            if frames[0].0 != SourceKind::Clause("Walk.step".into()) {
                continue;
            }
            assert_eq!(frames[0].1, "main");
            assert_eq!(frames[0].2.map(|(line, _)| line), Some(20), "{frames:?}");
            assert_eq!(frames[1].0, SourceKind::Function);
            assert_eq!(frames[1].1, "walk");
            performs.insert(frames[1].2);
        }
    }
    assert_eq!(
        performs.into_iter().collect::<Vec<_>>(),
        [Some((10, 9)), Some((13, 9))]
    );
    machine.close();
}

/// 継続の関数 (`f$kN`、`f{H}$hN`) と`$owned`の写しは、`f`のソースを根に持つ。
#[test]
fn continuations_and_owned_copies_have_the_root_source_of_their_function() {
    let continuation = format!(
        "\
effect Ask where
  ask : Unit -> Int

{HIDE}
twice : Int -> <Panic> Int
twice x = x * 2

f : Int -> <Ask, Panic> Int
f n =
  let a = twice n
  let b = if n > 0 then ask () else 0
  a + b + 1

main : Unit -> <IO, Panic> Unit
main () =
  let Box g = hide 0 f
  let r =
    handle g 3 with
      | ctl ask () k -> k 41
  println (show r)
"
    );
    let region = "\
effect Walk where
  step : Int -> Unit
  never stop : Unit -> a

walk : Int -> <Walk, Panic> Unit
walk i =
  if i > 9 then stop ()
  else
    let j = if i == 4 then
        step i
        i + 1
      else
        i + 2
    walk j

main : Unit -> <IO, Panic> Unit
main () =
  handle walk 1 with
    | fn step n -> println (show n)
    | ctl stop () -> println \"stopped\"
";
    let owned = format!(
        "\
import std.String
{HIDE}
g : String -> (Int -> <Panic> String) -> Int -> Int -> <Panic> String
g s f k n =
  if k > 0 then g s f (k - 1) n
  else if n == 0 then show (String.byte_length s) else f (n - 1)

data Fix = | Fix (Fix -> Int -> <Panic> String)

go : Fix -> Int -> <Panic> String
go (Fix h) n =
  let Box f = hide 0 (fn m -> h (Fix h) m)
  g (show n) f 1 n

main : Unit -> <IO, Panic> Unit
main () = println (go (Fix go) 1)
"
    );
    for (text, copy, of) in [
        (continuation.as_str(), "f:f$k0", "f"),
        (region, "}$h", "walk"),
        (owned.as_str(), "f:g$owned", "g"),
    ] {
        let machine = loaded(&lir(text));
        let copies: Vec<_> = machine.origins()[0]
            .functions()
            .filter(|function| function.symbol().contains(copy))
            .collect();
        assert!(!copies.is_empty(), "{copy}");
        for function in copies {
            let root = function.root();
            assert_eq!(
                (&root.kind, &*root.name),
                (&SourceKind::Function, of),
                "{}",
                function.symbol()
            );
        }
        machine.close();
    }
}

/// `dup`の文は`Rc`の行を持ち、`con`の文の確保の呼び出しは`Alloc`で、エントリ`eml_rt_alloc_data`に入る。
#[test]
fn a_dup_is_rc_and_an_allocation_call_is_alloc() {
    let program = lir("\
data Tree =
  | Leaf
  | Node Tree Int Tree

insert : Int -> Tree -> Tree
insert x t = match t with
  | Leaf -> Node Leaf x Leaf
  | Node l v r ->
    if x < v then Node (insert x l) v r
    else Node l v (insert x r)

size : Tree -> <Panic> Int
size t = match t with
  | Leaf -> 0
  | Node l _ r -> size l + 1 + size r

main : Unit -> <IO, Panic> Unit
main () =
  let t = insert 3 (insert 1 (insert 2 Leaf))
  let u = insert 5 t
  println (show (size t + size u))
");
    let machine = loaded(&program);
    let (mut dups, mut cons) = (0, 0);
    for function in &program.functions {
        let symbol = format!("f:{}", function.name);
        let Some(table) = machine.origins()[0].function(&symbol) else {
            continue;
        };
        for stmt in function.blocks.iter().flat_map(|block| &block.stmts) {
            let Some(loc) = stmt.at.loc else { continue };
            let parts: Vec<_> = table
                .rows()
                .map(|(_, point)| point)
                .filter(|point| {
                    let first = point.frames().next().expect("a point has a frame");
                    first.at.map(|at| (at.line, at.column)) == Some((loc.line.get(), loc.column))
                })
                .map(|point| (point.role, point.callee))
                .collect();
            match &stmt.kind {
                StmtKind::Dup(_) => {
                    assert!(parts.contains(&(Role::Rc, None)), "{parts:?}");
                    dups += 1;
                }
                StmtKind::Let {
                    rhs: Rhs::Con { reuse: None, .. },
                    ..
                } => {
                    let alloc = Some(Callee::Entry("eml_rt_alloc_data"));
                    assert!(parts.contains(&(Role::Alloc, alloc)), "{parts:?}");
                    cons += 1;
                }
                _ => {}
            }
        }
    }
    assert!(dups > 0 && cons > 0, "{dups} {cons}");
    machine.close();
}
