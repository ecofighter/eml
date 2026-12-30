-- 資源を持たない`Lin`の構造体と関数の組を返す。
data D : Lin =
  | K Int Int

f : Int -> <Panic> (Int -> Int, D)
f n = if n == 0 then (fn x -> x, K 1 2) else f (n - 1)

main : Unit -> <IO, Panic> Unit
main () =
  let (g, K a b) = f 3
  println (show (g a + b))
