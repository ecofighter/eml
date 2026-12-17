-- E2026: 節が操作の型変数`a`を、handleの外で束縛した局所変数の型と結ぶ。ラムダの引数`seen`の型が`a`になる
effect Put where
  put : a -> Unit

body : Unit -> <Put> Unit
body () =
  put 1
  put "s"

main : Unit -> <IO, Panic> Unit
main () =
  let check = fn seen ->
    handle body () with
      | fn put x ->
        let _ = [x, seen]
        ()
  println "done"
