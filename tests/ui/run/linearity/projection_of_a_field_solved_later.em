-- A projection discards the other fields at the type they have at the end of the body. `u.v` decides that the fields
-- of `r` are `Box Int` only after `r.f0` was projected, and `f`, which also runs at a `once` type, must not make the
-- field `f1` look linear.
data R a = | R { f0 : a, f1 : a }
data Box a = | Box { v : a }

f : Int -> a -> a
f n x =
  if n == 0 then x
  else
    let l = f 0 (fn () -> 1 : once Unit -> Int)
    let z = l ()
    x

mkr : Unit -> R (Box a)
mkr () = mkr ()

g : Unit -> <Panic> Int
g () =
  let r = mkr ()
  let u = r.f0
  let w = f 1 u.v
  w + 1

main : Unit -> <IO> Unit
main () = println "ok"
