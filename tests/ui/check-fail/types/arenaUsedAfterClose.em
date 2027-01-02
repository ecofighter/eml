-- 閉じた領域のセルを後で使う。1件目はすぐ下で、2件目は同じ名前の別の領域の中で使う
import std.Arena (NewArena (..), new, finish, ref, get, within)

late : Unit -> <Panic> Int
late () =
  let New a = new ()
  let (c, a) = within a (fn r -> ref r 1)
  let one = finish a (fn _ -> get c)
  one + get c

other : Unit -> <Panic> Int
other () =
  let New a = new ()
  let (c, a) = within a (fn r -> ref r 1)
  let one = finish a (fn _ -> get c)
  let New a = new ()
  one + finish a (fn _ -> get c)

main : Unit -> Unit
main () = ()
