-- fixtures: only runnable through the test harness
-- fixture ids: 1060..1061
-- `blocking`のCの関数を待つ間、タスクは生きた領域を2つ持って止まる。同じタスクが再開するので、答えを受けた後も2つの
-- 領域のセルを読み書きできる。ほかのタスクの領域とは混ざらない。

import std.Async (Async)
import std.Arena (Heap, Ref, NewArena (..), finish, ref, get, set)

extern "C" blocking symbol "fixture_add_i32" add : Int as int -> Int as int -> <IO, Panic, Async> Int as int

step : Ref h Int -> Int -> <Heap h, IO, Panic, Async> Int
step r n =
  let v = add (get r) n
  set r (get r + v)
  get r

job : Int -> <IO, Panic, Async> Int
job n = let New own = Arena.new () in finish own (fn a ->
  let x = ref a n
  let New own = Arena.new ()
  let y = finish own (fn b ->
    let z = ref b 10
    let _ = step x 1
    let _ = step z (get x)
    get x * 100 + get z)
  get x + step x y)

main : Unit -> <IO, Panic, Async> Unit
main () =
  let a = Async.start (fn () -> job 1)
  let b = Async.start (fn () -> job 2)
  let c = job 3
  println (show (Async.await a))
  println (show (Async.await b))
  println (show c)
