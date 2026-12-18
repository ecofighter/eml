-- 上書きする、参照を数えるフィールドを読む更新は、古い値を分けて読む。レコードは葉が7語で、構造体にならない。
-- 同じフィールドを2回読む形、更新の後で元の値を使う形、分岐のある形、同じ道の入れ子の更新、元の値をそのまま渡す形、
-- 閉包に捕まえる形、型引数を持つ形、`match`を通して読む形の出力を確かめる。分けても値は分けない更新と同じである。
import std.List as List

data S =
  | S { name : String, items : List Int, n : Int, tag : String, p1 : Int, p2 : Int, p3 : Int }

data G a =
  | G { item : a, rest : List a, k : Int, k2 : Int, k3 : Int, k4 : Int, k5 : Int }

twice : S -> <Panic> S
twice s = { s | items = 1 :: s.items, name = s.name ++ "!", n = List.length s.items }

later : S -> <Panic> S
later s =
  let t = { s | items = 2 :: s.items, n = s.n + 1 }
  { t | name = s.name ++ t.name }

branchy : Bool -> S -> <Panic> S
branchy b s = { s | n = s.n + 1, items = if b then 3 :: s.items else s.items, name = if b then "x" else s.name }

nested : S -> <Panic> S
nested s = { s | items = 4 :: s.items, n = ({ s | n = List.length s.items }).n }

whole : S -> <Panic> S
whole s = { s | items = 5 :: s.items, n = size s }

size : S -> <Panic> Int
size s = List.length s.items

captured : S -> <Panic> S
captured s = { s | items = 6 :: s.items, n = (fn x -> x + List.length s.items) 1 }

generic : G a -> G a
generic g = { g | rest = g.item :: g.rest }

swap2 : G Int -> G Int
swap2 g = { g | rest = [], item = match g.rest with
                                  | x :: _ -> x
                                  | [] -> g.item }

show_s : S -> <Panic> String
show_s s = "\{s.name} \{show s.items} \{s.n} \{s.tag}"

main : Unit -> <IO, Panic> Unit
main () =
  let s = S { name = "a", items = [0], n = 0, tag = "t", p1 = 0, p2 = 0, p3 = 0 }
  println (show_s (twice s))
  println (show_s (later s))
  println (show_s (branchy True s))
  println (show_s (branchy False (twice (twice s))))
  println (show_s (nested s))
  println (show_s (whole s))
  println (show_s (captured s))
  println (show_s s)
  let g = generic (G { item = 7, rest = [8], k = 1, k2 = 0, k3 = 0, k4 = 0, k5 = 0 })
  println (show g.rest)
  let h = generic (G { item = "p", rest = ["q"], k = 1, k2 = 0, k3 = 0, k4 = 0, k5 = 0 })
  println (show h.rest)
  println (show (swap2 g).item)
