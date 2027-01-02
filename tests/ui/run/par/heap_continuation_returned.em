-- 領域を持つ`once`の継続を`par`の右の子で再開し、右の子は本体が2度目に止まったところで新しい継続を返す。joinは
-- 継続と一緒に領域とchunkを親へ戻すので、親は新しい継続を再開し、前に作ったセルを読み、書ける。chunkの容量は15、
-- 31、63と増えるので、右の子の40個の`new`は16個目と47個目のセルで境をまたぎ、親の70個の`new`は110個目のセルで
-- 境をまたぐ。どのchunkも漏れない (docs/spec/object-model.mdの「領域とchunk」、docs/future/multicore.mdの
-- 「不変条件」)
import std.Par
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)

effect Pause where
  pause : Unit -> Unit

data Step =
  | Done Int
  | Paused (once Unit -> <Panic> Step)

spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)

fill : Region h -> Int -> List (Ref h Int) -> <Heap h, Panic> List (Ref h Int)
fill rg i acc = if i == 0 then acc else fill rg (i - 1) (ref rg i :: acc)

total : List (Ref h Int) -> Int -> <Heap h, Panic> Int
total cells acc = match cells with
  | [] -> acc
  | r :: rest -> total rest (acc + get r)

body : Unit -> <Pause, Panic> Int
body () = let New own = Arena.new () in finish own (fn rg ->
  let first = fill rg 10 []
  let sum = ref rg 0
  pause ()
  let middle = fill rg 40 []
  set sum (total first 0 + total middle 0)
  pause ()
  let last = fill rg 70 []
  set sum (get sum + total last 0)
  get sum)

start : Unit -> <Panic> Step
start () =
  handle Done (body ()) with
    | ctl pause () k -> Paused k

run_out : Step -> <Panic> Int
run_out s = match s with
  | Done n -> n
  | Paused k -> run_out (k ())

main : Unit -> <IO, Panic> Unit
main () =
  match start () with
    | Paused k ->
      let (a, s) = Par.par (fn () -> spin 8192 + 1) (fn () -> k ())
      println (show (a, run_out s))
    | Done n -> println (show n)
