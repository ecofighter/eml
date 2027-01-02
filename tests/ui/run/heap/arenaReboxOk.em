-- 生きている領域を箱に入れ直して開くと、箱の中のセルは新しい名前で使える
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, Heap, Ref, Region, NewArena (..), within, finish, ref, get, set)

data Tree h = Leaf | Node (Ref h Int) (Tree h) (Tree h)
data Parsed = forall h. Parsed (Arena h) (Tree h)

build : Region h -> Int -> <Heap h, Panic> Tree h
build r n = if n == 0 then Leaf else Node (ref r n) (build r (n - 1)) (build r (n - 1))

sum : Tree h -> <Heap h, Panic> Int
sum t = match t with
  | Leaf -> 0
  | Node c l r -> get c + sum l + sum r

inc : Tree h -> <Heap h, Panic> Unit
inc t = match t with
  | Leaf -> ()
  | Node c l r ->
    set c (get c + 1)
    inc l
    inc r

parse : Int -> <Panic> Parsed
parse n =
  let New a = Arena.new ()
  let (t, a) = within a (fn r -> build r n)
  Parsed a t

main : Unit -> <IO, Panic> Unit
main () =
  let Parsed a t = parse 2
  let Parsed b u = Parsed a t
  println (show (finish b (fn _ -> sum u) + 1))
