import std.Arena as Arena
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap, close)

top : Unit -> <Panic> Int
top () =
  var slot = None
  let go n =
    let New a = Arena.new ()
    let old = finish a (fn g ->
      let seen = match slot with
        | Some r -> get r
        | None -> 0
      slot <- Some (ref g n)
      seen)
    if n == 0 then old else go (n - 1)
  go 3

main : Unit -> <IO, Panic> Unit
main () = println (show (top ()))
