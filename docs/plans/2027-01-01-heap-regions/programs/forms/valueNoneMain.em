import std.Heap (Ref, Heap, run_heap, new, get, set)

orElse : Option (Ref x Int) -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
orElse first f = match first with
  | Some r -> get r + f ()
  | None -> f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = orElse None (fn () -> get r)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () -> top (new 5))))
