-- E3002: 閉じた領域は使えない
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, close, ref, get)

go : Arena h -> <Panic> Int
go a =
  let (p, a) = within a (fn r -> ref r 40)
  close a
  let (x, a) = within a (fn _ -> get p)
  close a
  x

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (go a))
