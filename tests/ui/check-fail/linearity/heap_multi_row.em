-- E3006: rowの変数を通しても同じである。`twice`の`e`に`multi`の操作が入ると、`finish`の領域が2度使われる
import std.Arena (NewArena (..), finish, ref, get)

effect Choose where
  multi choose : Unit -> Bool

twice : (Unit -> <e> Int) -> <Panic | e> Int
twice f = let New own = Arena.new () in finish own (fn rg ->
  let r = ref rg 1
  f () + get r)

main : Unit -> <IO, Panic> Unit
main () =
  let n = handle twice (fn () -> if choose () then 1 else 2) with
    | ctl choose () k -> k True + k False
  println (show n)
