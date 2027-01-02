-- 5000のセルを作り、早いほうのセルをどれも読み戻す。セルは領域が終わるまで残り、chunkの境をいくつもまたぐ
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get)

build : Region h -> Int -> List (Ref h Int) -> <Heap h, Panic> List (Ref h Int)
build rg i acc = if i == 0 then acc else build rg (i - 1) (ref rg i :: acc)

total : List (Ref h Int) -> Int -> <Heap h, Panic> Int
total cells acc = match cells with
  | [] -> acc
  | r :: rest -> total rest (acc + get r)

main : Unit -> <IO, Panic> Unit
main () =
  let New own = Arena.new ()
  let n = finish own (fn rg ->
    let cells = build rg 5000 []
    total cells 0)
  println (show n)
