-- The free row of `h` appears only in the type argument of `St` that `wrap h` performs, so it is closed to `<>`. `k`
-- stays unused: applying it under a handler of `St` would add a second inclusion that closes the row on its own.
effect St s where
  put : s -> Unit

wrap : (Unit -> <e> Int) -> <St (Unit -> <e> Int) | e> Int
wrap h =
  put h
  h ()

first : Int -> Int -> Int
first a b = a

main : Unit -> <IO> Unit
main () =
  let k = fn h -> first (wrap h) (h ())
  println "ok"
