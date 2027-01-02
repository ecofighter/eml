-- 補助の関数が持ち主を受け取って返し、木を領域に作る
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, Heap, Ref, Region, NewArena (..), within, close, ref, get)

data Tree h =
  | Leaf
  | Node (Ref h Int) (Tree h) (Tree h)
build : Region h -> Int -> <Heap h, Panic> Tree h
build r n = if n == 0 then Leaf else Node (ref r n) (build r (n - 1)) (build r (n - 1))
sum : Tree h -> <Heap h, Panic> Int
sum t = match t with
  | Leaf -> 0
  | Node c l r -> get c + sum l + sum r
parse : Arena h -> Int -> <Panic> (Tree h, Arena h)
parse a n = within a (fn r -> build r n)
go : Arena h -> <Panic> Int
go a =
  let (t, a) = parse a 3
  let (n, a) = within a (fn _ -> sum t)
  close a
  n

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (go a))
