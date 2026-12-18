-- E2024: 地点を囲むローカルの再帰関数は、前の回の領域のセル`prev`を次の回へ渡す。再帰はどの回も同じ地点の`h1`に入る
import std.Heap (run_heap, new, get)

main : Unit -> <IO, Panic> Unit
main () =
  let go n prev = run_heap (fn () ->
    let r = new n
    if n == 0 then get prev else go (n - 1) r)
  println "x"
