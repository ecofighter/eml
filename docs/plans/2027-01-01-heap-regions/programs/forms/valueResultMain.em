import std.Heap (Ref, Heap, run_heap, new, get, set)

data Held h = | Held (Option (Ref h Int)) (Unit -> <Heap h, Panic> Int)

lift : (Unit -> <Heap x, Panic> Int) -> Held x
lift f = Held None f

force : Held x -> <Heap x, Panic> Int
force (Held seen f) = match seen with
  | Some r -> get r + f ()
  | None -> f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = force (lift (fn () -> get r))

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () -> top (new 5))))
