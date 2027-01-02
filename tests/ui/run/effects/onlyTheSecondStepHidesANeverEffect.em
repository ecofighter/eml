-- `g 1 2`の2つ目の矢印の`stop`は、`over`のhandlerを飛ばして`main`のhandlerに届く。そのため、1でなく2になる。
effect Stop where
  never stop : Unit -> a

over : (Int -> <Stop, Panic | e> (Int -> <Panic | e> Int)) -> <Panic | e> Int
over g =
  handle g 1 2 with
    | ctl stop () -> 1

step : Int -> <Stop, Panic> (Int -> <Stop, Panic> Int)
step a =
  if a > 5 then stop ()
  else if a > 0 then step (a - 1)
  else fn b -> if b > 1 then stop () else b

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle over step with
    | ctl stop () -> 2
  println (show r)
