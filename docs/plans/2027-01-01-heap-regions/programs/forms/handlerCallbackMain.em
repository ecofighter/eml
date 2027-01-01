import std.Heap (Ref, Heap, run_heap, new, get, set)

skip : (Unit -> <e> a) -> <Heap h | e> a
skip f = f ()

readBoth : Ref h Int -> Ref k Int -> Unit -> <Heap h, Heap k, Panic> Int
readBoth r s () = get r + skip (fn () -> get s)

effect Ask where
  ask : Unit -> Int

withAsk : (Unit -> <Ask, Heap x, Heap y, Panic> Int) -> <Heap x, Heap y, Panic> Int
withAsk f = handle f () with
  | fn ask () -> 1

asks : Ref h Int -> Ref k Int -> Unit -> <Ask, Heap h, Heap k, Panic> Int
asks r s () = ask () + readBoth r s ()

top : Ref h Int -> Ref k Int -> <Heap h, Heap k, Panic> Int
top r s = withAsk (asks r s)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () ->
    let s = new 20
    run_heap (fn () -> top (new 5) s))))
