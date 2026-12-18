-- bench/prof/deep.emと同じ繰り返しを、メインのworkerで動かす。メインのworkerはプロセスの最初のスレッドにあるので、
-- 登録したスタックの下端がスタックの伸びに付いていくかを試す (docs/implementation/profiling.mdの「限り」)。
import std.Async (Async)

depth : Int -> <Panic> Int
depth n = if n == 0 then 0 else 1 + depth (n - 1)

rounds : Int -> Int -> <Panic> Int
rounds k acc = if k == 0 then acc else rounds (k - 1) (acc + depth 100000)

main : Unit -> <IO, Panic, Async> Unit
main () = println (show (Async.scope (fn _ -> Async.run_on_main (fn () -> rounds 3000 0))))
