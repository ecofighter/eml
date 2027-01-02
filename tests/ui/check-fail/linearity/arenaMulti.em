-- E3006: 持ち主を持ったまま`multi`の操作を起こせない
-- (docs/spec/stdlib.mdの「`std.Arena`」)
import std.Arena (Arena, NewArena (..), within, close, ref, get)

effect Flip where
  multi flip : Unit -> Bool
go : Arena h -> <Flip, Panic> Int
go a =
  let (x, a) = within a (fn r ->
    let p = ref r 1
    if flip () then get p else 0)
  close a
  x

main : Unit -> <IO, Panic> Unit
main () =
  let New a = Arena.new ()
  println (show (handle go a with
    | ctl flip () k -> k True
    | return x -> x))
