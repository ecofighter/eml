import std.Heap (Ref, Heap, run_heap, new, get, set)

skip : (Unit -> <e> a) -> <Heap h | e> a
skip f = f ()

readBoth : Ref h Int -> Ref k Int -> Unit -> <Heap h, Heap k, Panic> Int
readBoth r s () = get r + skip (fn () -> get s)

repeat : Int -> (Unit -> <Heap x, Heap y, Panic> Int) -> <Heap x, Heap y, Panic> Int
repeat n f = if n == 0 then 0 else f () + repeat (n - 1) f

top : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
top r s = repeat 3 (readBoth r s)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () ->
    let s = new 20
    run_heap (fn () -> top (new 5) s))))
