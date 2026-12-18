-- E2025が2つ: `|>`と`<|`の引数の`run_heap`は適用ではない。どちらも普通の関数の引数である
import std.Heap (run_heap, new, get)

main : Unit -> <IO, Panic> Unit
main () =
  let body = fn () -> get (new 1)
  let a = body |> run_heap
  let b = run_heap <| body
  println (show (a + b))
