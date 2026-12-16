-- 等式のガードは腕のガードと同じ規則である。偽なら次の等式へ進む (docs/spec/declarations.md の「シグネチャと等式」)。
-- ガードの中の`println`が、順と回数を示す。
data Shape =
  | Circle Int
  | Rect Int Int
  | Dot

seen : String -> Bool -> <IO> Bool
seen label b =
  println ("  guard " ++ label)
  b

-- 偽なら次の等式へ落ちる
area : Shape -> <IO, Panic> Int
area (Circle r) when seen "big circle" (r > 10) = 1000
area (Circle r) = 3 * r * r
area (Rect w h) when seen "square" (w == h) = w * w
area (Rect w h) = w * h
area Dot = 0

-- 等式が1つでも、ガードの偽は次の等式がないことになる。ガードの外で覆われた形にする
clamp : Int -> Int
clamp n when n > 100 = 100
clamp n = n

-- 引数が複数でも、ガードは全部の引数を見る
order : Int -> Int -> <IO, Panic> String
order a b when seen "less" (a < b) = "less"
order a b when seen "greater" (a > b) = "greater"
order _ _ = "equal"

-- 演算子の等式
(<+>) : Int -> Int -> <Panic> Int
a <+> b when a > b = a - b
a <+> b = b - a

-- 引数のない等式。ガードは何も覆わないので、下に覆う等式が要る
answer : Int
answer when 1 < 2 = 42
answer = 0

fallback : Int
fallback when 2 < 1 = 42
fallback = 7

-- 型クラスの既定のメソッドとinstanceのメソッド
class Describe a where
  describe : a -> String
  describe _ when False = "never"
  describe _ = "thing"

instance Describe Int where
  describe n when n < 0 = "negative"
  describe 0 = "zero"
  describe _ = "positive"

instance Describe Bool

main : Unit -> <IO, Panic> Unit
main () =
  println (show (area (Circle 20)))
  println (show (area (Circle 2)))
  println (show (area (Rect 3 3)))
  println (show (area (Rect 2 5)))
  println (show (area Dot))
  println (show (clamp 500 + clamp 5))
  println (order 1 2)
  println (order 3 2)
  println (order 2 2)
  println (show (5 <+> 2) ++ " " ++ show (2 <+> 5))
  println (show answer ++ " " ++ show fallback)
  println (describe (0 - 3) ++ " " ++ describe 0 ++ " " ++ describe 7 ++ " " ++ describe True)
