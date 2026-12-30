-- 資源を持たない`Lin`の`data`を、操作の結果に受ける。
data D a : Lin =
  | K a

effect E a where
  op : Int -> D a

f : List Int -> <E Int, Panic> Int
f xs = match xs with
  | [] -> 0
  | x :: rest ->
      match op x with
        | K n -> n + f rest

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle f [1, 2, 3] with
    | ctl op x k ->
        let a = k (K x)
        a + 1
  println (show r)
