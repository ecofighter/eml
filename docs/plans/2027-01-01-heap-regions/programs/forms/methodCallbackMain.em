import std.Heap (Ref, Heap, run_heap, new, get, set)

class Run t where
  run : t -> (Unit -> <Heap x> Int) -> <Heap x> Int

instance Run Int where
  run _ f = f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = run 1 (fn () -> get r)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () -> top (new 5))))
