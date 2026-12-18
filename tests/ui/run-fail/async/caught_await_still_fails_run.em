-- `await`の周りで失敗を捕まえても、スコープの失敗は残り、スコープが起こし直す。IOの失敗の種類は`await`を通っても
-- 残る。失敗した子が本体も取り消すので、`shield` の中で待ち、待ち始めが子の失敗の前か後かによらず子の失敗を受け取る
-- (docs/spec/stdlib.md の「取り消し」)。
import std.Async (Async)

spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)

body : Unit -> <IO, Panic, Async> Unit
body () =
  let t = Async.start (fn () ->
    let _ = spin 40
    (fail_io TimedOut "too slow" : Int))
  let _ = spin 40
  match try_io (fn () -> Async.shield (fn () -> Async.await t)) with
    | Ok n -> println "ok \{show n}"
    | Err e -> println "caught \{show e.kind}: \{e}"

main : Unit -> <IO, Panic, Async> Unit
main () =
  println "before"
  Async.scope (fn _ -> body ())
  println "unreachable"
