import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

class Cost t where
  cost : t -> <Heap h, Panic> Int

instance Cost Int where
  cost n = n + 1

top : Ref h Int -> <Heap h, Panic> Int
top r = cost (get r)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn g -> top (ref g 5))))
