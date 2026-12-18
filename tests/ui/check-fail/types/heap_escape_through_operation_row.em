-- E2026: `Heap h1`を持つ閉包が操作のrow変数`e`を通って`run_heap`の外へ出る
import std.Heap (run_heap, new, get)

effect R where
  xchg : (Unit -> <e> Int) -> Option (Unit -> <e> Int)

site : Int -> <R, Panic> Int
site n = run_heap (fn () ->
  let r = new n
  match xchg (fn () -> get r) with
    | Some old -> old ()
    | None -> 0)

main : Unit -> <IO, Panic> Unit
main () =
  let v = handle site 1 + site 2 from None with
    | fn xchg f st -> (st, Some f)
    | return v st -> v
  println (show v)
