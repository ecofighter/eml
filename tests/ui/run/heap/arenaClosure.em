-- セルに書く閉包を外の領域に入れ、持ち主のある`within`の中で呼ぶ
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, finish, close, ref, get, set)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New o = Arena.new ()
  let (p, a) = within a (fn r -> ref r 40)
  let (c, o) = within o (fn r -> ref r (fn () -> set p (get p + 1)))
  let (x, a) = within a (fn _ -> finish o (fn _ ->
    (get c) ()
    (get c) ()
    get c))
  let (y, a) = within a (fn _ ->
    x ()
    get p)
  close a
  println (show y)
