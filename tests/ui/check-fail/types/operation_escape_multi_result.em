-- E2026: `multi`の節が、操作の型変数`a`の値をhandle式の値にする。状態がなくても、2度目の再開の結果が1度目の
-- `perform`に戻り、別の`a`の値として読まれる
effect X where
  multi xchg : a -> Option a

body : Unit -> <X, IO> Unit
body () =
  match xchg "s" with
    | Some s -> println s
    | None ->
      let _ = xchg 1
      ()

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle body () with
    | ctl xchg x k -> match k None with
      | Some y -> k (Some y)
      | None -> Some x
    | return v -> None
  println "done"
