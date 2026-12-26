-- 多相再帰の関数がyieldし、結果の組の中の`Option`が`Lin`の値を持つ。結果を開く`unbox`の持ち主は、yieldの確認の両方の
-- 行き先で要るフィールドを持つので、確認の前で手放す (docs/spec/lir.mdの「所有を取る時点」)
effect Out where
  out : Int -> Int

data Box a = | Box a

data Q : Lin =
  | Q (List Int)

pair : Int -> a -> <Out, Panic> (a, Int)
pair n x =
  let k = out n
  if n == 0 then (x, k)
  else match pair (n - 1) (Box x) with
    | (Box y, j) -> (y, j + k)

work : Int -> <Out, Panic> Int
work n =
  let (q, j) = pair n (Some (Q [n]))
  let z = out 1
  match q with
    | Some (Q (x :: _)) -> x * 100 + j + z
    | Some (Q []) -> 0
    | None -> 1

main : Unit -> <IO, Panic> Unit
main () =
  let r = handle work 5 with
    | return x -> x
    | ctl out m k ->
        let r = k (m + 1)
        r + 1
  println (show r)
