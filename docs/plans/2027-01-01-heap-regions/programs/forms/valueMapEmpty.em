import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)
import std.Map
sumAll : Map.Map String (Ref x Int) -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
sumAll m f = Map.fold (fn acc _ c -> acc + get c) (f ()) m

top : Ref h Int -> <Heap h, Panic> Int
top r =
  let x : Map.Map String (Ref h Int) = Map.empty
  sumAll x (fn () -> get r)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn g -> top (ref g 5))))
