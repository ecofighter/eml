import std.Heap (Ref, Heap, run_heap, new, get, set)

size : Int -> <Heap h, Panic> Int
size n = n + 1

top : Ref h Int -> <Heap h, Panic> Int
top r = size (get r)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () -> top (new 5))))
