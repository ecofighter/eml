-- `h`について多相なトップレベルの関数は、ラムダの中で名札を渡して呼ぶ。呼ぶたびに具体化するので、地点の`h1`は外へ出ない。同じ地点に
-- 何度入っても、毎回新しい領域になる
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)

fill : Int -> Region h -> <Heap h, Panic> Int
fill n rg =
  let r = ref rg 0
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
  for 1 4 (fn i -> println (show (let New own = Arena.new () in finish own (fn rg -> fill i rg))))
