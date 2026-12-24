-- E2005: `f` performs `St` with `x` as the type argument, and `x` calls `f`, so the row of `x` would have to hold a
-- label that holds the row itself. It is reported at the call that brings the label into that row.
effect St s where
  put : s -> Unit

seq : Unit -> Int -> Int
seq _ n = n

main : Unit -> <IO> Unit
main () =
  let f n =
    let x = fn () -> f n
    seq (put x) (x ())
  println "x"
