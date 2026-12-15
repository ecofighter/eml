-- `bench/pfib.em`と同じ`par`の再帰を、カットオフ20、大きさ40で動かす。forkするのは20以上の呼び出しだけである。
import Std.Par

fib : Int -> <Panic> Int
fib n = if n < 2 then n else fib (n - 1) + fib (n - 2)

pfib : Int -> Int -> <Panic> Int
pfib cutoff n =
  if n < cutoff then fib n
  else
    let (a, b) = Par.par (fn () -> pfib cutoff (n - 1)) (fn () -> pfib cutoff (n - 2))
    a + b

main : Unit -> <IO, Panic> Unit
main () = println (show (pfib 20 40))
