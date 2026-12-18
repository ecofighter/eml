-- E2024: セルを外の`State`の状態に入れると、`run_heap`の後で状態から取り出せる。適用の場所のrowの`State`が`h1`を
-- 運ぶ
import std.Heap (run_heap, new)
import std.State

main : Unit -> <IO, Panic> Unit
main () =
  let n = State.eval None (fn () ->
    run_heap (fn () -> State.put (Some (new 1)))
    0)
  println (show n)
