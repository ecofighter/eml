-- 平らな`par`の繰り返し。2,000回のforkが、盗む側の訪れと続けて並ぶ。訪れが`Raced`と答えても、シェルは同じ欄をまた
-- 訪れ、どのworker数でも和は変わらない (docs/spec/scheduler.mdの「`par`のforkとjoin」)。
import Std.Par

loop : Int -> Int -> <Panic> Int
loop i acc =
  if i == 0 then acc
  else
    let (a, b) = Par.par (fn () -> 1) (fn () -> 2)
    loop (i - 1) (acc + a + b)

main : Unit -> <IO, Panic> Unit
main () = println (show (loop 2000 0))
