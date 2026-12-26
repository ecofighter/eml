-- 状態を渡す形のhandlerの内側から、外側の`ctl`のhandlerへ継続を渡す。多相再帰の関数の結果は大きな`Int`、組、`Lin`の値を含む組、
-- 関数で、受けて変換する値はyieldの間はダミーである (docs/spec/lir.mdの「ダミーの値」)
effect Tick where
  tick : Unit -> Unit

effect Out where
  out : Int -> Int

data Box a = | Box a

data Q : Lin =
  | Q (List Int)

nest : Int -> a -> <Tick, Out, Panic> a
nest n x =
  tick ()
  let k = out n
  if n == 0 then x
  else match nest (n - 1) (Box x) with
    | Box y -> y

work : Int -> <Tick, Out, Panic> Int
work n =
  let big = nest n 9000000000000000000
  let (a, b) = nest n (n, 2.5)
  let (Q ys, c) = nest n (Q [n, 3], 7)
  let f = nest n (fn x -> x + n)
  let z = out 1
  tick ()
  match ys with
    | y :: _ -> if big == 9000000000000000000 && b == 2.5 then a * 1000 + y * 100 + c + z + f 1 + f 2 else 0
    | [] -> 0

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle (handle work 4 from 0 with
      | return x s -> (x, s)
      | fn tick () s -> ((), s + 1)) with
    | return x -> x
    | ctl out m k ->
        let (v, s) = k (m + 1)
        (v + 1, s)
  println (show r)
