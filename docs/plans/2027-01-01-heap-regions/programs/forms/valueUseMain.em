import std.Heap (Ref, Heap, run_heap, new, get, set, swap)

after : Option (Ref x Int) -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
after o f = match o with
  | None -> f ()
  | Some c -> get c + f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = 
  use after None
  get r

main : Unit -> <IO, Panic> Unit
main () = println (show (run_heap (fn () -> top (new 5))))
