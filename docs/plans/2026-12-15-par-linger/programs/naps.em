-- 8つのタスクが1 msの眠りを300回ずつ繰り返す。workerはタイマーで空き、何も盗まない。
import Async (Async)
import Async

naps : Int -> Int -> <IO, Panic, Async> Int
naps i acc = if i == 0 then acc else
  let _ = Async.sleep_ms 1
  naps (i - 1) (acc + 1)

starts : Int -> List (Async.Task Int) -> <IO, Panic, Async> List (Async.Task Int)
starts k acc = if k == 0 then acc else starts (k - 1) (Async.start (fn () -> naps 300 0) :: acc)

awaits : List (Async.Task Int) -> Int -> <IO, Panic, Async> Int
awaits ts sum =
  match ts with
    | Nil -> sum
    | t :: rest -> awaits rest (sum + Async.await t)

main : Unit -> <IO, Panic, Async> Unit
main () = println (show (awaits (starts 8 Nil) 0))
