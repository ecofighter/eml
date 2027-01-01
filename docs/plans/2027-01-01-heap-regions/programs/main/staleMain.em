-- the argument of the inner run_heap is computed once, makes a cell of the OUTER region, then flips
import std.Heap (Heap, Ref, run_heap, new, get, set)
import std.List (append)

effect Flip where
  multi flip : Unit -> Bool

body : (Unit -> <e> List (Ref h Int)) -> (List (Ref h Int) -> <e> Unit) -> Unit -> <Heap h | e> Int
body rd wr () =
  match rd () with
    | [] ->
      let r = new 1111
      let _ = wr [r]
      get r
    | r :: _ ->
      let other = new 9999
      let _ = set other 9999
      get r

mk : Unit -> <Flip, Heap g> (Unit -> <Heap h, Heap g> Int)
mk () =
  let c = new []
  let _ = flip ()
  body (fn () -> get c) (fn v -> set c v)

inner : Unit -> <Flip, Heap g> Int
inner () = run_heap (mk ())

outer : Unit -> <Heap g> List Int
outer () =
  handle inner () with
    | ctl flip () k -> append (k True) (k False)
    | return x -> [x]

main : Unit -> <IO, Panic> Unit
main () = println (show (run_heap outer))
