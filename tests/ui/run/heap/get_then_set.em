-- 読んだ値はセルと別に持つ。読んだ後の`set`は前に読んだ値を変えず、`set r (get r)`と`swap r (get r)`は同じ値を置き直す。
-- セルは自分自身を指す値を持てる
import std.Arena (Ref, NewArena (..), finish, ref, get, set, swap)

data Link h = | Link (Option (Ref h (Link h)))

main : Unit -> <IO, Panic> Unit
main () =
  let New own = Arena.new ()
  let out = finish own (fn rg ->
    let r = ref rg "first"
    let a = get r
    set r "second"
    set r (get r)
    let b = swap r (get r)
    let c = get r
    let cell = ref rg (Link None)
    set cell (Link (Some cell))
    let linked = match get cell with
      | Link (Some inner) -> inner == cell
      | Link None -> False
    a ++ " " ++ b ++ " " ++ c ++ " " ++ show linked)
  println out
