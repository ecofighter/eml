-- `Async.scope`はその本体が始めたすべてのタスクを、待たない孫も含めて待ってから戻る (docs/spec/stdlib.mdの「`std.Async`」)。
import std.Async (Async)

spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)

body : Unit -> <IO, Panic, Async> Unit
body () =
  Async.spawn (fn () ->
    Async.spawn (fn () ->
      let _ = spin 40
      println "grandchild")
    let _ = spin 40
    ())
  let _ = spin 40
  ()

main : Unit -> <IO, Panic, Async> Unit
main () =
  Async.scope (fn _ -> body ())
  println "after run"
