-- E2022: `Ref`の語は領域のslotの番地なので、Cの関数と受け渡せない。引数でも結果でも断る
import std.Heap

extern "C" take : Heap.Ref Unit Int -> <IO> Int
extern "C" give : Int -> <IO> Heap.Ref Unit Int

main : Unit -> <IO> Unit
main () = println "x"
