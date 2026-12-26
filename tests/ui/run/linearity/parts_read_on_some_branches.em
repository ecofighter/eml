-- `Lin`と宣言した型の値の`Unr`の部分を、ある枝は読むだけで、別の枝は値を全体で使う。読むだけの部分が死んだ後に残る値は、
-- 分解した所の`drop`が消費するので、`Lin`の値を手放し忘れたとは見なされない(docs/spec/lir.mdの「Perceus」)。
import std.String

data T : Lin = | A (List Int) (List Int) | B Int

data W : Lin = | W T (List Int)

len : List Int -> Int -> <Panic> Int
len xs a = match xs with
  | [] -> a
  | _ :: r -> len r (a + 1)

mk : Int -> T
mk n = if n == 0 then B 3 else A [1, 2] [3, 4, 5]

eat : T -> <Panic> Int
eat t = match t with
  | A s u -> len s 0 + len u 0
  | B n -> n

both : Int -> T -> <Panic> Int
both k t = if k > 5 then both (k - 1) t else match t with
  | A s u -> if k == 1 then len s 0 + 10 * len u 0 else len u 0 + 10 * len s 0 + 1
  | B n -> n

in_option : Int -> Option T -> <Panic> Int
in_option n e = if n > 9 then in_option (n - 1) e else match (e, n) with
  | (None, _) -> 0
  | (Some (A s u), 0) -> len s 0
  | (Some (A s u), 1) -> len u 0 + 1
  | (Some (B k), 2) -> k
  | (Some q, _) -> 100 * eat q

in_lin : Int -> Option W -> <Panic> Int
in_lin n e = if n > 9 then in_lin (n - 1) e else match (e, n) with
  | (None, _) -> 0
  | (Some (W (A s _) v), 0) -> len s 0 + len v 0
  | (Some (W (B k) _), 1) -> k
  | (Some (W t v), 2) -> eat t + len v 0
  | (Some (W t _), _) -> 100 * eat t

in_pair : Int -> (T, Int) -> <Panic> Int
in_pair n p = if n > 9 then in_pair (n - 1) p else match p with
  | (A s _, 0) -> if n == 0 then len s 0 else 7
  | (B k, 1) -> k
  | (q, _) -> if n == 3 then eat q else 100 * eat q

in_list : Int -> Option (List T) -> <Panic> Int
in_list n e = if n > 9 then in_list (n - 1) e else match (e, n) with
  | (None, _) -> 0
  | (Some (A s _ :: r), 0) -> len s 0 + in_list 5 (Some r)
  | (Some (B k :: r), 1) -> k + in_list 5 (Some r)
  | (Some [], _) -> 1
  | (Some (q :: r), _) -> 100 * eat q + in_list 5 (Some r)

data N : Lin = | N String Int | O

-- 部分の最後の使いが、借りるexternである
name : Int -> N -> <Panic> Int
name k n = if k > 9 then name (k - 1) n else match n with
  | O -> 0
  | N s i -> String.byte_length s + i

by_extern : Int -> Option N -> <Panic> Int
by_extern n e = if n > 9 then by_extern (n - 1) e else match (e, n) with
  | (None, _) -> 0
  | (Some (N s _), 0) -> String.byte_length s
  | (Some (N s i), 1) -> if i == 2 then String.byte_length s + 1 else i
  | (Some q, _) -> 100 * name 1 q

data R : Lin = | R { label : String, size : Int }

whole : Int -> R -> <Panic> Int
whole k r = if k > 9 then whole (k - 1) r else match r with
  | R { label, size } -> String.byte_length label + size

-- 射影で読む
by_projection : Int -> Option R -> <Panic> Int
by_projection n e = if n > 9 then by_projection (n - 1) e else match e with
  | None -> 0
  | Some r -> if n == 0 then String.byte_length r.label else if n == 1 then r.size else 100 * whole 1 r

text : Int -> <Panic> String
text n = if n == 0 then "" else "ab" ++ text (n - 1)

go : Int -> <IO, Panic> Unit
go i = if i > 3 then () else
  let a = [both i (mk 1), both i (mk 0), in_option i (Some (mk 1)), in_option i (Some (mk 0))]
  let b = [in_lin i (Some (W (mk 1) [9])), in_lin i (Some (W (mk 0) [9])), in_pair i (mk 1, i), in_pair i (mk 0, i)]
  let c = [in_list i (Some [mk 1, mk 0]), in_list i (Some [mk 0, mk 1])]
  let d = [by_extern i (Some (N (text 2) i)), by_extern i (Some (N (text 2) 2)), by_projection i (Some (R { label = text 3, size = i }))]
  println (show a)
  println (show b)
  println (show c)
  println (show d)
  go (i + 1)

main : Unit -> <IO, Panic> Unit
main () = go 0
