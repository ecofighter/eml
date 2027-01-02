-- E2002: `par`の子は、親の持つ領域のセルに触れない
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, finish, ref, get)
import std.Par (par)

go : Arena h -> <Panic> Int
go a =
  let (p, a) = within a (fn r -> ref r 1)
  finish a (fn _ ->
    let (x, y) = par (fn () -> get p) (fn () -> get p)
    x + y)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (go a))
