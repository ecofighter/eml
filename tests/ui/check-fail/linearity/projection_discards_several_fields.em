-- E3004: every linear field a projection leaves behind is reported by name, whether the fields share a type parameter
-- or not, and once for each projection that leaves it behind.
data R a b = | R { a0 : a, b0 : b, both : (a, b), n : Int, a1 : a, log : once Unit -> Unit }

-- One parameter is linear: `b0` stays unrestricted.
one : R (once Unit -> Int) Int -> Int
one r = r.n

-- Both parameters have the same linear Kind.
two : R (once Unit -> Int) (once Unit -> Int) -> Int
two r = r.n

-- Two projections of one value leave different fields behind.
twice : R (once Unit -> Int) Int -> <Panic> Int
twice r = r.a0 () + r.a1 ()

-- The elements of a tuple are reported by number.
tuple : (once Unit -> Int, Int, once Unit -> Int) -> Int
tuple t = t.0 ()

main : Unit -> <IO> Unit
main () = println "ok"
