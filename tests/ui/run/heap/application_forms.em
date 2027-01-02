-- `finish`の適用の形: 引数のラムダ、括弧の頭、引数の後の引数、入れ子の呼び出し、`use`。どれも
-- 新しい領域で走り、領域は適用が戻ると終わる (docs/spec/types.mdの「隠した領域」)
import std.Arena (Heap, Region, NewArena (..), finish, ref, get, set)

count : Region h -> <Heap h, Panic> Int
count rg =
  let r = ref rg 1
  set r (get r + 1)
  get r

with_use : Unit -> <Panic> Int
with_use () =
  let New own = Arena.new ()
  use rg <- finish own
  let r = ref rg 40
  set r (get r + 2)
  get r

main : Unit -> <IO, Panic> Unit
main () =
  println (show (let New own = Arena.new () in finish own (fn rg -> get (ref rg 10))))
  println (show (let New own = Arena.new () in finish own (fn rg -> count rg)))
  println (show (let New own = Arena.new () in finish own (fn rg -> count rg)))
  println (show ((let New own = Arena.new () in finish own (fn rg -> fn x -> x + 1)) 3))
  println (show ((let New own = Arena.new () in finish own (fn rg -> fn x -> x * 2)) 4))
  println (show (with_use ()))
