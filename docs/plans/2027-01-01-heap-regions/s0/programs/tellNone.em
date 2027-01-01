import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set)

effect Tell a where
  tell : Option a -> Int

go : Unit -> <Panic> Int
go () =
  handle tell None with
    | fn tell x -> 3

main : Unit -> <IO, Panic> Unit
main () = println (show (go ()))
