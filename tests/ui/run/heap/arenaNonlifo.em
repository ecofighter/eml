-- 2つの領域の寿命は入れ子でなくてよい
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, close, ref, get)

go : Arena h -> Arena g -> <Panic> Int
go a b =
  let (p, a) = within a (fn r -> ref r 40)
  let (q, b) = within b (fn r -> ref r 2)
  let (x, a) = within a (fn _ -> get p)
  close a
  let (y, b) = within b (fn _ -> get q)
  close b
  x + y

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (go a b))
