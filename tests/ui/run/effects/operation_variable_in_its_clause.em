-- 操作の型変数を節の中だけで使う節は通る (docs/spec/types.mdの「操作の型変数の範囲」)。`k`に渡すだけの節、節の
-- 中の局所変数と、節の中で入れ子にしたhandlerの状態に入れる節、エフェクトの型引数で`Err`を作る`ctl`の節を動かす。
import Std.List
import Std.State

effect Choose where
  choose : a -> a -> a

effect Count where
  count : a -> List a

effect Reject e where
  never reject : e -> a

first : Unit -> <Panic> Int
first () =
  handle choose 1 2 + choose 10 20 with
    | ctl choose x y k -> k x

counted : Unit -> <Panic> Int
counted () =
  handle List.length (count "s") + List.length (count 7) with
    | fn count x ->
      let both = [x, x]
      State.eval both (fn () ->
        State.put (x :: State.get ())
        State.get ())

parse : String -> <Reject String> Int
parse s = if s == "1" then 1 else reject ("not a digit: " ++ s)

attempt : String -> Result String Int
attempt s =
  handle Ok (parse s) with
    | ctl reject x -> Err x

main : Unit -> <IO, Panic> Unit
main () =
  println (show (first ()))
  println (show (counted ()))
  println (show (attempt "1"))
  println (show (attempt "x"))
