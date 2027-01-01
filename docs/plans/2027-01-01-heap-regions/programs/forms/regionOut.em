import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

runAndKeep : Ref x a -> (Unit -> <Heap x | e> Int) -> <Heap x | e> (Unit -> <e> Int)
runAndKeep _ f =
  let n = f ()
  fn () -> n

pureCall : (Unit -> Int) -> Int
pureCall g = g ()

top : Ref h Int -> <Heap h, Panic> Int
top r = 
  let k = runAndKeep r (fn () -> get r)
  pureCall (fn () -> k ())

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra -> top (ref ra 5))))
