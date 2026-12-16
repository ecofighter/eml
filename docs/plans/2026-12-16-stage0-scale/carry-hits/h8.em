k : (Unit -> <e> Unit) -> Int -> <e> Int -> <e> b -> <e> b
k act a c x =
  act ()
  x

tail_var : (Unit -> <e> Unit) -> b -> <e> b
tail_var act x = k act 1 2 x

main : Unit -> <IO> Unit
main () = println "ok"
