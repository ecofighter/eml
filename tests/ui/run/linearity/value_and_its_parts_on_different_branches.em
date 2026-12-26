-- `Lin`の値を、ある枝は全体で使い、別の枝は分解した部分で使う。枝に分かれる前、呼び出しの前、合流の前、兄弟の消費の前の
-- どこで外側の持ち主を解いても、部分は値から借りたままで、`dup`されない(docs/spec/lir.mdの「所有を取る時点」)。間の呼び出しがpanicしても、値は1回だけ閉じる。
import std.FileIn (FileIn)

data Ei a : Lin = | One a | Two a Int

shut : FileIn -> <IO, Panic> Int
shut f =
  FileIn.close f
  1

eatL : List FileIn -> <IO, Panic> Int
eatL xs = match xs with
  | [] -> 0
  | a :: r ->
    let k = shut a
    k + eatL r

risky : Int -> <Panic> Int
risky n = if n == 1 then panic "boom" else if n > 5 then risky (n - 1) else n

-- `switch`の前で解く
by_match : Int -> Option (List FileIn) -> <IO, Panic> Int
by_match n e = if n > 9 then by_match (n - 1) e else match (e, n) with
  | (None, _) -> 0
  | (Some (a :: r), 0) ->
    let k = shut a
    k + eatL r
  | (Some (a :: r), 1) ->
    let k = eatL r
    k + 10 * shut a
  | (Some q, _) -> 100 * eatL q

eatR : Int -> (FileIn, Int) -> <IO, Panic> Int
eatR n x = if n > 0 then eatR (n - 1) x else
  let (f, i) = x
  FileIn.close f
  i

eatO : Int -> Option (FileIn, Int) -> <IO, Panic> Int
eatO n x = if n > 0 then eatO (n - 1) x else match x with
  | None -> 0
  | Some p -> eatR 0 p

-- 呼び出しの前で解く
by_call : Int -> Ei (FileIn, Int) -> <IO, Panic> Int
by_call n e = if n > 9 then by_call (n - 1) e else
  match e with
    | One q -> eatR 1 q
    | Two q k ->
      let z = risky n
      if k == z then eatR 1 q else if k == 1 then eatR 2 q else 10 * eatO 1 (Some q)

data Pr a : Lin = | Alone a | Pr a Int FileIn

-- 兄弟の`FileIn`を先に消費する
by_sibling : Int -> Pr (FileIn, Int) -> <IO, Panic> Int
by_sibling n e = if n > 9 then by_sibling (n - 1) e else
  match e with
    | Alone q -> eatR 1 q
    | Pr q k s ->
      FileIn.close s
      if k == 0 then eatR 1 q else if k == 1 then 10 + eatR 2 q else 10 * eatO 1 (Some q)

data Op a : Lin = | Bare a | Op a (Option Int)

-- 分解と枝の間に合流がある
by_join : Int -> Op (FileIn, Int) -> <IO, Panic> Int
by_join n e = if n > 9 then by_join (n - 1) e else
  match e with
    | Bare q -> eatR 1 q
    | Op q w ->
      let k = match w with
        | None -> 1
        | Some j -> j
      if k == 0 then eatR 1 q else if k == 1 then 10 + eatR 2 q else 10 * eatO 1 (Some q)

open : Unit -> <IO> FileIn
open () = FileIn.open "/dev/null"

shown : Result String Int -> <IO> Unit
shown r = match r with
  | Err m -> println m
  | Ok n -> println (show n)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (by_match 0 (Some [open (), open ()])))
  println (show (by_match 1 (Some [open (), open ()])))
  println (show (by_match 2 (Some [open (), open ()])))
  shown (try_panic (fn () -> by_call 0 (Two (open (), 7) 0)))
  shown (try_panic (fn () -> by_call 1 (Two (open (), 7) 1)))
  shown (try_panic (fn () -> by_call 2 (Two (open (), 7) 1)))
  shown (try_panic (fn () -> by_call 3 (Two (open (), 7) 0)))
  println (show (by_sibling 0 (Pr (open (), 7) 0 (open ()))))
  println (show (by_sibling 0 (Pr (open (), 7) 1 (open ()))))
  println (show (by_sibling 0 (Pr (open (), 7) 2 (open ()))))
  println (show (by_join 0 (Op (open (), 7) (Some 0))))
  println (show (by_join 0 (Op (open (), 7) None)))
  println (show (by_join 0 (Op (open (), 7) (Some 2))))
