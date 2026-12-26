-- E3002, E3003: the type of `r` is decided to be `Box (once Unit -> Int)` only after its first uses.
data Box a = | Box { v : a }

consume : Box (once Unit -> Int) -> Int
consume b = b.v ()

fresh : Unit -> Box a
fresh () = fresh ()

same : a -> a
same x = x

used : Unit -> <Panic> Int
used () =
  let r = fresh ()
  let s = same r
  consume r + consume s

dropped : Unit -> <Panic> Int
dropped () =
  let r = fresh ()
  let s = same (fresh ())
  let both = [r, s]
  consume r

main : Unit -> <IO> Unit
main () = println "ok"
