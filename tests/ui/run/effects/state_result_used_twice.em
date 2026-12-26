-- 状態つきのhandlerの経路の関数が返す閉包を、呼ぶ側が何回も使う。閉包の印は、作る関数では`poly`で、呼ぶ側では`unr`である。
-- 複製の結果は呼ぶ側の変数の印で受ける (docs/spec/core-ir.mdの「handler の複製」)
effect Tick where
  tick : Unit -> Unit

add : Int -> (Int -> <Panic> Int) -> <Tick> (Int -> <Panic> Int)
add n f =
  tick ()
  fn x -> f (x + n)

comp : (a -> <Panic> b) -> (b -> <Panic> c) -> <Tick> (a -> <Panic> c)
comp f g =
  tick ()
  fn x -> g (f x)

work : Int -> <Tick, Panic> Int
work n =
  let f = add n (fn x -> x * 2)
  tick ()
  let g = comp f f
  f 1 + f 2 + g 3 + g 4

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle work 5 from 0 with
    | return x s -> (x, s)
    | fn tick () s -> ((), s + 1)
  println (show r)
