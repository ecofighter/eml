-- E3002: 読む式は組の要素の矢印を広げない。`once`の位置に渡すと要素の矢印が`Lin`に決まり、`p`は2回使えない
-- (docs/spec/types.mdの「値を読む式の矢印の線形性」)。
run_p : (once Int -> Int, Int) -> Int
run_p p =
  match p with
    | (f, n) -> f n

main : Unit -> <IO> Unit
main () =
  let g = fn x -> x
  let p = (g, 3)
  println (show (run_p p))
  println (show (run_p p))
