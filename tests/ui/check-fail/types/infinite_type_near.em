-- E2005: `t10` wraps `x` in ten boxes, so `same x t10` would make `x` an infinite type. The bind finds
-- `x` within its search budget and refuses it at the call.
data Box a = | Box a

same : a -> a -> Int
same x y = 0

run : Unit -> Int
run () =
  let h = fn z x ->
    let t0 = Box x
    let t1 = Box t0
    let t2 = Box t1
    let t3 = Box t2
    let t4 = Box t3
    let t5 = Box t4
    let t6 = Box t5
    let t7 = Box t6
    let t8 = Box t7
    let t9 = Box t8
    let t10 = Box t9
    let s = same z t10
    same x t10
  0

main : Unit -> <IO> Unit
main () = println "x"
