-- max-bytes: 4194304
-- 持ち主を持ち回り、周ごとに領域を開いてセルを作り続けるループは、メモリの上限で止まる。止まった周が開いていた2つの領域も漏れ
-- ない (docs/spec/scheduler.mdの「上限と割り込み」)
import std.Arena (Arena, Ref, NewArena (..), finish, ref, get)

grow : Arena h -> List (Ref h Int) -> Int -> <Panic> Int
grow a rs n =
  let (rs, a) = Arena.within a (fn rg ->
    let New b = Arena.new ()
    let v = finish b (fn inner -> get (ref inner n))
    ref rg v :: rs)
  grow a rs (n + 1)

main : Unit -> <IO, Panic> Unit
main () =
  println "before"
  let New a = Arena.new ()
  println (show (grow a [] 0))
