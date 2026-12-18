-- `Counter`は`Async`のタスクの外でも使える。`add`は足した後の値を返し、64ビットで巻き戻る
-- (docs/spec/stdlib.md の「`std.Atomic`」)。
import std.Atomic

main : Unit -> <IO> Unit
main () =
  let c = Atomic.new 9223372036854775806
  println (show (Atomic.add 1 c))
  println (show (Atomic.add 1 c))
  Atomic.store 0 c
  println (show (Atomic.add (-3) c))
  println (show (Atomic.load c))
