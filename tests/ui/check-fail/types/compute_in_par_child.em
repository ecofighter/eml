-- E2002: `compute`は`IO`と`Async`を行うので、`par`の子の中では呼べない (docs/spec/stdlib.mdの「`std.Par`」)。
import std.Par
import std.Async (Async)

main : Unit -> <IO, Panic, Async> Unit
main () =
  let (a, b) = Par.par (fn () -> Async.compute (fn () -> 1)) (fn () -> 2)
  println (show (a + b))
