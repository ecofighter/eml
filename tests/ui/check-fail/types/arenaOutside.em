-- E2002: 持ち主を渡した`within`の外では、セルを読めない
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, close, ref, get)

go : Arena h -> <Panic> Int
go a =
  let (p, a) = within a (fn r -> ref r 40)
  let x = get p
  close a
  x

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (go a))
