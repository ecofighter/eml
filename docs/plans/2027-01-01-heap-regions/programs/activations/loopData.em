import std.Arena as Arena
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap, close)

data Job <e> = Job (Unit -> <e> Int)

top : Unit -> <Panic> Int
top () =
  let go n prev =
    let New a = Arena.new ()
    let k = finish a (fn g ->
      let r = ref g n
      let old = match prev with | Job f -> f ()
      Job (fn () -> get r + old))
    if n == 0 then 0 else go (n - 1) k
  go 3 (Job (fn () -> 0))

main : Unit -> <IO, Panic> Unit
main () = println (show (top ()))
