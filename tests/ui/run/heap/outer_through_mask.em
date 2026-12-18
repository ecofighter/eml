-- 外の領域のセルは、rigidなrowの末尾を持つ補助`skip`を通せば、中の領域の中で読み書きできる。`skip`の中の`new`は
-- 外の領域にセルを作るので、そのセルは中の領域が終わった後も外で読める。20個作って外の領域のchunkの境をまたぐ
-- (docs/spec/types.mdの「`run_heap`の適用」)
import std.Heap (Heap, Ref, run_heap, new, get, set)

skip : (Unit -> <e> a) -> <Heap h | e> a
skip cb = cb ()

made_outside : Int -> List (Ref h Int) -> <Heap h2, Heap h, Panic> List (Ref h Int)
made_outside i acc =
  if i == 0 then acc
  else
    let r = skip (fn () -> new i)
    made_outside (i - 1) (r :: acc)

total : List (Ref h Int) -> Int -> <Heap h, Panic> Int
total cells acc = match cells with
  | [] -> acc
  | r :: rest -> total rest (acc + get r)

main : Unit -> <IO, Panic> Unit
main () =
  let out = run_heap (fn () ->
    let r1 = new 1
    let (seen, made) = run_heap (fn () ->
      let inner = new 10
      let seen = skip (fn () ->
        set r1 (get r1 + 1)
        get r1)
      set inner (get inner + seen)
      let made = made_outside 20 []
      let v = get inner
      let one = skip (fn () -> new v)
      (seen, one :: made))
    (seen, get r1, total made 0))
  println (show out)
