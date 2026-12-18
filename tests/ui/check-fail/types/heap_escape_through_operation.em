-- E2026: `Ref`が操作の型変数を通って`run_heap`の外へ出る。外の節が状態に入れると、同じ地点の次の適用が、前の
-- 適用の終わった領域の`Ref`を受け取る
import std.Heap (run_heap, new, get)

effect X where
  xchg : a -> Option a

site : Int -> <X, Panic> Int
site n = run_heap (fn () ->
  let r = new n
  match xchg r with
    | Some old -> get old
    | None -> 0)

main : Unit -> <IO, Panic> Unit
main () =
  let v = handle site 1 + site 2 from None with
    | fn xchg x st -> (st, Some x)
    | return v st -> v
  println (show v)
