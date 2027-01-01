import std.Heap (Ref, Heap, run_heap, new, get, set)

runAndKeep : (Unit -> <Heap x | e> Int) -> <Heap x | e> (Unit -> <e> Int)
runAndKeep f =
  let n = f ()
  fn () -> n

pureCall : (Unit -> Int) -> Int
pureCall g = g ()

top : Ref h Int -> <Heap h, Panic> Int
top r = 
  let k = runAndKeep (fn () -> get r)
  pureCall (fn () -> k ())

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () -> top (new 5))))
