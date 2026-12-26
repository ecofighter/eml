-- 引数を読むだけの関数を、多相再帰の関数に値として渡す。`go`は一様なinstanceで動き、型変数の値の印は`poly`である。
-- 直接の呼び出しはその値を貸し、呼び出しの後で手放す (docs/spec/lir.mdの「Perceus」)
data Box a = | Box a

go : Int -> (a -> <Panic> b) -> a -> <Panic> b
go n f x = if n == 0 then f x else go (n - 1) (fn b -> f (unbox b)) (Box x)

unbox : Box a -> <Panic> a
unbox b = match b with
  | Box y -> y

len : List Int -> <Panic> Int
len xs = match xs with
  | [] -> 0
  | _ :: r -> 1 + len r

main : Unit -> <IO, Panic> Unit
main () = println (show (go 3 len [4, 5]))
