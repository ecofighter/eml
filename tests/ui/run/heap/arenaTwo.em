-- 2つの領域に触る閉包は、どちらの持ち主の`within`の中でも呼べる
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, close, ref, get)

go : Arena h -> Arena g -> <Panic> Int
go a b =
  let (p, a) = within a (fn r -> ref r 40)
  let (q, b) = within b (fn r -> ref r 2)
  let f = fn () -> get p
  let ((s, b), a) = within a (fn _ -> within b (fn _ -> f () + get q))
  let (t, a) = within a (fn _ -> f ())
  close a
  close b
  s + t

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let New b = Arena.new ()
  println (show (go a b))
