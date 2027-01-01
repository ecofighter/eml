import std.Heap (Ref, Heap, run_heap, new, get, set, swap)

effect Steps h where
  step : (Unit -> <Heap h, Panic> Int) -> Int

runSteps : Ref h Int -> (Unit -> <Steps h, Heap h, Panic | e> Int) -> <Heap h, Panic | e> Int
runSteps r f = handle f () with
  | fn step g -> g () + get r

top : Ref h Int -> <Heap h, Panic> Int
top r = runSteps r (fn () -> step (fn () -> get r) + step (fn () -> 1))

main : Unit -> <IO, Panic> Unit
main () = println (show (run_heap (fn () -> top (new 5))))
