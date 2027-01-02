-- E2002: 持ち主のない箱を開いた領域は、どの持ち主とも合わない
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, Ref, NewArena (..), within, close, ref, get)

data Any = forall h. Any (Ref h Int)

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  let (p, a) = within a (fn r -> ref r 1)
  let box = Any p
  let Any q = box
  let Any s = box
  let (x, a) = within a (fn _ -> get q + get s)
  close a
  println (show x)
