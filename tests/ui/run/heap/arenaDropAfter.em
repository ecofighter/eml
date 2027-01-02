-- `within`の後の持ち主と、持ち主の入った箱を`drop`する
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
  let New a = Arena.new ()
  let (x, a) = within a (fn r -> get (ref r 1))
  drop a
  println (show x)
  let New a = Arena.new ()
  let (t, a) = within a (fn r -> build r 2)
  let (y, a) = within a (fn _ -> sum t)
  let p = Parsed a t
  drop p
  println (show y)
  println (show (let Parsed a t = parse 2 in finish a (fn _ -> let _ = inc t in 0) + 6))
