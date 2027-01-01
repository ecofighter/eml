import std.Heap (Ref, Heap, run_heap, new, get, set)

data Conf h = | Conf { trace : Option (Ref h Int), onDone : Unit -> <Heap h, Panic> Int }

finishUp : Conf h -> <Heap h, Panic> Int
finishUp c = match c.trace with
  | Some t -> get t + (c.onDone) ()
  | None -> (c.onDone) ()

top : Ref h Int -> <Heap h, Panic> Int
top r = finishUp (Conf { trace = None, onDone = fn () -> get r })

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () -> top (new 5))))
