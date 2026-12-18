-- E3006: rowの変数を通しても同じである。`twice`の`e`に`multi`の操作が入ると、`run_heap`の領域が2度使われる
import std.Heap (run_heap, new, get)

effect Choose where
  multi choose : Unit -> Bool

twice : (Unit -> <e> Int) -> <Panic | e> Int
twice f = run_heap (fn () ->
  let r = new 1
  f () + get r)

main : Unit -> <IO, Panic> Unit
main () =
  let n = handle twice (fn () -> if choose () then 1 else 2) with
    | ctl choose () k -> k True + k False
  println (show n)
