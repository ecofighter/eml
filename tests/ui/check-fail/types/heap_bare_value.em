-- E2025: `run_heap`は適用の頭でだけ使える。値として名前を付けると、2つの領域が1つの`h`を持ちうる
-- (docs/spec/types.mdの「`run_heap`の適用」)
import std.Heap (run_heap, new, get)

main : Unit -> <IO, Panic> Unit
main () =
  let f = run_heap
  println (show (f (fn () -> get (new 1))))
