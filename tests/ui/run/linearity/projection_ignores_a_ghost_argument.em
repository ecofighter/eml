-- A type argument that does not affect the Kind of a data type may be linear: the field `ghost` of type
-- `Ghost (once Unit -> Int)` is unrestricted, so a projection may leave it behind.
data Ghost a = | Ghost (Unit -> a)
data R a = | R { ghost : Ghost a, count : Int }

count : R (once Unit -> Int) -> Int
count r = r.count

main : Unit -> <IO> Unit
main () = println (show (count (R { ghost = Ghost (fn () -> fn () -> 1), count = 7 })))
