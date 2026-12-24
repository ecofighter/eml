-- E2005: `same x a` would bind `x` to `Box x`. The bind is refused where it is made, so `x` stays unbound
-- and its later use as an `Int` reports nothing.
data Box a = | Box a

same : a -> a -> Int
same x y = 0

run : Unit -> Int
run () =
  let h = fn x ->
    let a = Box x
    let s = same a a
    let t = same x a
    let bad : Int = x
    s + t
  0

main : Unit -> <IO> Unit
main () = println "x"
