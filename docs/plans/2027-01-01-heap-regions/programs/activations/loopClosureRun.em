import std.Arena as Arena
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap, close)

top : Unit -> <Panic> Int
top () =
  let go n prev =
    let New a = Arena.new ()
    let k = finish a (fn g ->
      let r = ref g n
      fn () -> get r)
    let New b = Arena.new ()
    let old = finish b (fn g2 -> prev ())
    if n == 0 then old else go (n - 1) k
  go 3 (fn () -> 0)

main : Unit -> <IO, Panic> Unit
main () = println (show (top ()))
