-- A projection puts no constraint on the field it takes, so a function that only takes `v` keeps `a` free to be linear.
-- The same holds for the element of a tuple.
data Tagged a = | Tagged { v : a, tag : Int }

value : Tagged a -> a
value t = t.v

first : (a, Int) -> a
first p = p.0

f : (once Unit -> Int) -> Int
f k = (value (Tagged { v = k, tag = 1 })) ()

g : (once Unit -> Int) -> Int
g k = (first (k, 1)) ()

main : Unit -> <IO> Unit
main () =
  println (show (f (fn () -> 3)))
  println (show (g (fn () -> 4)))
