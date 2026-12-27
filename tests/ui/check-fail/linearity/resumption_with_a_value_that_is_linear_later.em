-- E3002: `k r` captures `r`, whose type is decided to be `Box (once Unit -> Int)` only after both calls of `resumed`.
data Box a = | Box { v : a }

consume : Box (once Unit -> Int) -> Int
consume b = b.v ()

fresh : Unit -> Box a
fresh () = fresh ()

effect Choose a where
  multi choose : Unit -> a

f : Unit -> <Panic> Int
f () =
  handle choose () from 0 with
    | ctl choose () k s ->
        let resumed = k (fresh ())
        resumed 1 + resumed 2
    | return x s -> s + consume x

main : Unit -> <IO> Unit
main () = println "ok"
