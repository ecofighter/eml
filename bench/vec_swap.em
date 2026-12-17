-- `vec_mut.em`と同じN回 (既定は100000) のpushを、`Std.Heap`のセルに持つ配列`Ref h (Array Int)`と長さのセル
-- `Ref h Int`に行う。pushは`swap`で配列を穴と入れ替えて取り出し、満ちていれば2倍の配列に写してから書き戻す。
-- 最後に長さと、添字0、N/2、N - 1の要素を書く。読み出しはO(1)で、配列を通して読まない
import Array
import Env
import Heap (Heap, Ref, run_heap, new, get, set, swap)
import String

grow : Array Int -> Int -> <Panic> Array Int
grow a cap =
  let copy e j =
    if j == cap then e
    else copy (Array.set e j a[j]) (j + 1)
  copy (Array.make (2 * cap) 0) 0

push : Ref h (Array Int) -> Ref h Int -> Array Int -> Int -> <Heap h, Panic> Unit
push d l hole x =
  let a = swap d hole
  let len = get l
  let cap = Array.length a
  let b = if len == cap then grow a cap else a
  set d (Array.set b len x)
  set l (len + 1)

fill : Ref h (Array Int) -> Ref h Int -> Array Int -> Int -> Int -> <Heap h, Panic> Unit
fill d l hole i total =
  if i == total then ()
  else
    push d l hole i
    fill d l hole (i + 1) total

vec : Int -> <Panic> String
vec n = run_heap (fn () ->
  let d = new (Array.make 16 0)
  let l = new 0
  let hole = Array.make 0 0
  fill d l hole 0 n
  let a = get d
  show (get l) ++ " " ++ show a[0] ++ " " ++ show a[n / 2] ++ " " ++ show a[n - 1])

main : Unit -> <IO, Panic> Unit
main () =
  let n = size 100000
  println (vec n)

-- 引数がなければ既定の大きさを使う。`bench/run-gate.sh`などは大きな大きさを引数で渡す
-- (docs/implementation/benchmarks.mdの「基準のプログラム」)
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
