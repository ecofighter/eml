-- `held`, `dropped`, `nested`は大きくなる型で自分を呼ぶので、`a`が一様な位置の1つのinstanceになり、`k`の結果は`tobj`の変数で
-- 受ける。handlerの複製では`k`が`tick`に決まり、`()`は複製の結果の並びに入らない。その変数の使いは、組とリストの要素、`drop`、
-- 戻り値、もう1つのhandlerの複製が渡す値のどれでも`()`になる(docs/spec/core-ir.mdの「handler の複製」)
effect E where
  op : Unit -> Int

effect F where
  up : Int -> Unit

held : Int -> (Unit -> <E> a) -> <E, Panic> (List a, a)
held n k =
  let r = k ()
  if n <= 0 then ([r], r) else
    let (_, _) = held (n - 1) (fn () -> (r, r))
    ([r, r], r)

dropped : Int -> (Unit -> <E> a) -> <E, Panic> Int
dropped n k =
  let r = k ()
  drop r
  if n <= 0 then op () else dropped (n - 1) (fn () -> (k (), k ()))

nested : Int -> (Unit -> <E, F> a) -> <E, F, Panic> List a
nested n k =
  let r = k ()
  let s = k ()
  up n
  if n <= 0 then [r, s] else
    let _ = nested (n - 1) (fn () -> (r, s))
    [s, r, r]

length : List a -> <Panic> Int
length xs = match xs with
  | [] -> 0
  | _ :: rest -> 1 + length rest

tick : Unit -> <E> Unit
tick () =
  let _ = op ()
  ()

counted : (Unit -> <E, Panic | e> Int) -> <Panic | e> (Int, Int)
counted body = handle body () from 0 with
  | fn op () s -> (s, s + 1)
  | return x s -> (x, s)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (counted (fn () ->
    let (xs, ()) = held 2 tick
    length xs)))
  println (show (counted (fn () -> dropped 2 tick)))
  let r = handle counted (fn () -> length (nested 2 (fn () -> up (op ())))) from 100 with
    | fn up n t -> ((), t + n)
    | return x t -> (x, t)
  println (show r)
