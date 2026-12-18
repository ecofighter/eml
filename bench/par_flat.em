-- 定数の2つの子を持つ平らな`par`を回すループ。子にはほとんど仕事がなく、この行はforkとjoinの道そのものの費用になる
-- (docs/implementation/benchmarks.mdの「基準のプログラム」)。引数がなければ100,000回 (回数のテストと`bench/run.sh`の
-- 大きさ)、引数があれば何であれ1,000,000回回す。
import std.Par
import std.Env

loop : Int -> Int -> <Panic> Int
loop i acc =
  if i == 0 then acc
  else
    let (a, b) = Par.par (fn () -> 1) (fn () -> 2)
    loop (i - 1) (acc + a + b)

size : Unit -> <IO, Panic> Int
size () =
  match Env.args () with
    | Nil -> 100000
    | _ -> 1000000

main : Unit -> <IO, Panic> Unit
main () = println (show (loop (size ()) 0))
