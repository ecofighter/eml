-- E3001: `dup` is called while the type of `r` is open, and it is decided to be `Box (once Unit -> Int)` later.
data Box a = | Box { v : a }

consume : Box (once Unit -> Int) -> Int
consume b = b.v ()

fresh : Unit -> Box a
fresh () = fresh ()

dup : a -> (a, a)
dup x = (x, x)

f : Unit -> <Panic> Int
f () =
  let (x, y) = dup (fresh ())
  consume x + consume y

main : Unit -> <IO> Unit
main () = println "ok"
