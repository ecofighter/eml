-- 釣り合わない`par`の入れ子。葉は`fib 36`と3つの`fib 33`である。
import Std.Par

fib : Int -> <Panic> Int
fib n = if n < 2 then n else fib (n - 1) + fib (n - 2)

main : Unit -> <IO, Panic> Unit
main () =
  let (abc, d) =
    Par.par
      (fn () ->
        let (ab, c) =
          Par.par
            (fn () ->
              let (a, b) = Par.par (fn () -> fib 36) (fn () -> fib 33)
              a + b)
            (fn () -> fib 33)
        ab + c)
      (fn () -> fib 33)
  println (show (abc + d))
