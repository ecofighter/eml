-- E2026: `ctl`の節が、`k`に渡す次の状態に操作の型変数`a`の値を入れる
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
    | ctl xchg x k st -> k st (Some x)
    | return v st -> v
