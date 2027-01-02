-- `finish`の本体がpanicすると、領域は巻き戻しで手放される
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, finish, ref, get)

go : Arena h -> <Panic> Int
go a =
  let (p, a) = within a (fn r -> ref r 1)
  match try_panic (fn () -> finish a (fn _ -> get p + panic "x")) with
    | Ok v -> v
    | Err _ -> 0

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (go a))
