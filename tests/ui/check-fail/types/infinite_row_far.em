-- E2005: `f` performs `Store` with `f` itself under 40 `Box`es as the type argument. The binder is too far down for the
-- bounded search, so the cycle is found at the end of the body and reported at the same kind of place.
data Box a = | Box a

effect Store s where
  put : s -> Unit

main : Unit -> <IO> Unit
main () =
  let f u = put (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box (Box f))))))))))))))))))))))))))))))))))))))))
  println "x"
