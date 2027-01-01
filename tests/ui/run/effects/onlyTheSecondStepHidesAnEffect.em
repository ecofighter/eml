-- `g 1 2`の1つ目の矢印の`ask`は`over`のhandlerに届いて1、2つ目の矢印の`ask`はそれを飛ばして`main`のhandlerに届き、
-- 2になる。そのため、100 + (20 + 1 + 2)で123になる。
effect Ask where
  multi ask : Unit -> Int

over : (Int -> <Ask, Panic | e> (Int -> <Panic | e> Int)) -> <Panic | e> Int
over g =
  handle ask () * 100 + g 1 2 with
    | ctl ask () k -> k 1

step : Int -> <Ask, Panic> (Int -> <Ask, Panic> Int)
step a =
  if a > 0 then step (a - 1)
  else
    let n = ask ()
    fn b -> b * 10 + n + ask ()

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle over step with
    | ctl ask () k -> k 2
  println (show r)
