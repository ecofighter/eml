-- E3001: `new`は値の型を`Unr`に縛る。包む関数のスキームもその制約を持つので、`FileIn`のセルは作れない
import std.FileIn
import std.Arena (Heap, Ref, Region, ref)

keep : Region h -> a -> <Heap h> Ref h a
keep rg x = ref rg x

keeps : Region h -> FileIn.FileIn -> <Heap h> Ref h FileIn.FileIn
keeps rg f = keep rg f

main : Unit -> <IO> Unit
main () = println "x"
