-- E2002: panicを捕まえた後には持ち主がない
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, finish, ref, get)

go : Arena h -> <Panic> Int
go a =
  let (p, a) = within a (fn r -> ref r 1)
  match try_panic (fn () -> finish a (fn _ -> get p + panic "x")) with
    | Ok v -> v
    | Err _ -> get p

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (go a))
