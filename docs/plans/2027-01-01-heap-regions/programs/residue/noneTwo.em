import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

two : Option (Ref x Int) -> Option (Ref y Int) -> (Unit -> <Heap x, Heap y, Panic> Int) -> <Heap x, Heap y, Panic> Int
two _ _ f = f ()

top : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
top r s = two None None (fn () -> get r + get s)
main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ga -> finish b (fn gb ->
    let p = ref ga 1
    let q = ref gb 2
    top p q))))
