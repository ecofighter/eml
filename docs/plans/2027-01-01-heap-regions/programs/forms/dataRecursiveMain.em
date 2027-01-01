import std.Heap (Ref, Heap, run_heap, new, get, set)

data Chain h = | Chain (Option (Int -> <Heap h> Chain h)) Int

step : Chain h -> <Heap h> Int
step c = match c with
  | Chain (Some k) _ -> last (k 1)
  | Chain None n -> n

last : Chain h -> Int
last (Chain _ n) = n

top : Ref h Int -> <Heap h, Panic> Int
top r = step (Chain (Some (fn n -> Chain None (get r))) 0)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () -> top (new 5))))
