-- 関数を展開して現れた`con`と、3つの違う`con`が合流する値を分ける。`None`の葉は欄を`drop`で手放す
-- (docs/spec/core-ir.mdの「既知のコンストラクタ」)。
import std.FileIn

data Job =
  | K Int FileIn.FileIn (Option FileIn.FileIn)
  | Idle

mk : Int -> FileIn.FileIn -> Option FileIn.FileIn -> Job
mk n f o = K n f o

pick : Int -> <IO, Panic> Job
pick c =
  if c == 0 then Idle
  else if c == 1 then K 1 (FileIn.open "input.txt") None
  else mk c (FileIn.open "input.txt") (Some (FileIn.open "input.txt"))

run : Int -> <IO, Panic> Int
run c = match pick c with
  | K n f None ->
      FileIn.close f
      n
  | K n f (Some g) ->
      FileIn.close f
      FileIn.close g
      n + 100
  | Idle -> 0

swap : Int -> <IO, Panic> Int
swap c =
  let o = if c == 1 then None else Some (FileIn.open "input.txt")
  let j = (mk c (FileIn.open "input.txt") o, c)
  match j with
    | (K n f None, 1) ->
        FileIn.close f
        n
    | (K n f None, _) ->
        FileIn.close f
        n + 50
    | (K n f (Some g), _) ->
        FileIn.close f
        FileIn.close g
        n + 100
    | (Idle, _) -> 0

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run 0))
  println (show (run 1))
  println (show (run 2))
  println (show (swap 1))
  println (show (swap 2))
