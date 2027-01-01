import std.Heap (Ref, Heap, run_heap, new, get, set)

both : (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
both f = f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = both (fn () -> get r)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () -> top (new 5))))
