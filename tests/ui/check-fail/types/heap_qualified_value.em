-- E2025が2つ: 修飾した名前も取り込んだ名前も、同じ`run_heap`を指す。どちらも値としては使えない
import std.Heap as H
import std.Heap (run_heap)

main : Unit -> <IO, Panic> Unit
main () =
  let f = H.run_heap
  let g = run_heap
  println "x"
