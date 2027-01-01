import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

data Slot <e> = Slot (Option (Unit -> <Panic | e> Int))

keep : (Unit -> <Panic | e> Int) -> <Panic | e> (Unit -> <Panic | e> Int)
keep f =
  let n = f ()
  fn () -> n

peek : (Unit -> <e> Int) -> (Unit -> <e> Int)
peek f = fn () -> 1

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let (g, a) = within a (fn ra -> let r = ref ra 5 in peek (fn () -> get r))
  Arena.close a
  println (show (g ()))
