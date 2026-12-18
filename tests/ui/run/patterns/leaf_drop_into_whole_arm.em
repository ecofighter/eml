-- ガードが偽の辺と、ガードのない`K 0 f o`の残りの辺が、値全体を受ける腕へ進む。その腕が呼ぶ`fin`の葉は、
-- `None`と照合した欄を`drop`で手放す (docs/spec/core-ir.mdの「決定木の葉の`drop`」)。
import std.FileIn

data Job =
  | K Int FileIn.FileIn (Option FileIn.FileIn)
  | Idle

fin : Job -> <IO, Panic> Int
fin j = match j with
  | K n f None ->
      FileIn.close f
      n
  | K n f (Some g) ->
      FileIn.close f
      FileIn.close g
      n + 100
  | Idle -> 0

run : Job -> <IO, Panic> Int
run job = match job with
  | K n f None when n > 10 ->
      FileIn.close f
      n + 1000
  | other -> fin other

run2 : Job -> <IO, Panic> Int
run2 job = match job with
  | K 0 f o ->
      FileIn.close f
      (match o with
        | Some g -> FileIn.close g
        | None -> ())
      7
  | other -> fin other

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run (K 20 (FileIn.open "input.txt") None)))
  println (show (run (K 2 (FileIn.open "input.txt") None)))
  println (show (run (K 20 (FileIn.open "input.txt") (Some (FileIn.open "input.txt")))))
  println (show (run Idle))
  println (show (run2 (K 0 (FileIn.open "input.txt") None)))
  println (show (run2 (K 3 (FileIn.open "input.txt") None)))
  println (show (run2 (K 3 (FileIn.open "input.txt") (Some (FileIn.open "input.txt")))))
