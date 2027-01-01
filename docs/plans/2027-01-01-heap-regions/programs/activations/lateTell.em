import std.Arena as Arena
import std.Arena (NewArena (..), Arena, Region, Ref, Heap, finish, within, ref, get, set, swap, close)

effect Tell a where
  tell : a -> Unit

main : Unit -> <IO, Panic> Unit
main () =
  var slot = None
  let keep = fn f -> handle f () with
    | fn tell x -> slot <- Some x
  let New a = Arena.new ()
  let n = finish a (fn g ->
    let r = ref g 7
    keep (fn () -> tell r)
    get r)
  println (show (match slot with | Some r2 -> get r2 + n | None -> n))
