-- As in projection_of_a_field_solved_later.em, but the declared field type is `Box a`, so a projection makes a new type
-- node for it. `same r.f0` asks the Kind of the node of `r.f0` while the argument of `r` is open. The discards of
-- `f0` and `f1` must not reuse that answer.
data R a = | R { f0 : Box a, f1 : Box a }
data Box a = | Box { v : a }

f : Int -> a -> a
f n x =
  if n == 0 then x
  else
    let l = f 0 (fn () -> 1 : once Unit -> Int)
    let z = l ()
    x

same : a -> a
same x = x

mkr : Unit -> R a
mkr () = mkr ()

g : Unit -> <Panic> Int
g () =
  let r = mkr ()
  let u = same r.f0
  let w = f 1 u.v
  let z = r.f1
  w + z.v

main : Unit -> <IO> Unit
main () = println "ok"
