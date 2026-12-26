-- `once`の関数値の部分適用の結果を2回使う。閉包は共有してよい値だけを捕まえるので、結果の矢印は`Unr`で、何回呼んでも
-- よい。閉包やPAPに`lin`ビットを立てると、検査モードが正しい`dup`を誤りにする (docs/spec/object-model.mdの「`lin`ビット」)。
-- `hide`と`ap`は再帰するので、最適化は適用を既知の閉包に直せない
hide : Int -> a -> <Panic> a
hide n x = if n == 0 then x else hide (n - 1) x

add : List Int -> Int -> Int -> <Panic> Int
add xs k m = match xs with
  | [] -> k + m
  | x :: _ -> x * k + m

lam : List Int -> <Panic> once Int -> <Panic> (Int -> <Panic> Int)
lam xs = fn k m -> add xs k m

ap : Int -> (once Int -> <Panic> (Int -> <Panic> Int)) -> <Panic> (Int -> <Panic> Int)
ap n g = if n == 0 then g 1 else ap (n - 1) g

-- 一様なinstanceの中では、捕まえる値の印は`poly`で、閉包を束縛する変数の印は`lin`である
data Box a = | Box a

go : Int -> (a -> <Panic> once Int -> <Panic> (Int -> <Panic> Int)) -> a -> <Panic> Int
go n f x =
  if n == 0 then
    let g = f x
    let h = g 1
    h 10 * 100 + h 20
  else go (n - 1) (fn (Box y) -> f y) (Box x)

data Job = | Job (once Int -> <Panic> (Int -> <Panic> Int))

open : Int -> Job -> <Panic> (Int -> <Panic> Int)
open n j =
  if n == 0 then
    match j with
      | Job g -> g 2
  else open (n - 1) j

lam4 : List Int -> <Panic> once Int -> <Panic> (Int -> <Panic> (Int -> <Panic> (Int -> <Panic> Int)))
lam4 xs = fn a b c m -> add xs (a + b + c) m

ap4 : Int -> (once Int -> <Panic> (Int -> <Panic> (Int -> <Panic> (Int -> <Panic> Int)))) -> <Panic> (Int -> <Panic> Int)
ap4 n g = if n == 0 then g 1 2 3 else ap4 (n - 1) g

main : Unit -> <IO, Panic> Unit
main () =
  let h = ap 2 (lam (hide 2 [5]))
  println "lambda: \{show (h 10 * 100 + h 20)}"
  println "uniform: \{show (go 3 add [6])}"
  let j = open 2 (Job (lam (hide 2 [7])))
  println "field: \{show (j 10 * 100 + j 20)}"
  let c = ap4 2 (lam4 (hide 2 [8]))
  println "chain: \{show (c 10 * 100 + c 20)}"
