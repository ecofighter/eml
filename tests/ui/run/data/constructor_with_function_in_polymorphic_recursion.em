-- 閉包を持つコンストラクタの値を、多相再帰の関数の型変数の引数に渡す。引数は一様な位置なので、呼ばれる関数は値の形に
-- ついて特殊化しない (docs/spec/core-ir.mdの「`con` の値の形についての特殊化」)
data Box a = | Box a

nest : Int -> a -> <Panic> a
nest n x = if n == 0 then x else unnest (n - 1) x

unnest : Int -> a -> <Panic> a
unnest n x = match nest n (Box x) with
  | Box y -> y

main : Unit -> <IO, Panic> Unit
main () =
  let k = 5
  let Box f = nest 3 (Box (fn y -> y + k))
  println (show (f 1))
