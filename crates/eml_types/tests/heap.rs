//! `std.Heap`の型の規則 (docs/spec/stdlib.mdの「`std.Heap`」)。

use crate::common::{check_short, kinds};

/// ハンドルの型 (`Chan a`) の型引数は、番地の型の規則のあとも`Unr`に縛られない
/// (docs/spec/declarations.mdの「`extern`」)。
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

/// 番地の型 (`Ref h a`) を読む行は、`a`を`Unr`に縛る。包みの関数のスキームにその制約が残る。`h`も縛るが、`h`は値を
/// 持たないので害はない。
#[test]
fn address_rows_fix_the_value_to_unr() {
    let text = "\
import std.Heap

read : Heap.Ref h a -> <Heap.Heap h> a
read r = Heap.get r

main : Unit -> <IO> Unit
main () = ()
";
    assert_eq!(check_short(text), Vec::<String>::new());
    insta::assert_snapshot!(kinds(text, "read"), @"  kinds: h <= Unr, a <= Unr");
}

/// `run_heap`の適用の形はどれも受ける。括弧、引数の後の引数、`use`、トップレベルの関数の引数、兄弟の地点
/// (docs/spec/types.mdの「`run_heap`の適用」)。
#[test]
fn every_application_form_checks() {
    let text = "\
import std.Heap (Heap, Ref, run_heap, new, get, set)

count : Unit -> <Heap h, Panic> Int
count () =
  let r = new 1
  set r (get r + 1)
  get r

direct : Unit -> <Panic> Int
direct () = run_heap (fn () -> get (new 1))

paren : Unit -> <Panic> Int
paren () = (run_heap) count

top_level : Unit -> <Panic> Int
top_level () = run_heap count

applied_further : Unit -> <Panic> Int
applied_further () = run_heap (fn () -> fn x -> x + 1) 1

nested_call : Unit -> <Panic> Int
nested_call () = (run_heap (fn () -> fn x -> x)) 2

with_use : Unit -> <Panic> Int
with_use () =
  use run_heap
  let r = new 3
  get r

siblings : Unit -> <Panic> Int
siblings () = run_heap count + run_heap (fn () -> get (new 2))

main : Unit -> <IO> Unit
main () = ()
";
    assert_eq!(check_short(text), Vec::<String>::new());
}

/// 1つの`run_heap`が返した関数と部分適用は、領域の定数を持たないので、兄弟の`run_heap`の中で呼べる。返した値の
/// 型は外の深さにあり、2つ目の領域の中で単一化しても脱出にならない (docs/spec/types.mdの「範囲の外へ出る閉包」)。
#[test]
fn a_function_returned_by_one_region_runs_inside_another() {
    let text = "\
import std.Heap (run_heap, new, get)

siblings : Unit -> <Panic> Int
siblings () =
  let f = run_heap (fn () -> fn x -> x + 1)
  run_heap (fn () -> f (get (new 2)))

partial : Unit -> <Panic> Int
partial () =
  let add = fn a b -> a + b
  let g = run_heap (fn () -> add (get (new 1)))
  run_heap (fn () -> g (get (new 2)))

main : Unit -> <IO> Unit
main () = ()
";
    assert_eq!(check_short(text), Vec::<String>::new());
}

/// 1つの`run_heap`が返した部分適用を、兄弟の`run_heap`の中で領域のセルを読む閉包と同じリストに入れると、その型の
/// rowが兄弟の領域の`Heap h2`を受け取る。部分適用の型は外の深さにあるので、E2024である (docs/spec/types.mdの
/// 「範囲の外へ出る閉包」)。
#[test]
fn a_function_returned_by_one_region_cannot_take_the_label_of_another() {
    let text = "\
import std.Heap (run_heap, new, get)

main : Unit -> <IO, Panic> Unit
main () =
  let add = fn a b -> a + b
  let p = run_heap (fn () -> add 1)
  let v = run_heap (fn () ->
    let r = new 2
    let both = [p, fn x -> x + get r]
    p 1)
  println (show v)
";
    insta::assert_snapshot!(check_short(text).join("\n"), @"E2024 9:32 a value of the region `h2` can escape its `run_heap`");
}

/// 外の領域のセルは、rigidなrowの末尾を持つ補助`skip`を通せば中の領域で使える。そこでの`new`は外の領域に作る。
/// 中の領域は外の領域のセルを返してよい。
#[test]
fn nested_regions_route_through_a_rigid_tail() {
    let text = "\
import std.Heap (Heap, Ref, run_heap, new, get, set)

skip : (Unit -> <e> a) -> <Heap h | e> a
skip cb = cb ()

routed : Unit -> <Panic> Int
routed () = run_heap (fn () ->
  let r1 = new 1
  let r2 = run_heap (fn () ->
    let inner = new 10
    let made = skip (fn () ->
      set r1 (get r1 + 1)
      new 5)
    let other = skip (fn () -> new 7)
    set inner (get inner + 1)
    made)
  get r1 + get r2)

main : Unit -> <IO> Unit
main () = ()
";
    assert_eq!(check_short(text), Vec::<String>::new());
}

/// ブロックの終わりの`use run_heap`は、`use`の誤りE1024だけになる。地点は記録するが、引数が`Missing`なので脱出の
/// 検査もdebugビルドの確かめも走らない。
#[test]
fn a_trailing_use_run_heap_is_only_e1024() {
    let text = "\
import std.Heap (run_heap)

f : Unit -> Int
f () =
  use run_heap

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
import std.Heap (run_heap, new, get)

f : Unit -> <Panic> Int
f () =
  let a = run_heap (fn () -> get (new 1))
  run_heap (fn () ->
    let r1 = new 1
    run_heap (fn () -> get r1))

main : Unit -> <IO> Unit
main () = ()
";
    insta::assert_snapshot!(check_short(text).join("\n"), @"E2001 8:24 `get` performs `Heap h2`, but the row allows `Heap h3`");
}
