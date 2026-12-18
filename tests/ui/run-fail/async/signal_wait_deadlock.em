-- テストの driver の run では、予定のないシグナルは来ないので、シグナルだけを待つ run はデッドロックになる
-- (docs/spec/io.md の「時計と driver」)。
import std.Async
import std.Signal

spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  println "before"
  Async.scope (fn _ ->
    let t = Async.start (fn () -> Signal.wait Signal.Terminate)
    let _ = spin 40
    Async.await t)
  println "unreachable"
