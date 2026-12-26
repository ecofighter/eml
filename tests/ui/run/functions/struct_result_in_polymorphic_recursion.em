-- 組を返す関数を、多相再帰の関数に値として渡す。`go`は一様なinstanceで動き、`f x`の結果を`tobj`で受ける。`f`の呼び出しを
-- 直接の呼び出しにすると、返る構造体を箱に入れてその変数に束縛する (docs/spec/lir.mdの「開く」)
data Box a = | Box a

go : Int -> (a -> <Panic> b) -> a -> <Panic> b
go n f x = if n == 0 then f x else unbox (go (n - 1) box (f x))

box : a -> <Panic> Box a
box x = Box x

unbox : Box a -> <Panic> a
unbox b = match b with
  | Box y -> y

pair : Int -> <Panic> (Int, Int)
pair x = (x, x + 1)

main : Unit -> <IO, Panic> Unit
main () = println (show (go 3 pair 4))
