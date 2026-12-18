-- E1058: `std.Heap`の`Heap`は抽象エフェクトで、利用者は生の操作`alloc`をhandlerの節に書けない。書けると、`Heap`を
-- rowに持たない関数がセルを読める (docs/spec/effects.mdの「抽象エフェクト」)
import std.Heap

main : Unit -> <IO, Panic> Unit
main () =
  let n = handle Heap.get (Heap.new 1) with
    | fn Heap.alloc x -> x
  println (show n)
