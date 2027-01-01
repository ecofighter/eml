import std.Heap (Ref, Heap, run_heap, new, get, set)

orElse : Option (Ref x Int) -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
orElse first f = match first with
  | Some r -> get r + f ()
  | None -> f ()

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () ->
    let r = new 5
    orElse None (fn () -> get r))))
