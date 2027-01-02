-- E2024: 領域のセルを`finish`の値として返すと、領域が終わった後に読める
import std.Arena (NewArena (..), finish, ref, get)

main : Unit -> <IO, Panic> Unit
main () =
  let r = (let New own = Arena.new () in finish own (fn rg -> ref rg 1))
  println "x"
