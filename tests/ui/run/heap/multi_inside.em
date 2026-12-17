-- 領域の中の`multi`のhandlerは、再開をまたいで同じセルを見る。2度の再開がどちらも1つのセルを1増やすので`[1, 2]`に
-- なる。`multi`の継続は同じ領域のセルにも入れられる。セルから2度再開し、継続の中でも`new`を呼ぶ。継続が捕まえた
-- evidenceは領域に届かないので、領域を手放せばセルの継続も解放され、漏れは残らない
-- (docs/spec/types.mdの「`run_heap`の適用」)
import Heap (Heap, Ref, run_heap, new, get, set)
import List

effect Choose where
  multi choose : Unit -> Bool

bump : Ref h Int -> <Choose, Heap h, Panic> Int
bump r =
  let _ = choose ()
  let extra = new 100
  set r (get r + 1)
  get r + get extra - 100

shared : Unit -> <Panic> List Int
shared () = run_heap (fn () ->
  let r = new 0
  handle bump r with
    | ctl choose () k -> List.append (k True) (k False)
    | return x -> [x])

stored : Unit -> <Panic> List Int
stored () = run_heap (fn () ->
  let r = new 10
  let saved = new None
  let first = handle bump r with
    | ctl choose () k ->
      set saved (Some k)
      []
    | return x -> [x]
  match get saved with
    | Some k -> List.append first (List.append (k True) (k False))
    | None -> first)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (shared ()))
  println (show (stored ()))
