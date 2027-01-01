import std.Heap (Ref, Heap, run_heap, new, get, set)

viaUse : Unit -> <Panic> Int
viaUse () =
  use run_heap
  let r = new 2
  get r

main : Unit -> <IO, Panic> Unit
main () = println (show (run_heap (fn () -> get (new 1)), viaUse ()))
