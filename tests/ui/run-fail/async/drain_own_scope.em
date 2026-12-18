-- `s` に属するタスクが `shield` の中で `drain_within` を呼ぶと、自分の終わりを待つことになり、どのタスクも進めない。
-- 実行時エラー `deadlock` で止まる (docs/spec/stdlib.md の「時間」、docs/spec/io.md の「時計と driver」)。
import std.Async (Async)

spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)

main : Unit -> <IO, Panic, Async> Unit
main () =
  println "before"
  Async.scope (fn _ ->
    Async.scope (fn s ->
      Async.spawn_in s (fn () -> Async.shield (fn () -> Async.drain_within 10 s))
      let _ = spin 40
      ()))
  println "unreachable"
