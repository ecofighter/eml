import std.Heap (Ref, Heap, run_heap, new, get, set)

effect Ask a where
  ask : Unit -> a

asked : (Unit -> <Heap x> Int) -> <Ask (Ref x Int), Heap x> Int
asked f = f ()

inner : Ref h Int -> <Ask (Ref h Int), Heap h> Int
inner r = asked (fn () -> get r)

top : Ref h Int -> <Heap h, Panic> Int
top r = 
  handle inner r with
    | fn ask () -> r

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () -> top (new 5))))
