-- `g 1 2`の2つの矢印は、飛ばすエフェクトが違う。1つ目の`tell`は内側のhandlerに届いて3、2つ目の`ask`は外側のhandlerに
-- 届いて1になる。そのため、100 + 3000 + (2 + 30 + 1)で3133になる。
effect Ask where
  multi ask : Unit -> Int

effect Tell where
  multi tell : Unit -> Int

over : (Int -> <Tell, Panic | e> (Int -> <Ask, Panic | e> Int)) -> <Panic | e> Int
over g =
  let inner = fn () ->
    handle ask () * 100 + tell () * 1000 + g 1 2 with
      | ctl tell () k -> k 3
  handle inner () with
    | ctl ask () k -> k 1

step : Int -> <Tell, Panic> (Int -> <Ask, Panic> Int)
step a =
  if a > 0 then step (a - 1)
  else
    let n = tell ()
    fn b -> b + n * 10 + ask ()

main : Unit -> <IO, Panic> Unit
main () = println (show (over step))
