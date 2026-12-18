-- 平らな`par`の繰り返し。2,000回のforkが、盗む側の訪れと続けて並ぶ。訪れが`Raced`と答えても、シェルは同じ欄をまた
-- 訪れ、どのworker数でも和は変わらない (docs/spec/scheduler.mdの「`par`のforkとjoin」)。左の子は`spin 4200`で
-- `BEAT`回を少し超える入口を数えるので、右の子は昇格し、その直後に持ち主の取り戻しが来て、盗む側の訪れと並ぶ
-- (docs/spec/native.mdの「時計」)。
import std.Par

spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)

loop : Int -> Int -> <Panic> Int
loop i acc =
  if i == 0 then acc
  else
    let (a, b) = Par.par (fn () -> spin 4200 + 1) (fn () -> 2)
    loop (i - 1) (acc + a + b)

main : Unit -> <IO, Panic> Unit
main () = println (show (loop 2000 0))
