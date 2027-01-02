-- `uf.em`と同じunion-findで、`parent`と`sizes`の表をそれぞれ1つのセル`Ref h (Array Int)`に持つ。読みはセルの配列を
-- 引き、書きは`swap`で配列を穴と入れ替えてから書き戻す。穴はループの前で1度だけ作る
import std.Array
import std.Env
import std.Arena (Heap, Ref, NewArena (..), finish, ref, get, set, swap)
import std.String

uf : Int -> Int -> <Panic> Int
uf n m =
  let New a = Arena.new ()
  use rg <- finish a
  let parent = ref rg (Array.tabulate n (fn i -> i))
  let sizes = ref rg (Array.make n 1)
  let hole = Array.make 0 0
  let write c i v =
    let a = swap c hole
    set c (Array.set a i v)
  var seed = 42
  var comps = n
  let find x =
    let p = (get parent)[x]
    if p == x then x
    else
      let g = (get parent)[p]
      write parent x g
      find g
  for 0 m (fn _ ->
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let a = find (seed % n)
    seed <- (seed * 1103515245 + 12345) % 2147483648
    let b = find (seed % n)
    if a != b then
      comps <- comps - 1
      let sa = (get sizes)[a]
      let sb = (get sizes)[b]
      if sa < sb then
        write parent a b
        write sizes b (sa + sb)
      else
        write parent b a
        write sizes a (sa + sb))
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
usage () = panic "usage: uf_one_cell [SIZE]"
