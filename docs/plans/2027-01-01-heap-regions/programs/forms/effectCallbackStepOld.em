import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

effect Steps h where
  step : (Unit -> <Heap h, Panic> Int) -> Int

runSteps : (Unit -> <Steps h, Heap h, Panic> Int) -> <Heap h, Panic> Int
runSteps f = handle f () with
  | fn step g -> g () + 1

top : Ref h Int -> <Heap h, Panic> Int
top r = runSteps (fn () -> step (fn () -> get r))

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn g -> top (ref g 5))))
