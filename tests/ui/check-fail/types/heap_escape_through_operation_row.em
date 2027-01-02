-- E2026: `Heap h1`を持つ閉包が操作のrow変数`e`を通って`finish`の外へ出る
import std.Arena (NewArena (..), finish, ref, get)

effect R where
  xchg : (Unit -> <e> Int) -> Option (Unit -> <e> Int)

site : Int -> <R, Panic> Int
site n = let New own = Arena.new () in finish own (fn rg ->
  let r = ref rg n
  match xchg (fn () -> get r) with
    | Some old -> old ()
    | None -> 0)

main : Unit -> <IO, Panic> Unit
main () =
  let v = handle site 1 + site 2 from None with
    | fn xchg f st -> (st, Some f)
    | return v st -> v
  println (show v)
