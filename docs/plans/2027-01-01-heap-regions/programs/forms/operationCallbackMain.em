import std.Heap (Ref, Heap, run_heap, new, get, set)

effect Act where
  act : (Unit -> <Heap x, Panic> Int) -> Int

withAct : Ref x Int -> (Unit -> <Act, Heap x, Panic> Int) -> <Heap x, Panic> Int
withAct r f = handle f () with
  | fn act _ -> get r

top : Ref h Int -> <Heap h, Panic> Int
top r = withAct r (fn () -> act (fn () -> get r) + 1)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () -> top (new 5))))
