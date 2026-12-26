-- 引数の足りない適用を、多相再帰の関数の中で2回使う。`go`は一様なinstanceで動き、`f x`の`x`の印は`poly`で、結果の印は
-- `unr`である。`f x`は`closure`にならず、関数値の呼び出しのまま残る (docs/spec/core-ir.mdの「既知の閉包」)
data Box a = | Box a

go : Int -> (a -> <Panic> (Int -> <Panic> Int)) -> a -> <Panic> Int
go n f x =
  if n == 0 then
    let g = f x
    g 1 + g 2
  else go (n - 1) (fn (Box y) -> f y) (Box x)

add : List Int -> Int -> <Panic> Int
add xs k = match xs with
  | [] -> k
  | x :: _ -> x + k

main : Unit -> <IO, Panic> Unit
main () = println (show (go 3 add [5]))
