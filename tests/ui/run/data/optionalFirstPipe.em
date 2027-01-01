-- 最初のコンストラクタの前の`|`は省ける (docs/spec/grammar.mdの「文法」)
data A = A Int
data B = B Int | C deriving (Eq, Show)
data P = P { x : Int, y : Int }
data I = Int :+ Int
data S = Circle Int
  | Rect Int Int
data D
  = E Int
  | F
data G =
  G1 Int
  | G2
  deriving (Show)
data H =
  H { h : Int }
data Old = | O1 | O2
data Old2 =
  | Q1
  | Q2
data L = L
  { l : Int
  }

main : Unit -> <IO> Unit
main () =
  println (show (B 1))
  println (show (G1 2))
  let p = P { x = 3, y = 4 }
  println (show p.x)
  match Rect 5 6 with
    | Circle a -> println (show a)
    | Rect a _ -> println (show a)
