-- 同じ値が2つの列にあると、決定木はそれを1本の道で2度分ける。そうした値はいつも`unr`で、ガードの節点で開かない
-- (docs/spec/core-ir.mdの「変換の規則」)。
data T =
  | A Int
  | B Int

heads : List Int -> <Panic> Int
heads xs = match (xs, xs) with
  | (a :: _, b :: _) -> a + b
  | _ -> 0

both : T -> <Panic> Int
both t =
  let u = t
  match (t, u) with
    | (A a, A b) -> a + b
    | (B a, _) -> a
    | _ -> 0

-- ガードがあっても同じである
guarded : List Int -> <Panic> Int
guarded xs = match (xs, xs) with
  | (a :: _, b :: _) when a > 1 -> a * b
  | (a :: _, _) -> a
  | _ -> 0

main : Unit -> <IO, Panic> Unit
main () =
  println (show (heads [1, 2]))
  println (show (heads []))
  println (show (both (A 2)))
  println (show (both (B 3)))
  println (show (guarded [3]))
  println (show (guarded [1]))
  println (show (guarded []))
