-- 領域の中の`multi`のhandlerは、再開をまたいで同じセルを見る。2度の再開がどちらも1つのセルを1増やすので`[1, 2]`に
-- なる。`multi`の継続は同じ領域のセルにも入れられる。セルから2度再開し、継続の中でも`new`を呼ぶ。検査モードは
-- 漏れも`LinDup`も報告しない
-- (docs/spec/types.mdの「隠した領域」)
import std.Arena (Heap, Ref, Region, NewArena (..), finish, ref, get, set)
import std.List

effect Choose where
  multi choose : Unit -> Bool

bump : Region h -> Ref h Int -> <Choose, Heap h, Panic> Int
bump rg r =
  let _ = choose ()
  let extra = ref rg 100
  set r (get r + 1)
  get r + get extra - 100

shared : Unit -> <Panic> List Int
shared () = let New own = Arena.new () in finish own (fn rg ->
  let r = ref rg 0
  handle bump rg r with
    | ctl choose () k -> List.append (k True) (k False)
    | return x -> [x])

stored : Unit -> <Panic> List Int
stored () = let New own = Arena.new () in finish own (fn rg ->
  let r = ref rg 10
  let saved = ref rg None
  let first = handle bump rg r with
    | ctl choose () k ->
      set saved (Some k)
      []
    | return x -> [x]
  match get saved with
    | Some k -> List.append first (List.append (k True) (k False))
    | None -> first)

main : Unit -> <IO, Panic> Unit
main () =
  println (show (shared ()))
  println (show (stored ()))
