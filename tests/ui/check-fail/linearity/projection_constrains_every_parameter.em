-- E3001: a field that holds two type variables is discarded, so neither may be linear.
data P a b = | P { pair : (a, b), n : Int }

count : P a b -> Int
count p = p.n

f : (once Unit -> Int) -> Int
f k = count (P { pair = (k, 1), n = 0 })

g : (once Unit -> Int) -> Int
g k = count (P { pair = (1, k), n = 0 })

main : Unit -> <IO> Unit
main () = println "ok"
