-- 外の領域のセルに入れた、別の領域のセルを読む閉包
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, close, ref, get)

go : Arena h -> Arena g -> <Panic> Int
go a b =
  let (p, a) = within a (fn r -> ref r 40)
  let (c, b) = within b (fn r -> ref r (fn () -> get p))
  let ((x, b), a) = within a (fn _ -> within b (fn _ -> (get c) ()))
  close a
  close b
  x

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (go a b))
