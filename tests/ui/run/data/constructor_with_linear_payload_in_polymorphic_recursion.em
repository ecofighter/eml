-- 線形の値を包むコンストラクタを、多相再帰の関数に値として渡す。`f x`の結果は型の決まったReprを持つが、引数は`tobj`で、
-- コンストラクタのフィールドは`obj`なので、`con`にならない (docs/spec/core-ir.mdの「包む関数」)
data Items : Lin =
  | Last Int
  | More Int Items

data W : Lin =
  | W Items

data Box a = | Box a

go : Int -> (a -> <Panic> W) -> a -> <Panic> W
go n f x = if n == 0 then f x else go (n - 1) (fn (Box y) -> f y) (Box x)

total : Items -> <Panic> Int
total items = match items with
  | Last n -> n
  | More n rest -> n + total rest

main : Unit -> <IO, Panic> Unit
main () = match go 3 W (More 4 (Last 5)) with
  | W items -> println (show (total items))
