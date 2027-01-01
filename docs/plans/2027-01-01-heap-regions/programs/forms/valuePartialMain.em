import std.Heap (Ref, Heap, run_heap, new, get, set, swap)

after : Option (Ref x Int) -> Int -> (Unit -> <Heap x, Panic> Int) -> <Heap x, Panic> Int
after first n f = match first with
  | Some c -> get c + n + f ()
  | None -> n + f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = 
  let go = after None 3
  go (fn () -> get r)

main : Unit -> <IO, Panic> Unit
main () = println (show (run_heap (fn () -> top (new 5))))
