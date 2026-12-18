-- 各段が `FileIn` を持ったまま、いちばん深い所で `fail` して外側の `Fail.to_result` へ中断する。どの段の `FileIn` も
-- 巻き戻しで1回ずつ閉じる。
import std.Fail (Fail(..))
import std.FileIn

deep : Int -> <Fail String, IO, Panic> Int
deep n =
  let f = FileIn.open "input.txt"
  let r = if n == 0 then Fail.fail "stop" else deep (n - 1) + 1
  FileIn.close f
  r

main : Unit -> <IO, Panic> Unit
main () =
  println (show (Fail.to_result (fn () -> deep 3)))
