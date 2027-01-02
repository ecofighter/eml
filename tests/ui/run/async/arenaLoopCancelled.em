-- 自分を末尾で呼ぶループが、領域を開いたまま待つ。取り消しと期限は周の途中の待ちで届き、その周が開いていた領域と、ループが
-- 持ち回る領域を手放す
-- (docs/spec/tasks.mdの「取り消しの届け方」、docs/spec/linearity.mdの「暗黙の後始末」)
import std.Async (Async)
import std.Arena (Arena, Ref, NewArena (..), finish, ref, get, set)

rounds : Arena h -> Ref h (List Int) -> Int -> <IO, Panic, Async> Int
rounds a r n =
  if n == 0 then finish a (fn _ -> sum (get r) 0)
  else
    let ((), a) = Arena.within a (fn _ ->
      let New b = Arena.new ()
      finish b (fn rg ->
        let mine = ref rg n
        Async.sleep_ms 10
        set r (get mine :: get r)))
    if n % 5 == 0 then println "round \{show n}" else ()
    rounds a r (n - 1)

sum : List Int -> Int -> <Panic> Int
sum xs acc = match xs with
  | [] -> acc
  | x :: rest -> sum rest (acc + x)

job : Int -> <IO, Panic, Async> Int
job n =
  let New a = Arena.new ()
  let (r, a) = Arena.within a (fn rg -> ref rg [])
  rounds a r n

main : Unit -> <IO, Panic, Async> Unit
main () =
  println (show (job 20))
  println (show (Async.timeout 105 (fn () -> job 20)))
  let r = try_io (fn () ->
    Async.scope (fn s ->
      let t = Async.start_in s (fn () -> job 100)
      Async.sleep_ms 35
      Async.cancel_scope s
      Async.await t))
  match r with
    | Ok n -> println (show n)
    | Err e -> println (show e.kind)
