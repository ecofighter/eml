-- E2001: an arrow that reaches a call result through a type argument is not opened, so `id2 f` keeps
-- the pure type `Int -> Int` of the parameter `f`.
apply1 : (Int -> <IO> Int) -> <IO> Int
apply1 g = g 1

id2 : a -> a
id2 x = x

through : (Int -> Int) -> <IO> Int
through f = apply1 (id2 f)

main : Unit -> <IO> Unit
main () = println (show (through (fn x -> x)))
