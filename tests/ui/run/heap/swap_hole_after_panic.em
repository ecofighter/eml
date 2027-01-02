-- `swap r hole`とそれに続く`set`の間で`Panic`が起きると、セルには`hole`が残る。取り出した値は巻き戻しが手放し、
-- 領域の中の`try_panic`が捕まえた後もセルは使える (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Heap, Ref, NewArena (..), finish, ref, get, set, swap)
import std.List

grow : List String -> <Panic> List String
grow xs = if List.length xs >= 2 then panic "full" else "more" :: xs

update : Ref h (List String) -> <Heap h, Panic> Unit
update r =
  let v = swap r []
  set r (grow v)

main : Unit -> <IO, Panic> Unit
main () =
  let New own = Arena.new ()
  let out = finish own (fn rg ->
    let r = ref rg [show 1]
    update r
    let caught = match try_panic (fn () -> update r) with
      | Ok () -> "kept"
      | Err message -> message
    let left = List.length (get r)
    set r ["again"]
    update r
    (caught, left, get r))
  println (show out)
