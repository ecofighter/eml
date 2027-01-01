-- E2002: 閉じた領域のセルを、別の領域の`finish`の中で読む (docs/spec/types.mdの「隠した領域」)
import std.Arena (NewArena (..), Heap, Ref, Region, Arena, finish, within, ref, get, set)

data Cell = forall h. Cell (Ref h Int)

mk : Unit -> Cell
mk () =
  let New a = Arena.new ()
  finish a (fn rg -> Cell (ref rg 7))

main : Unit -> <IO, Panic> Unit
main () =
  let Cell r = mk ()
  let New a = Arena.new ()
  println (show (finish a (fn rg -> get r)))
