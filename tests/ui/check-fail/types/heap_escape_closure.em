-- E2024: セルを読む閉包を返すと、領域が終わった後に呼べる。脱出した束縛は`Heap h1`のラベルを持たないので、外での
-- 呼び出しにE2002は続かない
import std.Heap (run_heap, new, get)

main : Unit -> <IO, Panic> Unit
main () =
  let f = run_heap (fn () ->
    let r = new 1
    fn () -> get r)
  println (show (f ()))
