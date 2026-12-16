import MutArray

effect Choose where
  multi choose : Unit -> Bool

k : (Unit -> <e> Unit) -> Int -> <e> Int -> <e> b -> <e> b
k act a c x =
  act ()
  x

-- a var inside an argument
in_var : (Unit -> <Choose | e> Unit) -> b -> <Choose | e> b
in_var act x = k act (block ()) 2 x

block : Unit -> Int
block () =
  var v = 0
  v <- 2
  v

-- an array var crossing a multi call inside an argument of a chain
arr : (Unit -> <Choose, Panic | e> Unit) -> b -> <Choose, Panic | e> b
arr act x = k act (k act 1 (if choose () then 1 else 2) 3) 2 x

main : Unit -> <IO> Unit
main () = println "ok"
