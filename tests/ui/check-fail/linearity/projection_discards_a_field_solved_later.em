-- E3004: the type of the discarded field is decided to be `Box (once Unit -> Int)` only after the projection.
data R a = | R { f0 : a, f1 : a }
data Box a = | Box { v : a }

mkr : Unit -> R (Box a)
mkr () = mkr ()

same : a -> a -> a
same x y = same x y

g : Unit -> Int
g () =
  let r = mkr ()
  let u = r.f0
  let s = same u (Box { v = (fn () -> 1 : once Unit -> Int) })
  s.v ()

main : Unit -> <IO> Unit
main () = println "ok"
