-- `finish`の中の`exit`は領域を持つフレームを抜け、領域と20個のセルの値を解放してから終わる。外の`finish`の
-- 領域も同じように解放する。検査モードは漏れを報告しない (docs/spec/object-model.mdの「領域とchunk」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get)

fill : Region h -> Int -> List (Ref h String) -> <Heap h, Panic> List (Ref h String)
fill rg i acc =
  if i == 0 then acc
  else fill rg (i - 1) (ref rg (show i) :: acc)

main : Unit -> <IO, Panic> Unit
main () =
  let New own = Arena.new ()
  finish own (fn rg ->
    let outer = fill rg 20 []
    let New own = Arena.new ()
    finish own (fn rg ->
      let cells = fill rg 20 []
      match cells with
        | r :: _ -> println (get r)
        | [] -> ()
      exit 5)
    match outer with
      | r :: _ -> println (get r)
      | [] -> ())
