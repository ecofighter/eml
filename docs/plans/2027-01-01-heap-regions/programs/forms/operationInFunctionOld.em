import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

effect Steps h where
  touch : Ref h Int -> Unit

stepF : (Unit -> <Heap h, Panic> Int) -> <Steps h, Heap h, Panic> Int
stepF f = f ()

top : Ref h Int -> <Heap h, Panic> Int
top r = handle stepF (fn () -> get r) with
  | fn touch _ -> ()

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (finish a (fn g -> top (ref g 5))))
