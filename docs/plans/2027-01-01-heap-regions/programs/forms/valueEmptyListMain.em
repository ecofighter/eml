import std.Heap (Ref, Heap, run_heap, new, get, set)

walk : List (Ref x Int) -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
walk seen f = match seen with
  | [] -> f ()
  | r :: rest -> get r + walk rest f

top : Ref h Int -> <Heap h, Panic> Int
top r = walk [] (fn () -> get r)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () -> top (new 5))))
