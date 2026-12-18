-- E2024: セルを外の`var`に入れると、`run_heap`の後で変数から読める
import std.Heap (run_heap, new)

main : Unit -> <IO, Panic> Unit
main () =
  var cell = None
  run_heap (fn () -> cell <- Some (new 1))
  println "x"
