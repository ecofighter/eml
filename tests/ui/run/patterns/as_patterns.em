-- `as`パターンは、左の選択肢の全体に名前を付ける。名前は中のパターンと同じ値を受ける
-- (docs/spec/expressions.md の「orパターンと`as`パターン」)。
data Option a =
  | None
  | Some a
  deriving (Show)

data Point = | Point { x : Int, y : Int }
  deriving (Show)

-- `y :: _ as rest`は`(y :: _) as rest`である
dedup : List Int -> List Int
dedup xs = match xs with
  | x :: (y :: _ as rest) -> if x == y then dedup rest else x :: dedup rest
  | short -> short

-- 入れ子の`as`。外の`as`は欄の全体を受ける
firsts : List (Option Int) -> List (Option Int)
firsts xs = match xs with
  | (Some n as o) :: _ as l -> o :: Some n :: l
  | _ -> []

-- 等式の引数とラムダの引数では括弧に入れる
origin : Point -> String
origin (Point { x = 0 } as p) = "on the y axis: \{show p}"
origin p = show p

main : Unit -> <IO, Panic> Unit
main () =
  println (show (dedup [1, 1, 2, 3, 3, 3, 4]))
  println (show (firsts [Some 1, None, Some 3]))
  println (show (firsts [None]))
  println (origin (Point 0 5))
  println (origin (Point 2 5))
  let (a, _) as pair = (10, 20)
  let (_, b) = pair
  println (show (a + b))
  let twice = fn (n as m) -> n + m
  println (show (twice 21))
