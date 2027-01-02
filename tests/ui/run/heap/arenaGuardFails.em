-- ガードが偽なら、次の腕が同じ箱を開き直す
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), finish, ref, get)

go : Int -> NewArena -> <Panic> Int
go n x = match x with
  | New a when n > 3 -> finish a (fn r -> get (ref r 1))
  | New a -> finish a (fn r -> get (ref r 2))

main : Unit -> <IO, Panic> Unit
main () =
  println (show (go 1 (Arena.new ())))
  println (show (go 5 (Arena.new ())))
