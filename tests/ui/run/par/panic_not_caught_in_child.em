-- 子の中で捕まえない`Panic`は、その子だけを終える。`par`は両方の子が終わった後で、それを呼んだ側で起こし直す。
-- 呼んだ側の`try_panic`はメッセージを受け取る (docs/spec/stdlib.mdの「`Std.Par`」)。
import Std.Par

spin : Int -> <Panic> Int
spin n = if n == 0 then 0 else spin (n - 1)

boom : Unit -> <Panic> Int
boom () = panic "boom"

main : Unit -> <IO, Panic> Unit
main () =
  println (show (try_panic (fn () -> Par.par boom (fn () -> spin 40))))
  println (show (try_panic (fn () -> Par.par (fn () -> spin 40) boom)))
  println (show (try_panic (fn () -> Par.par (fn () -> spin 40 + 9223372036854775807 + 1) (fn () -> 2))))
