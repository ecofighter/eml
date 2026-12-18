-- 5000のセルを作り、早いほうのセルをどれも読み戻す。セルは領域が終わるまで残り、chunkの境をいくつもまたぐ
import std.Heap (Heap, Ref, run_heap, new, get)

build : Int -> List (Ref h Int) -> <Heap h, Panic> List (Ref h Int)
build i acc = if i == 0 then acc else build (i - 1) (new i :: acc)

total : List (Ref h Int) -> Int -> <Heap h, Panic> Int
total cells acc = match cells with
  | [] -> acc
  | r :: rest -> total rest (acc + get r)

main : Unit -> <IO, Panic> Unit
main () =
  let n = run_heap (fn () ->
    let cells = build 5000 []
    total cells 0)
  println (show n)
