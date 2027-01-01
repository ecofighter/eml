import std.Arena (NewArena (..), Arena, Region, Ref, Heap, within, finish, close, ref, get, set)

data Slot <e> = Slot (Option (Unit -> <Panic | e> Int))

put : (Unit -> <Panic | e> Int) -> Slot <e>
put f = Slot (Some f)

runSlot : Slot <e> -> <Panic | e> Int
runSlot (Slot o) = match o with
  | Some f -> f ()
  | None -> 0

main : Unit -> <IO, Panic> Unit
main () =
  let go prev n =
    let New a = Arena.new ()
    let (old, next) = finish a (fn rg ->
      let r = ref rg (n * 1111)
      let old = runSlot prev
      (old, put (fn () -> get r)))
    if n == 0 then old else go next (n - 1) + old
  println (show (go (Slot None) 3))
