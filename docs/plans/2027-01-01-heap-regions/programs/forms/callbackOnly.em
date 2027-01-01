import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

both : Ref x a -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
both _ f = f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = both r (fn () -> get r)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra -> top (ref ra 5))))
