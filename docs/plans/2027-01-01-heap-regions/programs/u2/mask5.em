effect Ask where
  multi ask : Unit -> Int

over : (Int -> Int -> <Panic | e> Int) -> <Panic | e> Int
over g =
  handle ask () * 100 + g 1 2 with
    | ctl ask () k -> k 1

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle over (fn a b -> ask ()) with
    | ctl ask () k -> k 2
  println (show r)
