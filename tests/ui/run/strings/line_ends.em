-- 行の終わりを除く関数と`to_int`の結果。どれも`Panic`を起こさない。
import std.List
import std.String

main : Unit -> <IO, Panic> Unit
main () =
  let shared = "x\r\n"
  println (show (List.map String.trim_line_end ["", "a", "\n", "a\n", "a\r\n", "\r\n", "a\r", "日\n", "日\r\n", shared]))
  println (show shared)
  println (show (String.lines "日\r\n\r\nb\r"))
  println (show (String.lines "a\r\n"))
  println (show (String.lines "\r\n\r\n"))
  println (show (List.map String.to_int ["1日", "١", "日", "-12", "+", "12\r"]))
