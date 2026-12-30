-- `once`の関数を持つ`con`を作ってから開くまでの間に、操作がyieldする。
data D =
  | A (once Unit -> Int)
  | B Int

effect Ask where
  ask : Unit -> Int

f : Int -> <Ask, Panic> Int
f s =
  let v = (A (fn () -> s), ask ())
  let (t, n) = v
  match t with
    | y -> match y with
      | A g -> g () + n
      | B i -> i

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle f 7 with
    | ctl ask () k -> k 1 + 1
  println (show r)
