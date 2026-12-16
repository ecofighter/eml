-- ガードは、orパターンと`as`パターンが結んだ名前を見る。orパターンの腕でガードが偽なら、同じ腕のほかの選択肢は
-- 試さずに次の腕へ進む (docs/spec/expressions.md の「ガード」)。
data Shape =
  | Circle Int
  | Square Int
  | Rect Int Int

seen : String -> Bool -> <IO> Bool
seen label b =
  println ("  guard " ++ label)
  b

size : Shape -> <IO, Panic> String
size s = match s with
  | Circle n | Square n when seen "round or square" (n > 5) -> "big"
  | Rect w _ as r when seen "wide" (w > 10) -> "wide \{show (area r)}"
  | other -> "small \{show (area other)}"

area : Shape -> <Panic> Int
area s = match s with
  | Circle n | Square n -> n * n
  | Rect w h -> w * h

-- 2つの選択肢がどちらも当たる値でも、ガードは1度だけ走る
both : (Int, Int) -> <IO, Panic> String
both p = match p with
  | (0, _) | (_, 0) when seen "zero" False -> "never"
  | (a, b) as q when seen "sum" (a + b == q.0 + q.1) -> "sum"
  | _ -> "rest"

main : Unit -> <IO, Panic> Unit
main () =
  println (size (Circle 9))
  println (size (Square 2))
  println (size (Rect 20 2))
  println (size (Rect 3 2))
  println (both (0, 0))
