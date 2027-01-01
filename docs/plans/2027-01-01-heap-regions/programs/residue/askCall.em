import std.Arena as Arena
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

effect Ask a where
  ask : Unit -> a

one : Option (Ref x Int) -> (Unit -> <Ask (Ref x Int), Heap x> Int) -> <Ask (Ref x Int), Heap x> Int
one _ f = f ()

inner : Ref h Int -> <Ask (Ref h Int), Heap h> Int
inner r = one None (fn () -> get r)

top : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
top r s = handle inner r with
  | fn ask () -> r

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (finish a (fn ga -> finish b (fn gb ->
    let p = ref ga 1
    let q = ref gb 2
    top p q))))
