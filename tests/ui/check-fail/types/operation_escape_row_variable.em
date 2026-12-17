-- E2026: 操作のrow変数`e`も節の外へ出られない。`e`を持つ関数を状態に入れると、次の`xchg`がそれを別の`e`の
-- 関数として受け取る
effect R where
  xchg : (Unit -> <e> Int) -> Option (Unit -> <e> Int)

body : Unit -> <R, IO, Panic> Unit
body () =
  let _ = xchg (fn () -> 1)
  match xchg (fn () -> 2) with
    | Some f -> println (show (f ()))
    | None -> println "none"

main : Unit -> <IO, Panic> Unit
main () =
  handle body () from None with
    | fn xchg f st -> (st, Some f)
    | return v st -> v
