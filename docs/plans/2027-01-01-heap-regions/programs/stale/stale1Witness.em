import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap)

data Slot <e> = Slot (Option (Unit -> <Panic | e> Int))

keep : Ref x Int -> (Unit -> <Heap x, Panic | e> Int) -> <Heap x, Panic | e> (Unit -> <Panic | e> Int)
keep _ f =
  let n = f ()
  fn () -> n

peek : Ref x Int -> (Unit -> <Heap x | e> Int) -> (Unit -> <e> Int)
peek _ f = fn () -> 1

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let (g, a) = within a (fn ra -> let r = ref ra 5 in peek r (fn () -> get r))
  Arena.close a
  println (show (g ()))
