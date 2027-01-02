-- 領域を持つ`once`の継続を、昇格した`par`の右の子で再開する。forkは継続と一緒に領域とchunkを右の子へ移すので、
-- 右の子は前に作ったセルを読み、40個の`ref`でchunkの境をまたいで書ける。領域は右の子の上で終わり、どのchunkも
-- 漏れない (docs/spec/object-model.mdの「領域とchunk」、docs/future/multicore.mdの「不変条件」)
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
  let later = fill rg 40 []
  set sum (total first 0 + total later 0)
  get sum)

start : Unit -> <Panic> Step
start () =
  handle Done (body ()) with
    | ctl pause () k -> Paused k

run_out : Step -> <Panic> Int
run_out s = match s with
  | Done n -> n
  | Paused k ->
    drop k
    -1

main : Unit -> <IO, Panic> Unit
main () =
  match start () with
    | Paused k ->
      let (a, b) = Par.par (fn () -> spin 8192 + 1) (fn () -> run_out (k ()))
      println (show (a, b))
    | Done n -> println (show n)
