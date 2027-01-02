-- E3006: 部分適用した`finish a`が持ち主を捕まえても、`multi`の操作を越えられない (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (NewArena (..), finish, ref, get, set)

effect Choose where
  multi choose : Unit -> Bool

twice : (Unit -> <Panic | e> Int) -> <Panic | e> Int
twice f = f ()

user : Unit -> <Choose, Panic> Int
user () =
  let New a = Arena.new ()
  let w = finish a
  w (fn t ->
    let r = ref t 1
    let x = twice (fn () -> if choose () then 10 else 100)
    set r (get r + x)
    get r)

main : Unit -> <IO, Panic> Unit
main () =
  let n = handle user () with
    | ctl choose () k -> k True + k False
    | return v -> v
  println (show n)
