-- E2001: 外の領域のセルを中の`run_heap`の中で直接読むと、`get`の`Heap h1`がいちばん内側の`Heap h2`と組になる
import std.Heap (run_heap, new, get)

main : Unit -> <IO, Panic> Unit
main () =
  let n = run_heap (fn () ->
    let r1 = new 1
    run_heap (fn () -> get r1))
  println (show n)
