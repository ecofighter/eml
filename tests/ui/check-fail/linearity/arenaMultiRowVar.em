-- E3006: `multi`の操作が、`finish`を呼ぶ関数のrow変数から届く (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (NewArena (..), finish, ref, get, set)

effect Choose where
  multi choose : Unit -> Bool

run : (Unit -> <Panic | e> Int) -> <Panic | e> Int
run f =
  let New a = Arena.new ()
  finish a (fn t ->
    let r = ref t 1
    let x = f ()
    set r (get r + x)
    get r)

pick : Unit -> <Choose, Panic> Int
pick () = if choose () then 10 else 100

main : Unit -> <IO, Panic> Unit
main () =
  let n = handle run pick with
    | ctl choose () k -> k True + k False
    | return v -> v
  println (show n)
