-- `run_heap`の適用の形: 引数のラムダ、括弧の頭、トップレベルの関数、引数の後の引数、入れ子の呼び出し、`use`。どれも
-- 新しい領域で走り、領域は適用が戻ると終わる (docs/spec/types.mdの「`run_heap`の適用」)
import std.Heap (Heap, run_heap, new, get, set)

count : Unit -> <Heap h, Panic> Int
count () =
  let r = new 1
  set r (get r + 1)
  get r

with_use : Unit -> <Panic> Int
with_use () =
  use run_heap
  let r = new 40
  set r (get r + 2)
  get r

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run_heap (fn () -> get (new 10))))
  println (show ((run_heap) count))
  println (show (run_heap count))
  println (show (run_heap (fn () -> fn x -> x + 1) 3))
  println (show ((run_heap (fn () -> fn x -> x * 2)) 4))
  println (show (with_use ()))
