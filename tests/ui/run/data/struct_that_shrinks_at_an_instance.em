-- フィールドの型が、宣言では構造体の大きさの上限を超え、instanceでは超えない。
data T a =
  | T a Int Int Int Int Int

data O a =
  | O (T a) Int

data W a =
  | W (O a) Int
  | N (O a)

f : Int -> W (Int, Int)
f n = W (O (T (n, n) 1 2 3 4 5) 6) 7

g : W a -> (O a, Int)
g w = match w with
  | W o n -> (o, n)
  | N o -> (o, 0)

main : Unit -> <IO, Panic> Unit
main () =
  let (O (T (a, b) c d e h i) j, k) = g (f 10)
  println (show [a, b, c, d, e, h, i, j, k])
