-- E3004: the type of the overwritten field is decided to be `Box (once Unit -> Int)` only after the update.
data R a = | R { f0 : a, f1 : a }
data Box a = | Box { v : a }

mkr : Unit -> R (Box a)
mkr () = mkr ()

mkb : Unit -> Box a
mkb () = mkb ()

same : a -> a -> a
same x y = same x y

g : Unit -> <Panic> Int
g () =
  let r = mkr ()
  let moved = { r | f1 = mkb () }
  let R { f0, f1 = Box { v = w } } = moved
  let Box { v } = same f0 (Box { v = (fn () -> 1 : once Unit -> Int) })
  v () + w ()

main : Unit -> <IO> Unit
main () = println "ok"
