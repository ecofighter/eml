-- E2024: セルを読む閉包を返すと、領域が終わった後に呼べる。外での呼び出しに足りない`Heap h1`のE2002は、E2024が
-- 出たので出さない
import Heap (run_heap, new, get)

main : Unit -> <IO, Panic> Unit
main () =
  let f = run_heap (fn () ->
    let r = new 1
    fn () -> get r)
  println (show (f ()))
