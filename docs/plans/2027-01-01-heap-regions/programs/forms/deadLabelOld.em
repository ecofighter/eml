import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

size : Int -> <Heap h, Panic> Int
size n = n + 1

top : Ref h Int -> <Heap h, Panic> Int
top r = size (get r)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra -> top (ref ra 5))))
