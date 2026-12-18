-- `pfib.em`と同じ`par`の再帰を、カットオフ20で動かす。forkするのは20以上の呼び出しだけで、子はそれぞれ`fib`の
-- 逐次の仕事を持つ。釣り合った再帰の速さの伸びを測る行である (docs/implementation/benchmarks.mdの「基準のプログラム」)。
-- 引数がなければ大きさ20 (回数のテストと`bench/run.sh`の大きさ)、引数があれば何であれ大きさ30で動く。
import std.Par
import std.Env

fib : Int -> <Panic> Int
fib n = if n < 2 then n else fib (n - 1) + fib (n - 2)

pfib : Int -> Int -> <Panic> Int
pfib cutoff n =
  if n < cutoff then fib n
  else
    let (a, b) = Par.par (fn () -> pfib cutoff (n - 1)) (fn () -> pfib cutoff (n - 2))
    a + b

size : Unit -> <IO, Panic> Int
size () =
  match Env.args () with
    | Nil -> 20
    | _ -> 30

main : Unit -> <IO, Panic> Unit
main () = println (show (pfib 20 (size ())))
