-- カットオフ2の`pfib`の葉を、Cの`cos`の呼び出しに替えたもの。Cを呼ぶ前に輪のforkをすべて昇格するので、この行は、
-- 昇格したforkの道の費用を測る (docs/implementation/benchmarks.mdの「基準のプログラム」)。引数がなければ大きさ20
-- (回数のテストと`bench/run.sh`の大きさ)、引数があれば何であれ大きさ30で動く。
import std.Par
import std.Float
import std.Env

link on linux "libm.so.6"
link on macos "m"
link on windows "ucrtbase"

extern "C" pure symbol "cos" ccos : Float -> Float

pfib : Int -> <Panic> Float
pfib n =
  if n < 2 then ccos (Float.of_int n)
  else
    let (a, b) = Par.par (fn () -> pfib (n - 1)) (fn () -> pfib (n - 2))
    a + b

size : Unit -> <IO, Panic> Int
size () =
  match Env.args () with
    | Nil -> 20
    | _ -> 30

main : Unit -> <IO, Panic> Unit
main () = println (Float.to_fixed 3 (pfib (size ())))
