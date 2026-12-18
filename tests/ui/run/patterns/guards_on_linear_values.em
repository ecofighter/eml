-- ガードは`Lin`の値の上の`match`にも書ける。ガードが読むのは`Unr`の値だけで、`Lin`の値は腕の本体が使う。ガードの
-- 前に分解した`Lin`の値は、ガードが偽なら欄から組み直して後の腕に渡る (docs/spec/expressions.mdの「ガード」)。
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

-- `Lin`のscrutineeと、ガードのある腕で結ぶ`Lin`の欄。ガードが偽なら、後の腕が値全体を受けて消費する
run : Job -> <IO, Panic> Int
run job = match job with
  | Read f n when n > 10 ->
      FileIn.close f
      n * 2
  | Copy n f when n < 0 ->
      FileIn.close f
      0
  | other -> finish other

-- 状態を通す`match`。`Lin`の状態`st`と、ガードが読む`Unr`の字句の組
data Token =
  | Num Int
  | Word String
  | End

consume : FileIn.FileIn -> Token -> (FileIn.FileIn, Int)
consume st tok = match (st, tok) with
  | (s, Num k) when k > 100 -> (s, 100)
  | (s, Num k) -> (s, k)
  | (s, Word w) when w == "skip" -> (s, 0)
  | (s, _) -> (s, 1)

-- 組を1つの値で受けても同じである
consume_pair : (FileIn.FileIn, Token) -> (FileIn.FileIn, Int)
consume_pair p = match p with
  | (s, Num k) when k > 100 -> (s, 100)
  | (s, Word w) when w == "skip" -> (s, 0)
  | (s, _) -> (s, 1)

-- 入れ子の`Lin`の持ち主
data Inner =
  | P FileIn.FileIn
  | Q FileIn.FileIn

data Outer =
  | K Int Inner
  | E FileIn.FileIn

nested : Outer -> <IO, Panic> Int
nested t = match t with
  | K n (P h) when n > 10 ->
      FileIn.close h
      n
  | K n (Q h) when n > 5 ->
      FileIn.close h
      n * 10
  | K n (P h) | K n (Q h) ->
      FileIn.close h
      0 - n
  | E h ->
      FileIn.close h
      0

-- ガードが偽になる前に分解した`Lin`のレコード
data Log = | Log { file : FileIn.FileIn, level : Int, name : String }

write : Log -> <IO> String
write log = match log with
  | Log { file, level } when level > 3 ->
      FileIn.close file
      "loud"
  | Log { file, name } ->
      FileIn.close file
      name

-- ガードが読んだ外の値を、ガードが偽の後の腕が消費する。後の腕は戻らない。戻らない腕は持っている`Lin`の値を
-- 手放してから止まる
label : FileIn.FileIn -> String -> Int -> <IO, Panic> String
label f name n = match n with
  | 0 when name == "zero" ->
      FileIn.close f
      "named zero"
  | 0 ->
      FileIn.close f
      name ++ "!"
  | _ -> panic "not zero"

close_pair : (FileIn.FileIn, Int) -> <IO> Int
close_pair (f, n) =
  FileIn.close f
  n

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run (Read (FileIn.open "input.txt") 20)))
  println (show (run (Read (FileIn.open "input.txt") 3)))
  println (show (run (Copy (0 - 1) (FileIn.open "input.txt"))))
  println (show (run (Copy 4 (FileIn.open "input.txt"))))
  println (show (run Idle))
  println (show (close_pair (consume (FileIn.open "input.txt") (Num 500))))
  println (show (close_pair (consume (FileIn.open "input.txt") (Num 7))))
  println (show (close_pair (consume (FileIn.open "input.txt") (Word "skip"))))
  println (show (close_pair (consume (FileIn.open "input.txt") (Word "go"))))
  println (show (close_pair (consume_pair (FileIn.open "input.txt", Num 500))))
  println (show (close_pair (consume_pair (FileIn.open "input.txt", Word "skip"))))
  println (show (close_pair (consume_pair (FileIn.open "input.txt", End))))
  println (show (nested (K 20 (P (FileIn.open "input.txt")))))
  println (show (nested (K 3 (P (FileIn.open "input.txt")))))
  println (show (nested (K 6 (Q (FileIn.open "input.txt")))))
  println (show (nested (K 2 (Q (FileIn.open "input.txt")))))
  println (show (nested (E (FileIn.open "input.txt"))))
  println (write (Log { file = FileIn.open "input.txt", level = 5, name = "a" }))
  println (write (Log { file = FileIn.open "input.txt", level = 1, name = "quiet" }))
  println (show (try_panic (fn () -> label (FileIn.open "input.txt") "zero" 0)))
  println (show (try_panic (fn () -> label (FileIn.open "input.txt") "x" 0)))
  println (show (try_panic (fn () -> label (FileIn.open "input.txt") "x" 1)))
