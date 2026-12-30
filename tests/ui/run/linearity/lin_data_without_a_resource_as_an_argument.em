-- 資源を持たない`Lin`の`data`を、型引数で決まる形のまま操作の引数に渡す。
data D a : Lin =
  | K (a, Int)

effect E a where
  op : D a -> a

f : List Int -> <E Int, Panic> Int
f xs = match xs with
  | [] -> 0
  | x :: rest -> op (K (x, 1)) + f rest

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle f [1, 2, 3] with
    | ctl op x k ->
        drop x
        let a = k 9
        a + 1
  println (show r)
