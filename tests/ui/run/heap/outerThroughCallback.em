-- 外の領域の名札とセルは、rowの末尾がrigidな補助`skip`の引数の中でも使える。外の領域の名札で作ったセルは外の領域に
-- 入るので、そのセルは中の領域が終わった後も外で読める。20個作って外の領域のchunkの境をまたぐ
-- (docs/spec/types.mdの「隠した領域」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)

skip : (Unit -> <e> a) -> <e> a
skip cb = cb ()

madeOutside : Region h -> Int -> List (Ref h Int) -> <Heap h, Panic> List (Ref h Int)
madeOutside rg i acc =
  if i == 0 then acc
  else
    let r = skip (fn () -> ref rg i)
    madeOutside rg (i - 1) (r :: acc)

total : List (Ref h Int) -> Int -> <Heap h, Panic> Int
total cells acc = match cells with
  | [] -> acc
  | r :: rest -> total rest (acc + get r)

main : Unit -> <IO, Panic> Unit
main () =
  let New own = Arena.new ()
  let out = finish own (fn rg ->
    let r1 = ref rg 1
    let New own = Arena.new ()
    let (seen, made) = finish own (fn ri ->
      let inner = ref ri 10
      let seen = skip (fn () ->
        set r1 (get r1 + 1)
        get r1)
      set inner (get inner + seen)
      let made = madeOutside rg 20 []
      let v = get inner
      let one = skip (fn () -> ref rg v)
      (seen, one :: made))
    (seen, get r1, total made 0))
  println (show out)
