-- E2026: `Ref`が操作の型変数を通って`finish`の外へ出る。外の節が状態に入れると、同じ地点の次の適用が、前の
-- 適用の終わった領域の`Ref`を受け取る
import std.Arena (NewArena (..), finish, ref, get)

effect X where
  xchg : a -> Option a

site : Int -> <X, Panic> Int
site n = let New own = Arena.new () in finish own (fn rg ->
  let r = ref rg n
  match xchg r with
    | Some old -> get old
    | None -> 0)

main : Unit -> <IO, Panic> Unit
main () =
  let v = handle site 1 + site 2 from None with
    | fn xchg x st -> (st, Some x)
    | return v st -> v
  println (show v)
