-- まれに盗む行: `fib 26`の逐次の仕事の後に、`fib 18`の2つの子の`par`を1つ置くことを1,000回繰り返す。
import Std.Par

fib : Int -> <Panic> Int
fib n = if n < 2 then n else fib (n - 1) + fib (n - 2)

loop : Int -> Int -> <Panic> Int
loop i acc =
  if i == 0 then acc
  else
    let s = fib 26
    let (a, b) = Par.par (fn () -> fib 18) (fn () -> fib 18)
    loop (i - 1) (acc + s + a + b)

main : Unit -> <IO, Panic> Unit
main () = println (show (loop 1000 0))
