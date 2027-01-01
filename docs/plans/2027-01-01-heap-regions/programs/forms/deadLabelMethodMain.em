import std.Heap (Ref, Heap, run_heap, new, get, set, swap)

class Cost t where
  cost : t -> <Heap h, Panic> Int

instance Cost Int where
  cost n = n + 1

top : Ref h Int -> <Heap h, Panic> Int
top r = cost (get r)

main : Unit -> <IO, Panic> Unit
main () = println (show (run_heap (fn () -> top (new 5))))
