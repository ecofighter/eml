-- E2001: 外の領域のセルの上の部分適用を中の`run_heap`の引数にすると、`h1`と`h2`を合わせることになる
import std.Heap (Heap, Ref, run_heap, new, get)

go : Ref h Int -> Unit -> <Heap h | e> Int
go r () = get r

main : Unit -> <IO, Panic> Unit
main () =
  let n = run_heap (fn () ->
    let r1 = new 1
    run_heap (go r1))
  println (show n)
