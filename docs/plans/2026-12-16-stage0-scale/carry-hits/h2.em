effect Choose where
  multi choose : Unit -> Bool

step : a -> <Choose> a
step x = if choose () then x else x

lstep : (Unit -> Int) -> <Choose> (Unit -> Int)
lstep f = f

run : Int -> <Choose> Int
run n =
  let x = fn () -> n
  let y = step step step step x step step step (step 5)
  let z = step step (fn () -> x ()) step step 1
  y () + z + x ()

bad : Int -> <Choose> Int
bad n =
  let q = undefined_name
  step step step step n

main : Unit -> <IO> Unit
main () = println (show (handle run 3 with
    | ctl choose () k -> k True))
