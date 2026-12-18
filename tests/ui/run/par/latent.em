-- forkは記録を輪に入れるだけで、左の子の入口が`BEAT`回を超えたときか、左の子がCの関数を呼ぶ前にだけ昇格する
-- (docs/spec/native.mdの「`par`」、「時計」)。昇格の集合はプログラムだけで決まるので、`RunStats`の`promotions`は
-- どのworker数でも等しい。長い左の子、短い左の子、昇格した右の子の中の短いfork、長い左の子の中の3つの入れ子、
-- 長い左の子の中のyield、左の子の中のCの呼び出しを並べる。
link on linux "libm.so.6"
link on macos "m"
link on windows "ucrtbase"

import std.Par
import std.Float

extern "C" pure symbol "cos" ccos : Float -> Float

effect Gen where
  emit : Int -> Unit

data Box a = | Box a

spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)

-- handlerの特殊化がyieldを消さないよう、生産者を箱に隠す
hide : Int -> a -> <Panic> Box a
hide n x = if n <= 0 then Box x else hide (n - 1) x

count : Int -> <Gen, Panic> Unit
count n =
  if n == 0 then ()
  else
    emit n
    count (n - 1)

gather : (Unit -> <Gen, Panic> Unit) -> <Panic> List Int
gather producer =
  let Box p = hide 1 producer
  handle p () with
    | ctl emit x k -> x :: k ()
    | return _ -> []

sum : List Int -> <Panic> Int
sum xs = match xs with
  | [] -> 0
  | x :: rest -> x + sum rest

short : Unit -> <Panic> Int
short () =
  let (a, b) = Par.par (fn () -> 1) (fn () -> 2)
  a + b

nested : Int -> <Panic> Int
nested n =
  let (a, b) =
    Par.par
      (fn () ->
        let (c, d) =
          Par.par
            (fn () ->
              let (e, f) = Par.par (fn () -> spin n) (fn () -> 3)
              e + f)
            (fn () -> 4)
        c + d)
      (fn () -> 5)
  a + b

main : Unit -> <IO, Panic> Unit
main () =
  println (show (Par.par (fn () -> spin 8192 + 1) (fn () -> 2)))
  println (show (short ()))
  println (show (Par.par (fn () -> spin 8192 + 1) (fn () -> short ())))
  println (show (nested 6000))
  println (show (nested 14000))
  println (show (Par.par (fn () -> sum (gather (fn () -> count 3000))) (fn () -> 2)))
  println (show (Par.par (fn () -> Float.truncate (ccos 0.0)) (fn () -> 2)))
