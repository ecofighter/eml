k : (Unit -> <e1> Unit) -> Int -> <e1> Int -> <e2> Int -> <e3> b -> <e4> b
k act a c d x =
  x

distinct_tails : (Unit -> <e> Unit) -> b -> <e> b
distinct_tails act x = k act 1 2 3 x

main : Unit -> <IO> Unit
main () = println "ok"
