-- 節の継続のパターンが結ぶ名前は、どれも同じ継続である。直接に呼ぶ名前は再開し、値として渡す名前は
-- 同じ継続を包む (docs/spec/expressions.md の「handler」)。
effect Many where
  multi many : Unit -> Int

effect Ask where
  ask : Unit -> Int

both : (Int -> <Panic | e> Int) -> <Panic | e> Int
both f = f 10 + f 20

main : Unit -> <IO, Panic> Unit
main () =
  let a = handle many () + 1 with
      | ctl many () (k as j) -> k 1 + j 2
  println (show a)
  let b = handle many () + 1 with
      | ctl many () (k as j) -> k 1 + k 2
  println (show b)
  let c = handle many () + 1 with
      | ctl many () (k as j) -> j 1
  println (show c)
  let d = handle many () + 1 with
      | ctl many () (k as j) -> k 1 + both j
  println (show d)
  let e = handle many () + 1 with
      | ctl many () (k as j) -> both k + both j
  println (show e)
  let f = handle many () + 1 with
      | ctl many () ((k : Int -> <IO, Panic> Int) as j) -> both k + j 5
  println (show f)
  let g = handle many () + 1 with
      | ctl many () ((k as j) as h) -> k 1 + j 2 + both h
  println (show g)
  let h = handle many () + 1 with
      | ctl many () (_ as j) -> j 1 + both j
  println (show h)
  let i = handle many () + 1 with
      | ctl many () (k as j) -> 7
  println (show i)
  let l = handle many () + 1 with
      | ctl many () (k as j) -> let _ = drop k in j 3
  println (show l)
  -- 状態のある`handler`では、どの名前も状態を受ける。`j 5`は部分適用である
  let m = handle many () + 1 from 100 with
      | ctl many () (k as j) st -> k 1 (st + 1) + j 2 (st + 2)
      | return x st -> x + st
  println (show m)
  let n = handle many () + 1 from 100 with
      | ctl many () (k as j) st -> k 1 st + both (fn v -> j v st) + (let p = j 5 in p 7)
      | return x st -> x + st
  println (show n)
  -- `as`とorを組み合わせても、どの名前も同じ継続である。どちらも2つ目の選択肢は届かないので、E4004の警告に
  -- なる
  let p = handle many () + 1 with
      | ctl many () (k as j | k as j) -> k 1 + both j
  println (show p)
  let q = handle many () + 1 with
      | ctl many () ((k | k) as j) -> both k + j 2
  println (show q)
  -- `once`の操作でも、`_ as j`は継続の持ち主が1つなので書ける
  let o = handle ask () + 1 with
      | ctl ask () (_ as j) -> j 1
  println (show o)
