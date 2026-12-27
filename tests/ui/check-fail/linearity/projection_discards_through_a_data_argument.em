-- E3004: the discarded field `p` has the data type `Box a`, whose Kind follows the first type argument of the record.
data Box a = | Box a
data P a b = | P { p : Box a, q : b }

f : (once Unit -> Int) -> Int
f k = (P { p = Box k, q = 1 }).q

main : Unit -> <IO> Unit
main () = println "ok"
