import std.Heap (Ref, Heap, run_heap, new, get, set, swap)

effect Ask a where
  ask : Unit -> a

serve : (Unit -> <Ask (Option (Ref x Int)), Heap x, Panic> Int) -> <Heap x, Panic> Int
serve f = handle f () with
  | fn ask () -> None

top : Ref h Int -> <Heap h, Panic> Int
top r = serve (fn () -> get r)

main : Unit -> <IO, Panic> Unit
main () = println (show (run_heap (fn () -> top (new 5))))
