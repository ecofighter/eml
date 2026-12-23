-- E3002: 読む式は型構成子の引数の中の矢印を広げない。`once`の位置に渡すと`Some g`の要素の矢印が`Lin`に決まり、
-- `o`は2回使えない (docs/spec/types.mdの「値を読む式の矢印の線形性」)。
data Option a =
  | None
  | Some a

run_opt : Option (once Int -> Int) -> Int
run_opt o = match o with
  | Some f -> f 1
  | None -> 0

main : Unit -> <IO, Panic> Unit
main () =
  let g = fn x -> x
  let o = Some g
  let a = run_opt o
  let b = run_opt o
  println (show (a + b))
