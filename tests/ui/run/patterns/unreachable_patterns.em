-- 上のガードのない腕が覆うガードの腕と、上の腕が覆うorパターンの選択肢は届かない。どちらもE4004の警告で、
-- プログラムは動く (docs/spec/exhaustiveness.md の「検査パス」)。
data Light =
  | Red
  | Yellow
  | Green

next : Light -> Light
next l = match l with
  | Red -> Green
  | _ -> Red
  | Yellow when True -> Yellow

name : Light -> String
name l = match l with
  | Red -> "red"
  | Yellow | Red -> "yellow"
  | Green -> "green"

main : Unit -> <IO> Unit
main () =
  println (name (next Red))
  println (name (next Yellow))
  println (name Yellow)
