import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

both : Ref x a -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
both _ f = f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = if get r > 9 then (let x : Ref h Int = panic "x" in both x (fn () -> get r)) else 1

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn g -> top (ref g 5))))
