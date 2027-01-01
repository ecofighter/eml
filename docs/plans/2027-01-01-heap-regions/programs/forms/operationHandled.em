import std.Arena (NewArena (..), Region, Ref, Heap, finish, ref, get, set)

effect Steps h where
  step : (Unit -> <Heap h, Panic> Int) -> Int

top : Ref h Int -> <Heap h, Panic> Int
top r = 
  let around : Unit -> <Steps h> Int = fn () -> step (fn () -> get r)
  handle around () with
    | fn step g -> g () + 1

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn ra -> top (ref ra 5))))
