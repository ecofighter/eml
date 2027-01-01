import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

walk : List (Ref x Int) -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
walk seen f = match seen with
  | [] -> f ()
  | r :: rest -> get r + walk rest f

top : Ref h Int -> <Heap h, Panic> Int
top r = 
  let seen : List (Ref h Int) = []
  walk seen (fn () -> get r)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra -> top (ref ra 5))))
