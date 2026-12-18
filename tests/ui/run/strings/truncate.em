-- `String.truncate n s`は前の`n`バイトを返す。一意ならその場で長さだけを書き換え、共有していれば元は変わらない。
-- 範囲の外と文字の境界でない位置は`Panic`である。数える文字列も、`Panic`のときに参照を1回だけ手放す。
import std.String

main : Unit -> <IO, Panic> Unit
main () =
  let unique = "hello" ++ " world"
  println (String.truncate 5 unique)
  let shared = "a日b"
  println (String.truncate 4 shared)
  println shared
  println (show (String.byte_length (String.truncate 0 "x")))
  println (show (try_panic (fn () -> String.truncate 2 shared)))
  println (show (try_panic (fn () -> String.truncate 6 shared)))
  println (show (try_panic (fn () -> String.truncate (-1) shared)))
  println (show (try_panic (fn () -> String.truncate 2 ("a" ++ "日b"))))
  let counted = "a日" ++ "b"
  println (String.truncate 1 counted)
  println counted
  let grown = "ab" ++ "cd"
  println (String.push 'x' (String.truncate 2 grown))
