-- E2001が2件だけ: `g`は`Panic`を起こすので、どのエフェクトも許さない`pure1`に渡せない。`g`と`h`のrowに後から入るエフェクト
-- まで断って、正しい呼び出し`h k`と`p k`を誤りにしない。
effect Ask where
  ask : Unit -> Int

pure1 : (Int -> Int) -> Int
pure1 f = f 1

asks : Int -> <Ask, Panic> Int
asks n =
  let g k = h k - 1
  and a () = pure1 g
  and h k = if k == 0 then ask () else g k
  g n + a ()

calls : (Int -> <e> Int) -> <Panic | e> Int
calls p =
  let g k = h k - 1
  and h k = p k
  let a = pure1 g
  a + g 2
