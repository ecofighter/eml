-- 節の本体が展開の上限を超え、その操作の`perform`が経路に2つ以上あるhandler。どの地点も1つの関数を呼ぶ
-- (docs/spec/core-ir.mdの「handler の節の形」)。`Lin`の状態と結果、`Unit`の結果、定数の状態、外側のエフェクトを起こす節、
-- `k`を末尾でなく呼ぶ節を確かめる
data Queue : Lin =
  | Queue (List Int)

effect Q where
  push : Int -> Unit
  swap : Queue -> Queue
  size : Unit -> Int
  reset : Unit -> Unit

effect C where
  bump : Int -> Unit
  read : Unit -> Int

effect Choose where
  choose : Int -> Int

len : List Int -> <Panic> Int
len xs =
  match xs with
    | [] -> 0
    | _ :: r -> 1 + len r

work : Int -> <Q, C, Panic> Int
work n =
  push n
  bump n
  push (n + 1)
  let old = swap (Queue [7, 8, 9])
  let a = size ()
  let back = swap old
  bump a
  match back with
    | Queue xs ->
        reset ()
        push (len xs)
        let b = size ()
        reset ()
        a * 10 + b + read () + read ()

-- `push`、`swap`、`reset`の節は、外側の`C`の操作も起こす
run : Int -> <Panic> Int
run n =
  handle (handle work n from Queue [] with
    | fn push x st ->
        let y = x + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
        match st with
          | Queue xs ->
              bump y
              ((), Queue (y :: xs))
    | fn swap q st ->
        let y = read () + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
        bump y
        (st, q)
    | fn size () st ->
        match st with
          | Queue xs ->
              let l = len xs + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
              (l, Queue xs)
    | fn reset () st ->
        match st with
          | Queue xs ->
              bump (len xs + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1)
              ((), Queue [])
    | return x st ->
        match st with
          | Queue xs -> x * 100 + len xs) from 0 with
    | fn bump x c -> ((), c + x + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1)
    | fn read () c ->
        let d = c + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
        (d, 5)
    | return x c -> x * 10 + c

pick : Int -> <Choose, Panic> Int
pick n =
  let a = choose n
  let b = choose (n + 1)
  a * 10 + b

count : Int -> <Panic> Int
count n =
  handle pick n with
    | ctl choose x k ->
        let y = x + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
        1000 + k y

main : Unit -> <IO, Panic> Unit
main () =
  println (show (run 1))
  println (show (run 2))
  println (show (count 3))
