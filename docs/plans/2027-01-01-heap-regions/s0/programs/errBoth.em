f : Bogus -> Int
f x = 1

main : Unit -> <IO, Panic> Unit
main () = println (show (f (panic "x")))
