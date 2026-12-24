-- 射影は読むフィールドだけを取り出す。線形なフィールドは値を`release`して移り、線形な値のフィールドは値を`drop`する
-- 前に写す。走査する語と生の語が交互に並ぶ値でも、どのフィールドも自分の位置から読む。どの関数も自分を呼ぶので
-- 展開されず、射影は既知の値として消えずに残る。
data Res : Lin =
  | Spent
  | Res Int

consume : Res -> Int
consume r = match r with
  | Spent -> 0
  | Res n -> n

data Job = | Job { name : String, res : Res, a : Int, b : Int, c : Int, d : Int, e : Int }

data Ledger : Lin = | Ledger { items : List Int, a : Int, b : Int, c : Int, d : Int, e : Int, f : Int }

data R = | R { a : Int, b : String, c : Int, d : String, e : Int, f : String, g : Int }

take : Int -> Job -> <Panic> Res
take n j = if n > 0 then take (n - 1) j else j.res

items : Int -> Ledger -> <Panic> (List Int, List Int)
items n l = if n > 0 then items (n - 1) l else
  let xs = l.items
  (xs, xs)

third : Int -> (String, String, String, String, String, String, String) -> <Panic> String
third n t = if n > 0 then third (n - 1) t else t.2

make : Int -> <Panic> R
make n = if n > 0 then make (n - 1) else R { a = 1, b = "two", c = 3, d = "four", e = 5, f = "six", g = 7 }

main : Unit -> <IO, Panic> Unit
main () =
  println (show (consume (take 1 (Job { name = "build", res = Res 42, a = 1, b = 2, c = 3, d = 4, e = 5 }))))
  let (xs, ys) = items 1 (Ledger { items = [1, 2], a = 1, b = 2, c = 3, d = 4, e = 5, f = 6 })
  println (show xs)
  println (show ys)
  println (third 1 ("a", "b", "c", "d", "e", "f", "g"))
  let r = make 1
  println (show r.a)
  println r.b
  println (show r.c)
  println r.d
  println (show r.e)
  println r.f
  println (show r.g)
