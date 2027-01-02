-- 領域を持つ`once`の継続をchannelで送り、受け手のタスクが再開する。送りは継続と一緒に領域とchunkを受け手へ移す
-- ので、受け手は前に作ったセルを読み、40個の`new`でchunkの境をまたいで書ける。領域は受け手の上で終わり、どの
-- chunkも漏れない (docs/spec/object-model.mdの「領域とchunk」、docs/future/multicore.mdの「不変条件」)
import std.Async (Async)
import std.Chan
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)

effect Pause where
  pause : Unit -> Unit

data Step =
  | Done Int
  | Paused (once Unit -> <Panic> Step)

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
  | Paused k -> run_out (k ())

put : a -> Chan.Chan a -> <IO, Async> Unit
put x c =
  match Chan.send x c with
    | Chan.Sent -> ()
    | Chan.Rejected x -> drop x

resume : Chan.Chan Step -> Chan.Chan Int -> <IO, Panic, Async> Unit
resume inbox outbox =
  match Chan.recv inbox with
    | Some s -> put (run_out s) outbox
    | None -> ()

main : Unit -> <IO, Panic, Async> Unit
main () =
  let inbox = Chan.new 0
  let outbox = Chan.new 1
  Async.spawn (fn () -> resume inbox outbox)
  put (start ()) inbox
  match Chan.recv outbox with
    | Some n -> println (show n)
    | None -> println "unreachable"
  Chan.close inbox
  Chan.close outbox
