-- E3006: `run_heap`の状態の領域は`Lin`なので、中で起こして外で扱う`multi`の操作は、領域を2度使う
import std.Heap (run_heap, new, get)

effect Choose where
  multi choose : Unit -> Bool

pick : Unit -> <Choose, Panic> Int
pick () = run_heap (fn () ->
  let r = new 1
  if choose () then get r else 0)

main : Unit -> <IO, Panic> Unit
main () =
  let n = handle pick () with
    | ctl choose () k -> k True + k False
  println (show n)
