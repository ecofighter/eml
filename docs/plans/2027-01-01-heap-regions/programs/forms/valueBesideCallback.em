import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

each : (Ref h Int -> <Heap h, Panic> Int) -> List (Ref h Int) -> <Heap h, Panic> Int
each f cs = match cs with
  | [] -> 0
  | c :: t -> f c + each f t

top : Ref h Int -> <Heap h, Panic> Int
top r =
  let x : List (Ref h Int) = []
  each (fn c -> get c + get r) x

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn g -> top (ref g 5))))
