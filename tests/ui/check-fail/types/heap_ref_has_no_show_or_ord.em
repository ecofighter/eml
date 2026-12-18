-- E2006: `Ref`は`Eq`だけを持ち、`Show`も`Ord`も持たない
import std.Heap

shown : Heap.Ref h Int -> String
shown r = show r

less : Heap.Ref h Int -> Heap.Ref h Int -> Bool
less a b = a < b

main : Unit -> <IO> Unit
main () = println "x"
