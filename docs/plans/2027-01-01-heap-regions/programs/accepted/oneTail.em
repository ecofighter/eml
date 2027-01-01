import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

one : Option (Ref x Int) -> (Unit -> <Heap x | e> Int) -> <Heap x | e> Int
one _ f = f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = one None (fn () -> get r + 0)
main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ga -> top (ref ga 1))))
