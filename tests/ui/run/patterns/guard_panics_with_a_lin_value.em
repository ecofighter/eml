-- ガードの中の戻らない呼び出しは、ガードの中で結んだ値だけを手放す。腕が持つ`Lin`の値は、外のフレームの巻き戻しが
-- 解放する (docs/spec/linearity.mdの「ガード」)。検査モードの漏れの検査も通る。
import std.FileIn

data Job =
  | Read FileIn.FileIn Int
  | Idle

checked : Int -> <Panic> Bool
checked n = if n > 100 then panic "too big" else n > 10

run : Job -> <IO, Panic> Int
run job = match job with
  | Read f n when checked n ->
      FileIn.close f
      n
  | Read f n ->
      FileIn.close f
      0 - n
  | Idle -> 0

hold : Int -> <IO, Panic> Int
hold n =
  let f = FileIn.open "input.txt"
  match n with
    | m when checked m ->
        FileIn.close f
        m
    | _ ->
        FileIn.close f
        0

main : Unit -> <IO> Unit
main () =
  println (show (try_panic (fn () -> run (Read (FileIn.open "input.txt") 20))))
  println (show (try_panic (fn () -> run (Read (FileIn.open "input.txt") 3))))
  println (show (try_panic (fn () -> run (Read (FileIn.open "input.txt") 500))))
  println (show (try_panic (fn () -> hold 500)))
  println (show (try_panic (fn () -> hold 50)))
