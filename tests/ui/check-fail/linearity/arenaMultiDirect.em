-- E3006: `multi`の操作を`finish`の本体が直接起こす。再開のたびに同じ領域を閉じることになる (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (NewArena (..), finish, ref, get, set)

effect Choose where
  multi choose : Unit -> Bool

user : Unit -> <Choose, Panic> Int
user () =
  let New a = Arena.new ()
  finish a (fn t ->
    let r = ref t 1
    let b = choose ()
    set r (get r + (if b then 10 else 100))
    get r)

main : Unit -> <IO, Panic> Unit
main () =
  let n = handle user () with
    | ctl choose () k -> k True + k False
    | return v -> v
  println (show n)
