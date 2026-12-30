-- 戻らない操作の結果の構造体を分ける。葉はダミーの定数になる。
data D =
  | K Int Bool

effect E where
  never stop : Unit -> z

f : Unit -> <E> Bool
f () =
  match (stop () : D) with
    | K a b -> b

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle f () with
    | ctl stop () -> False
  println (show r)
