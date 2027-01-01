import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

effect Steps h where
  step : (Unit -> <Heap h, Panic> Int) -> Int

runSteps : Ref h Int -> (Unit -> <Steps h, Heap h, Panic | e> Int) -> <Heap h, Panic | e> Int
runSteps r f = handle f () with
  | fn step g -> g () + get r

top : Ref h Int -> <Heap h, Panic> Int
top r = runSteps r (fn () -> step (fn () -> get r) + step (fn () -> 1))

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn g -> top (ref g 5))))
