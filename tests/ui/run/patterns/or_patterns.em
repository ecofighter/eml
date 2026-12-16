-- orパターンは、選択肢のどれかに当たる値に当たる。どの選択肢も同じ変数を結び、腕の本体は1つである
-- (docs/spec/expressions.md の「orパターンと`as`パターン」)。
data Shape =
  | Circle Int
  | Square Int
  | Rect Int Int
  | Dot

data Side =
  | Left Int
  | Right Int

-- 違う位置の値を同じ名前で受ける
size : Shape -> Int
size s = match s with
  | Circle n | Square n | Rect n _ -> n
  | Dot -> 0

-- リテラルと1行の形
kind : Int -> String
kind n = match n with | 0 | 1 -> "small" | 2 | 3 | 4 -> "medium" | _ -> "large"

-- コンストラクタの中のorパターンと、選択肢の`as`と、全体に付ける`as`
describe : Option Shape -> String
describe o = match o with
  | Some (Circle _ as s | Square _ as s) -> "round or square: \{show (size s)}"
  | Some (Rect _ _ | Dot) as whole -> if is_some whole then "other" else "none"
  | None -> "nothing"

is_some : Option a -> Bool
is_some (Some _) = True
is_some None = False

-- 入れ子のorパターンと、等式とラムダと`let`の引数
weekend : String -> Bool
weekend ("sat" | ("sun" | "holiday")) = True
weekend _ = False

-- 節の継続の位置のorパターン。どの名前も同じ継続で、`k`と同じく再開する。2つ目の選択肢は届かないので E4004 の
-- 警告になる
effect Many where
  multi many : Unit -> Int

both : (Int -> <IO, Panic> Int) -> <IO, Panic> Int
both f = f 1 + f 2

main : Unit -> <IO, Panic> Unit
main () =
  println (show (size (Circle 3) + size (Square 4) + size (Rect 5 6) + size Dot))
  println (kind 1 ++ " " ++ kind 3 ++ " " ++ kind 9)
  println (describe (Some (Square 2)))
  println (describe (Some Dot))
  println (describe None)
  println (show (weekend "sun") ++ " " ++ show (weekend "holiday") ++ " " ++ show (weekend "mon"))
  let (Left r | Right r) = Right 7
  println (show r)
  let value = fn (Left v | Right v) -> v * 2
  println (show (value (Left 21)))
  let n =
    handle many () * 10 with
      | ctl many () (k | k) -> both k + k 3
  println (show n)
