-- E2002: 別の領域の持ち主では、セルを読めない
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, close, ref, get)

go : Arena h -> Arena g -> <Panic> Int
go a b =
  let (p, a) = within a (fn r -> ref r 40)
  let (x, b) = within b (fn _ -> get p)
  close a
  close b
  x

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (go a b))
