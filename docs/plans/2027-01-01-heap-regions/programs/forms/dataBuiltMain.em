import std.Heap (Ref, Heap, run_heap, new, get, set)

skip : (Unit -> <e> a) -> <Heap h | e> a
skip f = f ()

readBoth : Ref h Int -> Ref k Int -> Unit -> <Heap h, Heap k, Panic> Int
readBoth r s () = get r + skip (fn () -> get s)

data Job h k = | Job (Unit -> <Heap h, Heap k, Panic> Int)

fire : Job h k -> <Heap h, Heap k, Panic> Int
fire (Job f) = f ()

top : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
top r s = fire (Job (readBoth r s))

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () ->
    let s = new 20
    run_heap (fn () -> top (new 5) s))))
