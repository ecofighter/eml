-- E3004: a `once` field is linear whatever the type argument of the record is.
data R a = | R { k : once Unit -> Unit, v : a }

f : R Int -> Int
f r = r.v

main : Unit -> <IO> Unit
main () = println "ok"
