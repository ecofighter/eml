import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

walk : List (Ref x Int) -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
walk seen f = match seen with
  | [] -> f ()
  | c :: t -> get c + walk t f

top : Ref h Int -> <Heap h, Panic> Int
top r = 
  let go seen =
    let x : List (Ref h Int) = seen
    walk x (fn () -> get r)
  go []

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn g -> top (ref g 5))))
