-- E3006: `finish`の領域は`Lin`なので、中で起こして外で扱う`multi`の操作は、領域を2度使う
import std.Arena (NewArena (..), finish, ref, get)

effect Choose where
  multi choose : Unit -> Bool

pick : Unit -> <Choose, Panic> Int
pick () = let New own = Arena.new () in finish own (fn rg ->
  let r = ref rg 1
  if choose () then get r else 0)

main : Unit -> <IO, Panic> Unit
main () =
  let n = handle pick () with
    | ctl choose () k -> k True + k False
  println (show n)
