-- 書き誤った領域は誤りの跡になり、そのラベルは今のrowのどの領域とも合う。E2002を連鎖させない
import std.Arena (NewArena (..), Arena, Ref, finish, get)

data Box = forall g. Box (Arena g) (Ref g Int)

open_ : Box -> Int
open_ (Box a r) =
  let own a = finish (a : Arena wrong) (fn _ -> get r)
  own a

main : Unit -> Unit
main () = ()
