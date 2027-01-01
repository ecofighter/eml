import std.Heap (Ref, Heap, run_heap, new, get, set, swap)

effect Ping h where
  ping : Unit -> Int

serve : Ref h Int -> (Unit -> <Ping h, Heap h, Panic> Int) -> <Heap h, Panic> Int
serve r f = handle f () with
  | fn ping () -> get r

top : Ref h Int -> <Heap h, Panic> Int
top r = serve r (fn () -> ping () + get r)

main : Unit -> <IO, Panic> Unit
main () = println (show (run_heap (fn () -> top (new 5))))
