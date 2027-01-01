import std.Heap (Ref, Heap, run_heap, new, get, set, swap)
import std.Map
sumAll : Map.Map String (Ref x Int) -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
sumAll m f = Map.fold (fn acc _ c -> acc + get c) (f ()) m

top : Ref h Int -> <Heap h, Panic> Int
top r = sumAll Map.empty (fn () -> get r)

main : Unit -> <IO, Panic> Unit
main () = println (show (run_heap (fn () -> top (new 5))))
