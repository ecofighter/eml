-- ガードはエフェクトを起こしてよい。ガードはそれを含む関数と同じrowで動き、`once`の操作も`never`の操作も、`multi`の
-- 節の`k`の再開も、`var`への書き込みも書ける (docs/spec/expressions.mdの「ガード」)。
import std.FileIn

effect Ask where
  ask : String -> Bool

effect Fail where
  never fail : String -> a

effect Choice where
  multi choose : Unit -> Int

-- 利用者の`once`の操作。偽なら次の腕のガードへ進む
pick : List Int -> <Ask> Int
pick xs = match xs with
  | x :: _ when ask "first \{show x}" -> x
  | _ :: y :: _ when ask "second \{show y}" -> y
  | _ -> 0

answered : List Int -> <IO> Int
answered xs =
  handle pick xs with
    | ctl ask question k ->
        println ("  asked " ++ question)
        k (question == "second 2")

-- 利用者の`never`の操作
positive : Int -> <Fail> Int
positive n = match n with
  | m when m < 0 && fail "negative" -> 0
  | m -> m

safe : Int -> String
safe n =
  handle show (positive n) with
    | ctl fail message -> "failed: " ++ message

-- `multi`の節で、ガードが`k`を再開する
twice : Unit -> <Choice, Panic> Int
twice () = choose () * 10

larger : Unit -> <Panic> Int
larger () =
  handle twice () with
    | ctl choose () k -> match k 1 with
        | a when k 2 > a -> k 2
        | a -> a

-- ガードが`multi`の`k`を`as`の別名で再開する
smaller : Unit -> <Panic> Int
smaller () =
  handle twice () with
    | ctl choose () (k as j) -> match k 3 with
        | a when j 2 < a -> j 2
        | a -> a

-- `var`に書くガード。ガードは、走ったときだけ書く
tally : List Int -> <Panic> Int
tally xs =
  var runs = 0
  let r = match xs with
    | x :: _ when (let _ = runs <- runs + 1 in x > 10) -> x
    | _ :: y :: _ when (let _ = runs <- runs + 1 in y > 10) -> y
    | _ -> 0
  r * 100 + runs

-- 同じ関数の`handle`が、`Lin`の値を持ったまま、ガードの`never`の操作を扱う
opened : Int -> <IO> String
opened n =
  let body () =
    let f = FileIn.open "input.txt"
    match n with
      | m when m < 0 && fail "negative" ->
          FileIn.close f
          "never"
      | m ->
          FileIn.close f
          "closed \{show m}"
  handle body () with
    | ctl fail message -> "failed: " ++ message

main : Unit -> <IO, Panic> Unit
main () =
  println (show (answered [1, 2, 3]))
  println (show (answered [5]))
  println (safe 4)
  println (safe (0 - 4))
  println (show (larger ()))
  println (show (smaller ()))
  println (show (tally [20, 1]))
  println (show (tally [1, 20]))
  println (show (tally [1]))
  println (opened 3)
  println (opened (0 - 3))
