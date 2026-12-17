-- E2026: `fn`の節が操作の型変数`a`の値を状態に入れる。次の`xchg`はそれを別の`a`の値として受け取る
effect X where
  xchg : a -> Option a

body : Unit -> <X, IO> Unit
body () =
  let _ = xchg 1
  match xchg "s" with
    | Some s -> println s
    | None -> println "none"

main : Unit -> <IO, Panic> Unit
main () =
  handle body () from None with
    | fn xchg x st -> (st, Some x)
    | return v st -> v
