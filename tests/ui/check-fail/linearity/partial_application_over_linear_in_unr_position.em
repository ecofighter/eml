-- `Lin`の値を捕まえた関数値の部分適用の結果は、`Unr`の矢印を待つ所に渡せない。`once`の矢印の後に`Unr`の矢印を持つ型の
-- 所には、`Unr`の値だけを捕まえた関数値しか渡せない (docs/spec/types.mdの「関数型」)
import std.MutArray

eat : MutArray Int -> <Panic> Int
eat a =
  let (n, a) = MutArray.length a
  drop a
  n

twice : (Int -> <Panic> Int) -> <Panic> Int
twice h = h 1 + h 2

open : (once Int -> <Panic> (Int -> <Panic> Int)) -> <Panic> Int
open g = twice (g 1)

named : MutArray Int -> Int -> Int -> <Panic> Int
named a k m = eat a + k + m

named_result : MutArray Int -> <Panic> Int
named_result a = twice (named a 1)

lambda_result : MutArray Int -> <Panic> Int
lambda_result a =
  let g = fn k m -> eat a + k + m
  twice (g 1)

named_function : MutArray Int -> <Panic> Int
named_function a = open (named a)

lambda : MutArray Int -> <Panic> Int
lambda a = open (fn k m -> eat a + k + m)

data Job = | Job { run : once Int -> <Panic> (Int -> <Panic> Int) }

record_field : MutArray Int -> <Panic> Job
record_field a = Job { run = fn k m -> eat a + k + m }

-- 呼ばれるたびに`MutArray`を渡す側は、受けた関数の2つ目の矢印を`Unr`と宣言している
give : (MutArray Int -> <Panic> (Int -> <Panic> (Int -> <Panic> Int))) -> <Panic> Int
give g = twice (g (MutArray.make 3 0) 1)

earlier_parameter : Unit -> <Panic> Int
earlier_parameter () = give named

effect Ask where
  ask : Unit -> Int

continuation : Unit -> <Panic> Int
continuation () =
  handle ask () from 0 with
    | ctl ask () k st -> twice (k st)
    | return x st -> x + st
