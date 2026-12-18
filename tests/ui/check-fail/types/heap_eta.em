-- E2024: `fn f -> run_heap f`は適用だが、引数`f`は地点の外で束縛した局所変数で、型に`h1`を持つ
import std.Heap (run_heap, new, get)

main : Unit -> <IO, Panic> Unit
main () =
  let run = fn f -> run_heap f
  println (show (run (fn () -> get (new 1))))
