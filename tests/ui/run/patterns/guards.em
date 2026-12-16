-- ガードは、腕のパターンが当たり、上のどの腕も選ばれなかった後にだけ走り、1回の`match`で多くても1度走る。
-- 偽なら下の腕へ進む (docs/spec/expressions.md の「ガード」)。ガードの中の`println`が、順と回数を示す。
data Shape =
  | Circle Int
  | Rect Int Int
  | Dot

seen : String -> Bool -> <IO> Bool
seen label b =
  println ("  guard " ++ label)
  b

-- 偽なら下の腕へ落ちる
area : Shape -> <IO, Panic> Int
area s = match s with
  | Circle r when seen "big circle" (r > 10) -> 1000
  | Circle r -> 3 * r * r
  | Rect w h when seen "square" (w == h) -> w * w
  | Rect w h -> w * h
  | Dot -> 0

-- リテラルの腕の後のガード
parity : Int -> <IO, Panic> String
parity n = match n with
  | 0 -> "zero"
  | m when seen "even" (m % 2 == 0) -> "even"
  | _ -> "odd"

-- タプルとガードの鎖
order : (Int, Int) -> <IO, Panic> String
order p = match p with
  | (a, b) when seen "less" (a < b) -> "less"
  | (a, b) when seen "greater" (a > b) -> "greater"
  | _ -> "equal"

-- 1行の形
sign : Int -> String
sign n = match n with | m when m > 0 -> "+" | m when m < 0 -> "-" | _ -> "0"

main : Unit -> <IO, Panic> Unit
main () =
  println (show (area (Circle 20)))
  println (show (area (Circle 2)))
  println (show (area (Rect 3 3)))
  println (show (area (Rect 2 5)))
  println (show (area Dot))
  println (parity 0)
  println (parity 4)
  println (parity 7)
  println (order (1, 2))
  println (order (3, 2))
  println (order (2, 2))
  println (sign 5 ++ sign (0 - 5) ++ sign 0)
