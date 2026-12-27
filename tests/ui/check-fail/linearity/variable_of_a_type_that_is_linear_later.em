-- E3007: the type of the `var` variable `w` is decided to be `Box (once Unit -> Int)` only after its block.
data Box a = | Box { v : a }

consume : Box (once Unit -> Int) -> Int
consume b = b.v ()

fresh : Unit -> Box a
fresh () = fresh ()

same : a -> a
same x = x

f : Unit -> Int
f () =
  let s =
    var w = fresh ()
    w <- same w
    w
  consume s

main : Unit -> <IO> Unit
main () = println "ok"
