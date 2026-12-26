-- 1つの値を、ある腕は名前で受けて使い、ほかの腕は受けた名前をさらに`match`で分ける。どの腕も中の資源を1回ずつ使い切る。
-- 名前が値に届く道は、組、`as`と`let`の別名、1つの枝に決まる`match`、ガード、レコード、`return`の節、`once`の閉包を持つ値、配列の変数から取り出した値を持つ値である。
import std.FileIn
import std.MutArray

effect Ask where
  ask : Unit -> Int

data Job : Lin = | Job { key : Int, file : Option FileIn.FileIn }

shut : FileIn.FileIn -> <IO> Int
shut f =
  FileIn.close f
  1

shut_some : Int -> Option FileIn.FileIn -> <IO, Panic> Int
shut_some n o = if n > 0 then shut_some (n - 1) o else match o with
  | None -> 0
  | Some f -> shut f

boxed : Int -> FileIn.FileIn -> <IO, Panic> Int
boxed n x =
  let p = Some x
  match (n, p) with
    | (0, q) -> shut_some 2 q
    | (_, r) -> match r with
        | None -> 0
        | Some f -> 10 * shut f

-- 組は、yieldしうるガードをまたいで生きる
pair : FileIn.FileIn -> FileIn.FileIn -> FileIn.FileIn -> <Ask, IO, Panic> Int
pair x y f =
  let p = (x, y)
  match (f, p) with
    | whole when ask () == 0 -> panic "stop"
    | (u, q) -> (match q with | (v, w) -> shut v + shut w) + shut u

named : Int -> FileIn.FileIn -> <IO, Panic> Int
named n x =
  let p = Some x
  let s = p
  match (n, s) with
    | (0, _ as q) ->
      let t = q
      shut_some 2 t
    | (_, r) ->
      let u = r
      match (True, u) with
        | (False, a) -> shut_some 2 a
        | (True, None) -> 0
        | (True, Some f) -> 10 * shut f

guarded : Int -> FileIn.FileIn -> <IO, Panic> Int
guarded n x =
  let p = Some x
  match (n, p) with
    | w when n == 0 -> match w with
        | (_, None) -> 0
        | (_, Some f) -> shut f
    | (m, q) when (match m with | 1 -> True | _ -> False) -> 10 * shut_some 2 q
    | (_, r) -> match r with
        | None -> 0
        | Some f -> 100 * shut f

record : Int -> FileIn.FileIn -> <IO, Panic> Int
record n x =
  let j = Job { key = n, file = Some x }
  match (n, j) with
    | (0, q) -> shut_some 2 q.file
    | (_, r) -> match r with
        | Job { key = _, file = None } -> 0
        | Job { key = _, file = Some f } -> 10 * shut f

in_return : Int -> FileIn.FileIn -> <IO, Panic> Int
in_return n x =
  let p = Some x
  match (n, p) with
    | (0, q) -> handle ask () with
        | ctl ask () k -> k 2
        | return m -> shut_some m q
    | (_, r) -> match r with
        | None -> 0
        | Some f -> 10 * shut f

shut_all : List FileIn.FileIn -> <IO, Panic> Int
shut_all xs = match xs with
  | [] -> 0
  | a :: r ->
    let k = shut a
    k + shut_all r

-- 受けた名前を分ける`match`の中でも、部分を使う腕と、値の全体を使う腕がある
parts : Int -> List FileIn.FileIn -> <IO, Panic> Int
parts n xs = if n > 9 then parts (n - 1) xs else
  let p = Some xs
  match (n, p) with
    | (7, q) -> match q with
        | None -> 0
        | Some l -> shut_all l
    | (_, r) -> match (r, n) with
        | (None, _) -> 0
        | (Some (a :: l), 0) ->
          let k = shut a
          k + shut_all l
        | (Some (a :: l), 1) ->
          let k = shut_all l
          k + 10 * shut a
        | (Some q, _) -> 100 * shut_all q

call_some : Int -> Option (once Unit -> <IO> Int) -> <IO, Panic> Int
call_some n o = if n > 0 then call_some (n - 1) o else match o with
  | None -> 0
  | Some f -> f ()

closure : Int -> FileIn.FileIn -> <IO, Panic> Int
closure n x =
  let p = Some (fn () -> shut x)
  match (n, p) with
    | (0, q) -> call_some 2 q
    | (_, r) -> match r with
        | None -> 0
        | Some f -> 10 * f ()

first : Int -> Option (MutArray Int) -> <Panic> Int
first n o = if n > 0 then first (n - 1) o else match o with
  | None -> 0
  | Some a ->
    let (v, b) = MutArray.read a 0
    let _ = MutArray.freeze b
    v

one : Unit -> <Panic> MutArray Int
one () =
  var a = MutArray.make 2 0
  a[0] <- 1
  a

array : Int -> <Panic> Int
array n =
  let p = Some (one ())
  match (n, p) with
    | (0, q) -> first 2 q
    | (_, r) -> match r with
        | None -> 0
        | Some b ->
          let (v, c) = MutArray.read b 0
          let _ = MutArray.freeze c
          10 * v

open : Unit -> <IO> FileIn.FileIn
open () = FileIn.open "input.txt"

-- `n`を再帰の引数にして、最適化が枝を決めないようにする
report : Int -> <IO, Panic> Unit
report n = if n > 2 then () else
  println (show [boxed n (open ()), named n (open ()), guarded n (open ())])
  println (show [record n (open ()), in_return n (open ()), closure n (open ()), array n])
  println (show (parts n [open (), open ()]))
  report (n + 1)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (handle pair (open ()) (open ()) (open ()) with | ctl ask _ k -> 100 + k 1))
  report 0
