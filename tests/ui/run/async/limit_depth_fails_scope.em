-- stack: 8388608
-- spawnしたタスクの深さの超過はスコープの失敗になり、スコープが`ResourceLimit`のIOの失敗として起こし直す
-- (docs/spec/stdlib.md の「`std.Async`」)。
import std.Async (Async)
import std.String

spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)

dive : Int -> <Panic> Int
dive n =
  let label = show n
  let below = dive (n + 1)
  below + String.byte_length label

body : Unit -> <IO, Panic, Async> Int
body () =
  Async.spawn (fn () ->
    let _ = spin 40
    let n = dive 0
    println "unreachable \{show n}")
  let _ = spin 40
  1

main : Unit -> <IO, Panic, Async> Unit
main () =
  match try_io (fn () -> Async.scope (fn _ -> body ())) with
    | Ok n -> println "unreachable \{show n}"
    | Err e -> println "run failed: \{show e.kind}: \{e}"
