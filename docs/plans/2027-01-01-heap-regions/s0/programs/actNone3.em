import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set)

effect Act x where
  act : (Unit -> <Heap x> Int) -> Int

go : Unit -> <Panic> Int
go () =
  handle act (fn () -> 1) with
    | fn act f -> f ()

main : Unit -> <IO, Panic> Unit
main () = println (show (go ()))
