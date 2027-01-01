import std.Arena as Arena
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap, close)

go : Int -> (Unit -> <Panic | e> Int) -> <Panic | e> Int
go n prev =
  let New a = Arena.new ()
  let k = finish a (fn g ->
    let r = ref g n
    let old = prev ()
    fn () -> get r + old)
  if n == 0 then 0 else go (n - 1) k

main : Unit -> <IO, Panic> Unit
main () = println (show (go 3 (fn () -> 0)))
