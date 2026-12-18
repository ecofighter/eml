-- orパターンの選択肢は、`Lin`の値を違う位置で受けてよい。変数は1つの局所変数で、腕の本体がちょうど1度使う
-- (docs/spec/linearity.mdの「パターンの規則」)。
import std.FileIn

data Job =
  | Read FileIn.FileIn Int
  | Copy Int FileIn.FileIn
  | Idle

finish : Job -> <IO> Int
finish job = match job with
  | Read f n | Copy n f ->
      FileIn.close f
      n
  | Idle -> 0

pick : (FileIn.FileIn, FileIn.FileIn, Bool) -> <IO> Unit
pick t = match t with
  | (keep, other, True) | (other, keep, False) ->
      FileIn.close other
      println "closed one"
      FileIn.close keep
      println "closed the other"

main : Unit -> <IO> Unit
main () =
  println (show (finish (Read (FileIn.open "input.txt") 1)))
  println (show (finish (Copy 2 (FileIn.open "input.txt"))))
  println (show (finish Idle))
  pick (FileIn.open "input.txt", FileIn.open "input.txt", False)
