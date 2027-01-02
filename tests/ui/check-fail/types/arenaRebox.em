-- E2002: 箱に入れ直して開くと、古いセルは新しい持ち主で読めない
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, finish, ref, get)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let (p, a) = within a (fn r -> ref r 1)
  let New b = New a
  println (show (finish b (fn _ -> get p)))
