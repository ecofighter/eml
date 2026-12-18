-- E1001: 領域を作る行は`std.Heap`の外から見えない
import std.Heap

main : Unit -> <IO> Unit
main () =
  let r = Heap.region_new ()
  println "x"
