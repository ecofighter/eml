import std.Heap (Ref, Heap, run_heap, new, get, set)

effect Steps h where
  step : (Unit -> <Heap h, Panic> Int) -> Int

top : Ref h Int -> <Heap h, Panic> Int
top r = handle step (fn () -> get r) with
  | fn step g -> g () + 1

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () -> top (new 5))))
