//! `std.Arena`の型の規則 (docs/spec/stdlib.mdの「`std.Arena`」)。

use eml_hir::ValueItem;
use eml_test_support::check;
use eml_types::{Lin, TypeKind};

use crate::common::{check_short, check_text, kinds};

/// ハンドルの型 (`Chan a`) の型引数は、番地の型の規則のあとも`Unr`に縛られない
/// (docs/spec/internal.mdの「`extern`」)。
#[test]
fn handle_types_still_hold_linear_values() {
    let text = "\
import std.Chan
import std.FileIn

f : Chan.Chan FileIn.FileIn -> <IO> Unit
f c = Chan.close c

main : Unit -> <IO> Unit
main () = ()
";
    assert_eq!(check_short(text), Vec::<String>::new());
}

/// 番地の型 (`Ref h a`) を読む行は、`a`を`Unr`に縛る。包みの関数のスキームにその制約が残る。領域`h`は値を
/// 持たないので縛らない。縛ると、クラスのメソッドがセルに触れない (docs/spec/types.mdの「領域の型引数」)。
#[test]
fn address_rows_fix_the_value_to_unr() {
    let text = "\
import std.Arena

read : Arena.Ref h a -> <Arena.Heap h> a
read r = Arena.get r

main : Unit -> <IO> Unit
main () = ()
";
    assert_eq!(check_short(text), Vec::<String>::new());
    insta::assert_snapshot!(kinds(text, "read"), @"  kinds: a <= Unr");
}

/// 領域を守るexternの宣言のKind。本体がないので、どの検査も宣言のKindを正しいものとして読む。`ref`か`get`の中身を`Unr`に
/// 縛らなければ、`Lin`の値をセルに入れて2度取り出せる (docs/spec/internal.mdの「`extern`」)。
#[test]
fn arena_externs_have_the_written_kinds() {
    let text = "\
import std.Arena (Arena, Ref, Region)
import std.FileIn

kinds : Arena h -> Region h -> Ref h FileIn.FileIn -> <IO> Unit
kinds a _ _ = Arena.close a

main : Unit -> <IO> Unit
main () = ()
";
    let checked = check(text);
    let module = |name: &str| {
        let (id, _) = (checked.program.modules.iter())
            .find(|(_, data)| data.name == name)
            .unwrap();
        eml_types::dump_module(&checked.program, &checked.typed, checked.files(), id)
    };
    let arena = module("std.Arena");
    for name in ["ref", "get", "set", "swap"] {
        let head = format!("{name} : ");
        let mut lines = arena.lines().skip_while(|line| !line.starts_with(&head));
        assert!(lines.next().is_some(), "`{name}` is declared");
        assert_eq!(lines.next(), Some("  kinds: a <= Unr"), "{name}");
    }
    let (id, _) = (checked.program.functions())
        .find(|(_, function)| function.name == "kinds")
        .unwrap();
    let types = &checked.typed.types;
    let mut ty = checked.typed.decls[&ValueItem::Function(id)].ty;
    for expected in [Lin::Lin, Lin::Unr, Lin::Unr] {
        let &TypeKind::Fn { param, ret, .. } = types.kind(ty) else {
            panic!("`kinds` takes three arguments");
        };
        assert_eq!(types.resource(param), expected);
        ty = ret;
    }
}

/// `finish`の適用の形はどれも受ける。名前の付いた関数、括弧の頭、引数の後の引数、`use`、兄弟の地点
/// (docs/spec/types.mdの「隠した領域」)。
#[test]
fn every_application_form_checks() {
    let text = "\
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)

count : Region h -> <Heap h, Panic> Int
count rg =
  let r = ref rg 1
  set r (get r + 1)
  get r

direct : Unit -> <Panic> Int
direct () = let New own = Arena.new () in finish own (fn rg -> get (ref rg 1))

paren : Unit -> <Panic> Int
paren () = let New own = Arena.new () in (finish) own count

top_level : Unit -> <Panic> Int
top_level () = let New own = Arena.new () in finish own count

applied_further : Unit -> <Panic> Int
applied_further () = let New own = Arena.new () in finish own (fn rg -> fn x -> x + 1) 1

nested_call : Unit -> <Panic> Int
nested_call () = (let New own = Arena.new () in finish own (fn rg -> fn x -> x)) 2

with_use : Unit -> <Panic> Int
with_use () =
  let New own = Arena.new ()
  use rg <- finish own
  let r = ref rg 3
  get r

siblings : Unit -> <Panic> Int
siblings () = (let New own = Arena.new () in finish own (fn rg -> count rg)) + (let New own = Arena.new () in finish own (fn rg -> get (ref rg 2)))

main : Unit -> <IO> Unit
main () = ()
";
    assert_eq!(check_short(text), Vec::<String>::new());
}

