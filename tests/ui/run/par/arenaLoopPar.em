-- 領域を持ち回るループが、周ごとに`par`へ分ける。子はそれぞれ自分の領域でループを回り、持ち主を返すので、次の周は別の
-- workerから戻った領域のセルを読み書きする (docs/spec/object-model.mdの「領域とchunk」、docs/spec/native.mdの「`par`」)
import std.Par
import std.Arena (Arena, Heap, Ref, NewArena (..), finish, ref, get, set)

data Cell = forall h. Cell (Arena h) (Ref h Int)

make : Int -> Cell
make n =
  let New a = Arena.new ()
  let (r, a) = Arena.within a (fn rg -> ref rg n)
  Cell a r

add : Ref h Int -> Int -> <Heap h, Panic> Unit
add r n =
  if n == 0 then ()
  else
    set r (get r + 1)
    add r (n - 1)

work : Cell -> Int -> <Panic> Cell
work (Cell a r) n =
  let ((), a) = Arena.within a (fn _ -> add r n)
  Cell a r

read : Cell -> Int
read (Cell a r) = finish a (fn _ -> get r)

rounds : Cell -> Cell -> Int -> <Panic> (Int, Int)
rounds a b n =
  if n == 0 then (read a, read b)
  else
    let (a, b) = Par.par (fn () -> work a 5000) (fn () -> work b 7000)
    rounds b a (n - 1)

main : Unit -> <IO, Panic> Unit
main () = println (show (rounds (make 1) (make 2) 9))
