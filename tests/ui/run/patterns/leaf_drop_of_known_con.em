-- `if`の両方の枝が作る`con`を、後の`match`が分ける。最適化がその`con`を開くので、`None`の葉は欄を`drop`で手放す
-- (docs/spec/core-ir.mdの「既知のコンストラクタ」)。
import std.FileIn

data Job =
  | Read Int FileIn.FileIn (Option FileIn.FileIn)
  | Idle

pos : Int -> Bool
pos n = n > 10

run : Job -> <IO> Int
run job =
  let other = match job with
    | Read n f o -> if pos n then Read 0 f o else Read n f o
    | Idle -> Idle
  match other with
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
  println (show (run (Read 2 (FileIn.open "input.txt") (Some (FileIn.open "input.txt")))))
  println (show (run Idle))
