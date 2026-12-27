-- E3004: a field whose type holds several linear parts is reported once for each projection that leaves it behind.
data P a b c = | P { two : (a, b), three : (a, b, c), last : c, n : Int }
data Q a = | Q { mixed : (once Unit -> Unit, a), n : Int }

-- Each lambda captures its own linear value, so the arguments of `P` have different Kinds.
several : (once Unit -> Int) -> (once Unit -> Int) -> (once Unit -> Int) -> Int
several j k l =
  let (a, b, c) = (fn () -> j (), fn () -> k (), fn () -> l ())
  let (d, e, f) = (fn () -> 1, fn () -> 2, fn () -> 3)
  (P { two = (a, b), three = (d, e, c), last = f, n = 1 }).n

-- The arguments have the same linear Kind.
same : P (once Unit -> Int) (once Unit -> Int) (once Unit -> Int) -> Int
same p = p.n

-- One field holds a linear type of the declaration and a linear argument.
constant : Q (once Unit -> Int) -> Int
constant q = q.n

main : Unit -> <IO> Unit
main () = println "ok"
