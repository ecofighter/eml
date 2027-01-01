import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

effect Act x where
  act : (Unit -> <Heap x, Panic> Int) -> Int

withAct : Ref x Int -> (Unit -> <Act x, Heap x, Panic> Int) -> <Heap x, Panic> Int
withAct r f = handle f () with
  | fn act g -> g () + get r

top : Ref h Int -> <Heap h, Panic> Int
top r = withAct r (fn () -> act (fn () -> get r) + 1)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra -> top (ref ra 5))))
