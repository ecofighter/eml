-- 調べる値と融合した`v`は、`v`を名指す腕でしか値を持たない。戻らない腕の前で手放すものはない。
data Nest a = | Leaf a | Deep (Nest (a, a))

f0 : Int -> a -> <Panic> (a, Int)
f0 n x =
  let v = if n == 7 then panic "stuck" else (x, n)
  match v with
    | (a, 3) -> panic "stuck"
    | (b, _) -> v

f1 : Int -> a -> <Panic> Option (a, Int)
f1 n x =
  let v = if n == 7 then None else Some (x, n)
  match v with
    | None -> panic "none"
    | Some (a, 3) -> panic "stuck"
    | _ -> v

deep : Int -> Nest a -> <Panic> Int
deep n t = match t with
  | Leaf x ->
      let (y, m) = f0 n x
      match f1 m y with
        | Some (_, k) -> k
        | None -> 0
  | Deep u -> 1 + deep n u

main : Unit -> <IO, Panic> Unit
main () =
  println (show (f0 2 "s"))
  println (show (f1 2 [1]))
  println (show (deep 5 (Deep (Deep (Leaf ((1, 2), (3, 4)))))))
  let g = f0 4
  println (show (g (Some "x")))
  println (show (f0 3 1.5))
