import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

both : Ref x a -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
both _ f = f ()

constant : Int -> (Unit -> <Heap h, Panic> Int)
constant n = fn () -> n

top : Ref h Int -> <Heap h, Panic> Int
top r = both r (constant 3)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn g -> top (ref g 5))))
