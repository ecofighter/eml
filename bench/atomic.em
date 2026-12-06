-- 1つの`Counter`に`Atomic.add`で足すことを10万回繰り返す末尾再帰のループ。ネイティブのコードでは、速いモードの
-- `add`はCPUのアトミック命令1つになる (docs/implementation/benchmarks.mdの「基準のプログラム」)。
import Std.Atomic

count : Int -> Atomic.Counter -> <IO, Panic> Int
count i c =
  if i == 0 then Atomic.load c
  else
    let _ = Atomic.add i c
    count (i - 1) c

main : Unit -> <IO, Panic> Unit
main () = println (show (count 100000 (Atomic.new 0)))
