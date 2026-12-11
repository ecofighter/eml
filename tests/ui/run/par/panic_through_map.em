-- `Par.map`のコールバックの算術の`Panic`は、背骨の`par`を1段ずつ起こし直されて、`Par.map`を呼んだ側の`try_panic`に
-- 届く (docs/spec/stdlib.mdの「`Std.Par`」)。
import Std.Array
import Std.Par

main : Unit -> <IO, Panic> Unit
main () =
  let xs = Par.tabulate 3000 (fn i -> if i == 2500 then 9223372036854775807 else i)
  println (show (try_panic (fn () -> Array.length (Par.map (fn x -> x + 1) xs))))
