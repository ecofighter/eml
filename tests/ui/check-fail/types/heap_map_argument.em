-- E2025: ほかの関数の引数にした`run_heap`は適用ではない
import std.Heap (run_heap, new, get)
import std.List

main : Unit -> <IO, Panic> Unit
main () =
  let xs = List.map run_heap [fn () -> get (new 1)]
  println (show (List.length xs))
