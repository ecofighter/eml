-- E3001: `std.Heap`の`get`、`set`、`swap`は値の型を`Unr`に縛る。包む関数のスキームもその制約を持つので、`FileIn`の
-- `Ref`には使えない
import std.FileIn
import std.Heap

read : Heap.Ref h a -> <Heap.Heap h> a
read r = Heap.get r

write : Heap.Ref h a -> a -> <Heap.Heap h> Unit
write r x = Heap.set r x

exchange : Heap.Ref h a -> a -> <Heap.Heap h> a
exchange r x = Heap.swap r x

reads : Heap.Ref h FileIn.FileIn -> <Heap.Heap h> FileIn.FileIn
reads r = read r

writes : Heap.Ref h FileIn.FileIn -> FileIn.FileIn -> <Heap.Heap h> Unit
writes r f = write r f

exchanges : Heap.Ref h FileIn.FileIn -> FileIn.FileIn -> <Heap.Heap h> FileIn.FileIn
exchanges r f = exchange r f

main : Unit -> <IO> Unit
main () = println "x"
