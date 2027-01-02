-- `vec_mut.em`と同じN回 (既定は100000) のpushを、`std.Arena`のセルに持つ配列`Ref h (Array Int)`に行う。長さは
-- `vec_mut.em`と同じくループの添字で渡し、2つの行の違いは配列の置き場所だけにする。pushは`swap`で配列を穴と入れ替えて
-- 取り出し、満ちていれば2倍の配列に写してから書き戻す。最後に長さと、添字0、N/2、N - 1の要素を書く。読み出しはO(1)で、
-- 配列を通して読まない
import std.Array
import std.Env
import std.Arena (Heap, Ref, NewArena (..), finish, ref, get, set, swap)
import std.String

grow : Array Int -> Int -> <Panic> Array Int
grow a cap =
  let copy e j =
    if j == cap then e
    else copy (Array.set e j a[j]) (j + 1)
  copy (Array.make (2 * cap) 0) 0

push : Ref h (Array Int) -> Array Int -> Int -> Int -> <Heap h, Panic> Unit
push d hole len x =
  let a = swap d hole
  let cap = Array.length a
  let b = if len == cap then grow a cap else a
  set d (Array.set b len x)

fill : Ref h (Array Int) -> Array Int -> Int -> Int -> <Heap h, Panic> Unit
fill d hole i total =
  if i == total then ()
  else
    push d hole i i
    fill d hole (i + 1) total

vec : Int -> <Panic> String
vec n =
  let New a = Arena.new ()
  use rg <- finish a
  let d = ref rg (Array.make 16 0)
  let hole = Array.make 0 0
  fill d hole 0 n
  let a = get d
  show n ++ " " ++ show a[0] ++ " " ++ show a[n / 2] ++ " " ++ show a[n - 1]

main : Unit -> <IO, Panic> Unit
main () =
  let n = size 100000
  println (vec n)

-- 引数がなければ既定の大きさを使う。門の大きさは、測るときに手で引数に渡す
-- (docs/implementation/benchmarks.mdの「命令の数の測り方」)
size : Int -> <IO, Panic> Int
size default =
  match Env.args () with
    | Nil -> default
    | [arg] ->
      match String.to_int arg with
        | Some n -> if n >= 1 then n else usage ()
        | None -> usage ()
    | _ -> usage ()

usage : Unit -> <Panic> Int
usage () = panic "usage: vec_swap [SIZE]"
