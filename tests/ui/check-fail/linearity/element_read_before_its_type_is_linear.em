-- E3001: the element is read while its type is open, and it is decided to be `Box (once Unit -> Int)` later.
import std.MutArray

data Box a = | Box { v : a }

consume : Box (once Unit -> Int) -> Int
consume b = b.v ()

fresh : Unit -> Box a
fresh () = fresh ()

f : Unit -> <Panic> Int
f () =
  let array =
    var a = MutArray.empty ()
    let b = a[0]
    let n = consume b
    a
  drop array
  1

main : Unit -> <IO> Unit
main () = println "ok"
