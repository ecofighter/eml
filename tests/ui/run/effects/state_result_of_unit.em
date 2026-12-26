-- 多相再帰の関数の結果が`()`か、`()`を含む組である。状態を渡す形の複製の結果は一様な形で返り、呼ぶ側の変数の形で受ける
-- (docs/spec/core-ir.mdの「handler の複製」)
effect Tick where
  tick : Unit -> Unit

data Box a = | Box a

nest : Int -> a -> <Tick, Panic> a
nest n x =
  tick ()
  if n == 0 then x
  else match nest (n - 1) (Box x) with
    | Box y -> y

work : Int -> <Tick, Panic> Int
work n =
  let u = nest n ()
  let (a, v) = nest n (n, ())
  tick ()
  let w = nest n (u, v)
  match w with
    | ((), ()) -> a

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle work 4 from () with
    | return x s -> (x, s)
    | fn tick () s -> ((), s)
  println (show r)
  let q = handle work 3 from 0 with
    | return x s -> (x, s)
    | fn tick () s -> ((), s + 1)
  println (show q)
