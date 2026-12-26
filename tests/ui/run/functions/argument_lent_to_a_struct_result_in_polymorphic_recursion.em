-- 引数を読むだけで組を返す関数を、多相再帰の関数に値として渡す。直接の呼び出しは、開いた後は複数の値を束縛する。その形でも、
-- 貸した`poly`の値を呼び出しの後で手放す (docs/spec/lir.mdの「Perceus」)
data Box a = | Box a

ai : Int -> (a -> <Panic> b) -> a -> <Panic> b
ai n f x = if n == 0 then f x else ai (n - 1) (fn (Box y) -> f y) (Box x)

ends : List Int -> <Panic> (Int, Int)
ends xs = match xs with
  | [] -> (0, 0)
  | x :: r -> (x, len r)

len : List Int -> <Panic> Int
len xs = match xs with
  | [] -> 0
  | _ :: r -> 1 + len r

two : Int -> (a -> <Panic> (Int, Int)) -> a -> <Panic> Int
two n f x =
  if n == 0 then
    let (a, b) = f x
    a * 10 + b
  else two (n - 1) (fn (Box y) -> f y) (Box x)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (ai 2 ends [4, 5]))
  println (show (two 2 ends [4, 5]))
