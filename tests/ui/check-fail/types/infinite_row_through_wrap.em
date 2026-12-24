-- E2005: `wrap` performs `St` with its argument as the type argument, and the argument calls `f`, which calls `wrap`.
effect St s where
  put : s -> Unit

wrap : (Unit -> <e> Int) -> <St (Unit -> <e> Int) | e> Int
wrap h =
  put h
  h ()

main : Unit -> <IO> Unit
main () =
  let f n = wrap (fn () -> f n)
  println "x"
