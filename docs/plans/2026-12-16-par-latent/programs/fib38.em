-- `fib 38`。関数の呼び出しと`Int`の算術だけで、何もforkしない。
fib : Int -> <Panic> Int
fib n = if n < 2 then n else fib (n - 1) + fib (n - 2)

main : Unit -> <IO, Panic> Unit
main () = println (show (fib 38))
