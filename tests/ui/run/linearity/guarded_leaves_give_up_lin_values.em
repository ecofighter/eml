-- ガードのある`match`で、`Lin`と宣言した型の値を分け、ある腕は`Unr`の部分だけを使い、別の腕は資源か値の全体を使う。
-- `Unr`の部分だけを使う腕でも、元の値を1回だけ手放す(docs/spec/core-ir.mdの「決定木の葉の`drop`」)。
import std.FileIn (FileIn)
import std.Par
import std.String

data Job : Lin = | Read FileIn | Msg String

data D : Lin = | A (Option Int) | B Int

data Deep : Lin = | Deep D (List Int) | Flat Int

data Two : Lin = | Two D (Option FileIn) | One D

data Rec : Lin = | Rec { left : D, right : D, n : Int }

shut : FileIn -> <IO> Int
shut f =
  FileIn.close f
  1

job : Int -> Job -> <IO, Panic> Int
job n j = if n > 9 then job (n - 1) j else match j with
  | Msg s -> 10 + String.byte_length s
  | Read f -> shut f

eat : Int -> D -> <Panic> Int
eat n d = if n > 0 then eat (n - 1) d else match d with
  | A None -> 100
  | A (Some k) -> 200 + k
  | B k -> 300 + k

len : List Int -> Int -> <Panic> Int
len xs a = match xs with
  | [] -> a
  | _ :: r -> len r (a + 1)

deep : Int -> Deep -> <Panic> Int
deep n d = if n > 0 then deep (n - 1) d else match d with
  | Deep a xs -> eat 1 a + 1000 * len xs 0
  | Flat k -> k

two : Int -> Two -> <IO, Panic> Int
two n t = if n > 0 then two (n - 1) t else match t with
  | Two d None -> eat 1 d
  | Two d (Some f) -> eat 1 d + 10000 * shut f
  | One d -> eat 1 d

-- 構築子の腕のガード。偽なら、下の腕が資源か文字列を使う
by_constructor : Int -> Job -> <IO, Panic> Int
by_constructor n j = if n > 9 then by_constructor (n - 1) j else match j with
  | Msg _ when n == 0 -> 0
  | Read f -> shut f
  | Msg s -> 20 + String.byte_length s

-- 欄を持たない構築子の欄。偽の辺の先の腕は、組み直した値を受け取る
by_empty_field : Int -> D -> <Panic> Int
by_empty_field n x = if n > 9 then by_empty_field (n - 1) x else match (n, x) with
  | (i, A None) when i == 2 -> 7
  | (_, r) -> eat 1 r

-- 1つの値に続くガード。どの葉も元の値を1回だけ手放す
in_a_row : Int -> D -> <Panic> Int
in_a_row n x = if n > 9 then in_a_row (n - 1) x else match x with
  | A _ when n == 0 -> 1
  | A (Some k) when k == n -> 2
  | y when n == 2 -> eat 1 y
  | A (Some k) when k > n -> k
  | A _ -> 3
  | B k when k > n -> 4 + k
  | z -> eat 1 z

-- ガードは部分を読み、真なら組み直した全体を、偽なら部分を使う
reads_a_part : Int -> D -> <Panic> Int
reads_a_part n x = if n > 9 then reads_a_part (n - 1) x else match x with
  | A (Some k) as whole when k > n -> eat 1 whole
  | A (Some k) -> k
  | y -> eat 1 y

-- 開いた値の中の開いた値。資源のない`Lin`の値だけを含む
nested : Int -> Deep -> <Panic> Int
nested n x = if n > 9 then nested (n - 1) x else match x with
  | Deep (A None) [] when n == 0 -> 1
  | Deep (A (Some k)) xs when k == n -> len xs 0
  | Deep a _ when n == 2 -> eat 1 a
  | Deep (B k) (_ :: xs) when k > n -> k + len xs 0
  | y when n == 3 -> deep 1 y
  | Deep (A _) xs -> 50 + len xs 0
  | z -> deep 1 z

-- 開いた値の欄の片方は資源で、もう片方は資源のない`Lin`の値である
beside_a_resource : Int -> Two -> <IO, Panic> Int
beside_a_resource n x = if n > 9 then beside_a_resource (n - 1) x else match x with
  | Two (A (Some k)) (Some f) when k == n -> shut f
  | Two d None when n == 1 -> eat 1 d
  | Two (B _) (Some f) when n == 2 -> 2 * shut f
  | Two (A None) f when n == 3 ->
    drop f
    5
  | y when n == 4 -> two 1 y
  | One (B k) when k == n -> k
  | z -> two 1 z

-- 構造体に開くレコード
record : Int -> Rec -> <Panic> Int
record n x = if n > 9 then record (n - 1) x else match x with
  | Rec { left = A None, right = B k, n = _ } when k == n -> 1
  | Rec { left = l, right = A _, n = _ } when n == 1 -> eat 1 l
  | Rec { left = l, right = r, n = m } when m == n ->
    drop (l, r)
    2
  | Rec { left = l, right = r, n = _ } -> eat 1 l + 1000 * eat 1 r

