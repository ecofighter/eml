-- `run_on_main`はメインのworkerで動かした関数の値を返す。値は待つ側のタスクに戻る
-- (docs/spec/stdlib.mdの「`std.Async`」の「メインのworker」)。
import std.Async (Async)

spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)

body : Unit -> <IO, Panic, Async> Unit
body () =
  let t = Async.start (fn () -> spin 40 + 1)
  let _ = spin 40
  let n = Async.run_on_main (fn () -> spin 40 + 20)
  let m = Async.await t
  println "main worker: \{show n}"
  println "plain task: \{show m}"

main : Unit -> <IO, Panic, Async> Unit
main () =
  Async.scope (fn _ -> body ())
  let k = Async.scope (fn _ -> Async.run_on_main (fn () -> 7))
  println "after run: \{show k}"
