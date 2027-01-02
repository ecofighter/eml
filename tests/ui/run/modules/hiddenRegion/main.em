-- 別のモジュールの`data`の型引数が領域かは公開され、その`data`を通して領域を隠せる (docs/spec/types.mdの「隠した領域」)
import std.Arena (Heap, NewArena (..), finish)
import Store (Table(..), Holder, Kept(..), hold, make, total)

data Both = | forall h. Both (Table h) (Holder h)

same : Both -> Bool
same (Both (Table c cs) _) = match cs with
  | [d] -> c == d
  | _ -> False

kept : Kept -> Bool
kept (Kept (Table c _)) = c == c

main : Unit -> <IO, Panic> Unit
main () =
  println (show (let New own = Arena.new () in finish own (fn r ->
    let t = make r 41
    let b = Both t (hold r)
    let ok = same b && kept (Kept t)
    (ok, total t))))
