-- `Lin`の値を捕まえた関数値は、部分適用した結果も`Lin`である。捕まえた値と前の引数のKindは、残りのどの矢印にも効くので、
-- 結果を2回使うと、どの作り方でも断る (docs/spec/types.mdの「関数型」)
import std.MutArray

eat : MutArray Int -> <Panic> Int
eat a =
  let (n, a) = MutArray.length a
  drop a
  n

-- 引数が2つと3つのラムダ
lambda_of_two : MutArray Int -> <Panic> Int
lambda_of_two a =
  let g = fn k m -> eat a + k + m
  let h = g 1
  h 1 + h 2

lambda_of_three : MutArray Int -> <Panic> Int
lambda_of_three a =
  let g = fn j k m -> eat a + j + k + m
  let h = g 1 2
  h 1 + h 2

named : MutArray Int -> Int -> Int -> <Panic> Int
named a k m = eat a + k + m

named_after_two : MutArray Int -> <Panic> Int
named_after_two a =
  let h = named a 1
  h 1 + h 2

named_after_one : MutArray Int -> <Panic> Int
named_after_one a =
  let h = named a
  h 1 1 + h 2 2

local_function : MutArray Int -> <Panic> Int
local_function a =
  let g k m = eat a + k + m
  let h = g 1
  h 1 + h 2

data Held = | Held (MutArray Int) Int Int

size : Held -> <Panic> Int
size held = match held with
  | Held a k m -> eat a + k + m

constructor : MutArray Int -> <Panic> Int
constructor a =
  let h = Held a 1
  size (h 1) + size (h 2)

effect Give where
  give : MutArray Int -> Int -> Int

operation : MutArray Int -> <Give, Panic> Int
operation a =
  let h = give a
  h 1 + h 2

class Weigh a where
  weigh : a -> MutArray Int -> Int -> <Panic> Int

method : Weigh b => b -> MutArray Int -> <Panic> Int
method b a =
  let h = weigh b a
  h 1 + h 2

extern_function : MutArray Int -> <Panic> Unit
extern_function a =
  let h = MutArray.write a 0
  drop (h 1)
  drop (h 2)

infixl 6 +++

(+++) : Int -> MutArray Int -> Int -> <Panic> Int
k +++ a = named a k

section : MutArray Int -> <Panic> Int
section a =
  let g = (+++ a)
  let h = g 1
  h 1 + h 2

data Holder f = | Holder { run : f, count : Int }

record_field : MutArray Int -> <Panic> Int
record_field a =
  match Holder { run = fn k m -> eat a + k + m, count = 1 } with
    | Holder { run = g, count = n } ->
      let h = g n
      h 1 + h 2

effect Ask where
  ask : Unit -> Int

-- 状態のあるhandlerの`k`は、状態を待つ2つ目の矢印も`Lin`である (docs/spec/effects.mdの「handler の意味」)
continuation : Unit -> <Panic> Int
continuation () =
  handle ask () from 0 with
    | ctl ask () k st ->
      let h = k 1
      h st + h 2
    | return x st -> x + st
