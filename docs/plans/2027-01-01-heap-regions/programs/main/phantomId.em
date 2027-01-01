import std.Heap (Ref, Heap, run_heap, new, get, set)

data Id h = | Id Int

f : Ref h Int -> Id h -> <Heap h, Panic> Int
f r (Id n) = get r + n

main : Unit -> <IO, Panic> Unit
main () = println (show (run_heap (fn () -> f (new 2) (Id 3))))
