-- E3001: `std.Arena`の`get`、`set`、`swap`は値の型を`Unr`に縛る。包む関数のスキームもその制約を持つので、`FileIn`の
-- `Ref`には使えない
import std.FileIn
import std.Arena

read : Arena.Ref h a -> <Arena.Heap h> a
read r = Arena.get r

write : Arena.Ref h a -> a -> <Arena.Heap h> Unit
write r x = Arena.set r x

exchange : Arena.Ref h a -> a -> <Arena.Heap h> a
exchange r x = Arena.swap r x

reads : Arena.Ref h FileIn.FileIn -> <Arena.Heap h> FileIn.FileIn
reads r = read r

writes : Arena.Ref h FileIn.FileIn -> FileIn.FileIn -> <Arena.Heap h> Unit
writes r f = write r f

exchanges : Arena.Ref h FileIn.FileIn -> FileIn.FileIn -> <Arena.Heap h> FileIn.FileIn
exchanges r f = exchange r f

main : Unit -> <IO> Unit
main () = println "x"
