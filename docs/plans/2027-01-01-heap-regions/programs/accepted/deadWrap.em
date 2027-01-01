import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

myGet : Ref h Int -> <Heap h> Int
myGet r = get r

top : Int -> <Panic> Int
top n =
  let none = None
  match none with
    | Some r -> myGet r + n
    | None -> n
main : Unit -> <IO, Panic> Unit
main () = println (show (top 3))
