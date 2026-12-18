-- E2025: セクションの中の`run_heap`は適用ではない
import std.Heap (run_heap, new, get)

main : Unit -> <IO, Panic> Unit
main () =
  let run = (|> run_heap)
  println (show (run (fn () -> get (new 1))))
