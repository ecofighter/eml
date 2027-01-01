import std.Arena as Arena
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

top : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
top r s =
  let go = fn (f : Unit -> <Heap h> Int) -> f ()
  go (fn () -> get r)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ga -> finish b (fn gb ->
    let p = ref ga 1
    let q = ref gb 2
    top p q))))
