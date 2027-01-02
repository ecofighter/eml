-- E2024: セルを外の`var`に入れると、`finish`の後で変数から読める
import std.Arena (NewArena (..), finish, ref)

main : Unit -> <IO, Panic> Unit
main () =
  var cell = None
  let New own = Arena.new ()
  finish own (fn rg -> cell <- Some (ref rg 1))
  println "x"
