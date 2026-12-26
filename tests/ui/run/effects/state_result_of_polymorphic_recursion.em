-- 状態つきのhandlerの経路の関数が、多相再帰の関数の結果を受ける。呼ばれる関数は一様なinstanceで、結果を`tobj`で返し、
-- 印は`poly`でありうる。受けた値は、呼ぶ側の型の`Int`、`(Int, Float)`、リスト、`Lin`の値として使う
-- (docs/spec/core-ir.mdの「handler の複製」)
effect Tick where
  tick : Unit -> Unit

data Box a = | Box a

data Q : Lin =
  | Q (List Int)

nest : Int -> a -> <Tick, Panic> a
nest n x =
  tick ()
  if n == 0 then x
  else match nest (n - 1) (Box x) with
    | Box y -> y

sum : List Int -> <Panic> Int
sum xs = match xs with
  | [] -> 0
  | x :: rest -> x + sum rest

work : Int -> <Tick, Panic> Int
work n =
  let big = nest n 9000000000000000000
  let (a, b) = nest n (n, 2.5)
  let xs = nest n [n, 2]
  let Q ys = nest n (Q [n, 3])
  tick ()
  let twice = sum xs + sum xs
  if big == 9000000000000000000 && b == 2.5 then a * 10000 + twice * 100 + sum ys else 0

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle work 4 from 0 with
    | return x s -> (x, s)
    | fn tick () s -> ((), s + 1)
  println (show r)
