-- `reuse_token_io_failure`と同じく、生きているtokenを持ったまま`try_io`へ巻き戻す。
-- `step`は呼び出しをまたいで`tag`の文字列も持つので、tokenは鎖の根でなく、根の下の節点に並ぶ
-- (docs/spec/native.md の「巻き戻しの地点」)。巻き戻しはその節点のtokenも手放す
import std.FileIn
import std.List

data Stats =
  | Stats { count : Int, total : Int, a : Int, b : Int, c : Int, d : Int, e : Int }

probe : Int -> Int -> <IO, Panic> Unit
probe depth count =
  if depth == 0 then (if count > 3 then FileIn.close (FileIn.open "missing.txt") else ())
  else probe (depth - 1) count

step : String -> Stats -> <IO, Panic> Stats
step tag st =
  match st with
    | Stats { count, total } ->
      let next = count + 1
      probe 5 next
      println tag
      Stats { count = next, total = total + next, a = 0, b = 0, c = 0, d = 0, e = 0 }

run : Int -> String -> Stats -> <IO, Panic> Stats
run n tag st =
  if n == 0 then st
  else
    let st = step tag st
    println "count \{st.count} \{tag}"
    run (n - 1) tag st

main : Unit -> <IO, Panic> Unit
main () =
  let tag = "t" ++ show (List.length [1])
  match try_io (fn () -> run (List.length [1, 2, 3, 4, 5, 6]) tag (Stats { count = 0, total = 0, a = 0, b = 0, c = 0, d = 0, e = 0 })) with
    | Ok st -> println "total \{st.total}"
    | Err e -> println "Err \{e}"
