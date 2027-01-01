import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

class Run t where
  run : t -> (Unit -> <Heap x> Int) -> <Heap x> Int

instance Run Int where
  run _ f = f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = run 1 (fn () -> get r)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra -> top (ref ra 5))))
