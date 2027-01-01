import std.Heap (Ref, Heap, run_heap, new, get, set, swap)

each : (Ref h Int -> <Heap h, Panic> Int) -> List (Ref h Int) -> <Heap h, Panic> Int
each f cs = match cs with
  | [] -> 0
  | c :: t -> f c + each f t

top : Ref h Int -> <Heap h, Panic> Int
top r = each (fn c -> get c + get r) []

main : Unit -> <IO, Panic> Unit
main () = println (show (run_heap (fn () -> top (new 5))))
