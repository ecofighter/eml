-- E2024: セルを外のchannelで送ると、受け手が`run_heap`の後で受け取れる
import std.Async
import std.Chan
import std.Heap (run_heap, new)

main : Unit -> <IO, Panic, Async.Async> Unit
main () =
  let c = Chan.new 1
  run_heap (fn () ->
    let _ = Chan.send (new 1) c
    ())
  println "x"
