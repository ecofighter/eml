-- `uf_var.em`と同じunion-findを、`std.Arena`のセルで書く。`parent`と`sizes`は節ごとに1つの`Ref`を持つ配列で、
-- `seed`と`comps`は領域の中の`var`である。引数N (既定は20000) 個の要素に2N回の併合を乱数で行い、残った成分の数を書く
import std.Array
import std.Env
import std.Arena (Heap, Ref, NewArena (..), finish, ref, get, set)
import std.String

uf : Int -> Int -> <Panic> Int
uf n m =
  let New a = Arena.new ()
  use rg <- finish a
  let parent = Array.tabulate n (fn i -> ref rg i)
  let sizes = Array.tabulate n (fn _ -> ref rg 1)
  var seed = 42
  var comps = n
  let find x =
    let p = get parent[x]
    if p == x then x
    else
      let g = get parent[p]
      set parent[x] g
      find g
  for 0 m (fn _ ->
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let a = find (seed % n)
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let b = find (seed % n)
    if a != b then
      comps <- comps - 1
      let sa = get sizes[a]
      let sb = get sizes[b]
      if sa < sb then
        set parent[a] b
        set sizes[b] (sa + sb)
      else
        set parent[b] a
        set sizes[a] (sa + sb))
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
usage () = panic "usage: uf [SIZE]"
