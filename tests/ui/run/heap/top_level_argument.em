-- `h`について多相なトップレベルの関数は引数にできる。使うたびに具体化するので、地点の`h1`は外へ出ない。同じ地点に
-- 何度入っても、毎回新しい領域になる
import std.Heap (Heap, Ref, run_heap, new, get, set)

fill : Int -> Unit -> <Heap h, Panic> Int
fill n () =
  let r = new 0
  step r n
  get r

step : Ref h Int -> Int -> <Heap h, Panic> Unit
step r n =
  if n > 0 then
    set r (get r + n)
    step r (n - 1)
  else ()

main : Unit -> <IO, Panic> Unit
main () =
  for 1 4 (fn i -> println (show (run_heap (fill i))))
