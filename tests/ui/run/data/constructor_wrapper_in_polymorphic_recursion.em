-- コンストラクタを、多相再帰の関数に値として渡す。`go`は一様なinstanceで動き、`f x`の引数と結果は`tobj`なので、`f x`は
-- `con`にならず、関数値の呼び出しのまま残る (docs/spec/core-ir.mdの「包む関数」)
data Box a = | Box a

go : Int -> (a -> <Panic> b) -> a -> <Panic> b
go n f x = if n == 0 then f x else unbox (go (n - 1) Box (f x))

unbox : Box a -> <Panic> a
unbox b = match b with
  | Box y -> y

main : Unit -> <IO, Panic> Unit
main () =
  let r = go 3 (fn y -> y + 1) 4
  println (show r)
