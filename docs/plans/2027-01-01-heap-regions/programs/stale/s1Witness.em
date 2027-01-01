import std.Arena (NewArena (..), Arena, Region, Ref, Heap, within, finish, close, ref, get, set)

data Slot h = Slot (Option (Ref h Int)) (Option (Unit -> <Heap h, Panic> Int))

put : Ref h Int -> (Unit -> <Heap h, Panic> Int) -> Slot h
put r f = Slot (Some r) (Some f)

runSlot : Slot h -> <Heap h, Panic> Int
runSlot (Slot _ o) = match o with
  | Some f -> f ()
  | None -> 0

main : Unit -> <IO, Panic> Unit
main () =
  let go prev n =
    let New a = Arena.new ()
    let (old, next) = finish a (fn rg ->
      let r = ref rg (n * 1111)
      let old = runSlot prev
      (old, put r (fn () -> get r)))
    if n == 0 then old else go next (n - 1) + old
  println (show (go (Slot None None) 3))
