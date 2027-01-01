import std.Heap (Ref, Heap, run_heap, new, get, set, swap)

effect Steps h where
  touch : Ref h Int -> Unit

stepF : (Unit -> <Heap h, Panic> Int) -> <Steps h, Heap h, Panic> Int
stepF f = f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = handle stepF (fn () -> get r) with
  | fn touch _ -> ()

main : Unit -> <IO, Panic> Unit
main () = println (show (run_heap (fn () -> top (new 5))))
