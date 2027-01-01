import std.Arena as Arena
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap, close)

effect Ask a where
  ask : Unit -> a

main : Unit -> <IO, Panic> Unit
main () =
  var slot = None
  let New a = Arena.new ()
  let n = finish a (fn g ->
    let r = ref g 7
    handle (fn () ->
      slot <- ask ()
      get r) () with
      | fn ask () -> Some r)
  println (show (match slot with | Some r2 -> get r2 + n | None -> n))
