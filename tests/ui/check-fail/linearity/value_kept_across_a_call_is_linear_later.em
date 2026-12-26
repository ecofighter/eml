-- E3006: the type of `r` is decided to be `Box (once Unit -> Int)` only after the call of the `multi` operation.
data Box a = | Box { v : a }

consume : Box (once Unit -> Int) -> Int
consume b = b.v ()

fresh : Unit -> Box a
fresh () = fresh ()

effect Choose where
  multi choose : Unit -> Bool

f : Unit -> <Choose> Int
f () =
  let r = fresh ()
  let b = choose ()
  consume r

main : Unit -> <IO> Unit
main () = println "ok"
