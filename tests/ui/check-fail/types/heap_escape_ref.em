-- E2024: 領域のセルを`run_heap`の値として返すと、領域が終わった後に読める
import std.Heap (run_heap, new, get)

main : Unit -> <IO, Panic> Unit
main () =
  let r = run_heap (fn () -> new 1)
  println "x"
