-- E3004: the Kind of a discarded field follows the type argument of the record.
data R a = | R { f0 : a, f1 : a }

f : (once Unit -> Int) -> (once Unit -> Int) -> Int
f k l = (R { f0 = k, f1 = l }).f0 ()

main : Unit -> <IO> Unit
main () = println "ok"
