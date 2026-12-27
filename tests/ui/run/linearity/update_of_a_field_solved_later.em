-- An update and a projection discard fields at the type they have at the end of the body. Both functions replace or
-- leave behind a field `f1` whose type becomes `Box Int` only at the last call of `f`, which also runs at a `once` type.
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

old_field_projected : Unit -> <Panic> Int
old_field_projected () =
  let r = mkr ()
  let r2 = { r | f1 = r.f0 }
  let w = f 1 r2.f0.v
  w + 1

old_field_replaced : Unit -> <Panic> Int
old_field_replaced () =
  let r = mkr ()
  let r2 = { r | f1 = Box { v = 3 } }
  let u = r2.f0
  let w = f 1 u.v
  w + 1

main : Unit -> <IO> Unit
main () = println "ok"
