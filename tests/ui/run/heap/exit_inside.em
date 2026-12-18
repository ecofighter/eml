-- `run_heap`の中の`exit`は領域を持つフレームを抜け、領域と20個のセルの値を解放してから終わる。外の`run_heap`の
-- 領域も同じように解放する。検査モードは漏れを報告しない (docs/spec/object-model.mdの「領域とchunk」)
import std.Heap (Heap, Ref, run_heap, new, get)

fill : Int -> List (Ref h String) -> <Heap h, Panic> List (Ref h String)
fill i acc =
  if i == 0 then acc
  else fill (i - 1) (new (show i) :: acc)

main : Unit -> <IO, Panic> Unit
main () =
  run_heap (fn () ->
    let outer = fill 20 []
    run_heap (fn () ->
      let cells = fill 20 []
      match cells with
        | r :: _ -> println (get r)
        | [] -> ()
      exit 5)
    match outer with
      | r :: _ -> println (get r)
      | [] -> ())
