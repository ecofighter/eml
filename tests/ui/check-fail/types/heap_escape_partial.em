-- E2024: セルの上の部分適用`set r`も、`Heap h1`を持つ関数として領域の外へ出る
import std.Heap (run_heap, new, set)

main : Unit -> <IO, Panic> Unit
main () =
  let put = run_heap (fn () ->
    let r = new 1
    set r)
  println "x"
