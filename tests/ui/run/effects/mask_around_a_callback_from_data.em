-- 渡す関数の値をデータから取り出すので、`mask`の付いた呼び出しは`apply`のまま残る。その`mask`も、特殊化で消えたhandlerの
-- evidenceを探さない。

effect S where
  put : Int -> Unit

data Box =
  | Box (Unit -> <IO> Unit)

inner : (Unit -> <e> Unit) -> <S | e> Unit
inner p = p ()

open : Box -> <S, IO> Unit
open b =
  match b with
    | Box p -> inner p

pick : Int -> Box
pick n =
  if n == 0 then Box (fn () -> println "zero") else Box (fn () -> println "more")

run : Box -> <S, IO> Unit
run b =
  open b
  println "after"

main : Unit -> <IO> Unit
main () =
  let b = pick 3
  handle run b with
    | fn put x -> println "p"
