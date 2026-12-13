import Std.String as String
-- 共有のレコードを更新する。`replicate`が同じレコードを何度も並べるので、`update`に届く値は静的には最後の使いで、
-- 実行時には共有である。読んで消費する上書きのフィールド (`items`)、読まない上書きのフィールド (`log`)、残すフィールド
-- (`name`) を持つ
data Stats =
  | Stats { items : List Int, log : List Int, name : String, count : Int, a : Int, b : Int, c : Int }

update : Stats -> Int -> <Panic> Stats
update st x = { st | items = x :: st.items, count = st.count + String.byte_length st.name, name = "n" }

weigh : Stats -> <Panic> Int
weigh st =
  match st.items with
    | x :: _ -> x + st.count + String.byte_length st.name
    | [] -> st.count

replicate : Int -> Stats -> List Stats -> <Panic> List Stats
replicate n st acc = if n == 0 then acc else replicate (n - 1) st (st :: acc)

total : List Stats -> Int -> Int -> <Panic> Int
total sts n acc =
  match sts with
    | st :: rest -> total rest (n + 1) (acc + weigh (update st n))
    | [] -> acc

main : Unit -> <IO, Panic> Unit
main () =
  let base = Stats { items = [1, 2, 3], log = [4, 5], name = "base", count = 0, a = 0, b = 0, c = 0 }
  println (show (total (replicate 100000 base []) 0 0))