-- 同じ関数の中で作った値を、ガードのある腕が名前で受ける。別の腕は、受けた名前をさらに分ける
received : Int -> D -> <Panic> Int
received n x = if n > 9 then received (n - 1) x else
  let p = Some x
  match (n, p) with
    | (0, Some (A None)) when n == 0 -> 1
    | (m, q) when m == 1 -> match q with
        | Some d -> eat 1 d
        | None -> 0
    | (_, r) -> match r with
        | Some (A _) when n == 2 -> 2
        | Some d -> eat 1 d
        | None -> 0

data Part a = | Num Int | Val a

seen : Int -> Part a -> <Panic> Int
seen n p = if n > 0 then seen (n - 1) p else match p with
  | Num k -> k
  | Val _ -> 9

-- 型変数を持つ値は、分ける値の別名を腕が使う。ガードが開いた後の別名は、組み直した値になる
alias : Int -> Part a -> <Panic> Int
alias n p = if n > 9 then alias (n - 1) p else
  let whole = p
  match whole with
    | Num k when k == n -> seen 1 whole
    | Val _ when n == 1 -> 10 + seen 1 whole
    | Num _ when n == 2 -> 6
    | Num k -> k + seen 1 whole
    | Val v -> seen 1 (Val v) + seen 1 whole

-- 組と`Option`の中の値に`as`で名前を付け、その部分も読む腕と、リストの先頭をガードで選び、残りへ再帰する腕
inner_alias : Int -> (Option Deep, D) -> <Panic> Int
inner_alias n p = if n > 9 then inner_alias (n - 1) p else match p with
  | (Some (Deep (A None) xs as j), B k) when k == n -> 10000 * len xs 0 + deep 1 j
  | (None, d) when n == 1 -> eat 1 d
  | (o, d) -> eat 1 d + (match o with
      | Some j -> deep 1 j
      | None -> 0)

in_a_list : Int -> List Job -> <IO, Panic> Int
in_a_list n js = if n > 9 then in_a_list (n - 1) js else match js with
  | [] -> 0
  | Msg _ :: r when n == 0 -> 1 + in_a_list n r
  | Msg s :: r when String.byte_length s > n -> 50 + in_a_list n r
  | j :: r -> job 1 j + in_a_list n r

effect Ask where
  ask : Unit -> Int

-- `handle`の本体の中の`match`。ガードは操作を呼び、値はその間も生きている
in_a_handler : Int -> Job -> <IO, Panic> Int
in_a_handler n j =
  handle (match j with
      | Msg _ when ask () == n -> 0
      | Read f -> shut f + ask ()
      | Msg s when ask () > n -> 20 + String.byte_length s
      | y -> job 1 y + 100 * ask ()) with
    | ctl ask _ k -> k 2

-- `par`の枝の中の`match`
in_par : Int -> <Panic> Int
in_par n =
  let (a, b) = Par.par (fn () -> by_empty_field n (A None) + in_a_row n (A (Some 1))) (fn () -> nested n (Deep (A None) [1]))
  1000 * a + b

open : Unit -> <IO> FileIn
open () = FileIn.open "input.txt"

go : Int -> <IO, Panic> Unit
go n = if n > 4 then () else
  println (show [by_constructor n (Msg "a"), by_constructor n (Read (open ())), job 1 (Msg "b")])
  println (show [by_empty_field n (A None), by_empty_field n (A (Some 1)), by_empty_field n (B 5)])
  println (show [in_a_row n (A None), in_a_row n (A (Some 1)), in_a_row n (A (Some 9)), in_a_row n (B 3)])
  println (show [reads_a_part n (A (Some 2)), reads_a_part n (A None), reads_a_part n (B 1)])
  println (show [nested n (Deep (A None) []), nested n (Deep (A (Some 1)) [1, 2]), nested n (Deep (B 2) [1, 2]), nested n (Flat 8)])
  println (show [beside_a_resource n (Two (A (Some 1)) (Some (open ()))), beside_a_resource n (Two (B 1) None), beside_a_resource n (Two (B 1) (Some (open ())))])
  println (show [beside_a_resource n (Two (A None) (Some (open ()))), beside_a_resource n (One (B 2))])
  println (show [record n (Rec { left = A None, right = B 2, n = 3 }), record n (Rec { left = B 1, right = A None, n = 4 })])
  println (show [received n (A None), received n (A (Some 1)), received n (B 1)])
  println (show [alias n (Num 0), alias n (Num 1), alias n (Val "a")])
  println (show [inner_alias n (Some (Deep (A None) [1]), B 2), inner_alias n (None, A None), inner_alias n (Some (Flat 3), B 1)])
  println (show (in_a_list n [Msg "a", Read (open ()), Msg "bcd", Msg ""]))
  println (show [in_a_handler n (Msg "a"), in_a_handler n (Read (open ()))])
  println (show (in_par n))
  go (n + 1)

main : Unit -> <IO, Panic> Unit
main () = go 0
