-- `var`と`MutArray`で書いたunion-find (経路の半分の短縮と大きさによる併合)。引数N (既定は20000) 個の要素に、
-- 2N回の併合を乱数で行い、残った成分の数を書く。
import Array
import Env
import MutArray
import String

uf : Int -> Int -> <Panic> (Int, Array Int, Array Int)
uf n m =
  var parent = MutArray.tabulate n (fn i -> i)
  var sizes = MutArray.make n 1
  var seed = 42
  var comps = n
  let find x =
    let p = parent[x]
    if p == x then x
    else
      let g = parent[p]
      parent[x] <- g
      find g
  for 0 m (fn _ ->
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let a = find (seed % n)
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let b = find (seed % n)
    if a != b then
      comps <- comps - 1
      if sizes[a] < sizes[b] then
        parent[a] <- b
        sizes[b] <- sizes[a] + sizes[b]
      else
        parent[b] <- a
        sizes[a] <- sizes[a] + sizes[b])
  let c = comps
  (c, MutArray.freeze parent, MutArray.freeze sizes)

main : Unit -> <IO, Panic> Unit
main () =
  let n = size 20000
  let (c, _, _) = uf n (2 * n)
  println (show c)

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
usage () = panic "usage: uf_var [SIZE]"
