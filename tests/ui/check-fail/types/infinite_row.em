-- E2005: a row variable cannot occur in the type argument of a label of its own row. `f` performs `Store` with `f`
-- itself as the type argument, so the row of `f` would be infinite.
effect Store s where
  put : s -> Unit

main : Unit -> <IO> Unit
main () =
  let f u = put f
  println "x"
