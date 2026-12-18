-- E1058: 生の操作`alloc`は`std.Heap`の外で起こせない。セルは`new`で作る
import std.Heap (run_heap, get)

main : Unit -> <IO, Panic> Unit
main () =
  let n : Int = run_heap (fn () -> get (Heap.alloc 1))
  println (show n)
