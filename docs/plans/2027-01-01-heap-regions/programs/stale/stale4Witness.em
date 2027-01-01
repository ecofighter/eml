import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

data Box = forall h. Box (Arena h) (Ref h Int)

open_ : Ref x Int -> (Unit -> <Heap x | e> Int) -> <e> (Unit -> <e> Int)
open_ _ f = fn () -> 3

steal : Box -> Box -> <Panic> Int
steal (Box a r) (Box b s) =
  let f = fn () -> get r
  let g = open_ r f
  let n = finish b (fn _ -> get s)
  let m = g ()
  Arena.close a
  n + m

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  let (r, a) = within a (fn t -> ref t 1)
  let (s, b) = within b (fn t -> ref t 2)
  println (show (steal (Box a r) (Box b s)))
