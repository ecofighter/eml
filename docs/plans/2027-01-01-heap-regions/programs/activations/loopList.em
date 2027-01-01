import std.Arena as Arena
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap, close)

top : Unit -> <Panic> Int
top () =
  let go n acc =
    let New a = Arena.new ()
    let k = finish a (fn g ->
      let r = ref g n
      let old = match acc with
        | f :: _ -> f ()
        | [] -> 0
      fn () -> get r + old)
    if n == 0 then 0 else go (n - 1) (k :: acc)
  go 3 []

main : Unit -> <IO, Panic> Unit
main () = println (show (top ()))
