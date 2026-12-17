-- E2026: 節が操作の型変数`a`の値を、handleの外の`var`に代入する
effect Put where
  put : a -> Unit

body : Unit -> <Put> Unit
body () =
  put 1
  put "s"

main : Unit -> <IO, Panic> Unit
main () =
  var saved = None
  handle body () with
    | fn put x -> saved <- Some x
  println "done"
