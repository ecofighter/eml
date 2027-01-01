import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set)

effect Act x where
  act : (Unit -> <Heap x> Int) -> Int

main : Unit -> <IO, Panic> Unit
main () = println (show (handle act (fn () -> 1) with | fn act f -> 2))
