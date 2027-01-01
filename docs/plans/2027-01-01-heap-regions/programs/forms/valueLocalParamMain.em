import std.Heap (Ref, Heap, run_heap, new, get, set, swap)

walk : List (Ref x Int) -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
walk seen f = match seen with
  | [] -> f ()
  | c :: t -> get c + walk t f

top : Ref h Int -> <Heap h, Panic> Int
top r = 
  let go seen = walk seen (fn () -> get r)
  go []

main : Unit -> <IO, Panic> Unit
main () = println (show (run_heap (fn () -> top (new 5))))
