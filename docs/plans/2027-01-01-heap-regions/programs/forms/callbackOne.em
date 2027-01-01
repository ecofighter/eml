import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

both : (Unit -> <e> Int) -> <e> Int
both f = f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = both (fn () -> get r)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra -> top (ref ra 5))))
