-- 線形に受け渡す`MutArray Int`に、引数N (既定は100000) 回のpushを行う。容量16から始め、満ちたら2倍の配列に写す。
-- 最後に長さと、添字0、N/2、N - 1の要素を書く。読み出しはO(1)で、配列を通して読まない。
import Env
import MutArray
import String

grow : MutArray Int -> Int -> <Panic> MutArray Int
grow d cap =
  let copy d e j =
    if j == cap then
      let _ = MutArray.freeze d
      e
    else
      let (x, d2) = MutArray.read d j
      copy d2 (MutArray.write e j x) (j + 1)
  copy d (MutArray.make (2 * cap) 0) 0

push : MutArray Int -> Int -> Int -> Int -> <Panic> (MutArray Int, Int)
push d cap len x =
  if len == cap then (MutArray.write (grow d cap) len x, 2 * cap)
  else (MutArray.write d len x, cap)

fill : MutArray Int -> Int -> Int -> Int -> <Panic> (MutArray Int, Int)
fill d cap i total =
  if i == total then (d, cap)
  else
    let (d2, cap2) = push d cap i i
    fill d2 cap2 (i + 1) total

main : Unit -> <IO, Panic> Unit
main () =
  let n = size 100000
  let (d, _) = fill (MutArray.make 16 0) 16 0 n
  let (a, d1) = MutArray.read d 0
  let (b, d2) = MutArray.read d1 (n / 2)
  let (c, d3) = MutArray.read d2 (n - 1)
  let _ = MutArray.freeze d3
  println (show n ++ " " ++ show a ++ " " ++ show b ++ " " ++ show c)

-- 引数がなければ既定の大きさを使う。`bench/run-gate.sh` などは大きな大きさを引数で渡す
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
usage () = panic "usage: vec_mut [SIZE]"
