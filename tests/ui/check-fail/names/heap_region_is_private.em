-- E1001: 領域を作る行は`Std.Heap`の外から見えない
import Heap

main : Unit -> <IO> Unit
main () =
  let r = Heap.region_new ()
  println "x"
