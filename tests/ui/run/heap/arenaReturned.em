-- 領域を隠す`data`に木と持ち主を入れて返し、呼び出し元がいくつもの`within`で使う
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
  let Parsed a t = parse 3
  let (n, a) = within a (fn _ -> sum t)
  let ((), a) = within a (fn _ -> inc t)
  println (show n)
  let (m, a) = within a (fn _ ->
    let n = sum t
    inc t
    n)
  println (show m)
  println (show (finish a (fn _ -> sum t)))
  let Parsed a t = parse 3
  let Parsed b u = parse 3
  println (show (finish a (fn _ -> finish b (fn _ -> sum t + sum u))))
