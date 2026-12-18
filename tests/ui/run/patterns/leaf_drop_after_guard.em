-- ガードが偽なら、後の`match`が組み直した`Lin`の値を分ける。`None`の葉は、受け取らない欄`o`を`drop`で手放す。
-- 手放さないと、最適化が組み直した`con`を開いた後に、`o`を手放す命令がない (docs/spec/core-ir.mdの「決定木の葉の`drop`」)。
import std.FileIn

data Job =
  | Read Int FileIn.FileIn (Option FileIn.FileIn)
  | Idle

run : Job -> <IO> Int
run job = match job with
  | Read n f o when n > 10 ->
      FileIn.close f
      (match o with
        | Some g -> FileIn.close g
        | None -> ())
      n
  | other -> match other with
      | Read n f None ->
          FileIn.close f
          n
      | Read n f (Some g) ->
          FileIn.close f
          FileIn.close g
          n
      | Idle -> 0

main : Unit -> <IO> Unit
main () =
  println (show (run (Read 20 (FileIn.open "input.txt") None)))
  println (show (run (Read 2 (FileIn.open "input.txt") None)))
  println (show (run (Read 2 (FileIn.open "input.txt") (Some (FileIn.open "input.txt")))))
  println (show (run Idle))
