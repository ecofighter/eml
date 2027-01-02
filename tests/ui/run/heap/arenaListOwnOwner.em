-- 箱のリストを再帰で開く。どの回も自分の領域を持つ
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

go : List Parsed -> <Panic> Int
go bs = match bs with
  | [] -> 0
  | Parsed a t :: rest ->
    let (x, a) = within a (fn _ -> sum t)
    let y = go rest
    x + y + finish a (fn _ -> sum t) - x

deep : Int -> <Panic> Int
deep n = if n == 0 then 0 else
  let Parsed a t = parse 1
  let m = deep (n - 1)
  m + finish a (fn _ -> sum t)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (go [parse 1, parse 3, parse 1, parse 1, parse 1]))
  println (show (deep 4))
