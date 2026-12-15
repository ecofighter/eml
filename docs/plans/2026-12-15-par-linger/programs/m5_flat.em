-- 定数の2つの子を持つ平らな`par`を1,000,000回回す。
import Std.Par

loop : Int -> Int -> <Panic> Int
loop i acc =
  if i == 0 then acc
  else
    let (a, b) = Par.par (fn () -> 1) (fn () -> 2)
    loop (i - 1) (acc + a + b)

main : Unit -> <IO, Panic> Unit
main () = println (show (loop 1000000 0))