/// 1つの`finish`が返した関数と部分適用は、領域の定数を持たないので、兄弟の`finish`の中で呼べる。返した値の
/// 型は外の深さにあり、2つ目の領域の中で単一化しても脱出にならない (docs/spec/types.mdの「範囲の外へ出る閉包」)。
#[test]
fn a_function_returned_by_one_region_runs_inside_another() {
    let text = "\
import std.Arena (NewArena (..), finish, ref, get)

siblings : Unit -> <Panic> Int
siblings () =
  let New own = Arena.new ()
  let f = finish own (fn rg -> fn x -> x + 1)
  let New own = Arena.new ()
  finish own (fn rg -> f (get (ref rg 2)))

partial : Unit -> <Panic> Int
partial () =
  let add = fn a b -> a + b
  let New own = Arena.new ()
  let g = finish own (fn rg -> add (get (ref rg 1)))
  let New own = Arena.new ()
  finish own (fn rg -> g (get (ref rg 2)))

main : Unit -> <IO> Unit
main () = ()
";
    assert_eq!(check_short(text), Vec::<String>::new());
}

/// 1つの`finish`が返した部分適用を、兄弟の`finish`の中で領域のセルを読む閉包と同じリストに入れると、その型の
/// rowが兄弟の領域の`Heap h2`を受け取る。部分適用の型は外の深さにあるので、E2024である (docs/spec/types.mdの
/// 「範囲の外へ出る閉包」)。
#[test]
fn a_function_returned_by_one_region_cannot_take_the_label_of_another() {
    let text = "\
import std.Arena (NewArena (..), finish, ref, get)

main : Unit -> <IO, Panic> Unit
main () =
  let add = fn a b -> a + b
  let New own = Arena.new ()
  let p = finish own (fn rg -> add 1)
  let New own = Arena.new ()
  let v = finish own (fn rg ->
    let r = ref rg 2
    let both = [p, fn x -> x + get r]
    p 1)
  println (show v)
";
    insta::assert_snapshot!(check_short(text).join("\n"), @"E2024 11:32 a value of the region `h2` can escape the pattern that opened it");
}

/// 外の領域の名札とセルは、中の領域でもそのまま使え、rowの末尾がrigidな補助`skip`の引数の中でも使える。中の領域は外の
/// 領域のセルを返してよい。
#[test]
fn an_outer_region_is_used_inside_an_inner_one() {
    let text = "\
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)

skip : (Unit -> <e> a) -> <e> a
skip cb = cb ()

routed : Unit -> <Panic> Int
routed () = let New own = Arena.new () in finish own (fn outer ->
  let r1 = ref outer 1
  let New own = Arena.new ()
  let r2 = finish own (fn rg ->
    let inner = ref rg 10
    let made = skip (fn () ->
      set r1 (get r1 + 1)
      ref outer 5)
    let other = skip (fn () -> ref outer 7)
    set inner (get inner + 1)
    made)
  get r1 + get r2)

main : Unit -> <IO> Unit
main () = ()
";
    assert_eq!(check_short(text), Vec::<String>::new());
}

/// ブロックの終わりの`use finish`は、`use`の誤りE1024だけになる。地点は記録するが、引数が`Missing`なので脱出の
/// 検査もdebugビルドの確かめも走らない。
#[test]
fn a_trailing_use_finish_is_only_e1024() {
    let text = "\
import std.Arena (NewArena (..), finish)

f : Unit -> Int
f () =
  let New own = Arena.new ()
  use rg <- finish own

main : Unit -> <IO> Unit
main () = ()
";
    let shown = check_short(text);
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(shown[0].starts_with("E1024 "), "{shown:?}");
}

/// 領域の定数は、本体の中の地点の順に`h1`、`h2`と出る。
#[test]
fn regions_are_named_in_source_order() {
    let text = "\
import std.Arena (NewArena (..), finish, ref, get)

f : Unit -> <Panic> Int
f () =
  let New own = Arena.new ()
  let a = finish own (fn rg -> get (ref rg 1))
  let New own = Arena.new ()
  let r = finish own (fn rg -> ref rg 1)
  a

main : Unit -> <IO> Unit
main () = ()
";
    insta::assert_snapshot!(check_short(text).join("\n"), @"");
}

/// 何も決めなかった領域は、書き出す型では空の領域`_`になり、rowにはその`Heap`が残らない (docs/spec/types.mdの「推論」)。
#[test]
fn a_region_that_nothing_decides_is_the_empty_region() {
    let text = "\
import std.Arena (Heap, Ref)

sum : List (Ref h Int) -> <Heap h> Int
sum xs = 0

plain : Unit -> Int
plain () =
  let xs = []
  let f = fn () -> sum xs
  f ()
";
    insta::assert_snapshot!(check_text(text), @"
    -- Main
    sum : List (Ref h Int) -> <Heap h> Int
      xs@4:5 : List (Ref h Int)
    plain : Unit -> Int
      xs@8:7 : List (Ref _ Int)
      f@9:7 : Unit -> Int
    ");
}
