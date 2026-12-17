-- E2025: ほかの関数の引数にした`run_heap`は適用ではない
import Heap (run_heap, new, get)
import List

main : Unit -> <IO, Panic> Unit
main () =
  let xs = List.map run_heap [fn () -> get (new 1)]
  println (show (List.length xs))
