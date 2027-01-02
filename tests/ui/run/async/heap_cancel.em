-- `finish`の中で待つタスクを取り消すと、巻き戻しが領域を持つフレームを抜け、領域とセルの値を解放する。1つ目の
-- タスクは取り消しを捕まえずに終わり、2つ目は`finish`の外の`try_io`で捕まえる。どちらも検査モードで漏れが出ない
-- (docs/spec/stdlib.mdの「取り消し」、docs/spec/object-model.mdの「領域とchunk」)
import std.Async (Async)
import std.Chan
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get)

fill : Region h -> Int -> List (Ref h String) -> <Heap h, Panic> List (Ref h String)
fill rg i acc =
  if i == 0 then acc
  else fill rg (i - 1) (ref rg (show i) :: acc)

waiting : Chan.Chan Int -> Chan.Chan Int -> <IO, Panic, Async> Int
waiting ready idle = let New own = Arena.new () in finish own (fn rg ->
  let cells = fill rg 20 []
  let _ = Chan.send 1 ready
  match Chan.recv idle with
    | Some n -> n
    | None -> match cells with
      | r :: _ -> if get r == "1" then 1 else 0
      | [] -> 0)

body : Chan.Chan Int -> <IO, Panic, Async> Unit
body idle =
  let ready = Chan.new 2
  let plain = Async.start (fn () -> waiting ready idle)
  let caught = Async.start (fn () ->
    match try_io (fn () -> waiting ready idle) with
      | Ok n -> println "unreachable \{show n}"
      | Err e -> println "caught: \{show e.kind}")
  let _ = Chan.recv ready
  let _ = Chan.recv ready
  Async.cancel plain
  Async.cancel caught
  Chan.close ready

main : Unit -> <IO, Panic, Async> Unit
main () =
  let idle = Chan.new 0
  Async.scope (fn _ -> body idle)
  Chan.close idle
  println "after run"
