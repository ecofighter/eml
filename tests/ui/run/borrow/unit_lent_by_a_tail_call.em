-- `Unit`の変数を、末尾呼び出しで貸された引数へ渡す。
effect E where
  op : Int -> Unit

wrap : Int -> a -> <Panic> List a
wrap n x = if n > 100 then wrap (n - 1) x else []

q : Int -> a -> <Panic> Int
q n x =
  if n <= 0 then n
  else if n == 1 then 1 + q (n - 1) (wrap n x)
  else q (n - 1) x

unit : Int -> Unit -> <Panic> Unit
unit n u = if n > 50 then unit (n - 1) u else u

j : Int -> Unit -> <Panic> Int
j n v =
  if n > 60 then j (n - 1) v
  else
    let u = unit n v
    q n u

main : Unit -> <IO, Panic> Unit
main () =
  println (show (j 70 ()))
  println (show (j 1 ()))
