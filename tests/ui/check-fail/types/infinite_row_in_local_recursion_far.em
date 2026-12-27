-- E2005: `infinite_row_in_local_recursion.em` with `x` under 40 `Box`es. The binder is too far down for the bounded
-- search, so the cycle is found after the inclusions are solved and reported at the same call.
data Box a = | Box a

effect St s where
  put : s -> Unit

seq : Unit -> Int -> Int
seq _ n = n

main : Unit -> <IO> Unit
main () =
  let f n =
    let x = fn () -> f n
    seq (put (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box x))))))))))))))))))))))))))))))))))))))))) (x ())
  println "x"
