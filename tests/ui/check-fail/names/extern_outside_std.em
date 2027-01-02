-- E1033: `extern` is only allowed in the standard library, and using the declaration adds no other error.
extern shout : String -> String

-- a label of the refused effect names no region, so the call below is not undecided
extern effect S a

one : Option x -> (Unit -> <S x> Int) -> Int
one o f = 1

g : (Unit -> <S Int> Int) -> Int
g f = one None f

main : Unit -> <IO> Unit
main () = println (shout "hi")
