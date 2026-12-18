-- E3001: `new`は値の型を`Unr`に縛る。包む関数のスキームもその制約を持つので、`FileIn`のセルは作れない
import std.FileIn
import std.Heap (Heap, Ref, new)

keep : a -> <Heap h> Ref h a
keep x = new x

keeps : FileIn.FileIn -> <Heap h> Ref h FileIn.FileIn
keeps f = keep f

main : Unit -> <IO> Unit
main () = println "x"
