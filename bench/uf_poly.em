-- `uf.em`と同じだが、セルの読み書きをどれもrow多相のトップレベルの関数`rd`と`wr`に通す。`Heap h`をrowに持つ
-- 補助を呼ぶ形の費用を測る
import std.Array
import std.Env
import std.Arena (Heap, Ref, NewArena (..), finish, ref, get, set)
import std.String

rd : Ref h Int -> <Heap h | e> Int
rd r = get r

wr : Ref h Int -> Int -> <Heap h | e> Unit
wr r v = set r v

uf : Int -> Int -> <Panic> Int
uf n m =
  let New a = Arena.new ()
  use rg <- finish a
  let parent = Array.tabulate n (fn i -> ref rg i)
  let sizes = Array.tabulate n (fn _ -> ref rg 1)
  var seed = 42
  var comps = n
  let find x =
    let p = rd parent[x]
    if p == x then x
    else
      let g = rd parent[p]
      wr parent[x] g
      find g
  for 0 m (fn _ ->
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let a = find (seed % n)
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let b = find (seed % n)
    if a != b then
      comps <- comps - 1
      let sa = rd sizes[a]
      let sb = rd sizes[b]
      if sa < sb then
        wr parent[a] b
        wr sizes[b] (sa + sb)
      else
        wr parent[b] a
        wr sizes[a] (sa + sb))
  comps

main : Unit -> <IO, Panic> Unit
main () =
  let n = size 20000
  println (show (uf n (2 * n)))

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
usage () = panic "usage: uf_poly [SIZE]"
